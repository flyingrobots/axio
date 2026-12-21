//! Offline projection of synthetic distribution observations onto release v1.

use super::{BindingError, DistributionFiles, TrustedCapture};
use axio_core::{EvaluationError, ReleaseInput, ReleaseReceipt};
use thiserror::Error;

/// Result for one key in the independently frozen matrix.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyDisposition {
    /// The complete observation matched the control.
    Met,
    /// The observed effects did not match the control.
    Failed,
    /// The submitted inventory omitted one or more expected payloads.
    InventoryMismatch,
    /// No observation was supplied for this required key.
    Missing,
    /// Distinct observations disagree at the latest attempt.
    Conflict,
    /// The latest attempt did not finish collection.
    Incomplete,
    /// The producer reported an outcome without a known interpretation.
    Unrecognized,
    /// Inapplicability established by the pinned policy outside release v1.
    Excluded {
        /// Authority responsible for this exclusion.
        issuer: String,
        /// Policy explanation for this particular key.
        reason: String,
    },
}

/// The matrix and record positions identify the original facts behind a result.
#[derive(Debug)]
#[non_exhaustive]
pub struct KeyOutcome {
    /// One-based position in the expected-key matrix.
    pub expected_row: usize,
    /// All one-based record positions, including repeats and older attempts.
    pub observation_rows: Vec<usize>,
    /// First position of each distinct observation at the latest attempt.
    pub current_rows: Vec<usize>,
    /// Assessment before the family reduction.
    pub disposition: KeyDisposition,
}

/// Offline synthetic assessment. A positive decision grants no authority.
#[non_exhaustive]
pub struct DistributionEvaluation {
    /// Digest of the complete canonical record, including order and repeats.
    pub record_digest: String,
    /// Names absent from the submitted inventory.
    pub missing_inventory: Vec<String>,
    /// Per-key results in matrix order, including exclusions.
    pub rows: Vec<KeyOutcome>,
    /// The projected release v1 input, with one collection per reported family.
    pub input: ReleaseInput,
    /// Ordinary and effective decisions from the existing release evaluator.
    pub receipt: Box<ReleaseReceipt>,
}

/// An operational fault that prevents a distribution decision.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum DistributionError {
    /// The capture or submitted observations failed validation.
    #[error(transparent)]
    Binding(#[from] BindingError),
    /// Release v1 declined to evaluate the projected input.
    #[error("release evaluation failed")]
    Evaluation(Box<EvaluationError>),
    /// The projection is unavailable until the implementation lands.
    #[error("distribution projection is not implemented")]
    NotImplemented,
}

/// Evaluate a synthetic distribution against independently supplied pins.
///
/// # Errors
///
/// Returns a typed operational error without a receipt if a required input
/// is invalid or unavailable, or the release evaluator cannot decide.
pub fn evaluate_distribution(
    _files: &DistributionFiles<'_>,
    _capture: &TrustedCapture<'_>,
) -> Result<DistributionEvaluation, DistributionError> {
    Err(DistributionError::NotImplemented)
}
