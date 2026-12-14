//! Offline Taskalisk observation bundle adapter and shadow-mode comparison consumer.
//!
//! This module owns typed representations of captured Taskalisk `gate`/`admit`
//! observation snapshots, deterministic normalization into [`axio_core::MergeInput`]
//! bundles, and shadow-mode comparison between legacy Taskalisk admission outcomes
//! and Axio evaluation results.
//!
//! # Architectural invariants
//!
//! - **No legacy boolean collapse:** [`normalize_taskalisk_snapshot`] translates raw
//!   Taskalisk observations (checks, review receipts with exact commit SHA, scope,
//!   and open-finding counts, and review-thread summaries) into [`Observation`]
//!   entries rather than forwarding a legacy boolean conclusion.
//! - **Fail-closed completeness:** Any incomplete capture (`collection_complete == false`),
//!   head movement (`head_now_sha != head_sha`), or per-item incompleteness emits
//!   [`CollectionState::Incomplete`] and never becomes `"complete"`.
//! - **Shadow isolation:** [`ShadowConsumer::compare`] ALWAYS sets
//!   `authoritative_eligible == legacy.eligible` and `authorizes_merge == false`
//!   across every branch (agreement, disagreement, outage, evaluation error, and
//!   malformed receipt bytes).

#![deny(clippy::arithmetic_side_effects)]

use crate::github::AdapterError;
use axio_core::{
    CollectionState, EVALUATOR_SEMANTICS, EvaluationContext, EvaluationError, EvaluationOutcome,
    ExceptionGrant, INPUT_SCHEMA, MAX_INPUT_BYTES, MAX_OBSERVATIONS, MERGE_PROFILE, MergeInput,
    MergeReceipt, Observation, OptionalField, Policy, RECEIPT_SCHEMA, RESULT_KIND_RECEIPT, Subject,
    VerificationError, evaluate, parse_and_validate_input, verify_receipt,
};
use serde::{Deserialize, Serialize};

/// Kind of check reported for a pull request head commit in Taskalisk `gate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskaliskCheckKind {
    /// A GitHub check run published by an app.
    CheckRun,
    /// A GitHub commit status context.
    Status,
}

/// Check state reported by Taskalisk `gate` (`CheckState` in `issue-dag-gh`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskaliskCheckState {
    /// Completed with success, neutral, or skipped.
    Passed,
    /// Queued, in progress, waiting, pending, expected, or `ACTION_REQUIRED`.
    Pending,
    /// Completed with failure, error, cancelled, or timed out.
    Failed,
}

/// Captured run of a head-commit check observed by Taskalisk `gate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskaliskHeadCheck {
    /// Stable check run or status identifier.
    pub id: String,
    /// Check run name or status context.
    pub name: String,
    /// Check run or commit status kind.
    pub kind: TaskaliskCheckKind,
    /// Observed check state.
    pub state: TaskaliskCheckState,
    /// Producer identifier (app slug or app identity).
    pub producer: String,
    /// Head commit SHA observed by this check.
    pub head_sha: String,
    /// Integration candidate commit SHA observed by this check.
    pub integration_sha: String,
    /// Non-negative attempt number.
    pub attempt: i64,
    /// Logical tick when this check was observed or completed.
    pub observed_tick: i64,
    /// Whether the base branch ruleset or branch protection requires this check.
    pub required: bool,
    /// Whether check pagination/capture was complete for this check source.
    pub complete: bool,
}

/// Review receipt scope declared in `taskalisk.review_receipt` (`1.1.0` vs `1.0.0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskaliskReviewScope {
    /// Review covered the complete candidate head (`1.1.0` scope `"full"`).
    Full,
    /// Review covered only a delta since an earlier review (`1.1.0` scope `"delta"`).
    Delta,
    /// Receipt declared no scope (`1.0.0` receipt).
    Undeclared,
}

/// Captured Taskalisk review receipt observation bound to an exact commit SHA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskaliskReviewReceipt {
    /// Stable comment or receipt identifier.
    pub id: String,
    /// Login of the reviewer who authored the receipt.
    pub reviewer: String,
    /// Exact head commit SHA recorded inside the receipt.
    pub head_sha: String,
    /// Receipt decision (`READY`, `CHANGES_REQUIRED`, `INVESTIGATION_REQUIRED`, `BLOCKED`, `REFERRAL`).
    pub decision: String,
    /// Declared review scope.
    pub scope: TaskaliskReviewScope,
    /// Number of open findings reported (`Some(0)` required for full admission in `1.1.0`).
    pub open_findings: Option<u64>,
    /// Logical tick when the receipt comment was posted.
    pub submitted_tick: i64,
    /// Non-negative attempt number.
    pub attempt: i64,
    /// Whether review comment capture was complete and settled (no later unreadable trusted receipt).
    pub complete: bool,
}

