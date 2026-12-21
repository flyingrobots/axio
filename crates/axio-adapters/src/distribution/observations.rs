//! Record provenance and one-based joins against the independent matrix.

use super::documents::{FORMAT, Matrix, Observation, Record, Snapshot, invalid};
use super::{BindingError, BoundObservation, KeyBinding, TrustedCapture};
use axio_core::{
    InputError, ReleaseSubject, cmp_utf16, encode_canonical_jcs, sha256_hex, validate_artifact_name,
};
use serde_json::Value;

pub(super) fn verify_collection(
    record: &Record,
    policy: &Snapshot,
    capture: &TrustedCapture<'_>,
) -> Result<(), BindingError> {
    if record.format != FORMAT {
        return Err(BindingError::UnsupportedVersion);
    }
    if record.subject_id != capture.subject_id {
        return Err(BindingError::SubjectMismatch);
    }
    if record.policy_id != capture.policy_id {
        return Err(BindingError::PolicyMismatch);
    }
    if record.collector != capture.collector {
        return Err(BindingError::CollectorMismatch);
    }
    if record.attempt < 0 || record.attempt != capture.collector_attempt {
        return Err(BindingError::CollectionAttemptMismatch);
    }
    let [start, end] = policy.window;
    if !(start..=end).contains(&record.tick) {
        return Err(BindingError::CutMismatch);
    }
    Ok(())
}

pub(super) fn bind(
    bytes: &[u8],
    record: &Record,
    policy: &Snapshot,
    matrix: &Matrix,
) -> Result<Vec<KeyBinding>, BindingError> {
    let [exclusion] = &policy.exclusions;
    let mut rows: Vec<_> = matrix
        .rows
        .iter()
        .map(|key| {
            if key == &exclusion.key {
                KeyBinding::Excluded
            } else {
                KeyBinding::Unknown
            }
        })
        .collect();
    let inventory =
        encode_canonical_jcs(&record.reported).map_err(|_| invalid("invalid inventory"))?;
    let digest = sha256_hex(&inventory);

    // Strict decoding has already established the envelope. Only observation
    // objects occupy their own lines, with indentation and separators outside.
    let body = std::str::from_utf8(bytes)
        .map_err(|_| InputError::InvalidUtf8)?
        .trim_start()
        .strip_prefix('{')
        .ok_or_else(|| invalid("expected record object"))?;
    let mut lines = body
        .lines()
        .map(str::trim)
        // A separator can end the previous line or start this one.
        .map(|line| line.strip_prefix(',').unwrap_or(line).trim_start())
        .filter(|line| line.starts_with('{'));
    for (row, observation) in (1..).zip(&record.observations) {
        let line = lines
            .next()
            .ok_or(BindingError::NonCanonicalObservation { row })?;
        // JSON separator whitespace lies outside the canonical object bytes.
        let source = line.strip_suffix(',').unwrap_or(line).trim_end();
        let canonical =
            encode_canonical_jcs(observation).map_err(|_| invalid("invalid observation"))?;
        if canonical != source.as_bytes() {
            return Err(BindingError::NonCanonicalObservation { row });
        }
        let (key, slot) = matrix
            .rows
            .iter()
            .zip(&mut rows)
            .find(|(key, _)| key.target() == observation.key.target())
            .ok_or(BindingError::UnknownKey { row })?;
        if key.participant() != observation.key.participant() {
            return Err(BindingError::ParticipantMismatch { row });
        }
        let [start, _] = policy.window;
        if !(start..=record.tick).contains(&observation.tick) {
            return Err(BindingError::OutsideWindow { row });
        }
        if observation.attempt < 0 {
            return Err(BindingError::InvalidAttempt { row });
        }
        verify_evidence(observation, policy, &digest)?;
        add_observation(slot, observation, row)?;
    }
    Ok(rows)
}

fn verify_evidence(
    observation: &Observation,
    policy: &Snapshot,
    inventory_digest: &str,
) -> Result<(), BindingError> {
    let (_, control, _) = observation.key.target();
    let fields = observation
        .evidence
        .as_object()
        .ok_or_else(|| invalid("expected inline evidence"))?;
    if control == "exact-inventory" {
        if fields.len() != 1
            || fields.get("reported_sha256").and_then(Value::as_str) != Some(inventory_digest)
        {
            return Err(BindingError::InventoryDigestMismatch);
        }
        return Ok(());
    }
    // Only the shape is checked here. A negative observation is still evidence.
    let template = policy
        .expected_evidence
        .get(control)
        .ok_or_else(|| invalid("inactive control"))?;
    if fields.len() != template.len()
        || template.iter().any(|(name, expected)| {
            !matches!(
                (expected, fields.get(name)),
                (Value::Number(_), Some(Value::Number(_)))
                    | (Value::Bool(_), Some(Value::Bool(_)))
                    | (Value::String(_), Some(Value::String(_)))
            )
        })
    {
        return Err(invalid("invalid inline evidence fields"));
    }
    if control == "install" && fields.get("package").and_then(Value::as_str) != Some(&policy.source)
    {
        return Err(invalid("installation source mismatch"));
    }
    Ok(())
}

fn add_observation(
    slot: &mut KeyBinding,
    observation: &Observation,
    row: usize,
) -> Result<(), BindingError> {
    match slot {
        KeyBinding::Excluded => return Err(BindingError::UnknownKey { row }),
        KeyBinding::Unknown => {
            *slot = KeyBinding::Bound(BoundObservation {
                row,
                repeats: Vec::new(),
                producer: observation.key.participant().to_owned(),
                attempt: observation.attempt,
                tick: observation.tick,
                evidence: observation.evidence.clone(),
            });
        }
        // The same full key and canonical bytes have already been required.
        KeyBinding::Bound(first)
            if first.attempt == observation.attempt
                && first.tick == observation.tick
                && first.evidence == observation.evidence =>
        {
            first.repeats.push(row);
        }
        KeyBinding::Bound(_) => return Err(BindingError::AmbiguousObservation { row }),
    }
    Ok(())
}

pub(super) fn compare_inventory(
    reported: &[String],
    subject: &ReleaseSubject,
) -> Result<Vec<String>, BindingError> {
    if !reported.iter().is_sorted_by(|a, b| cmp_utf16(a, b).is_lt()) {
        return Err(invalid("expected unique, ordered inventory names"));
    }
    for name in reported {
        validate_artifact_name(name)?;
        if !subject
            .artifacts
            .iter()
            .any(|artifact| artifact.name == *name)
        {
            return Err(invalid("unresolved inventory name"));
        }
    }
    Ok(subject
        .artifacts
        .iter()
        .filter(|artifact| !reported.contains(&artifact.name))
        .map(|artifact| artifact.name.clone())
        .collect())
}
