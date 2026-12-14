//! RFC 8785 (JCS) canonical JSON serializer and SHA-256 digest helpers.
//!
//! This module owns UTF-16BE key sorting, RFC 8785 string escaping, safe integer
//! bounds checking, and canonical SHA-256 hashing.
#![deny(clippy::arithmetic_side_effects)]

use serde::Serialize;
use serde_json::{Number, Value};
use sha2::{Digest, Sha256};
use std::{cmp::Ordering, fmt::Write};
use thiserror::Error;

/// Inclusive minimum IEEE-754 exact safe integer (`-(2^53 - 1)`).
pub const JCS_MIN_SAFE_INT: i64 = -9_007_199_254_740_991;
/// Inclusive maximum IEEE-754 exact safe integer (`2^53 - 1`).
pub const JCS_MAX_SAFE_INT: i64 = 9_007_199_254_740_991;

/// Errors returned when a value cannot be canonically encoded under RFC 8785 (JCS).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum JcsError {
    /// Integer falls outside the IEEE-754 exact safe integer range.
    #[error("integer {value} is outside IEEE-754 safe range [{min}, {max}]")]
    UnsafeInteger {
        /// Offending integer value.
        value: i64,
        /// Inclusive minimum safe integer.
        min: i64,
        /// Inclusive maximum safe integer.
        max: i64,
    },
    /// Unsigned integer exceeds the IEEE-754 exact safe integer maximum.
    #[error("unsigned integer {value} exceeds IEEE-754 safe maximum {max}")]
    UnsafeUnsignedInteger {
        /// Offending unsigned integer value.
        value: u64,
        /// Inclusive maximum safe integer.
        max: i64,
    },
    /// Floating-point number is forbidden in v1 canonical JSON.
    #[error("non-integer floating-point number is forbidden in v1 canonical JSON")]
    NonIntegerFloat,
    /// Underlying serde serialization failed.
    #[error("failed to convert value to JSON tree: {message}")]
    Serialization {
        /// Error detail.
        message: String,
    },
}

/// Compare two strings lexicographically by UTF-16 code units per RFC 8785 §3.2.3.
pub fn cmp_utf16(left: &str, right: &str) -> Ordering {
    left.encode_utf16().cmp(right.encode_utf16())
}

fn write_escaped_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{0009}' => out.push_str("\\t"),
            '\u{000A}' => out.push_str("\\n"),
            '\u{000C}' => out.push_str("\\f"),
            '\u{000D}' => out.push_str("\\r"),
            other if u32::from(other) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(other));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

fn write_number(number: &Number, out: &mut String) -> Result<(), JcsError> {
    if let Some(signed) = number.as_i64() {
        if !(JCS_MIN_SAFE_INT..=JCS_MAX_SAFE_INT).contains(&signed) {
            return Err(JcsError::UnsafeInteger {
                value: signed,
                min: JCS_MIN_SAFE_INT,
                max: JCS_MAX_SAFE_INT,
            });
        }
        let _ = write!(out, "{signed}");
        return Ok(());
    }
    if let Some(unsigned) = number.as_u64() {
        let Ok(signed) = i64::try_from(unsigned) else {
            return Err(JcsError::UnsafeUnsignedInteger {
                value: unsigned,
                max: JCS_MAX_SAFE_INT,
            });
        };
        if signed > JCS_MAX_SAFE_INT {
            return Err(JcsError::UnsafeUnsignedInteger {
                value: unsigned,
                max: JCS_MAX_SAFE_INT,
            });
        }
        let _ = write!(out, "{signed}");
        return Ok(());
    }
    Err(JcsError::NonIntegerFloat)
}

fn write_value(value: &Value, out: &mut String) -> Result<(), JcsError> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => write_number(number, out)?,
        Value::String(text) => write_escaped_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_value(item, out)?;
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut entries: Vec<(&str, &Value)> =
                map.iter().map(|(k, v)| (k.as_str(), v)).collect();
            entries.sort_by(|left, right| cmp_utf16(left.0, right.0));
            out.push('{');
            for (idx, (key, val)) in entries.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_escaped_string(key, out);
                out.push(':');
                write_value(val, out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

/// Encode a `serde_json::Value` into canonical RFC 8785 UTF-8 text with no trailing newline.
///
/// # Errors
///
/// Returns [`JcsError`] if the value contains an unsafe integer or floating-point number.
pub fn encode_value_jcs(value: &Value) -> Result<String, JcsError> {
    let mut out = String::new();
    write_value(value, &mut out)?;
    Ok(out)
}

/// Encode any serializable value into canonical RFC 8785 UTF-8 bytes with no trailing newline.
///
/// # Errors
///
/// Returns [`JcsError`] if serialization fails or the value contains an unsafe integer or float.
pub fn encode_canonical_jcs<T: Serialize>(value: &T) -> Result<Vec<u8>, JcsError> {
    let json_value = serde_json::to_value(value).map_err(|err| JcsError::Serialization {
        message: err.to_string(),
    })?;
    encode_value_jcs(&json_value).map(String::into_bytes)
}

/// Compute the lowercase 64-character hexadecimal SHA-256 digest of raw bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