/// Captured review-thread and open-review-request summary from Taskalisk `gate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskaliskThreadSummary {
    /// Number of unresolved review threads observed.
    pub unresolved_count: u64,
    /// Number of open review requests observed.
    pub open_review_requests: u64,
    /// Logical tick when thread and request counts were observed.
    pub observed_tick: i64,
    /// Producer identifier recording the thread summary.
    pub producer: String,
    /// Whether thread list capture was complete.
    pub complete: bool,
}

/// Captured offline Taskalisk `gate`/`admit` observation snapshot for one pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskaliskObservationSnapshot {
    /// Repository slug (`owner/repo`).
    pub repository: String,
    /// Pull request number (`>= 1`).
    pub pull_request: i64,
    /// Target branch or ref name (`baseRefName`).
    pub base_ref: String,
    /// Base commit SHA at capture time.
    pub base_sha: String,
    /// Head commit SHA read at the start of `gate`/`admit`.
    pub head_sha: String,
    /// Head commit SHA re-read at the end of `gate`/`admit` to detect head movement.
    pub head_now_sha: String,
    /// Integration candidate commit SHA at capture time.
    pub integration_sha: String,
    /// Whether the head resides in another repository (e.g., a fork); untrusted CI when true.
    pub cross_repository: bool,
    /// Whether all bounded Taskalisk reads completed without truncation or list-limit abort.
    pub collection_complete: bool,
    /// Logical tick when this snapshot was captured.
    pub captured_tick: i64,
    /// Observed head-commit checks.
    pub checks: Vec<TaskaliskHeadCheck>,
    /// Observed review receipts.
    pub review_receipts: Vec<TaskaliskReviewReceipt>,
    /// Observed review-thread and review-request summary.
    pub threads: TaskaliskThreadSummary,
}

/// Adapter facade translating [`TaskaliskObservationSnapshot`] into [`MergeInput`].
#[derive(Debug, Clone, Copy, Default)]
pub struct TaskaliskObservationAdapter;

impl TaskaliskObservationAdapter {
    /// Translate a Taskalisk observation snapshot into a conforming [`MergeInput`].
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError`] if required fields are empty, numeric bounds are
    /// invalid, or observation limits are exceeded.
    pub fn normalize(
        &self,
        snapshot: &TaskaliskObservationSnapshot,
        policy: Policy,
        context: EvaluationContext,
        grant: Option<ExceptionGrant>,
    ) -> Result<MergeInput, AdapterError> {
        normalize_taskalisk_snapshot(snapshot, policy, context, grant)
    }
}

use std::collections::BTreeMap;

/// Subject coordinates captured alongside a legacy Taskalisk admission outcome.
///
/// Any missing or empty coordinate prevents exact subject binding and classifies
/// the comparison as [`ShadowComparisonClass::IncompleteOrIncomparable`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacySubjectCoordinates {
    /// Repository slug (`owner/repo`), if captured.
    pub repository: Option<String>,
    /// Pull request number (`>= 1`), if captured.
    pub pull_request: Option<i64>,
    /// Target branch or ref name (`baseRefName`), if captured.
    pub target: Option<String>,
    /// Base commit SHA at capture time, if captured.
    pub base_sha: Option<String>,
    /// Candidate head commit SHA, if captured.
    pub head_sha: Option<String>,
    /// Integration candidate commit SHA at capture time, if captured.
    pub integration_sha: Option<String>,
}

/// Expected authoritative policy and trust context for a shadow comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShadowComparisonExpectations {
    /// Expected authoritative policy identifier.
    pub expected_policy_id: String,
    /// Expected canonical SHA-256 hex digest of the authoritative policy.
    pub expected_policy_digest: String,
    /// Expected authoritative obligation-scoped trusted producers map.
    pub expected_trusted_producers: BTreeMap<String, Vec<String>>,
}

/// Legacy Taskalisk `admit` outcome captured for shadow comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyAdmissionOutcome {
    /// Pull request reference (`owner/repo#N`).
    pub pull_request: String,
    /// Expected candidate head commit SHA.
    pub expected_head: String,
    /// Exact subject coordinates captured for this legacy admission decision.
    pub subject: LegacySubjectCoordinates,
    /// Whether the shared observation collection completed without truncation or head movement.
    pub collection_complete: bool,
    /// Legacy admission decision (`admitted` field of `taskalisk.merge_admission`).
    pub eligible: bool,
    /// Legacy refusal codes (`refusals` array of `taskalisk.merge_admission`).
    pub refusals: Vec<String>,
}

/// Outcome returned by a shadow-mode Axio invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShadowAxioResult {
    /// Raw canonical receipt bytes emitted by Axio.
    ReceiptBytes(Vec<u8>),
    /// Structured normative evaluation error emitted by Axio.
    EvaluationError(EvaluationError),
    /// Axio was unavailable, timed out, or could not be invoked.
    Unavailable {
        /// Diagnostic reason describing the outage.
        reason: String,
    },
}

