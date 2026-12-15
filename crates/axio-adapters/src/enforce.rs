//! Fail-closed enforced-mode gate guard, privilege isolation, event reconciliation,
//! and explicit authorized rollback audit helpers.
//!
//! This module owns the enforcement boundary outside the pure `axio-core` kernel
//! (HEXAGON Law IV). It never performs live network I/O, never mutates external
//! repository settings, and never authorizes a merge directly.

#![deny(clippy::arithmetic_side_effects)]

use axio_core::{
    EVALUATOR_SEMANTICS, InputError, MAX_INPUT_BYTES, MERGE_PROFILE, MergeReceipt, RECEIPT_SCHEMA,
    RESULT_KIND_RECEIPT, Subject, is_valid_sha256_hex, parse_and_validate_input,
    parse_strict_json_value, verify_receipt,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

const MAX_RECORDED_MISSED_SEQUENCES: usize = 1024;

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

/// Independently trusted policy, evidence-authority, freshness-window, and current-time
/// binding supplied by the enforcement host (never loaded from the candidate bundle).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthoritativeEnforcementContext {
    /// Expected canonical SHA-256 hex digest of the authoritative policy.
    pub expected_policy_digest: String,
    /// Expected authoritative obligation-scoped trusted producers map.
    pub expected_trusted_producers: BTreeMap<String, Vec<String>>,
    /// Expected authoritative roster of principals permitted to issue exception grants
    /// (empty when operational exceptions are disabled).
    pub expected_trusted_grant_issuers: Vec<String>,
    /// Authoritative lower bound of the observation freshness window for `current_tick`.
    pub expected_window_start_tick: i64,
    /// Current trusted logical evaluation tick at the point of enforcement.
    pub current_tick: i64,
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
    /// Receipt policy digest does not match the authoritative policy binding.
    PolicyAuthorityMismatch,
    /// Input trust context does not match the authoritative trusted producers.
    TrustContextMismatch,
    /// Observations or applied exception grant are no longer valid at the current tick.
    StaleEvaluationContext,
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

fn refused(code: RefusalCode, receipt_digest: Option<String>, reason: &str) -> EnforcedDecision {
    EnforcedDecision {
        verdict: EnforcedVerdict::Refused(code),
        authorizes_merge: false,
        fallback_to_legacy: false,
        check_status: ProviderCheckStatus::Failure,
        receipt_digest,
        reason: reason.to_owned(),
    }
}

fn validate_profile_config(config: &EnforcementProfileConfig) -> Result<(), EnforcedDecision> {
    if config.policy_authority_source == PolicyAuthoritySource::CandidateBranch {
        return Err(refused(
            RefusalCode::CandidateControlledPolicy,
            None,
            "policy authority cannot originate from the untrusted candidate branch",
        ));
    }
    if config.status_publisher == StatusPublisher::CandidateToken {
        return Err(refused(
            RefusalCode::CandidateControlledPublisher,
            None,
            "acceptance status publisher cannot use a candidate-controlled token",
        ));
    }
    if config.self_check_name.trim().is_empty()
        || config
            .required_checks
            .iter()
            .any(|check| check == &config.self_check_name)
    {
        return Err(refused(
            RefusalCode::RecursiveRequiredCheck,
            None,
            "acceptance check cannot recursively require its own status check",
        ));
    }
    if config.requires_provider_atomicity && !config.provider_supports_atomicity {
        return Err(refused(
            RefusalCode::UnsupportedAtomicityProfile,
            None,
            "profile requires atomic provider guarantees not supported by this provider",
        ));
    }
    Ok(())
}

fn parse_and_check_receipt_version(
    raw_receipt_bytes: &[u8],
) -> Result<MergeReceipt, EnforcedDecision> {
    if raw_receipt_bytes.len() > MAX_INPUT_BYTES {
        return Err(refused(
            RefusalCode::InvalidOrMalformedReceipt,
            None,
            "receipt payload exceeds maximum permitted byte length",
        ));
    }
    let value = parse_strict_json_value(raw_receipt_bytes).map_err(|_| {
        refused(
            RefusalCode::InvalidOrMalformedReceipt,
            None,
            "receipt payload is not valid strict UTF-8 JSON",
        )
    })?;
    let Some(obj) = value.as_object() else {
        return Err(refused(
            RefusalCode::InvalidOrMalformedReceipt,
            None,
            "receipt payload must be a JSON object",
        ));
    };

    let version_mismatch = obj
        .get("schema")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|schema| schema != RECEIPT_SCHEMA)
        || obj
            .get("profile")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|profile| profile != MERGE_PROFILE)
        || obj
            .get("evaluator_semantics")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|semantics| semantics != EVALUATOR_SEMANTICS);
    if version_mismatch {
        return Err(refused(
            RefusalCode::UnsupportedVersion,
            None,
            "receipt schema, profile, or evaluator semantics version is unsupported",
        ));
    }
    if !obj.contains_key("exception") {
        return Err(refused(
            RefusalCode::InvalidOrMalformedReceipt,
            None,
            "receipt payload is missing required nullable field 'exception'",
        ));
    }

    let receipt: MergeReceipt = serde_json::from_value(value).map_err(|_| {
        refused(
            RefusalCode::InvalidOrMalformedReceipt,
            None,
            "receipt payload does not match normative MergeReceipt schema",
        )
    })?;
    if let Some(exc) = &receipt.exception
        && !matches!(
            exc.original_state,
            axio_core::ObligationState::Failed | axio_core::ObligationState::Unknown
        )
    {
        return Err(refused(
            RefusalCode::InvalidOrMalformedReceipt,
            None,
            "receipt exception.original_state must be failed or unknown",
        ));
    }
    if receipt.result_kind != RESULT_KIND_RECEIPT {
        return Err(refused(
            RefusalCode::InvalidOrMalformedReceipt,
            None,
            "receipt result_kind must be 'receipt'",
        ));
    }
    if !is_valid_sha256_hex(&receipt.policy_digest)
        || !is_valid_sha256_hex(&receipt.evidence_manifest_digest)
        || !is_valid_sha256_hex(&receipt.evaluation_input_digest)
    {
        return Err(refused(
            RefusalCode::InvalidOrMalformedReceipt,
            None,
            "receipt digest fields must be 64 lowercase hex characters",
        ));
    }
    Ok(receipt)
}

