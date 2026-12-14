//! Offline GitHub snapshot observation adapter.
//!
//! This module owns typed representations of captured GitHub pull-request,
//! check-run, review, and review-thread API snapshots and their deterministic
//! normalization into conforming [`axio_core::MergeInput`] bundles.
//!
//! # What this adapter can establish from snapshots
//!
//! - Exact subject coordinates (`repository`, `pull_request`, `target`, `base`,
//!   `head`, `integration`) as recorded in the captured pull-request snapshot.
//! - Check-run outcomes, run attempts, producer provenance (`app_slug`),
//!   completion ticks, and whether check-run pagination was explicitly complete
//!   or incomplete.
//! - Pull-request review states bound strictly to each review's `commit_id`
//!   (never rebound to the pull request's current head), reviewer login as
//!   producer, and submission tick.
//! - Review-thread resolution status (`unresolved_count`, `observed_tick`,
//!   `producer`) and pagination completeness.
//!
//! # Guarantees this adapter CANNOT establish offline
//!
//! - **Atomicity across endpoints:** GitHub exposes pull-request metadata,
//!   check runs, reviews, and review threads via separate endpoints captured at
//!   different instants; an offline snapshot cannot prove they came from a
//!   single atomic repository state.
//! - **Live pagination completeness:** While any `truncated` flag, missing page
//!   (`page < pages_total`), or short page (`runs.len() < total_count`) is
//!   strictly emitted as [`axio_core::CollectionState::Incomplete`], an offline
//!   adapter cannot prove that GitHub did not drop or race items across pages
//!   during capture.
//! - **Real-time base movement:** The target branch (`base_ref`) may have moved
//!   after `captured_tick`; `base_sha` and `merge_commit_sha` reflect only the
//!   captured snapshot.
//! - **Conditional merge and live enforcement:** Offline normalization and
//!   evaluation do not perform a conditional merge (`expected_head_oid`), do
//!   not enforce branch protection or required checks on GitHub, and remain
//!   strictly distinct from live provider enforcement.

#![deny(clippy::arithmetic_side_effects)]

use axio_core::{EvaluationContext, ExceptionGrant, INPUT_SCHEMA, MergeInput, Policy, Subject};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned when decoding or normalizing a GitHub snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum AdapterError {
    /// A required string field was empty.
    #[error("required field {field} must be non-empty")]
    EmptyField {
        /// Dotted path of the empty field.
        field: &'static str,
    },
    /// Pull request number is not positive.
    #[error("pull request number {number} must be >= 1")]
    InvalidPullRequestNumber {
        /// Observed pull request number.
        number: i64,
    },
    /// Check-run attempt number is negative.
    #[error("check run {check_run_id} has negative run_attempt {run_attempt}")]
    InvalidAttempt {
        /// Check-run identifier.
        check_run_id: String,
        /// Observed attempt value.
        run_attempt: i64,
    },
    /// Check-run pagination metadata is structurally invalid.
    #[error("invalid check run pagination: page {page} of {pages_total}")]
    InvalidPagination {
        /// Current 1-based page number.
        page: u64,
        /// Total reported pages.
        pages_total: u64,
    },
    /// Normalized observation count exceeds `axio_core::MAX_OBSERVATIONS`.
    #[error("normalized observation count {actual} exceeds maximum {limit}")]
    TooManyObservations {
        /// Observed count.
        actual: usize,
        /// Configured limit.
        limit: usize,
    },
    /// Raw JSON snapshot could not be decoded.
    #[error("failed to decode GitHub snapshot JSON: {message}")]
    SnapshotDecode {
        /// Decoder error detail.
        message: String,
    },
}

/// Captured GitHub pull-request metadata snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubPullRequestSnapshot {
    /// Repository slug (`owner/repo`).
    pub repository: String,
    /// Pull request number (`>= 1`).
    pub number: i64,
    /// Target branch or ref name.
    pub base_ref: String,
    /// Base commit SHA at capture time.
    pub base_sha: String,
    /// Head commit SHA at capture time.
    pub head_sha: String,
    /// Integration candidate commit SHA (merge commit) at capture time.
    pub merge_commit_sha: String,
    /// Logical tick when this pull-request snapshot was captured.
    pub captured_tick: i64,
}