/// Classification of a shadow comparison between legacy Taskalisk admission and Axio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadowComparisonClass {
    /// Legacy admission and verified Axio receipt are comparable and agree on eligibility.
    ComparableAgreement,
    /// Legacy admission and verified Axio receipt are comparable and disagree on eligibility.
    ComparableDisagreement {
        /// Legacy admission eligibility.
        legacy_eligible: bool,
        /// Axio effective eligibility.
        axio_eligible: bool,
    },
    /// Evaluated policy identifier or canonical policy digest differs from expected policy.
    PolicyDifference,
    /// Legacy admission and Axio receipt/input refer to different exact subject coordinates.
    SubjectMismatch,
    /// Collection was incomplete, subject coordinates were missing, evidence was unshared,
    /// or trust context did not match the expected authoritative trust context.
    IncompleteOrIncomparable,
    /// Axio returned a structured [`EvaluationError`].
    EvaluationError,
    /// Axio returned bytes that did not parse or replay as a valid normative v1 receipt.
    MalformedReceipt,
    /// Axio was unavailable during shadow evaluation.
    Unavailable,
}

/// Structured audit record emitted by [`ShadowConsumer::compare`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShadowComparisonRecord {
    /// Pull request reference (`owner/repo#N`).
    pub pull_request: String,
    /// Expected candidate head commit SHA.
    pub expected_head: String,
    /// Authoritative eligibility decision (always equals `legacy_eligible` in shadow mode).
    pub authoritative_eligible: bool,
    /// Whether this record authorizes a merge (always `false`).
    pub authorizes_merge: bool,
    /// Legacy Taskalisk admission eligibility.
    pub legacy_eligible: bool,
    /// Legacy Taskalisk refusal codes.
    pub legacy_refusals: Vec<String>,
    /// Axio effective eligibility when a valid v1 receipt was decoded.
    pub axio_eligible: Option<bool>,
    /// Axio ordinary eligibility when a valid v1 receipt was decoded.
    pub axio_ordinary_eligible: Option<bool>,
    /// Subject identifier from the decoded Axio receipt, if available.
    pub axio_subject_id: Option<String>,
    /// Policy identifier from the decoded Axio receipt, if available.
    pub axio_policy_id: Option<String>,
    /// Canonical policy digest from the decoded Axio receipt, if available.
    pub axio_policy_digest: Option<String>,
    /// Canonical evidence manifest digest from the decoded Axio receipt, if available.
    pub axio_evidence_manifest_digest: Option<String>,
    /// Comparison classification.
    pub classification: ShadowComparisonClass,
    /// Optional diagnostic detail for non-comparable or failure classifications.
    pub detail: Option<String>,
}

/// Aggregate shadow-mode audit summary preserving all 8 classification categories
/// and separate denominators for comparable, non-comparable, and operational outcomes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShadowAuditSummary {
    /// Total number of comparison records summarized.
    pub total_records: usize,
    /// Denominator of comparable records (`comparable_agreement + comparable_disagreement`).
    pub comparable_denominator: usize,
    /// Count of non-comparable records (`policy_difference + subject_mismatch + incomplete_or_incomparable`).
    pub non_comparable_count: usize,
    /// Count of operational failure records (`evaluation_error + malformed_receipt + unavailable`).
    pub operational_failure_count: usize,
    /// Comparable records where legacy and Axio agreed on eligibility.
    pub comparable_agreement: usize,
    /// Comparable records where legacy and Axio disagreed on eligibility.
    pub comparable_disagreement: usize,
    /// Comparable disagreements where legacy admitted (`true`) and Axio refused (`false`).
    pub legacy_eligible_axio_ineligible: usize,
    /// Comparable disagreements where legacy refused (`false`) and Axio admitted (`true`).
    pub legacy_ineligible_axio_eligible: usize,
    /// Records excluded due to policy ID or policy digest mismatch.
    pub policy_difference: usize,
    /// Records excluded due to exact subject coordinate mismatch.
    pub subject_mismatch: usize,
    /// Records excluded due to incomplete collection, missing coordinates, unshared evidence, or trust-context mismatch.
    pub incomplete_or_incomparable: usize,
    /// Records where Axio returned a structured evaluation error.
    pub evaluation_error: usize,
    /// Records where Axio returned malformed or non-reproducible receipt bytes.
    pub malformed_receipt: usize,
    /// Records where Axio was unavailable.
    pub unavailable: usize,
}

