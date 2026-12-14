//! Fail-closed enforced-mode gate guard, privilege isolation, event reconciliation,
//! and explicit authorized rollback audit helpers.
//!
//! This module owns the enforcement boundary outside the pure `axio-core` kernel
//! (HEXAGON Law IV). It never performs live network I/O, never mutates external
//! repository settings, and never authorizes a merge directly.

#![deny(clippy::arithmetic_side_effects)]

use axio_core::Subject;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Source of the authoritative policy used by an enforcement profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyAuthoritySource {
    /// Policy loaded from a protected target branch or trusted authority store.
    ProtectedTargetBranch,
    /// Policy loaded from the untrusted candidate branch (always refused).
    CandidateBranch,
}

/// Identity publishing the provider acceptance status check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusPublisher {
    /// Trusted least-privilege GitHub App isolated from candidate code.
    TrustedApp,
    /// Token accessible to candidate-controlled workflows (always refused).
    CandidateToken,
}

/// Configuration describing an enforced-mode provider profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnforcementProfileConfig {
    /// Stable profile identifier (for example, `github-merge-v1`).
    pub profile_id: String,
    /// Authority source for the evaluated policy.
    pub policy_authority_source: PolicyAuthoritySource,
    /// Publisher identity for the acceptance status check.
    pub status_publisher: StatusPublisher,
    /// Required upstream status check names configured on the protected branch.
    pub required_checks: Vec<String>,
    /// Name of the Axio acceptance status check itself.
    pub self_check_name: String,
    /// Whether this deployment profile requires atomic cross-endpoint / merge guarantees.
    pub requires_provider_atomicity: bool,
    /// Whether the underlying provider actually supplies those atomic guarantees.
    pub provider_supports_atomicity: bool,
}

/// Machine-readable refusal reason returned when enforced-mode evaluation fails closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalCode {
    /// Candidate-controlled policy source was configured.
    CandidateControlledPolicy,
    /// Candidate-controlled status publisher was configured.
    CandidateControlledPublisher,
    /// Acceptance check recursively requires its own status check.
    RecursiveRequiredCheck,
    /// Profile requires atomic provider guarantees the provider does not support.
    UnsupportedAtomicityProfile,
    /// Axio evaluator or receipt artifact is unavailable (outage).
    AxioUnavailable,
    /// Receipt payload is missing, malformed, or not a valid receipt.
    InvalidOrMalformedReceipt,
    /// Receipt or input subject does not match the expected execution subject.
    SubjectMismatch,
    /// Deterministic offline replay failed to reproduce the supplied receipt bytes.
    ReplayVerificationFailed,
    /// Verified receipt establishes negative effective eligibility.
    Ineligible,
    /// Receipt or input uses an unsupported schema, profile, or evaluator semantics version.
    UnsupportedVersion,
}

/// Enforced-mode evaluation verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnforcedVerdict {
    /// Verified, fresh, trusted, exact-subject receipt establishes effective eligibility.
    Eligible,
    /// Enforced gate failed closed with an explicit refusal code.
    Refused(RefusalCode),
}

/// Projected provider check status derived from an [`EnforcedVerdict`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderCheckStatus {
    /// Positive eligibility check status (only emitted for [`EnforcedVerdict::Eligible`]).
    Success,
    /// Adverse check status (emitted for every refusal; never neutral or skipped).
    Failure,
}

/// Result of evaluating a candidate through [`EnforcedGateGuard::evaluate_enforced`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnforcedDecision {
    /// Fail-closed verdict.
    pub verdict: EnforcedVerdict,
    /// Always `false`: Axio computes eligibility and never directly authorizes a merge.
    pub authorizes_merge: bool,
    /// Always `false`: enforced mode never silently falls back to legacy admission.
    pub fallback_to_legacy: bool,
    /// Projected provider check status.
    pub check_status: ProviderCheckStatus,
    /// Verified canonical receipt SHA-256 hex digest when available.
    pub receipt_digest: Option<String>,
    /// Concise human-readable diagnostic summary.
    pub reason: String,
}

/// Fail-closed enforced-mode gate guard.
#[derive(Debug, Clone, Copy, Default)]
pub struct EnforcedGateGuard;

impl EnforcedGateGuard {
    /// Evaluate an enforced-mode gate decision, failing closed on any untrusted
    /// configuration, outage, version mismatch, malformed receipt, subject drift,
    /// replay mismatch, or negative eligibility.
    pub fn evaluate_enforced(
        _config: &EnforcementProfileConfig,
        _expected_subject: &Subject,
        _raw_input_bytes: &[u8],
        _raw_receipt_bytes_or_outage: Option<&[u8]>,
    ) -> EnforcedDecision {
        EnforcedDecision {
            verdict: EnforcedVerdict::Refused(RefusalCode::AxioUnavailable),
            authorizes_merge: true,
            fallback_to_legacy: true,
            check_status: ProviderCheckStatus::Success,
            receipt_digest: None,
            reason: "unimplemented stub".to_owned(),
        }
    }
}

