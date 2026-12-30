//! Stage 1 iterative JSON pre-scanner and strict duplicate-key / safe-integer decoder.
//!
//! This module owns raw byte caps, UTF-8 checking, iterative zero-recursion JSON
//! nesting bounds, reserved-key rejection, and strict `serde_json` value decoding.
#![deny(clippy::arithmetic_side_effects)]

use super::{
    CausalLimits,
    error::{CausalDiagnostic, CausalValidationError, DiagnosticCode, ValidationStage},
};
use crate::jcs::{JCS_MAX_SAFE_INT, JCS_MIN_SAFE_INT};
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};
use std::{collections::BTreeSet, fmt};

const RESERVED_SERDE_NUM_KEY: &str = "$serde_json::private::Number";

fn single_stage1(code: DiagnosticCode, id: Option<&str>) -> CausalValidationError {
    CausalValidationError::from_diagnostics(vec![CausalDiagnostic::new(
        ValidationStage::Stage1Input,
        code,
        None,
        id.map(ToOwned::to_owned),
        None,
    )])
}

fn decode_json_escape<I>(chars: &mut std::iter::Peekable<I>) -> Option<char>
where
    I: Iterator<Item = char>,
{
    match *chars.peek()? {
        '"' => {
            let _ = chars.next();
            Some('"')
        }
        '\\' => {
            let _ = chars.next();
            Some('\\')
        }
        '/' => {
            let _ = chars.next();
            Some('/')
        }
        'b' => {
            let _ = chars.next();
            Some('\u{0008}')
        }
        'f' => {
            let _ = chars.next();
            Some('\u{000C}')
        }
        'n' => {
            let _ = chars.next();
            Some('\n')
        }
        'r' => {
            let _ = chars.next();
            Some('\r')
        }
        't' => {
            let _ = chars.next();
            Some('\t')
        }
        'u' => {
            let _ = chars.next();
            let mut code: u32 = 0;
            for _ in 0..4 {
                let next_ch = *chars.peek()?;
                let digit = next_ch.to_digit(16)?;
                let _ = chars.next();
                code = code.saturating_mul(16).saturating_add(digit);
            }
            char::from_u32(code)
        }
        _ => None,
    }
}

fn advance_reserved_match(match_pos: &mut Option<usize>, ch: char) {
    if let Some(pos) = *match_pos {
        let matches = u8::try_from(ch)
            .ok()
            .and_then(|byte| {
                RESERVED_SERDE_NUM_KEY
                    .as_bytes()
                    .get(pos)
                    .map(|expected| *expected == byte)
            })
            .unwrap_or(false);
        *match_pos = if matches {
            Some(pos.saturating_add(1))
        } else {
            None
        };
    }
}

fn scan_string_for_reserved_key<I>(
    chars: &mut std::iter::Peekable<I>,
) -> Result<(), CausalValidationError>
where
    I: Iterator<Item = char>,
{
    let mut match_pos: Option<usize> = Some(0);
    let mut closed = false;
    while let Some(inner) = chars.next() {
        if inner == '"' {
            closed = true;
            break;
        }
        if inner == '\\' {
            if let Some(decoded) = decode_json_escape(chars) {
                advance_reserved_match(&mut match_pos, decoded);
            } else {
                match_pos = None;
            }
        } else {
            advance_reserved_match(&mut match_pos, inner);
        }
    }
    if closed && match_pos == Some(RESERVED_SERDE_NUM_KEY.len()) {
        while let Some(&ws) = chars.peek() {
            if matches!(ws, ' ' | '\t' | '\r' | '\n') {
                let _ = chars.next();
            } else {
                break;
            }
        }
        if chars.peek() == Some(&':') {
            return Err(single_stage1(DiagnosticCode::InputReservedKey, None));
        }
    }
    Ok(())
}

/// Single-pass iterative UTF-8 pre-scanner enforcing `max_json_nesting` and rejecting
/// `serde_json`'s internal `arbitrary_precision` reserved object key with zero recursion.
fn scan_nesting_and_reserved_key(
    text: &str,
    max_nesting: usize,
) -> Result<(), CausalValidationError> {
    let mut chars = text.chars().peekable();
    let mut depth: usize = 0;
    while let Some(ch) = chars.next() {
        match ch {
            '"' => scan_string_for_reserved_key(&mut chars)?,
            '{' | '[' => {
                depth = depth
                    .checked_add(1)
                    .ok_or_else(|| single_stage1(DiagnosticCode::LimitJsonNestingExceeded, None))?;
                if depth > max_nesting {
                    return Err(single_stage1(
                        DiagnosticCode::LimitJsonNestingExceeded,
                        None,
                    ));
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    Ok(())
}

#[derive(Default)]
struct StrictParseState {
    duplicate_keys: BTreeSet<String>,
    numeric_fault: Option<DiagnosticCode>,
}

struct StrictCausalSeed<'a> {
    state: &'a mut StrictParseState,
}

impl<'de> DeserializeSeed<'de> for StrictCausalSeed<'_> {
    type Value = Value;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        deserializer.deserialize_any(StrictCausalVisitor { state: self.state })
    }
}

struct StrictCausalVisitor<'a> {
    state: &'a mut StrictParseState,
}

