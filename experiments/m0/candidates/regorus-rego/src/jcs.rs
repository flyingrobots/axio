//! RFC 8785 (JSON Canonicalization Scheme) encoder.
//!
//! This module owns deterministic canonical JSON encoding without trailing newlines.

use crate::{EvaluationOutput, EvaluatorError};
use serde_json::{Number, Value};

fn write_jcs_number(num: &Number, out: &mut Vec<u8>) -> Result<(), EvaluatorError> {
    if let Some(i) = num.as_i64() {
        out.extend_from_slice(i.to_string().as_bytes());
        return Ok(());
    }
    if let Some(u) = num.as_u64() {
        out.extend_from_slice(u.to_string().as_bytes());
        return Ok(());
    }
    let Some(f) = num.as_f64() else {
        return Err(EvaluatorError::Jcs(format!(
            "unsupported JSON number: {num}"
        )));
    };
    if !f.is_finite() {
        return Err(EvaluatorError::Jcs(format!(
            "non-finite JSON number is forbidden by RFC 8785: {num}"
        )));
    }
    if f == 0.0 {
        out.push(b'0');
        return Ok(());
    }
    let encoded = serde_json::to_string(num)?;
    out.extend_from_slice(encoded.as_bytes());
    Ok(())
}

fn write_jcs_string(text: &str, out: &mut Vec<u8>) -> Result<(), EvaluatorError> {
    let encoded = serde_json::to_string(text)?;
    out.extend_from_slice(encoded.as_bytes());
    Ok(())
}

fn write_jcs_value(value: &Value, out: &mut Vec<u8>) -> Result<(), EvaluatorError> {
    match value {
        Value::Null => out.extend_from_slice(b"null"),
        Value::Bool(true) => out.extend_from_slice(b"true"),
        Value::Bool(false) => out.extend_from_slice(b"false"),
        Value::Number(num) => write_jcs_number(num, out)?,
        Value::String(text) => write_jcs_string(text, out)?,
        Value::Array(items) => {
            out.push(b'[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(b',');
                }
                write_jcs_value(item, out)?;
            }
            out.push(b']');
        }
        Value::Object(map) => {
            let mut entries: Vec<(&str, &Value)> =
                map.iter().map(|(k, v)| (k.as_str(), v)).collect();
            // RFC 8785 §3.2.3: sort object property names by UTF-16 code units.
            entries.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
            out.push(b'{');
            for (idx, (key, val)) in entries.into_iter().enumerate() {
                if idx > 0 {
                    out.push(b',');
                }
                write_jcs_string(key, out)?;
                out.push(b':');
                write_jcs_value(val, out)?;
            }
            out.push(b'}');
        }
    }
    Ok(())
}

pub(crate) fn to_jcs_bytes(value: &Value) -> Result<Vec<u8>, EvaluatorError> {
    let mut out = Vec::new();
    write_jcs_value(value, &mut out)?;
    Ok(out)
}

pub(crate) fn encode_output_jcs(output: &EvaluationOutput) -> Result<Vec<u8>, EvaluatorError> {
    let value = match output {
        EvaluationOutput::Receipt(receipt) => serde_json::to_value(receipt)?,
        EvaluationOutput::Error(err) => serde_json::to_value(err)?,
    };
    to_jcs_bytes(&value)
}
