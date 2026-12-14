//! Independent RFC 8785 (JCS) canonical JSON serializer.
//!
//! This module owns deterministic canonical JSON encoding without delegating
//! canonical ordering or string escaping to external canonicalization libraries.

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
    /// Integer falls outside the IEEE-754 exact safe integer range `-(2^53 - 1)..=(2^53 - 1)`.
    #[error("integer {value} is outside IEEE-754 safe range [{min}, {max}]")]
    UnsafeInteger {
        /// Offending integer value.
        value: i64,
        /// Inclusive minimum safe integer.
        min: i64,
        /// Inclusive maximum safe integer.
        max: i64,
    },
}

/// Minimal JSON value tree for RFC 8785 canonical serialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JcsValue {
    /// JSON `null`.
    Null,
    /// JSON boolean.
    Bool(bool),
    /// JSON integer.
    Int(i64),
    /// JSON string.
    String(String),
    /// JSON array preserving element order.
    Array(Vec<Self>),
    /// JSON object whose keys are sorted by UTF-16 code unit order during encoding.
    Object(Vec<(String, Self)>),
}

fn cmp_utf16(left: &str, right: &str) -> Ordering {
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

fn write_value(value: &JcsValue, out: &mut String) -> Result<(), JcsError> {
    match value {
        JcsValue::Null => out.push_str("null"),
        JcsValue::Bool(true) => out.push_str("true"),
        JcsValue::Bool(false) => out.push_str("false"),
        JcsValue::Int(number) => {
            if *number < JCS_MIN_SAFE_INT || *number > JCS_MAX_SAFE_INT {
                return Err(JcsError::UnsafeInteger {
                    value: *number,
                    min: JCS_MIN_SAFE_INT,
                    max: JCS_MAX_SAFE_INT,
                });
            }
            let _ = write!(out, "{number}");
        }
        JcsValue::String(text) => write_escaped_string(text, out),
        JcsValue::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_value(item, out)?;
            }
            out.push(']');
        }
        JcsValue::Object(entries) => {
            let mut sorted: Vec<&(String, JcsValue)> = entries.iter().collect();
            sorted.sort_by(|left, right| cmp_utf16(&left.0, &right.0));
            out.push('{');
            for (idx, (key, val)) in sorted.iter().enumerate() {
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

/// Serialize a [`JcsValue`] into a canonical RFC 8785 string with no trailing newline.
///
/// # Errors
///
/// Returns [`JcsError::UnsafeInteger`] if any integer lies outside `-(2^53 - 1)..=(2^53 - 1)`.
pub fn to_canonical_string(value: &JcsValue) -> Result<String, JcsError> {
    let mut out = String::new();
    write_value(value, &mut out)?;
    Ok(out)
}

/// Serialize a [`JcsValue`] into canonical RFC 8785 UTF-8 bytes with no trailing newline.
///
/// # Errors
///
/// Returns [`JcsError::UnsafeInteger`] if any integer lies outside `-(2^53 - 1)..=(2^53 - 1)`.
pub fn to_canonical_bytes(value: &JcsValue) -> Result<Vec<u8>, JcsError> {
    to_canonical_string(value).map(String::into_bytes)
}
