//! Counterfactual policy comparison (`diff-policy`).
//!
//! This module owns comparing two policy evaluations while preserving the original receipt.

use crate::{
    CandidateInput, EvaluationOutput, EvaluatorError, LoadedPolicyEngine, PolicyDiffReport,
};
use std::collections::BTreeSet;

fn eligibility_pair(output: &EvaluationOutput) -> Option<(bool, bool)> {
    match output {
        EvaluationOutput::Receipt(receipt) => {
            Some((receipt.ordinary_eligibility, receipt.effective_eligibility))
        }
        EvaluationOutput::Error(_) => None,
    }
}

fn to_json_value(output: &EvaluationOutput) -> Result<serde_json::Value, EvaluatorError> {
    match output {
        EvaluationOutput::Receipt(receipt) => Ok(serde_json::to_value(receipt)?),
        EvaluationOutput::Error(err) => Ok(serde_json::to_value(err)?),
    }
}

pub(crate) fn diff_policy(
    from_input: &CandidateInput,
    to_input: &CandidateInput,
) -> Result<PolicyDiffReport, EvaluatorError> {
    let engine = LoadedPolicyEngine::load_embedded()?;
    let from_output = engine.evaluate(from_input)?;
    let to_output = engine.evaluate(to_input)?;

    let from_req: BTreeSet<&str> = from_input
        .policy
        .required
        .iter()
        .map(String::as_str)
        .collect();
    let to_req: BTreeSet<&str> = to_input
        .policy
        .required
        .iter()
        .map(String::as_str)
        .collect();

    let added_obligations: Vec<String> = to_req
        .difference(&from_req)
        .map(|s| (*s).to_owned())
        .collect();
    let removed_obligations: Vec<String> = from_req
        .difference(&to_req)
        .map(|s| (*s).to_owned())
        .collect();

    let mut missing_evidence_obligations: Vec<String> = match &to_output {
        EvaluationOutput::Receipt(receipt) => receipt
            .obligations
            .iter()
            .filter(|ob| ob.reason == "evidence.missing")
            .map(|ob| ob.id.clone())
            .collect(),
        EvaluationOutput::Error(_) => Vec::new(),
    };
    missing_evidence_obligations.sort();

    let (ordinary_eligibility_changed, effective_eligibility_changed) =
        match (eligibility_pair(&from_output), eligibility_pair(&to_output)) {
            (Some((from_ord, from_eff)), Some((to_ord, to_eff))) => {
                (from_ord != to_ord, from_eff != to_eff)
            }
            _ => (true, true),
        };

    Ok(PolicyDiffReport {
        schema: "axio.m0.2.diff/1".to_owned(),
        from_policy_id: from_input.policy.id.clone(),
        to_policy_id: to_input.policy.id.clone(),
        original_receipt: to_json_value(&from_output)?,
        counterfactual_receipt: to_json_value(&to_output)?,
        added_obligations,
        removed_obligations,
        missing_evidence_obligations,
        ordinary_eligibility_changed,
        effective_eligibility_changed,
    })
}
