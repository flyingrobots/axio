//! Single-bundle and batch counterfactual policy comparison.
//!
//! This module owns counterfactual policy evaluation that preserves original receipts
//! untouched and refuses non-policy input drift.

use crate::{
    contract::{
        BatchPolicyDiffReport, EvaluationOutcome, MergeInput, ObligationOutcome, Policy,
        PolicyDiffReport,
    },
    eval::evaluate,
    jcs::{JcsError, cmp_utf16, encode_canonical_jcs, sha256_hex},
};
use std::collections::BTreeMap;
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

fn receipt_obligations(outcome: &EvaluationOutcome) -> BTreeMap<&str, &ObligationOutcome> {
    match outcome {
        EvaluationOutcome::Receipt(receipt) => receipt
            .obligations
            .iter()
            .map(|ob| (ob.id.as_str(), ob))
            .collect(),
        EvaluationOutcome::Error(_) => BTreeMap::new(),
    }
}

/// Compare an existing merge input bundle against a proposed counterfactual policy,
/// preserving the original receipt without mutation.
///
/// # Errors
///
/// Returns [`DiffPolicyError::CanonicalEncode`] if canonical encoding fails.
pub fn diff_policy(
    from: &MergeInput,
    to_policy: &Policy,
) -> Result<PolicyDiffReport, DiffPolicyError> {
    let mut counterfactual = from.clone();
    counterfactual.policy = to_policy.clone();
    diff_policy_inputs(from, &counterfactual)
}

/// Compare two merge input bundles counterfactually, refusing any drift in `subject`,
/// `context`, `observations`, or `grant`.
///
/// # Errors
///
/// Returns [`DiffPolicyError::NonPolicyInputMismatch`] if any non-policy field differs,
/// or [`DiffPolicyError::CanonicalEncode`] if canonical encoding fails.
pub fn diff_policy_inputs(
    from: &MergeInput,
    to: &MergeInput,
) -> Result<PolicyDiffReport, DiffPolicyError> {
    if from.schema != to.schema {
        return Err(DiffPolicyError::NonPolicyInputMismatch { field: "schema" });
    }
    if from.subject != to.subject {
        return Err(DiffPolicyError::NonPolicyInputMismatch { field: "subject" });
    }
    if from.context != to.context {
        return Err(DiffPolicyError::NonPolicyInputMismatch { field: "context" });
    }
    if from.observations != to.observations {
        return Err(DiffPolicyError::NonPolicyInputMismatch {
            field: "observations",
        });
    }
    if from.grant != to.grant {
        return Err(DiffPolicyError::NonPolicyInputMismatch { field: "grant" });
    }

    let from_outcome = evaluate(from);
    let to_outcome = evaluate(to);
    let from_bytes = encode_canonical_jcs(&from_outcome)?;
    let to_bytes = encode_canonical_jcs(&to_outcome)?;

    let from_obs = receipt_obligations(&from_outcome);
    let to_obs = receipt_obligations(&to_outcome);

    let mut added_obligations: Vec<String> = to_obs
        .keys()
        .filter(|id| !from_obs.contains_key(*id))
        .map(|id| (*id).to_owned())
        .collect();
    added_obligations.sort_by(|left, right| cmp_utf16(left, right));

    let mut removed_obligations: Vec<String> = from_obs
        .keys()
        .filter(|id| !to_obs.contains_key(*id))
        .map(|id| (*id).to_owned())
        .collect();
    removed_obligations.sort_by(|left, right| cmp_utf16(left, right));

    let mut unestablished_obligations: Vec<String> = to_obs
        .values()
        .filter(|ob| ob.reason == "evidence.missing")
        .map(|ob| ob.id.clone())
        .collect();
    unestablished_obligations.sort_by(|left, right| cmp_utf16(left, right));

    let (ordinary_eligibility_changed, effective_eligibility_changed) =
        match (&from_outcome, &to_outcome) {
            (EvaluationOutcome::Receipt(from_r), EvaluationOutcome::Receipt(to_r)) => (
                from_r.ordinary_eligibility != to_r.ordinary_eligibility,
                from_r.effective_eligibility != to_r.effective_eligibility,
            ),
            _ => (false, false),
        };

    Ok(PolicyDiffReport {
        from_policy_id: from.policy.id.clone(),
        to_policy_id: to.policy.id.clone(),
        from_digest: sha256_hex(&from_bytes),
        to_digest: sha256_hex(&to_bytes),
        from_outcome,
        to_outcome,
        added_obligations,
        removed_obligations,
        unestablished_obligations,
        ordinary_eligibility_changed,
        effective_eligibility_changed,
    })
}

/// Evaluate a batch of retained merge input bundles against a proposed counterfactual policy.
///
/// # Errors
///
/// Returns [`DiffPolicyError::CanonicalEncode`] if canonical encoding fails for any bundle.
pub fn diff_policy_batch(
    bundles: &[MergeInput],
    to_policy: &Policy,
) -> Result<BatchPolicyDiffReport, DiffPolicyError> {
    let mut reports = Vec::with_capacity(bundles.len());
    let mut ordinary_changed_count = 0usize;
    let mut effective_changed_count = 0usize;
    let mut counterfactual_error_count = 0usize;

    for bundle in bundles {
        let report = diff_policy(bundle, to_policy)?;
        if report.ordinary_eligibility_changed {
            ordinary_changed_count = ordinary_changed_count.saturating_add(1);
        }
        if report.effective_eligibility_changed {
            effective_changed_count = effective_changed_count.saturating_add(1);
        }
        if matches!(report.to_outcome, EvaluationOutcome::Error(_)) {
            counterfactual_error_count = counterfactual_error_count.saturating_add(1);
        }
        reports.push(report);
    }

    Ok(BatchPolicyDiffReport {
        to_policy_id: to_policy.id.clone(),
        total_bundles: reports.len(),
        ordinary_changed_count,
        effective_changed_count,
        counterfactual_error_count,
        reports,
    })
}
