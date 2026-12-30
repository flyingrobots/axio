//! Iterative bounded RFC 8785 JCS encoder and versioned SHA-256 domain digests.
//!
//! This module owns `encode_bounded_canonical_jcs`, `compute_domain_digest`,
//! `compute_projection_digest`, and `compute_causal_input_digest`.
#![deny(clippy::arithmetic_side_effects)]

use super::{
    CAUSAL_INPUT_DIGEST_DOMAIN, CAUSAL_INPUT_SCHEMA, CAUSAL_PROJECTION_DIGEST_DOMAIN,
    error::{CausalDiagnostic, CausalValidationError, DiagnosticCode, ValidationStage},
    wire::{NormalizedAdmissionManifest, NormalizedCausalGraph, NormalizedCausalInput},
};
use crate::jcs::{JCS_MAX_SAFE_INT, JCS_MIN_SAFE_INT, cmp_utf16, sha256_hex};
use serde::Serialize;
use serde_json::{Number, Value};
use std::fmt::Write as _;

fn output_overflow_error() -> CausalValidationError {
    CausalValidationError::from_diagnostics(vec![CausalDiagnostic::new(
        ValidationStage::Stage1Input,
        DiagnosticCode::LimitOutputBytesExceeded,
        None,
        None,
        None,
    )])
}

struct BoundedBuffer {
    bytes: Vec<u8>,
    max_bytes: usize,
}

impl BoundedBuffer {
    fn new(max_bytes: usize) -> Self {
        Self {
            bytes: Vec::new(),
            max_bytes,
        }
    }

    fn push_bytes(&mut self, data: &[u8]) -> Result<(), CausalValidationError> {
        let next = self
            .bytes
            .len()
            .checked_add(data.len())
            .ok_or_else(output_overflow_error)?;
        if next > self.max_bytes {
            return Err(output_overflow_error());
        }
        self.bytes.extend_from_slice(data);
        Ok(())
    }

    fn push_str(&mut self, text: &str) -> Result<(), CausalValidationError> {
        self.push_bytes(text.as_bytes())
    }

    fn push_escaped_string(&mut self, value: &str) -> Result<(), CausalValidationError> {
        self.push_bytes(b"\"")?;
        let mut scratch = String::with_capacity(6);
        for ch in value.chars() {
            match ch {
                '"' => self.push_bytes(b"\\\"")?,
                '\\' => self.push_bytes(b"\\\\")?,
                '\u{0008}' => self.push_bytes(b"\\b")?,
                '\u{0009}' => self.push_bytes(b"\\t")?,
                '\u{000A}' => self.push_bytes(b"\\n")?,
                '\u{000C}' => self.push_bytes(b"\\f")?,
                '\u{000D}' => self.push_bytes(b"\\r")?,
                other if u32::from(other) < 0x20 => {
                    scratch.clear();
                    let _ = write!(scratch, "\\u{:04x}", u32::from(other));
                    self.push_str(&scratch)?;
                }
                other => {
                    let mut utf8 = [0u8; 4];
                    self.push_str(other.encode_utf8(&mut utf8))?;
                }
            }
        }
        self.push_bytes(b"\"")
    }

    fn push_number(&mut self, number: &Number) -> Result<(), CausalValidationError> {
        if let Some(signed) = number.as_i64() {
            if !(JCS_MIN_SAFE_INT..=JCS_MAX_SAFE_INT).contains(&signed) {
                return Err(CausalValidationError::from_diagnostics(vec![
                    CausalDiagnostic::new(
                        ValidationStage::Stage1Input,
                        DiagnosticCode::InputUnsafeInteger,
                        None,
                        None,
                        None,
                    ),
                ]));
            }
            return self.push_str(&signed.to_string());
        }
        if let Some(unsigned) = number.as_u64() {
            let Ok(signed) = i64::try_from(unsigned) else {
                return Err(CausalValidationError::from_diagnostics(vec![
                    CausalDiagnostic::new(
                        ValidationStage::Stage1Input,
                        DiagnosticCode::InputUnsafeInteger,
                        None,
                        None,
                        None,
                    ),
                ]));
            };
            if signed > JCS_MAX_SAFE_INT {
                return Err(CausalValidationError::from_diagnostics(vec![
                    CausalDiagnostic::new(
                        ValidationStage::Stage1Input,
                        DiagnosticCode::InputUnsafeInteger,
                        None,
                        None,
                        None,
                    ),
                ]));
            }
            return self.push_str(&signed.to_string());
        }
        Err(CausalValidationError::from_diagnostics(vec![
            CausalDiagnostic::new(
                ValidationStage::Stage1Input,
                DiagnosticCode::InputNonIntegerFloat,
                None,
                None,
                None,
            ),
        ]))
    }
}

