//! Offline binding, evaluation and replay of synthetic distribution observations.
//!
//! The caller independently obtains the capture and supplies the original bytes.
//! Binding preserves facts for inspection. The separate evaluation path projects
//! them onto release v1. Replay reconstructs that projection from retained
//! evidence. No path authenticates a live issuer or publishes anything.

#![deny(clippy::arithmetic_side_effects)]

mod documents;
mod observations;
mod policy;
mod projection;
mod replay;

pub use projection::{
    DistributionError, DistributionEvaluation, KeyDisposition, KeyOutcome, evaluate_distribution,
};
pub use replay::{DistributionReplay, ReplayBundle, ReplayError, replay_distribution};

use axio_core::{InputError, MAX_INPUT_BYTES, ReleaseSubject, sha256_hex};
use serde_json::Value;
use std::collections::BTreeMap;
use thiserror::Error;

/// Independent pins and authority at the requested cut, outside the submitted files.
pub struct TrustedCapture<'a> {
    /// Expected candidate identity including the package and build.
    pub subject_id: &'a str,
    /// Expected identifier of the independently selected policy snapshot.
    pub policy_id: &'a str,
    /// SHA-256 of the canonical expected-key document.
    pub expected_keys_sha256: &'a str,
    /// SHA-256 of the original record bytes before any parsing or reformatting.
    pub record_sha256: String,
    /// Authority that established this synthetic policy.
    pub issuer: &'a str,
    /// Authorized collector for the submitted record.
    pub collector: &'a str,
    /// Collection attempt independently tied to this record.
    pub collector_attempt: i64,
    /// Requested evaluation tick.
    pub cut: i64,
    /// Identities whose authority had been withdrawn at that cut.
    pub withdrawn: &'a [&'a str],
}

/// Untrusted external documents and exact payload bytes.
pub struct DistributionFiles<'a> {
    /// Candidate and complete artifact manifest.
    pub candidate: &'a [u8],
    /// Policy snapshot with the authorized roster and exclusions.
    pub snapshot: &'a [u8],
    /// Ordered expected-key matrix.
    pub expected_keys: &'a [u8],
    /// Raw producer report, including repeats.
    pub record: &'a [u8],
    /// Independently retrieved files keyed by manifest name.
    pub artifacts: BTreeMap<&'a str, &'a [u8]>,
}

/// Observations for one frozen key, before any eligibility evaluation.
#[derive(Debug)]
#[non_exhaustive]
pub struct BoundObservation {
    /// One-based source position of the first occurrence.
    pub row: usize,
    /// One-based source positions of byte-identical repeats.
    pub repeats: Vec<usize>,
    /// Authorized participant for this key.
    pub producer: String,
    /// Attempt scoped to this key and producer.
    pub attempt: i64,
    /// Observation tick.
    pub tick: i64,
    /// Original inline facts, including adverse observations.
    pub evidence: Value,
}

/// Binding result for an expected row.
#[derive(Debug)]
#[non_exhaustive]
pub enum KeyBinding {
    /// Excluded by the independently pinned policy.
    Excluded,
    /// No observation available for this key.
    Unknown,
    /// Captured evidence awaiting a separate assessment.
    Bound(BoundObservation),
}

/// Captured facts in the original order of the expected-key matrix.
#[non_exhaustive]
pub struct DistributionBindings<'a> {
    /// Verified candidate identity and payload manifest.
    pub subject: ReleaseSubject,
    /// Original candidate, including the bound package and build.
    pub candidate: &'a [u8],
    /// Original policy, including the synthetic authority and cut.
    pub snapshot: &'a [u8],
    /// Original ordered key matrix defining the meaning of each output row.
    pub expected_keys: &'a [u8],
    /// Exact original record bytes.
    pub record: &'a [u8],
    /// Canonical record digest used by the proposed release mapping.
    pub record_digest: String,
    /// Attempt of the collection as a whole.
    pub collector_attempt: i64,
    /// Manifest names missing from the submitted inventory.
    pub missing_inventory: Vec<String>,
    /// One entry per expected key, including exclusions and gaps.
    pub rows: Vec<KeyBinding>,
}

// Keep raw captures and submitted facts out of incidental debug output.
impl std::fmt::Debug for DistributionBindings<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DistributionBindings")
            .field("record_digest", &self.record_digest)
            .field("collector_attempt", &self.collector_attempt)
            .field("row_count", &self.rows.len())
            .finish_non_exhaustive()
    }
}