/// Fail-closed enforced-mode gate guard.
#[derive(Debug, Clone, Copy, Default)]
pub struct EnforcedGateGuard;

fn verify_authoritative_binding(
    receipt: &MergeReceipt,
    input: &axio_core::MergeInput,
    authoritative: &AuthoritativeEnforcementContext,
) -> Result<(), EnforcedDecision> {
    if authoritative.expected_policy_digest.trim().is_empty()
        || receipt.policy_digest != authoritative.expected_policy_digest
    {
        return Err(refused(
            RefusalCode::PolicyAuthorityMismatch,
            None,
            "receipt policy digest does not match authoritative policy binding",
        ));
    }

    if input.context.trusted_producers != authoritative.expected_trusted_producers {
        return Err(refused(
            RefusalCode::TrustContextMismatch,
            None,
            "input trusted producers do not match authoritative trust context",
        ));
    }

    if input.context.trusted_grant_issuers != authoritative.expected_trusted_grant_issuers {
        return Err(refused(
            RefusalCode::TrustContextMismatch,
            None,
            "input trusted grant issuers do not match authoritative trust context",
        ));
    }

    Ok(())
}

fn verify_freshness_at_tick(
    receipt: &MergeReceipt,
    input: &axio_core::MergeInput,
    authoritative: &AuthoritativeEnforcementContext,
    receipt_digest: &str,
) -> Result<(), EnforcedDecision> {
    if let Some(applied) = receipt.exception.as_ref() {
        let grant_still_valid = authoritative.current_tick >= applied.validity_interval.first_tick
            && authoritative.current_tick <= applied.validity_interval.last_tick;
        if !grant_still_valid {
            return Err(refused(
                RefusalCode::StaleEvaluationContext,
                Some(receipt_digest.to_owned()),
                "applied exception grant is no longer valid at the current enforcement tick",
            ));
        }
    }

    if authoritative.expected_window_start_tick > authoritative.current_tick
        || authoritative.current_tick != input.context.evaluation_tick
        || input.context.window_end_tick != authoritative.current_tick
        || input.context.window_start_tick != authoritative.expected_window_start_tick
    {
        return Err(refused(
            RefusalCode::StaleEvaluationContext,
            Some(receipt_digest.to_owned()),
            "input evaluation tick or freshness window [window_start_tick, window_end_tick] does not match authoritative [expected_window_start_tick, current_tick]; recapture required",
        ));
    }

    Ok(())
}

