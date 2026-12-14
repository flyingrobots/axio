//! Offline deterministic verification of retained merge receipts.
//!
//! This module owns full replay verification for both positive and negative receipts,
//! refusing digest mismatches, byte drift, or incomplete/malformed inputs.

use crate::{contract::VerificationReport, jcs::JcsError, parse::InputError};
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

/// Replay evaluation offline from raw input bytes and verify byte-for-byte reproduction
/// of `receipt_bytes` for both positive and negative receipts.
///
/// # Errors
///
/// Returns [`VerificationError`] if `input_bytes` or `receipt_bytes` cannot be strictly
/// parsed or canonical encoding fails.
pub fn verify_receipt(
    _input_bytes: &[u8],
    _receipt_bytes: &[u8],
) -> Result<VerificationReport, VerificationError> {
    Err(VerificationError::InvalidReceipt {
        message: "not yet implemented".to_owned(),
    })
}