impl ShadowAuditSummary {
    /// Aggregate comparison records into an 8-category audit summary with separate denominators.
    pub fn from_records(records: &[ShadowComparisonRecord]) -> Self {
        let mut summary = Self {
            total_records: records.len(),
            ..Self::default()
        };

        for record in records {
            match record.classification {
                ShadowComparisonClass::ComparableAgreement => {
                    summary.comparable_agreement = summary.comparable_agreement.saturating_add(1);
                    summary.comparable_denominator =
                        summary.comparable_denominator.saturating_add(1);
                }
                ShadowComparisonClass::ComparableDisagreement {
                    legacy_eligible,
                    axio_eligible,
                } => {
                    summary.comparable_disagreement =
                        summary.comparable_disagreement.saturating_add(1);
                    summary.comparable_denominator =
                        summary.comparable_denominator.saturating_add(1);
                    if legacy_eligible && !axio_eligible {
                        summary.legacy_eligible_axio_ineligible =
                            summary.legacy_eligible_axio_ineligible.saturating_add(1);
                    } else if !legacy_eligible && axio_eligible {
                        summary.legacy_ineligible_axio_eligible =
                            summary.legacy_ineligible_axio_eligible.saturating_add(1);
                    }
                }
                ShadowComparisonClass::PolicyDifference => {
                    summary.policy_difference = summary.policy_difference.saturating_add(1);
                    summary.non_comparable_count = summary.non_comparable_count.saturating_add(1);
                }
                ShadowComparisonClass::SubjectMismatch => {
                    summary.subject_mismatch = summary.subject_mismatch.saturating_add(1);
                    summary.non_comparable_count = summary.non_comparable_count.saturating_add(1);
                }
                ShadowComparisonClass::IncompleteOrIncomparable => {
                    summary.incomplete_or_incomparable =
                        summary.incomplete_or_incomparable.saturating_add(1);
                    summary.non_comparable_count = summary.non_comparable_count.saturating_add(1);
                }
                ShadowComparisonClass::EvaluationError => {
                    summary.evaluation_error = summary.evaluation_error.saturating_add(1);
                    summary.operational_failure_count =
                        summary.operational_failure_count.saturating_add(1);
                }
                ShadowComparisonClass::MalformedReceipt => {
                    summary.malformed_receipt = summary.malformed_receipt.saturating_add(1);
                    summary.operational_failure_count =
                        summary.operational_failure_count.saturating_add(1);
                }
                ShadowComparisonClass::Unavailable => {
                    summary.unavailable = summary.unavailable.saturating_add(1);
                    summary.operational_failure_count =
                        summary.operational_failure_count.saturating_add(1);
                }
            }
        }

        summary
    }
}

/// Shadow-mode comparison consumer preserving legacy admission authority.
#[derive(Debug, Clone, Copy, Default)]
pub struct ShadowConsumer;

struct CompleteLegacySubject<'a> {
    repository: &'a str,
    pull_request: i64,
    target: &'a str,
    base_sha: &'a str,
    head_sha: &'a str,
    integration_sha: &'a str,
}

fn require_present_coord<'a>(
    value: Option<&'a str>,
    field: &'static str,
) -> Result<&'a str, String> {
    match value {
        Some(v) if !v.trim().is_empty() => Ok(v),
        _ => Err(format!(
            "missing required legacy subject coordinate '{field}'"
        )),
    }
}

fn extract_complete_legacy_subject(
    legacy: &LegacyAdmissionOutcome,
) -> Result<CompleteLegacySubject<'_>, String> {
    if legacy.expected_head.trim().is_empty() {
        return Err("missing required legacy expected_head coordinate".to_owned());
    }
    let repository = require_present_coord(legacy.subject.repository.as_deref(), "repository")?;
    let pull_request = match legacy.subject.pull_request {
        Some(pr) if pr >= 1 => pr,
        _ => {
            return Err("missing or invalid legacy subject coordinate 'pull_request'".to_owned());
        }
    };
    let target = require_present_coord(legacy.subject.target.as_deref(), "target")?;
    let base_sha = require_present_coord(legacy.subject.base_sha.as_deref(), "base_sha")?;
    let head_sha = require_present_coord(legacy.subject.head_sha.as_deref(), "head_sha")?;
    let integration_sha =
        require_present_coord(legacy.subject.integration_sha.as_deref(), "integration_sha")?;
    Ok(CompleteLegacySubject {
        repository,
        pull_request,
        target,
        base_sha,
        head_sha,
        integration_sha,
    })
}

fn check_exact_subject_binding(
    legacy: &LegacyAdmissionOutcome,
    coords: &CompleteLegacySubject<'_>,
    input: &MergeInput,
    receipt: &MergeReceipt,
) -> Result<(), String> {
    let expected_pr_ref = format!("{}#{}", coords.repository, coords.pull_request);
    if legacy.pull_request != expected_pr_ref {
        return Err(format!(
            "legacy pull_request '{}' does not match subject coordinates '{}'",
            legacy.pull_request, expected_pr_ref
        ));
    }
    if legacy.expected_head != coords.head_sha {
        return Err(format!(
            "legacy expected_head '{}' does not match subject head_sha '{}'",
            legacy.expected_head, coords.head_sha
        ));
    }
    if input.subject.repository != coords.repository
        || input.subject.pull_request != coords.pull_request
        || input.subject.target != coords.target
        || input.subject.base != coords.base_sha
        || input.subject.head != coords.head_sha
        || input.subject.integration != coords.integration_sha
    {
        return Err(format!(
            "input subject ({}#{} target={} base={} head={} integration={}) does not match legacy subject ({}#{} target={} base={} head={} integration={})",
            input.subject.repository,
            input.subject.pull_request,
            input.subject.target,
            input.subject.base,
            input.subject.head,
            input.subject.integration,
            coords.repository,
            coords.pull_request,
            coords.target,
            coords.base_sha,
            coords.head_sha,
            coords.integration_sha,
        ));
    }
    if receipt.subject_id != input.subject.id {
        return Err(format!(
            "receipt subject_id '{}' does not match input subject id '{}'",
            receipt.subject_id, input.subject.id
        ));
    }
    Ok(())
}

