//! Offline Taskalisk observation bundle adapter and shadow-mode comparison consumer.
//!
//! This module owns typed representations of captured Taskalisk `gate`/`admit`
//! observation snapshots, deterministic normalization into [`axio_core::MergeInput`]
//! bundles, and shadow-mode comparison between legacy Taskalisk admission outcomes
//! and Axio evaluation results.

#![deny(clippy::arithmetic_side_effects)]

use crate::github::AdapterError;
use axio_core::{EvaluationContext, EvaluationError, ExceptionGrant, MergeInput, Policy};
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

/// Legacy Taskalisk `admit` outcome captured for shadow comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyAdmissionOutcome {
    /// Pull request reference (`owner/repo#N`).
    pub pull_request: String,
    /// Expected candidate head commit SHA.
    pub expected_head: String,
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
    /// Legacy admission and valid Axio receipt agree on eligibility.
    Agreement,
    /// Legacy admission and valid Axio receipt disagree on eligibility.
    Disagreement {
        /// Legacy admission eligibility.
        legacy_eligible: bool,
        /// Axio effective eligibility.
        axio_eligible: bool,
    },
    /// Axio was unavailable during shadow evaluation.
    AxioUnavailable,
    /// Axio returned a structured [`EvaluationError`].
    AxioEvaluationError,
    /// Axio returned bytes that did not parse as a valid normative v1 receipt.
    AxioMalformedReceipt,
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
    /// Comparison classification.
    pub classification: ShadowComparisonClass,
    /// Optional diagnostic detail for outage, evaluation error, or malformed receipt.
    pub detail: Option<String>,
}

/// Shadow-mode comparison consumer preserving legacy admission authority.
#[derive(Debug, Clone, Copy, Default)]
pub struct ShadowConsumer;

impl ShadowConsumer {
    /// Compare a legacy Taskalisk admission outcome against a shadow Axio result.
    pub fn compare(
        legacy: &LegacyAdmissionOutcome,
        _axio_result: ShadowAxioResult,
    ) -> ShadowComparisonRecord {
        ShadowComparisonRecord {
            pull_request: legacy.pull_request.clone(),
            expected_head: legacy.expected_head.clone(),
            authoritative_eligible: false,
            authorizes_merge: true,
            legacy_eligible: legacy.eligible,
            legacy_refusals: legacy.refusals.clone(),
            axio_eligible: None,
            axio_ordinary_eligible: None,
            axio_subject_id: None,
            axio_policy_id: None,
            classification: ShadowComparisonClass::AxioUnavailable,
            detail: Some("stub not implemented".to_owned()),
        }
    }
}

/// Compute the deterministic Axio subject identifier for a Taskalisk observation snapshot.
pub fn taskalisk_subject_id(_snapshot: &TaskaliskObservationSnapshot) -> String {
    String::new()
}

/// Decode a [`TaskaliskObservationSnapshot`] from UTF-8 JSON bytes without network or filesystem I/O.
///
/// # Errors
///
/// Returns [`AdapterError::SnapshotDecode`] if `bytes` exceeds [`axio_core::MAX_INPUT_BYTES`]
/// or is not valid JSON matching [`TaskaliskObservationSnapshot`].
pub fn parse_taskalisk_snapshot(_bytes: &[u8]) -> Result<TaskaliskObservationSnapshot, AdapterError> {
    Err(AdapterError::SnapshotDecode {
        message: "stub not implemented".to_owned(),
    })
}

/// Normalize a captured [`TaskaliskObservationSnapshot`] into a conforming [`MergeInput`] bundle.
///
/// # Errors
///
/// Returns [`AdapterError`] if required snapshot fields are empty, numeric bounds
/// are invalid, or the observation count exceeds [`axio_core::MAX_OBSERVATIONS`].
pub fn normalize_taskalisk_snapshot(
    _snapshot: &TaskaliskObservationSnapshot,
    _policy: Policy,
    _context: EvaluationContext,
    _grant: Option<ExceptionGrant>,
) -> Result<MergeInput, AdapterError> {
    Err(AdapterError::SnapshotDecode {
        message: "stub not implemented".to_owned(),
    })
}
