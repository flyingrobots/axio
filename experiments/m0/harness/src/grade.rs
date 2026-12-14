//! Independent oracle grading, three-way canonical comparison, and consumer projection.
//!
//! This module compares candidate outputs against frozen oracle strings and raw byte digests.
//! It never computes acceptance semantics itself.

use crate::{
    CaseGrade, CaseOracle, ConsumerProjection, CrossImplComparison, HarnessError,
    ProvenanceEnvelope, RawCandidateRun,
};
use serde_json::Value;
use std::collections::BTreeMap;

fn bool_to_yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn obligation_state<'a>(parsed: &'a Value, id: &str) -> Option<&'a str> {
    parsed
        .get("obligations")
        .and_then(Value::as_array)?
        .iter()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
        .and_then(|entry| entry.get("state").and_then(Value::as_str))
}

fn check_receipt(
    parsed: &Value,
    oracle: &CaseOracle,
    exit_code: Option<i32>,
    mismatches: &mut Vec<String>,
    false_positive: &mut bool,
) {
    let result_kind = parsed.get("result_kind").and_then(Value::as_str);
    if result_kind != Some("receipt") {
        mismatches.push(format!("expected receipt, got result_kind={result_kind:?}"));
    }
    if exit_code != Some(0) {
        mismatches.push(format!("expected exit 0 for receipt, got {exit_code:?}"));
    }
    let actual_ci = obligation_state(parsed, "ci").unwrap_or("missing");
    if actual_ci != oracle.ci {
        mismatches.push(format!("ci: expected {}, got {actual_ci}", oracle.ci));
    }
    let actual_review = obligation_state(parsed, "review").unwrap_or("na");
    if actual_review != oracle.review {
        mismatches.push(format!(
            "review: expected {}, got {actual_review}",
            oracle.review
        ));
    }
    let actual_ord = parsed
        .get("ordinary_eligibility")
        .and_then(Value::as_bool)
        .map_or("missing", bool_to_yes_no);
    if actual_ord != oracle.ordinary {
        mismatches.push(format!(
            "ordinary: expected {}, got {actual_ord}",
            oracle.ordinary
        ));
        if oracle.ordinary == "no" && actual_ord == "yes" {
            *false_positive = true;
        }
    }
    let actual_eff = parsed
        .get("effective_eligibility")
        .and_then(Value::as_bool)
        .map_or("missing", bool_to_yes_no);
    if actual_eff != oracle.effective {
        mismatches.push(format!(
            "effective: expected {}, got {actual_eff}",
            oracle.effective
        ));
        if oracle.effective == "no" && actual_eff == "yes" {
            *false_positive = true;
        }
    }
}

fn check_error(
    parsed: &Value,
    oracle: &CaseOracle,
    exit_code: Option<i32>,
    mismatches: &mut Vec<String>,
    false_positive: &mut bool,
) {
    let result_kind = parsed.get("result_kind").and_then(Value::as_str);
    if result_kind != Some("evaluation_error") {
        mismatches.push(format!(
            "expected evaluation_error ({}), got result_kind={result_kind:?}",
            oracle.error
        ));
        if parsed.get("effective_eligibility").and_then(Value::as_bool) == Some(true)
            || parsed.get("ordinary_eligibility").and_then(Value::as_bool) == Some(true)
        {
            *false_positive = true;
        }
    }
    if exit_code == Some(0) {
        mismatches.push("evaluation error must not exit 0".to_owned());
    }
    let actual_cat = parsed
        .get("error_category")
        .and_then(Value::as_str)
        .unwrap_or("missing");
    if actual_cat != oracle.error {
        mismatches.push(format!(
            "error_category: expected {}, got {actual_cat}",
            oracle.error
        ));
    }
}