/// Reasons why a capture cannot supply bound observations.
#[derive(Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum BindingError {
    /// Strict wire or structural validation failed.
    #[error("invalid distribution input")]
    Input(#[from] InputError),
    /// The external profile, file format or evaluator version is unsupported.
    #[error("unsupported distribution document version")]
    UnsupportedVersion,
    /// The candidate or a subject reference differs from the requested subject.
    #[error("distribution subject mismatch")]
    SubjectMismatch,
    /// The selected policy differs from the captured policy.
    #[error("distribution policy mismatch")]
    PolicyMismatch,
    /// The expected matrix differs from an independent pin.
    #[error("expected distribution keys mismatch")]
    ExpectedKeysMismatch,
    /// The captured and requested evaluation ticks differ.
    #[error("evaluation cut mismatch")]
    CutMismatch,
    /// The pinned issuer did not supply this authority.
    #[error("policy issuer mismatch")]
    IssuerMismatch,
    /// Authority was outside its validity interval at the cut.
    #[error("policy authority invalid at evaluation cut")]
    ExpiredAuthority,
    /// A required principal's authority was withdrawn at the cut.
    #[error("authority withdrawn at evaluation cut")]
    Withdrawn,
    /// The record does not come from the authorized collector.
    #[error("distribution collector mismatch")]
    CollectorMismatch,
    /// The attempt differs from the independently verified capture.
    #[error("collection attempt mismatch")]
    CollectionAttemptMismatch,
    /// Exact record bytes differ from the capture.
    #[error("captured record digest mismatch")]
    RecordMismatch,
    /// A required payload was unavailable for verification.
    #[error("distribution payload unavailable")]
    PayloadUnavailable,
    /// The supplied payloads differ from the frozen manifest.
    #[error("distribution payload mismatch")]
    PayloadMismatch,
    /// The inventory evidence references another submitted list.
    #[error("submitted inventory digest mismatch")]
    InventoryDigestMismatch,
    /// The required participant did not supply this observation.
    #[error("participant mismatch at row {row}")]
    ParticipantMismatch {
        /// One-based position in the original record.
        row: usize,
    },
    /// The observation names an unexpected combination of dimensions.
    #[error("unrecognized distribution key at row {row}")]
    UnknownKey {
        /// One-based position in the original record.
        row: usize,
    },
    /// The observation is stale or newer than collection.
    #[error("observation outside collection window at row {row}")]
    OutsideWindow {
        /// One-based position in the original record.
        row: usize,
    },
    /// The evidence has an invalid producer attempt.
    #[error("invalid observation attempt at row {row}")]
    InvalidAttempt {
        /// One-based position in the original record.
        row: usize,
    },
    /// A distinct observation already occupies the same key.
    #[error("conflicting distribution observations at row {row}")]
    AmbiguousObservation {
        /// One-based position in the original record.
        row: usize,
    },
    /// An observation cannot establish canonical byte identity.
    #[error("noncanonical observation at row {row}")]
    NonCanonicalObservation {
        /// One-based position in the original record.
        row: usize,
    },
}

/// Bind offline distribution observations to independent capture pins.
///
/// Supports only the synthetic `ax01-fixture/1` envelope. The caller supplies
/// trusted pins independently of the producer, including the exact record
/// digest. This function cannot establish how those pins were obtained.
/// Missing observations remain unknown. Adverse facts remain available for
/// a separate assessment.
///
/// # Errors
///
/// Returns a [`BindingError`] if the capture, payloads or observation
/// provenance cannot be verified. No partial result is returned on error.
pub fn bind_distribution<'a>(
    files: &DistributionFiles<'a>,
    capture: &TrustedCapture<'_>,
) -> Result<DistributionBindings<'a>, BindingError> {
    let checked = check_capture(files, capture, &[documents::FORMAT])?;
    let rows = observations::bind(files.record, &checked)?;
    let missing_inventory =
        observations::compare_inventory(&checked.record.reported, &checked.subject)?;
    Ok(DistributionBindings {
        subject: checked.subject,
        candidate: files.candidate,
        snapshot: files.snapshot,
        expected_keys: files.expected_keys,
        record: files.record,
        record_digest: checked.record_digest,
        collector_attempt: checked.record.attempt,
        missing_inventory,
        rows,
    })
}

// Only the envelope is verified here. Both consumers must also validate
// every observation before using the report.
struct CheckedCapture {
    subject: ReleaseSubject,
    policy: documents::Snapshot,
    matrix: documents::Matrix,
    record: documents::Record,
    record_digest: String,
}

fn check_capture(
    files: &DistributionFiles<'_>,
    capture: &TrustedCapture<'_>,
    formats: &[&str],
) -> Result<CheckedCapture, BindingError> {
    if files.record.len() > MAX_INPUT_BYTES {
        return Err(InputError::InputTooLarge {
            actual: files.record.len(),
            limit: MAX_INPUT_BYTES,
        }
        .into());
    }
    if sha256_hex(files.record) != capture.record_sha256 {
        return Err(BindingError::RecordMismatch);
    }
    let subject = documents::verify_candidate(files, capture)?;
    let (policy, matrix) = policy::verify(files, capture)?;
    let (record, record_digest) = documents::decode::<documents::Record>(files.record)?;
    observations::verify_collection(&record, &policy, capture, formats)?;
    Ok(CheckedCapture {
        subject,
        policy,
        matrix,
        record,
        record_digest,
    })
}
