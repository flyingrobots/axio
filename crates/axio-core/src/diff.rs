//! Single-bundle and batch counterfactual policy comparison.
//!
//! This module owns counterfactual policy evaluation that preserves original receipts
//! untouched and refuses non-policy input drift.

use crate::{
    contract::{BatchPolicyDiffReport, MergeInput, Policy, PolicyDiffReport},
    jcs::JcsError,
};
use thiserror::Error;

/// Errors returned when counterfactual policy comparison is refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum DiffPolicyError {
    /// Non-policy fields differed between the original and counterfactual inputs.
    #[error("non-policy input drift detected in field {field}")]
    NonPolicyInputMismatch {
        /// Name of the drifted input field.
        field: &'static str,
    },
    /// Canonical JCS encoding failed while computing outcome digests.
    #[error("canonical encoding failed: {0}")]
    CanonicalEncode(#[from] JcsError),
}

/// Compare an existing merge input bundle against a proposed counterfactual policy,
/// preserving the original receipt without mutation.
///
/// # Errors
///
/// Returns [`DiffPolicyError::CanonicalEncode`] if canonical encoding fails.
pub fn diff_policy(
    _from: &MergeInput,
    _to_policy: &Policy,
) -> Result<PolicyDiffReport, DiffPolicyError> {
    Err(DiffPolicyError::NonPolicyInputMismatch {
        field: "not_implemented",
    })
}

/// Compare two merge input bundles counterfactually, refusing any drift in `subject`,
/// `context`, `observations`, or `grant`.
///
/// # Errors
///
/// Returns [`DiffPolicyError::NonPolicyInputMismatch`] if any non-policy field differs,
/// or [`DiffPolicyError::CanonicalEncode`] if canonical encoding fails.
pub fn diff_policy_inputs(
    _from: &MergeInput,
    _to: &MergeInput,
) -> Result<PolicyDiffReport, DiffPolicyError> {
    Err(DiffPolicyError::NonPolicyInputMismatch {
        field: "not_implemented",
    })
}

/// Evaluate a batch of retained merge input bundles against a proposed counterfactual policy.
///
/// # Errors
///
/// Returns [`DiffPolicyError::CanonicalEncode`] if canonical encoding fails for any bundle.
pub fn diff_policy_batch(
    _bundles: &[MergeInput],
    _to_policy: &Policy,
) -> Result<BatchPolicyDiffReport, DiffPolicyError> {
    Err(DiffPolicyError::NonPolicyInputMismatch {
        field: "not_implemented",
    })
}
