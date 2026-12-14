//! Counterfactual policy comparison (`diff-policy`).
//!
//! This module owns comparing two policy evaluations while preserving the original receipt.

use crate::{CandidateInput, EvaluatorError, PolicyDiffReport};

pub(crate) fn diff_policy(
    _from_input: &CandidateInput,
    _to_input: &CandidateInput,
) -> Result<PolicyDiffReport, EvaluatorError> {
    Err(EvaluatorError::NotImplemented("diff::diff_policy"))
}