fn check_policy_binding(
    expectations: &ShadowComparisonExpectations,
    input: &MergeInput,
    receipt: &MergeReceipt,
) -> Result<(), String> {
    if expectations.expected_policy_id.trim().is_empty()
        || expectations.expected_policy_digest.trim().is_empty()
    {
        return Err(
            "expected authoritative policy_id and policy_digest must be non-empty".to_owned(),
        );
    }
    if receipt.policy_id != expectations.expected_policy_id
        || input.policy.id != expectations.expected_policy_id
    {
        return Err(format!(
            "evaluated policy_id '{}' (input '{}') does not match expected policy_id '{}'",
            receipt.policy_id, input.policy.id, expectations.expected_policy_id
        ));
    }
    if receipt.policy_digest != expectations.expected_policy_digest {
        return Err(format!(
            "evaluated policy_digest '{}' does not match expected policy_digest '{}'",
            receipt.policy_digest, expectations.expected_policy_digest
        ));
    }
    Ok(())
}

fn check_trust_and_completeness(
    legacy: &LegacyAdmissionOutcome,
    expectations: &ShadowComparisonExpectations,
    input: &MergeInput,
) -> Result<(), String> {
    if input.context.trusted_producers != expectations.expected_trusted_producers {
        return Err(
            "input trusted_producers do not match expected authoritative trust context".to_owned(),
        );
    }
    if !legacy.collection_complete {
        return Err("legacy observation collection was incomplete".to_owned());
    }
    if input
        .observations
        .iter()
        .any(|obs| obs.collection != CollectionState::Complete)
    {
        return Err("shared input bundle contains incomplete observation collection".to_owned());
    }
    Ok(())
}

fn decode_normative_receipt(bytes: &[u8]) -> Result<MergeReceipt, String> {
    if bytes.is_empty() {
        return Err("empty receipt payload".to_owned());
    }
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(format!(
            "receipt payload length {} exceeds maximum {} bytes",
            bytes.len(),
            MAX_INPUT_BYTES
        ));
    }
    let receipt: MergeReceipt = serde_json::from_slice(bytes)
        .map_err(|err| format!("receipt JSON decode failed: {err}"))?;
    if receipt.schema != RECEIPT_SCHEMA
        || receipt.profile != MERGE_PROFILE
        || receipt.evaluator_semantics != EVALUATOR_SEMANTICS
        || receipt.result_kind != RESULT_KIND_RECEIPT
    {
        return Err("receipt envelope does not match normative v1 contract".to_owned());
    }
    Ok(receipt)
}

fn classify_verified_receipt(
    legacy: &LegacyAdmissionOutcome,
    expectations: &ShadowComparisonExpectations,
    raw_input_bytes: &[u8],
    raw_receipt_bytes: &[u8],
    receipt: &MergeReceipt,
) -> (ShadowComparisonClass, Option<String>) {
    let input = match parse_and_validate_input(raw_input_bytes) {
        Ok(input) => input,
        Err(err) => {
            return (
                ShadowComparisonClass::IncompleteOrIncomparable,
                Some(format!("shared input bundle failed validation: {err}")),
            );
        }
    };

    let replay_result = verify_receipt(raw_input_bytes, raw_receipt_bytes);
    if let Err(VerificationError::InvalidReceipt { message }) = &replay_result {
        return (
            ShadowComparisonClass::MalformedReceipt,
            Some(message.clone()),
        );
    }

    let coords = match extract_complete_legacy_subject(legacy) {
        Ok(coords) => coords,
        Err(detail) => {
            return (
                ShadowComparisonClass::IncompleteOrIncomparable,
                Some(detail),
            );
        }
    };

    if let Err(detail) = check_exact_subject_binding(legacy, &coords, &input, receipt) {
        return (ShadowComparisonClass::SubjectMismatch, Some(detail));
    }

    if let Err(detail) = check_policy_binding(expectations, &input, receipt) {
        return (ShadowComparisonClass::PolicyDifference, Some(detail));
    }

    if let Err(detail) = check_trust_and_completeness(legacy, expectations, &input) {
        return (
            ShadowComparisonClass::IncompleteOrIncomparable,
            Some(detail),
        );
    }

    match replay_result {
        Ok(report) if report.verified => {
            let class = if receipt.effective_eligibility == legacy.eligible {
                ShadowComparisonClass::ComparableAgreement
            } else {
                ShadowComparisonClass::ComparableDisagreement {
                    legacy_eligible: legacy.eligible,
                    axio_eligible: receipt.effective_eligibility,
                }
            };
            (class, None)
        }
        Ok(report) => {
            let evidence_manifest_differs = match evaluate(&input) {
                EvaluationOutcome::Receipt(replayed) => {
                    replayed.evidence_manifest_digest != receipt.evidence_manifest_digest
                }
                EvaluationOutcome::Error(_) => false,
            };
            if evidence_manifest_differs {
                (
                    ShadowComparisonClass::IncompleteOrIncomparable,
                    Some(
                        "receipt evidence_manifest_digest does not match shared captured input bundle"
                            .to_owned(),
                    ),
                )
            } else {
                (
                    ShadowComparisonClass::MalformedReceipt,
                    Some(report.mismatch_reason.unwrap_or_else(|| {
                        "offline receipt replay verification failed".to_owned()
                    })),
                )
            }
        }
        Err(err) => (
            ShadowComparisonClass::IncompleteOrIncomparable,
            Some(format!("offline receipt replay failed: {err}")),
        ),
    }
}

