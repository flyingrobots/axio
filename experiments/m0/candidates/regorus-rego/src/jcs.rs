//! RFC 8785 (JSON Canonicalization Scheme) encoder.
//!
//! This module owns deterministic canonical JSON encoding without trailing newlines.

use crate::{EvaluationOutput, EvaluatorError};
use serde_json::{Number, Value};

/// Maximum IEEE-754 double-precision safe integer (`2^53 - 1`).
const MAX_SAFE_INT_I64: i64 = 9_007_199_254_740_991;
/// Minimum IEEE-754 double-precision safe integer (`-(2^53 - 1)`).
const MIN_SAFE_INT_I64: i64 = -9_007_199_254_740_991;
/// Maximum IEEE-754 double-precision safe unsigned integer (`2^53 - 1`).
const MAX_SAFE_INT_U64: u64 = 9_007_199_254_740_991;

fn write_es6_float(f: f64, out: &mut Vec<u8>) -> Result<(), EvaluatorError> {
    if !f.is_finite() {
        return Err(EvaluatorError::Jcs(format!(
            "non-finite JSON number is forbidden by RFC 8785: {f}"
        )));
    }
    if f == 0.0 {
        out.push(b'0');
        return Ok(());
    }
    if f.is_sign_negative() {
        out.push(b'-');
    }

    // Rust's `{:e}` emits the shortest round-trip decimal significand and base-10 exponent.
    let sci = format!("{:e}", f.abs());
    let Some((mantissa, exp_str)) = sci.split_once('e') else {
        return Err(EvaluatorError::Jcs(format!(
            "unexpected scientific float format: {sci}"
        )));
    };
    let exp: i32 = exp_str
        .parse()
        .map_err(|_| EvaluatorError::Jcs(format!("invalid exponent in float format: {exp_str}")))?;

    let digits: String = mantissa.chars().filter(|ch| *ch != '.').collect();
    let k = i32::try_from(digits.len())
        .map_err(|_| EvaluatorError::Jcs("float significand length overflow".to_owned()))?;
    let n = exp
        .checked_add(1)
        .ok_or_else(|| EvaluatorError::Jcs("float exponent overflow".to_owned()))?;

    if k <= n && n <= 21 {
        out.extend_from_slice(digits.as_bytes());
        let zeros = usize::try_from(n - k)
            .map_err(|_| EvaluatorError::Jcs("float zero-padding count invalid".to_owned()))?;
        out.resize(out.len() + zeros, b'0');
    } else if n > 0 && n < k {
        let split = usize::try_from(n)
            .map_err(|_| EvaluatorError::Jcs("float decimal split invalid".to_owned()))?;
        let (int_part, frac_part) = digits.as_bytes().split_at(split);
        out.extend_from_slice(int_part);
        out.push(b'.');
        out.extend_from_slice(frac_part);
    } else if n > -6 && n <= 0 {
        out.extend_from_slice(b"0.");
        let zeros = usize::try_from(-n)
            .map_err(|_| EvaluatorError::Jcs("float leading-zero count invalid".to_owned()))?;
        out.resize(out.len() + zeros, b'0');
        out.extend_from_slice(digits.as_bytes());
    } else {
        let mut digit_bytes = digits.as_bytes().iter();
        if let Some(&first) = digit_bytes.next() {
            out.push(first);
            let rest = digit_bytes.as_slice();
            if !rest.is_empty() {
                out.push(b'.');
                out.extend_from_slice(rest);
            }
        }
        out.push(b'e');
        if exp >= 0 {
            out.push(b'+');
            out.extend_from_slice(exp.to_string().as_bytes());
        } else {
            out.extend_from_slice(exp.to_string().as_bytes());
        }
    }
    Ok(())
}

fn write_jcs_number(num: &Number, out: &mut Vec<u8>) -> Result<(), EvaluatorError> {
    if let Some(i) = num.as_i64() {
        if !(MIN_SAFE_INT_I64..=MAX_SAFE_INT_I64).contains(&i) {
            return Err(EvaluatorError::Jcs(format!(
                "integer {i} exceeds IEEE-754 safe integer bounds (±{MAX_SAFE_INT_I64})"
            )));
        }
        out.extend_from_slice(i.to_string().as_bytes());
        return Ok(());
    }
    if let Some(u) = num.as_u64() {
        if u > MAX_SAFE_INT_U64 {
            return Err(EvaluatorError::Jcs(format!(
                "integer {u} exceeds IEEE-754 safe integer bound ({MAX_SAFE_INT_U64})"
            )));
        }
        out.extend_from_slice(u.to_string().as_bytes());
        return Ok(());
    }
    let Some(f) = num.as_f64() else {
        return Err(EvaluatorError::Jcs(format!(
            "unsupported JSON number: {num}"
        )));
    };
    write_es6_float(f, out)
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
