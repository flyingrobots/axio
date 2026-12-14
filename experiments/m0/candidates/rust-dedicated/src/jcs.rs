//! Independent RFC 8785 (JCS) canonical JSON serializer.
//!
//! This module owns deterministic canonical JSON encoding without delegating
//! canonical ordering or string escaping to external canonicalization libraries.

use std::{cmp::Ordering, fmt::Write};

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

fn write_value(value: &JcsValue, out: &mut String) {
    match value {
        JcsValue::Null => out.push_str("null"),
        JcsValue::Bool(true) => out.push_str("true"),
        JcsValue::Bool(false) => out.push_str("false"),
        JcsValue::Int(number) => {
            let _ = write!(out, "{number}");
        }
        JcsValue::String(text) => write_escaped_string(text, out),
        JcsValue::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_value(item, out);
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
                write_value(val, out);
            }
            out.push('}');
        }
    }
}

/// Serialize a [`JcsValue`] into a canonical RFC 8785 string with no trailing newline.
pub fn to_canonical_string(value: &JcsValue) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

/// Serialize a [`JcsValue`] into canonical RFC 8785 UTF-8 bytes with no trailing newline.
pub fn to_canonical_bytes(value: &JcsValue) -> Vec<u8> {
    to_canonical_string(value).into_bytes()
}