impl ShadowConsumer {
    /// Compare a legacy Taskalisk admission outcome against a shadow Axio result.
    ///
    /// Never counts a comparison toward [`ShadowComparisonClass::ComparableAgreement`]
    /// unless exact subject binding (`repository`, `pull_request`, `target`, `base`,
    /// `head`, `integration`), shared captured evidence (`evidence_manifest_digest`),
    /// authoritative policy ID and canonical `policy_digest`, authoritative trust
    /// context (`trusted_producers`), complete collection, and byte-for-byte offline
    /// replay (`axio_core::verify_receipt`) all succeed.
    ///
    /// Invariant: the returned [`ShadowComparisonRecord`] ALWAYS satisfies
    /// `record.authoritative_eligible == legacy.eligible` and
    /// `record.authorizes_merge == false` regardless of whether Axio agrees,
    /// disagrees, errors, returns malformed bytes, or is unavailable.
    pub fn compare(
        legacy: &LegacyAdmissionOutcome,
        expectations: &ShadowComparisonExpectations,
        raw_input_bytes: &[u8],
        axio_result: ShadowAxioResult,
    ) -> ShadowComparisonRecord {
        let (
            classification,
            axio_eligible,
            axio_ordinary_eligible,
            axio_subject_id,
            axio_policy_id,
            axio_policy_digest,
            axio_evidence_manifest_digest,
            detail,
        ) = match axio_result {
            ShadowAxioResult::Unavailable { reason } => (
                ShadowComparisonClass::Unavailable,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(reason),
            ),
            ShadowAxioResult::EvaluationError(err) => (
                ShadowComparisonClass::EvaluationError,
                None,
                None,
                err.subject_id,
                err.policy_id,
                None,
                None,
                Some(format!("{}: {}", err.error_category, err.reason)),
            ),
            ShadowAxioResult::ReceiptBytes(bytes) => match decode_normative_receipt(&bytes) {
                Ok(receipt) => {
                    let (classification, detail) = classify_verified_receipt(
                        legacy,
                        expectations,
                        raw_input_bytes,
                        &bytes,
                        &receipt,
                    );
                    (
                        classification,
                        Some(receipt.effective_eligibility),
                        Some(receipt.ordinary_eligibility),
                        Some(receipt.subject_id),
                        Some(receipt.policy_id),
                        Some(receipt.policy_digest),
                        Some(receipt.evidence_manifest_digest),
                        detail,
                    )
                }
                Err(err_msg) => (
                    ShadowComparisonClass::MalformedReceipt,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    Some(err_msg),
                ),
            },
        };

        ShadowComparisonRecord {
            pull_request: legacy.pull_request.clone(),
            expected_head: legacy.expected_head.clone(),
            authoritative_eligible: legacy.eligible,
            authorizes_merge: false,
            legacy_eligible: legacy.eligible,
            legacy_refusals: legacy.refusals.clone(),
            axio_eligible,
            axio_ordinary_eligible,
            axio_subject_id,
            axio_policy_id,
            axio_policy_digest,
            axio_evidence_manifest_digest,
            classification,
            detail,
        }
    }
}

/// Compute the deterministic Axio subject identifier for a Taskalisk observation snapshot.
pub fn taskalisk_subject_id(snapshot: &TaskaliskObservationSnapshot) -> String {
    format!(
        "taskalisk:{}#{}@{}:{}",
        snapshot.repository, snapshot.pull_request, snapshot.head_sha, snapshot.integration_sha
    )
}