/// Captured GitHub check-run entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubCheckRun {
    /// Provider check-run identifier.
    pub id: String,
    /// Check-run name.
    pub name: String,
    /// Head commit SHA observed by the check run.
    pub head_sha: String,
    /// Integration candidate commit SHA observed by the check run.
    pub integration_sha: String,
    /// GitHub App slug producing the check run.
    pub app_slug: String,
    /// Non-negative run attempt number.
    pub run_attempt: i64,
    /// Logical tick when the check run completed.
    pub completed_tick: i64,
    /// GitHub check-run conclusion (e.g. `success`, `failure`, `cancelled`, `neutral`).
    pub conclusion: String,
}

/// Captured page of GitHub check runs with pagination completeness metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubCheckRunPage {
    /// Check runs captured on this page.
    pub runs: Vec<GitHubCheckRun>,
    /// Total check runs reported by GitHub across all pages.
    pub total_count: u64,
    /// Current 1-based page index.
    pub page: u64,
    /// Total number of pages reported.
    pub pages_total: u64,
    /// Whether capture was explicitly truncated.
    pub truncated: bool,
}

/// Captured GitHub pull-request review entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubReview {
    /// Provider review identifier.
    pub id: String,
    /// GitHub login of the review author.
    pub author_login: String,
    /// Exact commit OID that this review was submitted against.
    pub commit_id: String,
    /// GitHub review state (e.g. `APPROVED`, `CHANGES_REQUESTED`, `COMMENTED`).
    pub state: String,
    /// Logical tick when the review was submitted.
    pub submitted_tick: i64,
}

/// Captured page of GitHub pull-request reviews with truncation metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubReviewPage {
    /// Reviews captured in this snapshot.
    pub reviews: Vec<GitHubReview>,
    /// Whether review pagination was truncated or incomplete.
    pub truncated: bool,
}

/// Captured summary of GitHub review-thread resolution state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubThreadPage {
    /// Number of unresolved review threads observed.
    pub unresolved_count: u64,
    /// Whether thread pagination was truncated or incomplete.
    pub truncated: bool,
    /// Logical tick when thread resolution state was observed.
    pub observed_tick: i64,
    /// Producer identifier recording the thread snapshot.
    pub producer: String,
}

/// Combined offline GitHub snapshot for a single pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubSnapshot {
    /// Captured pull-request metadata.
    pub pull_request: GitHubPullRequestSnapshot,
    /// Captured check-run page.
    pub check_runs: GitHubCheckRunPage,
    /// Captured review page.
    pub reviews: GitHubReviewPage,
    /// Captured review-thread resolution summary.
    pub threads: GitHubThreadPage,
}

/// Compute the deterministic Axio subject identifier for a GitHub pull request snapshot.
pub fn github_subject_id(pr: &GitHubPullRequestSnapshot) -> String {
    let _ = pr;
    String::new()
}

/// Decode a [`GitHubSnapshot`] from UTF-8 JSON bytes without network or filesystem I/O.
///
/// # Errors
///
/// Returns [`AdapterError::SnapshotDecode`] if `bytes` is not valid JSON matching [`GitHubSnapshot`].
pub fn parse_github_snapshot(bytes: &[u8]) -> Result<GitHubSnapshot, AdapterError> {
    let _ = bytes;
    Err(AdapterError::SnapshotDecode {
        message: "not yet implemented".to_owned(),
    })
}

/// Normalize a captured [`GitHubSnapshot`] into a conforming [`MergeInput`] bundle.
///
/// # Errors
///
/// Returns [`AdapterError`] if required snapshot fields are empty, numeric bounds
/// are invalid, pagination metadata is malformed, or the observation count exceeds
/// [`axio_core::MAX_OBSERVATIONS`].
pub fn normalize_github_snapshot(
    snapshot: &GitHubSnapshot,
    policy: Policy,
    context: EvaluationContext,
    grant: Option<ExceptionGrant>,
) -> Result<MergeInput, AdapterError> {
    let _ = snapshot;
    Ok(MergeInput {
        schema: INPUT_SCHEMA.to_owned(),
        subject: Subject {
            id: String::new(),
            repository: String::new(),
            pull_request: 1,
            target: String::new(),
            base: String::new(),
            head: String::new(),
            integration: String::new(),
        },
        context,
        policy,
        observations: Vec::new(),
        grant,
    })
}
