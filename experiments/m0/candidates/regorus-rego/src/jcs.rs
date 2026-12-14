//! RFC 8785 (JSON Canonicalization Scheme) encoder.
//!
//! This module owns deterministic canonical JSON encoding without trailing newlines.

use crate::{EvaluationOutput, EvaluatorError};
use serde_json::Value;

pub(crate) fn to_jcs_bytes(_value: &Value) -> Result<Vec<u8>, EvaluatorError> {
    Err(EvaluatorError::NotImplemented("jcs::to_jcs_bytes"))
}

pub(crate) fn encode_output_jcs(_output: &EvaluationOutput) -> Result<Vec<u8>, EvaluatorError> {
    Err(EvaluatorError::NotImplemented("jcs::encode_output_jcs"))
}