/// Decode a [`TaskaliskObservationSnapshot`] from UTF-8 JSON bytes without network or filesystem I/O.
///
/// # Errors
///
/// Returns [`AdapterError::SnapshotDecode`] if `bytes` exceeds [`MAX_INPUT_BYTES`]
/// or is not valid JSON matching [`TaskaliskObservationSnapshot`].
pub fn parse_taskalisk_snapshot(
    bytes: &[u8],
) -> Result<TaskaliskObservationSnapshot, AdapterError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(AdapterError::SnapshotDecode {
            message: format!(
                "snapshot length {} exceeds maximum {} bytes",
                bytes.len(),
                MAX_INPUT_BYTES
            ),
        });
    }
    serde_json::from_slice(bytes).map_err(|err| AdapterError::SnapshotDecode {
        message: err.to_string(),
    })
}

fn require_non_empty(value: &str, field: &'static str) -> Result<(), AdapterError> {
    if value.is_empty() {
        return Err(AdapterError::EmptyField { field });
    }
    Ok(())
}

fn validate_snapshot_header(snapshot: &TaskaliskObservationSnapshot) -> Result<(), AdapterError> {
    require_non_empty(&snapshot.repository, "repository")?;
    if snapshot.pull_request < 1 {
        return Err(AdapterError::InvalidPullRequestNumber {
            number: snapshot.pull_request,
        });
    }
    require_non_empty(&snapshot.base_ref, "base_ref")?;
    require_non_empty(&snapshot.base_sha, "base_sha")?;
    require_non_empty(&snapshot.head_sha, "head_sha")?;
    require_non_empty(&snapshot.head_now_sha, "head_now_sha")?;
    require_non_empty(&snapshot.integration_sha, "integration_sha")?;
    Ok(())
}

fn effective_collection(base_complete: bool, item_complete: bool) -> CollectionState {
    if base_complete && item_complete {
        CollectionState::Complete
    } else {
        CollectionState::Incomplete
    }
}

fn normalize_checks(
    snapshot: &TaskaliskObservationSnapshot,
    base_complete: bool,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    let mut max_attempt_by_name: std::collections::BTreeMap<&str, i64> =
        std::collections::BTreeMap::new();
    for check in &snapshot.checks {
        require_non_empty(&check.id, "checks.id")?;
        require_non_empty(&check.name, "checks.name")?;
        require_non_empty(&check.producer, "checks.producer")?;
        require_non_empty(&check.head_sha, "checks.head_sha")?;
        require_non_empty(&check.integration_sha, "checks.integration_sha")?;
        if check.attempt < 0 {
            return Err(AdapterError::InvalidAttempt {
                check_run_id: check.id.clone(),
                run_attempt: check.attempt,
            });
        }
        max_attempt_by_name
            .entry(check.name.as_str())
            .and_modify(|max_att| {
                if check.attempt > *max_att {
                    *max_att = check.attempt;
                }
            })
            .or_insert(check.attempt);
    }

    let multi_check = max_attempt_by_name.len() > 1;
    let latest_checks: Vec<&_> = snapshot
        .checks
        .iter()
        .filter(|check| {
            max_attempt_by_name
                .get(check.name.as_str())
                .is_some_and(|&max_att| check.attempt == max_att)
        })
        .collect();
    let all_latest_complete = latest_checks.iter().all(|check| check.complete);

    for check in latest_checks {
        let producer = if snapshot.cross_repository {
            format!("untrusted-cross-repo:{}", check.producer)
        } else {
            check.producer.clone()
        };
        let outcome = match check.state {
            TaskaliskCheckState::Passed => "success",
            TaskaliskCheckState::Failed => "failure",
            TaskaliskCheckState::Pending => "pending",
        };
        out.push(Observation {
            identity: format!("taskalisk:check:{}:attempt:{}", check.id, check.attempt),
            obligation: "ci".to_owned(),
            producer,
            repository: snapshot.repository.clone(),
            pull_request: snapshot.pull_request,
            target: snapshot.base_ref.clone(),
            base: snapshot.base_sha.clone(),
            head: check.head_sha.clone(),
            integration: check.integration_sha.clone(),
            attempt: if multi_check { 1 } else { check.attempt },
            tick: check.observed_tick,
            occurrence_tick: OptionalField::Absent,
            collection: effective_collection(base_complete && all_latest_complete, check.complete),
            outcome: outcome.to_owned(),
        });
    }
    Ok(())
}

fn map_review_receipt_outcome(receipt: &TaskaliskReviewReceipt) -> String {
    match receipt.decision.as_str() {
        "READY" => match (receipt.scope, receipt.open_findings) {
            (TaskaliskReviewScope::Full, Some(0)) => "approved".to_owned(),
            (TaskaliskReviewScope::Delta, _) => "delta_only".to_owned(),
            (TaskaliskReviewScope::Undeclared, _) => "scope_undeclared".to_owned(),
            (TaskaliskReviewScope::Full, _) => "findings_open".to_owned(),
        },
        "CHANGES_REQUIRED" | "BLOCKED" => "changes_requested".to_owned(),
        "INVESTIGATION_REQUIRED" => "investigation_required".to_owned(),
        "REFERRAL" => "referral".to_owned(),
        other => format!("unrecognized:{other}"),
    }
}