enum WriteOp<'a> {
    Value(&'a Value),
    Raw(&'static str),
    EscapedKey(&'a str),
}

fn push_value_ops<'a>(
    value: &'a Value,
    out: &mut BoundedBuffer,
    stack: &mut Vec<WriteOp<'a>>,
) -> Result<(), CausalValidationError> {
    match value {
        Value::Null => out.push_str("null")?,
        Value::Bool(true) => out.push_str("true")?,
        Value::Bool(false) => out.push_str("false")?,
        Value::Number(num) => out.push_number(num)?,
        Value::String(text) => out.push_escaped_string(text)?,
        Value::Array(items) => {
            out.push_str("[")?;
            stack.push(WriteOp::Raw("]"));
            for (idx, item) in items.iter().enumerate().rev() {
                stack.push(WriteOp::Value(item));
                if idx > 0 {
                    stack.push(WriteOp::Raw(","));
                }
            }
        }
        Value::Object(map) => {
            let mut entries: Vec<(&str, &Value)> =
                map.iter().map(|(k, v)| (k.as_str(), v)).collect();
            entries.sort_by(|left, right| cmp_utf16(left.0, right.0));
            out.push_str("{")?;
            stack.push(WriteOp::Raw("}"));
            for (idx, (key, val)) in entries.into_iter().enumerate().rev() {
                stack.push(WriteOp::Value(val));
                stack.push(WriteOp::Raw(":"));
                stack.push(WriteOp::EscapedKey(key));
                if idx > 0 {
                    stack.push(WriteOp::Raw(","));
                }
            }
        }
    }
    Ok(())
}

/// Encode a `serde_json::Value` into bounded RFC 8785 JCS UTF-8 bytes iteratively.
pub(crate) fn encode_bounded_value_jcs(
    root: &Value,
    max_output_bytes: usize,
) -> Result<Vec<u8>, CausalValidationError> {
    let mut out = BoundedBuffer::new(max_output_bytes);
    let mut stack = vec![WriteOp::Value(root)];
    while let Some(op) = stack.pop() {
        match op {
            WriteOp::Raw(token) => out.push_str(token)?,
            WriteOp::EscapedKey(key) => out.push_escaped_string(key)?,
            WriteOp::Value(value) => push_value_ops(value, &mut out, &mut stack)?,
        }
    }
    Ok(out.bytes)
}

/// Encode any serializable value into bounded RFC 8785 JCS UTF-8 bytes.
///
/// # Errors
///
/// Returns [`CausalValidationError`] with `limit.output_bytes_exceeded` when output
/// exceeds `max_output_bytes`, or a Stage 1 error on unsafe numbers or serialization failure.
pub fn encode_bounded_canonical_jcs<T: Serialize>(
    value: &T,
    max_output_bytes: usize,
) -> Result<Vec<u8>, CausalValidationError> {
    let json_value = serde_json::to_value(value).map_err(|_| {
        CausalValidationError::from_diagnostics(vec![CausalDiagnostic::new(
            ValidationStage::Stage1Input,
            DiagnosticCode::InputMalformedValue,
            None,
            None,
            None,
        )])
    })?;
    encode_bounded_value_jcs(&json_value, max_output_bytes)
}

#[derive(Serialize)]
struct DomainEnvelope<'a, T: Serialize> {
    domain: &'a str,
    payload: &'a T,
}

/// Compute a versioned domain-separated SHA-256 digest over a canonical RFC 8785 payload.
///
/// # Errors
///
/// Returns [`CausalValidationError`] if canonical encoding fails or exceeds `max_output_bytes`.
pub fn compute_domain_digest<T: Serialize>(
    domain: &str,
    payload: &T,
    max_output_bytes: usize,
) -> Result<String, CausalValidationError> {
    let envelope = DomainEnvelope { domain, payload };
    let bytes = encode_bounded_canonical_jcs(&envelope, max_output_bytes)?;
    Ok(sha256_hex(&bytes))
}

#[derive(Serialize)]
struct ProjectionPreimage<'a> {
    domain: &'static str,
    schema: &'static str,
    graphs: &'a [NormalizedCausalGraph],
}

#[derive(Serialize)]
struct InputPreimage<'a> {
    domain: &'static str,
    schema: &'static str,
    admission: &'a NormalizedAdmissionManifest,
    graphs: &'a [NormalizedCausalGraph],
}

/// Compute the versioned SHA-256 projection digest over normalized graphs.
/// Never hashes an object containing its own digest.
pub(crate) fn compute_projection_digest(
    graphs: &[NormalizedCausalGraph],
    max_output_bytes: usize,
) -> Result<String, CausalValidationError> {
    let preimage = ProjectionPreimage {
        domain: CAUSAL_PROJECTION_DIGEST_DOMAIN,
        schema: CAUSAL_INPUT_SCHEMA,
        graphs,
    };
    let bytes = encode_bounded_canonical_jcs(&preimage, max_output_bytes)?;
    Ok(sha256_hex(&bytes))
}

/// Compute the versioned SHA-256 digest over a normalized causal input bundle.
pub(crate) fn compute_causal_input_digest(
    input: &NormalizedCausalInput,
    max_output_bytes: usize,
) -> Result<String, CausalValidationError> {
    let preimage = InputPreimage {
        domain: CAUSAL_INPUT_DIGEST_DOMAIN,
        schema: CAUSAL_INPUT_SCHEMA,
        admission: &input.admission,
        graphs: &input.graphs,
    };
    let bytes = encode_bounded_canonical_jcs(&preimage, max_output_bytes)?;
    Ok(sha256_hex(&bytes))
}
