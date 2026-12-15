//! Offline deterministic verification of retained merge receipts.
//!
//! This module owns full replay verification for both positive and negative receipts,
//! refusing digest mismatches, byte drift, or incomplete/malformed inputs.

use crate::{
    EVALUATOR_SEMANTICS, MERGE_PROFILE, RECEIPT_SCHEMA, RESULT_KIND_RECEIPT,
    contract::{EvaluationOutcome, MergeReceipt, ObligationState, VerificationReport},
    eval::evaluate,
    jcs::{JcsError, encode_canonical_jcs, sha256_hex},
    parse::{InputError, parse_and_validate_input, parse_strict_json_value},
    release::is_valid_sha256_hex,
};
use thiserror::Error;

/// Errors returned when offline receipt verification cannot proceed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum VerificationError {
    /// Input bundle failed strict parsing or validation.
    #[error("input validation failed: {0}")]
    Input(#[from] InputError),
    /// Receipt payload failed strict parsing or validation.
    #[error("receipt payload invalid: {message}")]
    InvalidReceipt {
        /// Validation detail.
        message: String,
    },
    /// Canonical JCS encoding failed during replay.
    #[error("canonical encoding failed: {0}")]
    CanonicalEncode(#[from] JcsError),
}

fn validate_receipt_envelope(receipt: &MergeReceipt) -> Result<(), VerificationError> {
    if receipt.schema != RECEIPT_SCHEMA
        || receipt.profile != MERGE_PROFILE
        || receipt.evaluator_semantics != EVALUATOR_SEMANTICS
        || receipt.result_kind != RESULT_KIND_RECEIPT
    {
        return Err(VerificationError::InvalidReceipt {
            message: "receipt domain-separation fields do not match normative v1 contract"
                .to_owned(),
        });
    }
    if !is_valid_sha256_hex(&receipt.policy_digest)
        || !is_valid_sha256_hex(&receipt.evidence_manifest_digest)
        || !is_valid_sha256_hex(&receipt.evaluation_input_digest)
    {
        return Err(VerificationError::InvalidReceipt {
            message: "receipt digest fields must be 64 lowercase hex characters".to_owned(),
        });
    }
    if let Some(ref exc) = receipt.exception {
        if !matches!(
            exc.original_state,
            ObligationState::Failed | ObligationState::Unknown
        ) {
            return Err(VerificationError::InvalidReceipt {
                message: format!(
                    "exception.original_state must be failed or unknown, got {}",
                    exc.original_state.as_str()
                ),
            });
        }
        let matching = receipt
            .obligations
            .iter()
            .find(|ob| ob.id == exc.obligation);
        match matching {
            Some(ob) if ob.state == exc.original_state => {}
            Some(ob) => {
                return Err(VerificationError::InvalidReceipt {
                    message: format!(
                        "exception.original_state ({}) does not match preserved obligation {:?} state ({})",
                        exc.original_state.as_str(),
                        exc.obligation,
                        ob.state.as_str()
                    ),
                });
            }
            None => {
                return Err(VerificationError::InvalidReceipt {
                    message: format!(
                        "exception targets obligation {:?} not present in receipt.obligations",
                        exc.obligation
                    ),
                });
            }
        }
    }
    Ok(())
}

/// Replay evaluation offline from raw input bytes and verify byte-for-byte reproduction
/// of `receipt_bytes` for both positive and negative receipts.
///
/// # Errors
///
/// Returns [`VerificationError`] if `input_bytes` or `receipt_bytes` cannot be strictly
/// parsed or canonical encoding fails.
pub fn verify_receipt(
    input_bytes: &[u8],
    receipt_bytes: &[u8],
) -> Result<VerificationReport, VerificationError> {
    let input = parse_and_validate_input(input_bytes)?;
    let receipt_value = parse_strict_json_value(receipt_bytes).map_err(|err| {
        VerificationError::InvalidReceipt {
            message: err.to_string(),
        }
    })?;
    let Some(receipt_obj) = receipt_value.as_object() else {
        return Err(VerificationError::InvalidReceipt {
            message: "receipt payload must be a JSON object".to_owned(),
        });
    };
    if !receipt_obj.contains_key("exception") {
        return Err(VerificationError::InvalidReceipt {
            message: "missing required field \"exception\"".to_owned(),
        });
    }
    let expected_receipt: MergeReceipt =
        serde_json::from_value(receipt_value).map_err(|err| VerificationError::InvalidReceipt {
            message: err.to_string(),
        })?;
    validate_receipt_envelope(&expected_receipt)?;

    let expected_digest = sha256_hex(receipt_bytes);
    let outcome = evaluate(&input);
    let actual_bytes = encode_canonical_jcs(&outcome)?;
    let actual_digest = sha256_hex(&actual_bytes);

    match outcome {
        EvaluationOutcome::Error(err) => Ok(VerificationReport {
            verified: false,
            expected_digest,
            actual_digest,
            expected_byte_len: receipt_bytes.len(),
            actual_byte_len: actual_bytes.len(),
            mismatch_reason: Some(format!(
                "replay produced evaluation error: {} ({})",
                err.error_category, err.reason
            )),
        }),
        EvaluationOutcome::Receipt(_) => {
            let verified = actual_bytes == receipt_bytes && actual_digest == expected_digest;
            let mismatch_reason = if verified {
                None
            } else {
                Some("canonical re-evaluation bytes differ from supplied receipt".to_owned())
            };
            Ok(VerificationReport {
                verified,
                expected_digest,
                actual_digest,
                expected_byte_len: receipt_bytes.len(),
                actual_byte_len: actual_bytes.len(),
                mismatch_reason,
            })
        }
    }
}