fn normalize_review_receipts(
    snapshot: &TaskaliskObservationSnapshot,
    base_complete: bool,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    for receipt in &snapshot.review_receipts {
        require_non_empty(&receipt.id, "review_receipts.id")?;
        require_non_empty(&receipt.reviewer, "review_receipts.reviewer")?;
        require_non_empty(&receipt.head_sha, "review_receipts.head_sha")?;
        require_non_empty(&receipt.decision, "review_receipts.decision")?;
        if receipt.attempt < 0 {
            return Err(AdapterError::InvalidAttempt {
                check_run_id: receipt.id.clone(),
                run_attempt: receipt.attempt,
            });
        }
        out.push(Observation {
            identity: format!(
                "taskalisk:review:{}:attempt:{}",
                receipt.id, receipt.attempt
            ),
            obligation: "review".to_owned(),
            producer: receipt.reviewer.clone(),
            repository: snapshot.repository.clone(),
            pull_request: snapshot.pull_request,
            target: snapshot.base_ref.clone(),
            base: snapshot.base_sha.clone(),
            head: receipt.head_sha.clone(),
            integration: snapshot.integration_sha.clone(),
            attempt: receipt.attempt,
            tick: receipt.submitted_tick,
            occurrence_tick: OptionalField::Absent,
            collection: effective_collection(base_complete, receipt.complete),
            outcome: map_review_receipt_outcome(receipt),
        });
    }
    Ok(())
}

fn normalize_threads(
    snapshot: &TaskaliskObservationSnapshot,
    base_complete: bool,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    let threads = &snapshot.threads;
    require_non_empty(&threads.producer, "threads.producer")?;
    let collection = effective_collection(base_complete, threads.complete);
    let outcome = if threads.unresolved_count > 0 {
        "unresolved"
    } else if threads.open_review_requests > 0 {
        "open_review_requests"
    } else if collection == CollectionState::Incomplete {
        "incomplete"
    } else {
        "resolved"
    };
    out.push(Observation {
        identity: format!(
            "taskalisk:threads:{}#{}@{}:{}",
            snapshot.repository, snapshot.pull_request, snapshot.head_sha, threads.observed_tick
        ),
        obligation: "conversations_resolved".to_owned(),
        producer: threads.producer.clone(),
        repository: snapshot.repository.clone(),
        pull_request: snapshot.pull_request,
        target: snapshot.base_ref.clone(),
        base: snapshot.base_sha.clone(),
        head: snapshot.head_sha.clone(),
        integration: snapshot.integration_sha.clone(),
        attempt: 1,
        tick: threads.observed_tick,
        occurrence_tick: OptionalField::Absent,
        collection,
        outcome: outcome.to_owned(),
    });
    Ok(())
}

/// Normalize a captured [`TaskaliskObservationSnapshot`] into a conforming [`MergeInput`] bundle.
///
/// # Errors
///
/// Returns [`AdapterError`] if required snapshot fields are empty, numeric bounds
/// are invalid, or the observation count exceeds [`MAX_OBSERVATIONS`].
pub fn normalize_taskalisk_snapshot(
    snapshot: &TaskaliskObservationSnapshot,
    policy: Policy,
    context: EvaluationContext,
    grant: Option<ExceptionGrant>,
) -> Result<MergeInput, AdapterError> {
    validate_snapshot_header(snapshot)?;

    let total_observations = snapshot
        .checks
        .len()
        .checked_add(snapshot.review_receipts.len())
        .and_then(|count| count.checked_add(1))
        .ok_or(AdapterError::TooManyObservations {
            actual: usize::MAX,
            limit: MAX_OBSERVATIONS,
        })?;
    if total_observations > MAX_OBSERVATIONS {
        return Err(AdapterError::TooManyObservations {
            actual: total_observations,
            limit: MAX_OBSERVATIONS,
        });
    }

    let base_complete = snapshot.collection_complete && snapshot.head_sha == snapshot.head_now_sha;
    let mut observations = Vec::with_capacity(total_observations);
    normalize_checks(snapshot, base_complete, &mut observations)?;
    normalize_review_receipts(snapshot, base_complete, &mut observations)?;
    normalize_threads(snapshot, base_complete, &mut observations)?;

    Ok(MergeInput {
        schema: INPUT_SCHEMA.to_owned(),
        subject: Subject {
            id: taskalisk_subject_id(snapshot),
            repository: snapshot.repository.clone(),
            pull_request: snapshot.pull_request,
            target: snapshot.base_ref.clone(),
            base: snapshot.base_sha.clone(),
            head: snapshot.head_sha.clone(),
            integration: snapshot.integration_sha.clone(),
        },
        context,
        policy,
        observations,
        grant,
    })
}