impl EnforcedGateGuard {
    /// Evaluate an enforced-mode gate decision, failing closed on any untrusted
    /// configuration, outage, version mismatch, malformed receipt, subject drift,
    /// authoritative policy/producer/grant-issuer mismatch, stale or time-sliced
    /// freshness window (`[expected_window_start_tick, current_tick]`), expired
    /// exception grant, replay mismatch, or negative eligibility.
    pub fn evaluate_enforced(
        config: &EnforcementProfileConfig,
        expected_subject: &Subject,
        authoritative: &AuthoritativeEnforcementContext,
        raw_input_bytes: &[u8],
        raw_receipt_bytes_or_outage: Option<&[u8]>,
    ) -> EnforcedDecision {
        if let Err(decision) = validate_profile_config(config) {
            return decision;
        }

        let Some(raw_receipt_bytes) = raw_receipt_bytes_or_outage else {
            return refused(
                RefusalCode::AxioUnavailable,
                None,
                "Axio evaluator or receipt artifact is unavailable; failing closed",
            );
        };

        let receipt = match parse_and_check_receipt_version(raw_receipt_bytes) {
            Ok(receipt) => receipt,
            Err(decision) => return decision,
        };

        let input = match parse_and_validate_input(raw_input_bytes) {
            Ok(input) => input,
            Err(InputError::UnsupportedSchema { .. }) => {
                return refused(
                    RefusalCode::UnsupportedVersion,
                    None,
                    "input bundle schema version is unsupported",
                );
            }
            Err(_) => {
                return refused(
                    RefusalCode::ReplayVerificationFailed,
                    None,
                    "input bundle failed strict validation during replay",
                );
            }
        };

        if input.policy.semantics != EVALUATOR_SEMANTICS && input.policy.semantics != "baseline" {
            return refused(
                RefusalCode::UnsupportedVersion,
                None,
                "policy evaluator semantics version is unsupported",
            );
        }

        if input.subject != *expected_subject || receipt.subject_id != expected_subject.id {
            return refused(
                RefusalCode::SubjectMismatch,
                None,
                "receipt or input subject does not match expected execution subject",
            );
        }

        let report = match verify_receipt(raw_input_bytes, raw_receipt_bytes) {
            Ok(report) if report.verified => report,
            Ok(_) | Err(_) => {
                return refused(
                    RefusalCode::ReplayVerificationFailed,
                    None,
                    "deterministic replay failed to reproduce canonical receipt bytes",
                );
            }
        };

        if let Err(decision) = verify_authoritative_binding(&receipt, &input, authoritative) {
            return decision;
        }

        if let Err(decision) =
            verify_freshness_at_tick(&receipt, &input, authoritative, &report.actual_digest)
        {
            return decision;
        }

        if !receipt.effective_eligibility {
            return refused(
                RefusalCode::Ineligible,
                Some(report.actual_digest),
                "verified receipt establishes negative effective eligibility",
            );
        }

        EnforcedDecision {
            verdict: EnforcedVerdict::Eligible,
            authorizes_merge: false,
            fallback_to_legacy: false,
            check_status: ProviderCheckStatus::Success,
            receipt_digest: Some(report.actual_digest),
            reason: format!(
                "verified fresh eligibility under profile {}",
                config.profile_id
            ),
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

fn event_precedence_key(event: &ProviderEvent) -> (i64, i64, bool) {
    let is_invalidation = matches!(event.kind, ProviderEventKind::Invalidated { .. });
    (event.attempt, event.logical_tick, is_invalidation)
}

fn collect_missed_sequences(sequences: &BTreeSet<u64>) -> (Vec<u64>, bool) {
    let mut missed = Vec::new();
    let mut has_gap = false;
    let mut previous: Option<u64> = None;

    for &seq in sequences {
        if let Some(prev) = previous {
            let mut cursor = prev.checked_add(1);
            while let Some(expected) = cursor {
                if expected >= seq {
                    break;
                }
                has_gap = true;
                if missed.len() < MAX_RECORDED_MISSED_SEQUENCES {
                    missed.push(expected);
                } else {
                    break;
                }
                cursor = expected.checked_add(1);
            }
        }
        previous = Some(seq);
    }

    (missed, has_gap)
}

/// Reconcile provider events with deduplication, attempt/tick supersession,
/// and missed-event gap detection.
///
/// Precedence is strictly permutation-invariant: higher `attempt` supersedes lower
/// `attempt`, higher `logical_tick` supersedes lower `logical_tick`, and on equal
/// `(attempt, logical_tick)` an [`ProviderEventKind::Invalidated`] event always
/// supersedes [`ProviderEventKind::EligibilityEstablished`]. Any missed sequence
/// gap or empty event stream fails closed with `eligibility_valid = false` and
/// `requires_full_reconciliation = true`.
pub fn reconcile_events(events: &[ProviderEvent]) -> ReconciledState {
    let mut seen_by_id: BTreeMap<&str, &ProviderEvent> = BTreeMap::new();
    let mut has_conflicting_duplicate_id = false;
    let mut seen_subjects: BTreeSet<&str> = BTreeSet::new();
    let mut duplicate_event_ids = Vec::new();
    let mut sequences: BTreeSet<u64> = BTreeSet::new();
    let mut unique_count = 0usize;
    let mut has_negative_attempt = false;
    let mut winning: Option<&ProviderEvent> = None;

    for event in events {
        if let Some(&previous) = seen_by_id.get(event.event_id.as_str()) {
            duplicate_event_ids.push(event.event_id.clone());
            if previous != event {
                has_conflicting_duplicate_id = true;
            }
            continue;
        }
        seen_by_id.insert(event.event_id.as_str(), event);
        unique_count = unique_count.saturating_add(1);
        sequences.insert(event.sequence);
        seen_subjects.insert(event.subject_id.as_str());
        if event.attempt < 0 {
            has_negative_attempt = true;
        }

        let should_replace = winning
            .is_none_or(|current| event_precedence_key(event) > event_precedence_key(current));
        if should_replace {
            winning = Some(event);
        }
    }

    let (missed_sequences, has_gap) = collect_missed_sequences(&sequences);
    let mixed_subjects = seen_subjects.len() > 1;
    let requires_full_reconciliation = unique_count == 0
        || has_gap
        || mixed_subjects
        || has_negative_attempt
        || has_conflicting_duplicate_id;
    let invalidated = !has_conflicting_duplicate_id
        && winning.is_some_and(|ev| matches!(ev.kind, ProviderEventKind::Invalidated { .. }));
    let eligibility_valid = !requires_full_reconciliation && !invalidated && winning.is_some();
    let clear_diagnostics = mixed_subjects || has_conflicting_duplicate_id;

    ReconciledState {
        subject_id: if clear_diagnostics {
            None
        } else {
            winning.map(|ev| ev.subject_id.clone())
        },
        current_attempt: if clear_diagnostics {
            None
        } else {
            winning.map(|ev| ev.attempt)
        },
        latest_tick: if has_conflicting_duplicate_id {
            None
        } else {
            winning.map(|ev| ev.logical_tick)
        },
        eligibility_valid,
        invalidated,
        duplicate_event_ids,
        missed_sequences,
        requires_full_reconciliation,
        applied_event_count: unique_count,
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
    current_mode: GateMode,
    authorization: Option<&RollbackAuthorization>,
) -> Result<RollbackAuditRecord, RollbackError> {
    let Some(auth) = authorization else {
        return Err(RollbackError::MissingAuthorization);
    };
    if current_mode != GateMode::Enforced {
        return Err(RollbackError::NotInEnforcedMode { current_mode });
    }
    if auth.authorizer.trim().is_empty() {
        return Err(RollbackError::EmptyField {
            field: "authorizer",
        });
    }
    if auth.authorization_ref.trim().is_empty() {
        return Err(RollbackError::EmptyField {
            field: "authorization_ref",
        });
    }
    if auth.reason.trim().is_empty() {
        return Err(RollbackError::EmptyField { field: "reason" });
    }
    if !auth.preserve_native_protections {
        return Err(RollbackError::NativeProtectionsMustBePreserved);
    }

    Ok(RollbackAuditRecord {
        previous_mode: GateMode::Enforced,
        new_mode: GateMode::Shadow,
        authorizer: auth.authorizer.clone(),
        authorization_ref: auth.authorization_ref.clone(),
        reason: auth.reason.clone(),
        authorized_tick: auth.authorized_tick,
        native_protections_preserved: true,
        silent_fallback: false,
    })
}
