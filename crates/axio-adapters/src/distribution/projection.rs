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
    let checked = check_capture(files, capture, &[FORMAT, ATTEMPT_FORMAT])?;
    let missing_inventory =
        observations::compare_inventory(&checked.record.reported, &checked.subject)?;
    let rows = evaluate_keys(files.record, &checked, &missing_inventory)?;
    let input = project(&checked, &rows)?;
    let receipt = match evaluate_release(&input) {
        ReleaseEvaluationOutcome::Receipt(receipt) => receipt,
        ReleaseEvaluationOutcome::Error(error) => {
            return Err(DistributionError::Evaluation(Box::new(error)));
        }
    };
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
    // A policy can choose the protected state but cannot make a write a refusal.
    for control in ["transition", "capability", "tool"] {
        let template = policy
            .expected_evidence
            .get(control)
            .ok_or(BindingError::PolicyMismatch)?;
        if template.get("before") != template.get("after") {
            return Err(BindingError::PolicyMismatch);
        }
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
            .map(|id| (id.clone(), vec![checked.policy.collector.clone()]))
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
    Ok(ReleaseInput {
        schema: RELEASE_INPUT_SCHEMA.to_owned(),
        subject: checked.subject.clone(),
        context,
        policy,
        observations,
        grant: None,
    })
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
        producer: checked.policy.collector.clone(),
        subject_id: subject.id.clone(),
        repository: subject.repository.clone(),
        version: subject.version.clone(),
        source_commit: subject.source_commit.clone(),
        target_registry: subject.target_registry.clone(),
        artifact_manifest_digest: digest.to_owned(),
        attempt: checked.record.attempt,
        tick: checked.record.tick,
        collection,
        outcome: outcome.to_owned(),
        attestation_uri: None,
        predicate_type: None,
    }
}