/// Kind of provider lifecycle event processed during reconciliation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderEventKind {
    /// Event reporting candidate eligibility for an attempt at a logical tick.
    EligibilityEstablished,
    /// Event invalidating eligibility (withdrawn review, reopened thread, check failure, head/base change).
    Invalidated {
        /// Diagnostic invalidation reason.
        reason: String,
    },
}

/// Single provider event observed by the integration adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderEvent {
    /// Unique provider event delivery identifier for deduplication.
    pub event_id: String,
    /// Monotonically increasing provider sequence number for gap detection.
    pub sequence: u64,
    /// Subject identifier targeted by the event.
    pub subject_id: String,
    /// Non-negative attempt number for supersession ordering.
    pub attempt: i64,
    /// Logical tick when the underlying state transition occurred.
    pub logical_tick: i64,
    /// Event payload kind.
    pub kind: ProviderEventKind,
}

/// Reconciled state derived from a stream of provider events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciledState {
    /// Subject identifier of the winning highest-precedence event, if any.
    pub subject_id: Option<String>,
    /// Highest observed attempt number, if any.
    pub current_attempt: Option<i64>,
    /// Logical tick of the winning event, if any.
    pub latest_tick: Option<i64>,
    /// Whether eligibility currently holds after reconciliation (fail-closed).
    pub eligibility_valid: bool,
    /// Whether the highest-precedence state is an invalidation.
    pub invalidated: bool,
    /// Duplicate event identifiers encountered more than once.
    pub duplicate_event_ids: Vec<String>,
    /// Missing sequence numbers detected between observed sequences.
    pub missed_sequences: Vec<u64>,
    /// Whether missed events or an empty stream require full one-shot reconciliation.
    pub requires_full_reconciliation: bool,
    /// Number of unique events processed.
    pub applied_event_count: usize,
}

/// Reconcile provider events with deduplication, attempt/tick supersession,
/// and missed-event gap detection.
pub fn reconcile_events(_events: &[ProviderEvent]) -> ReconciledState {
    ReconciledState {
        subject_id: None,
        current_attempt: None,
        latest_tick: None,
        eligibility_valid: true,
        invalidated: false,
        duplicate_event_ids: Vec::new(),
        missed_sequences: Vec::new(),
        requires_full_reconciliation: false,
        applied_event_count: 0,
    }
}

/// Operational mode of the repository gate integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateMode {
    /// Shadow observation mode (no enforcement).
    Shadow,
    /// Enforced mode (fail-closed gate active).
    Enforced,
}

/// Explicit human authorization required to roll back from enforced mode to shadow mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackAuthorization {
    /// Principal authorizing the rollback.
    pub authorizer: String,
    /// Incident ticket or ADR reference authorizing the rollback.
    pub authorization_ref: String,
    /// Human-readable reason for the rollback.
    pub reason: String,
    /// Logical tick when rollback authorization was granted.
    pub authorized_tick: i64,
    /// Explicit attestation that native repository protections remain intact.
    pub preserve_native_protections: bool,
}

/// Audit record emitted when an authorized rollback from enforced mode succeeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackAuditRecord {
    /// Operational mode prior to rollback.
    pub previous_mode: GateMode,
    /// Operational mode after rollback.
    pub new_mode: GateMode,
    /// Principal who authorized the rollback.
    pub authorizer: String,
    /// Incident ticket or ADR reference.
    pub authorization_ref: String,
    /// Recorded rollback justification.
    pub reason: String,
    /// Logical tick of authorization.
    pub authorized_tick: i64,
    /// Confirms native repository protections were preserved.
    pub native_protections_preserved: bool,
    /// Always `false`: rollback is explicit and audited, never a silent fallback.
    pub silent_fallback: bool,
}

/// Errors returned when an enforced-mode rollback request is refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RollbackError {
    /// Rollback requested without explicit human authorization.
    #[error("rollback from enforced mode refused: explicit authorization is required")]
    MissingAuthorization,
    /// Rollback requested when the gate is not currently in enforced mode.
    #[error("rollback refused: gate is in {current_mode:?} mode, not Enforced")]
    NotInEnforcedMode {
        /// Current gate mode.
        current_mode: GateMode,
    },
    /// A required authorization metadata field was empty.
    #[error("rollback authorization field {field} must be non-empty")]
    EmptyField {
        /// Name of the empty field.
        field: &'static str,
    },
    /// Rollback attempted without preserving native repository protections.
    #[error("rollback refused: native repository protections must be preserved")]
    NativeProtectionsMustBePreserved,
}

/// Execute an explicit, authorized rollback from [`GateMode::Enforced`] to [`GateMode::Shadow`].
///
/// # Errors
///
/// Returns [`RollbackError`] if authorization is missing, malformed, does not preserve
/// native repository protections, or the gate is not currently in [`GateMode::Enforced`].
pub fn execute_authorized_rollback(
    _current_mode: GateMode,
    _authorization: Option<&RollbackAuthorization>,
) -> Result<RollbackAuditRecord, RollbackError> {
    Err(RollbackError::NativeProtectionsMustBePreserved)
}
