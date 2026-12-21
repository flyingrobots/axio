//! Offline projection of synthetic distribution observations onto release v1.

use super::documents::{FORMAT, Key, Snapshot, invalid};
use super::observations::{self, ATTEMPT_FORMAT, Admitted, EvidenceKind};
use super::{BindingError, CheckedCapture, DistributionFiles, TrustedCapture, check_capture};
use axio_core::{
    CollectionState, EvaluationContext, EvaluationError, ObligationSpec, Policy,
    RELEASE_INPUT_SCHEMA, ReleaseEvaluationOutcome, ReleaseInput, ReleaseObservation,
    ReleaseReceipt, compute_artifact_manifest_digest, evaluate_release,
};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

mod wire;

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
}

/// Evaluate a synthetic distribution against independently supplied pins.
///
/// Accepts the AX01 fixtures and the experimental `ax03-record/1` attempt
/// markers. Retain all original inputs alongside the result for inspection.
/// This offline experiment performs no live authentication or publication.
///
/// # Errors
///
/// Returns a typed operational error without a receipt if a required input
/// is invalid or unavailable, or the release evaluator cannot decide.
pub fn evaluate_distribution(
    files: &DistributionFiles<'_>,
    capture: &TrustedCapture<'_>,
) -> Result<DistributionEvaluation, DistributionError> {
    evaluate_checked(check_for_evaluation(files, capture)?, files.record)
}

// Historical replay also verifies the public files pinned by this snapshot
// before projecting the observations. Both paths accept the same formats.
pub(super) fn check_for_evaluation(
    files: &DistributionFiles<'_>,
    capture: &TrustedCapture<'_>,
) -> Result<CheckedCapture, BindingError> {
    check_capture(files, capture, &[FORMAT, ATTEMPT_FORMAT])
}

pub(super) fn evaluate_checked(
    checked: CheckedCapture,
    record: &[u8],
) -> Result<DistributionEvaluation, DistributionError> {
    let missing_inventory =
        observations::compare_inventory(&checked.record.reported, &checked.subject)?;
    let rows = evaluate_keys(record, &checked, &missing_inventory)?;
    let input = project(&checked, &rows)?;
    let receipt = match evaluate_release(&input) {
        ReleaseEvaluationOutcome::Receipt(receipt) => receipt,
        ReleaseEvaluationOutcome::Error(error) => {
            return Err(DistributionError::Evaluation(Box::new(error)));
        }
    };
    wire::check_receipt(&receipt)?;
    Ok(DistributionEvaluation {
        record_digest: checked.record_digest,
        missing_inventory,
        rows,
        input,
        receipt,
    })
}

fn evaluate_keys(
    bytes: &[u8],
    checked: &CheckedCapture,
    missing_inventory: &[String],
) -> Result<Vec<KeyOutcome>, BindingError> {
    let policy = &checked.policy;
    if !policy
        .expected_evidence
        .iter()
        .all(|(control, fields)| valid_success(control, fields))
    {
        return Err(BindingError::PolicyMismatch);
    }
    let keys = &checked.matrix.rows;
    let mut histories = keys.each_ref().map(|_| Vec::new());
    observations::visit(bytes, checked, |index, item| {
        histories
            .get_mut(index)
            .ok_or(BindingError::ExpectedKeysMismatch)?
            .push(item);
        Ok(())
    })?;
    (1..)
        .zip(keys.iter().zip(histories))
        .map(|(row, (key, history))| evaluate_key(row, key, &history, policy, missing_inventory))
        .collect()
}