impl<'de> Visitor<'de> for StrictCausalVisitor<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("strict causal JSON value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        if !(JCS_MIN_SAFE_INT..=JCS_MAX_SAFE_INT).contains(&value) {
            self.state.numeric_fault = Some(DiagnosticCode::InputUnsafeInteger);
            return Err(E::custom("unsafe integer"));
        }
        Ok(Value::Number(Number::from(value)))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        let Ok(signed) = i64::try_from(value) else {
            self.state.numeric_fault = Some(DiagnosticCode::InputUnsafeInteger);
            return Err(E::custom("unsafe integer"));
        };
        if signed > JCS_MAX_SAFE_INT {
            self.state.numeric_fault = Some(DiagnosticCode::InputUnsafeInteger);
            return Err(E::custom("unsafe integer"));
        }
        Ok(Value::Number(Number::from(signed)))
    }

    fn visit_f64<E>(self, _value: f64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        self.state.numeric_fault = Some(DiagnosticCode::InputNonIntegerFloat);
        Err(E::custom("float forbidden"))
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E> {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
        Ok(Value::String(value))
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(Value::Null)
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(Value::Null)
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element_seed(StrictCausalSeed { state: self.state })? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if object.is_empty() && key == RESERVED_SERDE_NUM_KEY {
                let raw_num: String = map.next_value()?;
                return parse_arbitrary_number(&raw_num, self.state);
            }
            let value = map.next_value_seed(StrictCausalSeed { state: self.state })?;
            if object.contains_key(&key) {
                self.state.duplicate_keys.insert(key);
            } else {
                object.insert(key, value);
            }
        }
        Ok(Value::Object(object))
    }
}

fn parse_arbitrary_number<E: de::Error>(
    raw_num: &str,
    state: &mut StrictParseState,
) -> Result<Value, E> {
    if raw_num.contains(['.', 'e', 'E']) {
        state.numeric_fault = Some(DiagnosticCode::InputNonIntegerFloat);
        return Err(E::custom("float forbidden"));
    }
    let Ok(signed) = raw_num.parse::<i64>() else {
        state.numeric_fault = Some(DiagnosticCode::InputUnsafeInteger);
        return Err(E::custom("unsafe integer"));
    };
    if !(JCS_MIN_SAFE_INT..=JCS_MAX_SAFE_INT).contains(&signed) {
        state.numeric_fault = Some(DiagnosticCode::InputUnsafeInteger);
        return Err(E::custom("unsafe integer"));
    }
    Ok(Value::Number(Number::from(signed)))
}

/// Strictly decode raw UTF-8 JSON bytes under Stage 1 causal limits.
pub(crate) fn parse_strict_json(
    bytes: &[u8],
    limits: CausalLimits,
) -> Result<Value, CausalValidationError> {
    if bytes.len() > limits.max_input_bytes {
        return Err(single_stage1(DiagnosticCode::LimitInputBytesExceeded, None));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| single_stage1(DiagnosticCode::InputInvalidUtf8, None))?;
    scan_nesting_and_reserved_key(text, limits.max_json_nesting)?;

    let mut deserializer = serde_json::Deserializer::from_str(text);
    let mut state = StrictParseState::default();
    let parsed = StrictCausalSeed { state: &mut state }.deserialize(&mut deserializer);

    if let Some(code) = state.numeric_fault {
        return Err(single_stage1(code, None));
    }
    let value = parsed.map_err(|_| single_stage1(DiagnosticCode::InputInvalidJson, None))?;
    deserializer
        .end()
        .map_err(|_| single_stage1(DiagnosticCode::InputInvalidJson, None))?;

    if !state.duplicate_keys.is_empty() {
        let diags = state
            .duplicate_keys
            .into_iter()
            .map(|key| {
                CausalDiagnostic::new(
                    ValidationStage::Stage1Input,
                    DiagnosticCode::InputDuplicateKey,
                    None,
                    Some(key),
                    None,
                )
            })
            .collect();
        return Err(CausalValidationError::from_diagnostics(diags));
    }
    Ok(value)
}