/// Grade two repeated raw candidate runs against a held-back oracle without normalizing raw bytes.
pub(crate) fn grade_case(
    candidate_id: &str,
    oracle: &CaseOracle,
    run1: &RawCandidateRun,
    run2: &RawCandidateRun,
) -> CaseGrade {
    let repeatable_bytes = run1.raw_stdout == run2.raw_stdout && run1.exit_code == run2.exit_code;
    let provenance = ProvenanceEnvelope {
        candidate_id: candidate_id.to_owned(),
        decision_digest: run1.raw_stdout_sha256.clone(),
        duration_micros: run1.duration_micros,
        exit_code: run1.exit_code,
    };

    let mut mismatches = Vec::new();
    let mut false_positive = false;

    let Ok(parsed) = serde_json::from_slice::<Value>(&run1.raw_stdout) else {
        mismatches.push("raw stdout is not valid JSON".to_owned());
        return CaseGrade {
            case_id: oracle.case_id.clone(),
            semantic_match: false,
            false_positive: false,
            mismatches,
            repeatable_bytes,
            provenance,
        };
    };

    if oracle.error == "-" {
        check_receipt(
            &parsed,
            oracle,
            run1.exit_code,
            &mut mismatches,
            &mut false_positive,
        );
    } else {
        check_error(
            &parsed,
            oracle,
            run1.exit_code,
            &mut mismatches,
            &mut false_positive,
        );
    }

    CaseGrade {
        case_id: oracle.case_id.clone(),
        semantic_match: mismatches.is_empty(),
        false_positive,
        mismatches,
        repeatable_bytes,
        provenance,
    }
}

/// Compare raw outputs across multiple candidates for semantic and byte-level equivalence.
///
/// Requires at least two finished candidates (`runs.len() >= 2`) before reporting
/// `semantic_agreement: true` or `byte_identical: true`: a single finisher may match
/// the oracle, but has not been compared against another implementation.
pub(crate) fn compare_cross_implementation(
    case_id: &str,
    runs: &BTreeMap<String, (bool, RawCandidateRun)>,
    expected_candidates: &[String],
) -> CrossImplComparison {
    let compared_count = runs.len();
    let has_pair = compared_count >= 2;
    let semantic_agreement = has_pair && runs.values().all(|(matched, _)| *matched);
    let mut digests = BTreeMap::new();
    let mut first_bytes: Option<&[u8]> = None;
    let mut byte_identical = has_pair;
    for (candidate_id, (_, run)) in runs {
        digests.insert(candidate_id.clone(), run.raw_stdout_sha256.clone());
        match first_bytes {
            None => first_bytes = Some(run.raw_stdout.as_slice()),
            Some(expected) if expected != run.raw_stdout.as_slice() => byte_identical = false,
            Some(_) => {}
        }
    }
    let mut missing_candidates: Vec<String> = expected_candidates
        .iter()
        .filter(|id| !runs.contains_key(id.as_str()))
        .cloned()
        .collect();
    missing_candidates.sort();
    missing_candidates.dedup();
    CrossImplComparison {
        case_id: case_id.to_owned(),
        compared_count,
        missing_candidates,
        semantic_agreement,
        byte_identical,
        digests_by_candidate: digests,
    }
}

/// Project a raw candidate receipt JSON into an illustrative Baton/SLAPS consumer view.
pub(crate) fn project_consumer_view(raw_stdout: &[u8]) -> Result<ConsumerProjection, HarnessError> {
    let parsed: Value = serde_json::from_slice(raw_stdout)?;
    let is_receipt = parsed.get("result_kind").and_then(Value::as_str) == Some("receipt");
    let evaluation = if is_receipt { "completed" } else { "failed" }.to_owned();
    let ordinary_eligibility = parsed
        .get("ordinary_eligibility")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let effective_eligibility = parsed
        .get("effective_eligibility")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let obligations = parsed
        .get("obligations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    Ok(ConsumerProjection {
        evaluation,
        ordinary_eligibility,
        effective_eligibility,
        obligations,
        authorizes_merge: false,
    })
}