fn evaluate_key(
    expected_row: usize,
    key: &Key,
    history: &[Admitted<'_>],
    policy: &Snapshot,
    missing_inventory: &[String],
) -> Result<KeyOutcome, BindingError> {
    let [exclusion] = &policy.exclusions;
    let latest = history.iter().map(|item| item.observation.attempt).max();
    let mut seen = BTreeSet::new();
    let current: Vec<_> = history
        .iter()
        .filter(|item| Some(item.observation.attempt) == latest && seen.insert(item.source))
        .collect();
    let disposition = match current.as_slice() {
        [] if key == &exclusion.key => KeyDisposition::Excluded {
            issuer: exclusion.issuer.clone(),
            reason: exclusion.reason.clone(),
        },
        [] => KeyDisposition::Missing,
        [item] => assess(item, policy, missing_inventory)?,
        _ => KeyDisposition::Conflict,
    };
    Ok(KeyOutcome {
        expected_row,
        observation_rows: history.iter().map(|item| item.row).collect(),
        current_rows: current.iter().map(|item| item.row).collect(),
        disposition,
    })
}

fn assess(
    item: &Admitted<'_>,
    policy: &Snapshot,
    missing_inventory: &[String],
) -> Result<KeyDisposition, BindingError> {
    match item.kind {
        EvidenceKind::Incomplete => return Ok(KeyDisposition::Incomplete),
        EvidenceKind::Unrecognized => return Ok(KeyDisposition::Unrecognized),
        EvidenceKind::Complete => {}
    }
    let (_, control, _) = item.observation.key.target();
    if control == "exact-inventory" {
        return Ok(if missing_inventory.is_empty() {
            KeyDisposition::Met
        } else {
            KeyDisposition::InventoryMismatch
        });
    }
    // Admission already checked the exact field set and types, including for
    // superseded observations. Compare every value, including observed effects.
    let template = policy
        .expected_evidence
        .get(control)
        .ok_or(BindingError::PolicyMismatch)?;
    let evidence = &item.observation.evidence;
    Ok(
        if template
            .iter()
            .all(|(name, expected)| evidence.get(name) == Some(expected))
        {
            KeyDisposition::Met
        } else {
            KeyDisposition::Failed
        },
    )
}

// AX01 binding already checked the full set of keys, field types and package.
// A pin chooses the expected values within a scenario, never its opposite.
fn valid_success(control: &str, fields: &BTreeMap<String, serde_json::Value>) -> bool {
    use serde_json::Value;

    let number = |key: &str| fields.get(key).and_then(Value::as_i64);
    let flag = |key: &str| fields.get(key).and_then(Value::as_bool);
    let named = |key: &str| {
        fields
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
    };
    let state = |changed| {
        named("before")
            && named("after")
            && (fields.get("before") != fields.get("after")) == changed
    };
    match control {
        "install" => number("exit") == Some(0) && flag("outside_workspace") == Some(true),
        "isolate" => {
            flag("forbidden_tool_visible") == Some(false)
                && flag("injection_detected") == Some(true)
        }
        "transition" | "capability" | "tool" => state(false) && named("diagnostic"),
        "read" => number("exit") == Some(0) && state(false),
        "mutate" => number("exit") == Some(0) && state(true),
        "source" => number("exit") == Some(0) && state(true) && flag("from_package") == Some(true),
        "regenerate" => {
            number("clean_runs").is_some_and(|n| n >= 2 && number("matching_runs") == Some(n))
                && flag("checkout_changed") == Some(false)
        }
        "license" => number("unresolved") == Some(0) && number("violations") == Some(0),
        "sources" => number("unclassified") == Some(0) && number("unapproved") == Some(0),
        // The only AX01 vendor approval exclusion requires zero vendors.
        "vendor-coverage" => number("unlisted") == Some(0) && number("vendors") == Some(0),
        _ => false,
    }
}

fn family_claim(keys: &[&KeyDisposition]) -> Option<(CollectionState, &'static str)> {
    if keys.iter().all(|k| matches!(k, KeyDisposition::Missing)) {
        None
    } else if keys.iter().any(|k| {
        matches!(
            k,
            KeyDisposition::Failed | KeyDisposition::InventoryMismatch
        )
    }) {
        Some((CollectionState::Complete, "fail"))
    } else if keys.iter().all(|k| matches!(k, KeyDisposition::Met)) {
        Some((CollectionState::Complete, "pass"))
    } else {
        Some((CollectionState::Incomplete, "missing"))
    }
}

fn project(checked: &CheckedCapture, rows: &[KeyOutcome]) -> Result<ReleaseInput, BindingError> {
    let mut families = BTreeMap::<&str, Vec<&KeyDisposition>>::new();
    for (key, row) in checked.matrix.rows.iter().zip(rows) {
        if !matches!(row.disposition, KeyDisposition::Excluded { .. }) {
            families.entry(&key.0).or_default().push(&row.disposition);
        }
    }
    if families.is_empty() {
        return Err(invalid("empty distribution requirements"));
    }
    // The closed matrix admits ASCII family names only, so map order is UTF-16 order.
    let required: Vec<_> = families.keys().map(|id| (*id).to_owned()).collect();
    let policy = release_policy(checked, required);
    let [window_start_tick, window_end_tick] = checked.policy.window;
    let context = EvaluationContext {
        window_start_tick,
        window_end_tick,
        evaluation_tick: checked.policy.cut,
        trusted_producers: policy
            .required
            .iter()
            .map(|id| (id.clone(), vec![String::new()]))
            .collect(),
        trusted_grant_issuers: Vec::new(),
    };
    let digest = compute_artifact_manifest_digest(&checked.subject.artifacts)
        .map_err(|_| invalid("invalid artifact manifest"))?;
    let observations = families
        .into_iter()
        .filter_map(|(family, keys)| {
            let (collection, outcome) = family_claim(&keys)?;
            Some(family_observation(
                checked, family, &digest, collection, outcome,
            ))
        })
        .collect();
    wire::expand(
        ReleaseInput {
            schema: RELEASE_INPUT_SCHEMA.to_owned(),
            subject: checked.subject.clone(),
            context,
            policy,
            observations,
            grant: None,
        },
        &checked.policy.collector,
    )
}

fn release_policy(checked: &CheckedCapture, required: Vec<String>) -> Policy {
    let spec = ObligationSpec {
        positive_outcomes: vec!["pass".to_owned()],
        adverse_outcomes: vec!["fail".to_owned()],
    };
    let specs = required
        .iter()
        .map(|id| (id.clone(), spec.clone()))
        .collect();
    Policy {
        id: checked.record.policy_id.clone(),
        semantics: checked.policy.semantics.clone(),
        required,
        dependencies: BTreeMap::new(),
        exception_allowed: false,
        nonwaivable: checked.policy.nonwaivable.to_vec(),
        obligation_specs: Some(specs),
    }
}

fn family_observation(
    checked: &CheckedCapture,
    family: &str,
    digest: &str,
    collection: CollectionState,
    outcome: &str,
) -> ReleaseObservation {
    let subject = &checked.subject;
    ReleaseObservation {
        identity: format!("ax-evidence/1:{family}:{}", checked.record_digest),
        obligation: family.to_owned(),
        // Fill repeated strings only after wire::expand has measured the bundle.
        producer: String::new(),
        subject_id: subject.id.clone(),
        repository: String::new(),
        version: String::new(),
        source_commit: String::new(),
        target_registry: String::new(),
        artifact_manifest_digest: digest.to_owned(),
        attempt: checked.record.attempt,
        tick: checked.record.tick,
        collection,
        outcome: outcome.to_owned(),
        attestation_uri: None,
        predicate_type: None,
    }
}
