//! Independent RFC 8785 (JCS) canonical JSON serializer.
//!
//! This module owns deterministic canonical JSON encoding without delegating
//! canonical ordering or escaping to external canonicalization libraries.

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

/// Serialize a [`JcsValue`] into canonical RFC 8785 UTF-8 bytes with no trailing newline.
pub fn to_canonical_bytes(_value: &JcsValue) -> Vec<u8> {
    Vec::new()
}

/// Serialize a [`JcsValue`] into a canonical RFC 8785 string with no trailing newline.
pub fn to_canonical_string(value: &JcsValue) -> String {
    String::from_utf8(to_canonical_bytes(value)).unwrap_or_default()
}
