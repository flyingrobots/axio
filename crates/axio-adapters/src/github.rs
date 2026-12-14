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

use axio_core::{
    CollectionState, EvaluationContext, ExceptionGrant, INPUT_SCHEMA, MAX_INPUT_BYTES,
    MAX_OBSERVATIONS, MergeInput, Observation, OptionalField, Policy, Subject,
};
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
    /// Raw JSON snapshot could not be decoded or exceeded size limits.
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
    format!(
        "github:{}#{}@{}:{}",
        pr.repository, pr.number, pr.head_sha, pr.merge_commit_sha
    )
}

/// Decode a [`GitHubSnapshot`] from UTF-8 JSON bytes without network or filesystem I/O.
///
/// # Errors
///
/// Returns [`AdapterError::SnapshotDecode`] if `bytes` exceeds [`MAX_INPUT_BYTES`]
/// or is not valid JSON matching [`GitHubSnapshot`].
pub fn parse_github_snapshot(bytes: &[u8]) -> Result<GitHubSnapshot, AdapterError> {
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

fn validate_pull_request(pr: &GitHubPullRequestSnapshot) -> Result<(), AdapterError> {
    require_non_empty(&pr.repository, "pull_request.repository")?;
    if pr.number < 1 {
        return Err(AdapterError::InvalidPullRequestNumber { number: pr.number });
    }
    require_non_empty(&pr.base_ref, "pull_request.base_ref")?;
    require_non_empty(&pr.base_sha, "pull_request.base_sha")?;
    require_non_empty(&pr.head_sha, "pull_request.head_sha")?;
    require_non_empty(&pr.merge_commit_sha, "pull_request.merge_commit_sha")?;
    Ok(())
}

fn check_run_collection_state(page: &GitHubCheckRunPage) -> Result<CollectionState, AdapterError> {
    if page.page == 0 || page.pages_total == 0 || page.page > page.pages_total {
        return Err(AdapterError::InvalidPagination {
            page: page.page,
            pages_total: page.pages_total,
        });
    }
    let observed_count = u64::try_from(page.runs.len()).unwrap_or(u64::MAX);
    if page.truncated || page.page < page.pages_total || observed_count < page.total_count {
        Ok(CollectionState::Incomplete)
    } else {
        Ok(CollectionState::Complete)
    }
}

fn normalize_check_runs(
    pr: &GitHubPullRequestSnapshot,
    page: &GitHubCheckRunPage,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    let collection = check_run_collection_state(page)?;
    for run in &page.runs {
        require_non_empty(&run.id, "check_runs.runs.id")?;
        require_non_empty(&run.name, "check_runs.runs.name")?;
        require_non_empty(&run.head_sha, "check_runs.runs.head_sha")?;
        require_non_empty(&run.integration_sha, "check_runs.runs.integration_sha")?;
        require_non_empty(&run.app_slug, "check_runs.runs.app_slug")?;
        require_non_empty(&run.conclusion, "check_runs.runs.conclusion")?;
        if run.run_attempt < 0 {
            return Err(AdapterError::InvalidAttempt {
                check_run_id: run.id.clone(),
                run_attempt: run.run_attempt,
            });
        }
        out.push(Observation {
            identity: format!("github:check_run:{}:attempt:{}", run.id, run.run_attempt),
            obligation: "ci".to_owned(),
            producer: run.app_slug.clone(),
            repository: pr.repository.clone(),
            pull_request: pr.number,
            target: pr.base_ref.clone(),
            base: pr.base_sha.clone(),
            head: run.head_sha.clone(),
            integration: run.integration_sha.clone(),
            attempt: run.run_attempt,
            tick: run.completed_tick,
            occurrence_tick: OptionalField::Absent,
            collection,
            outcome: run.conclusion.clone(),
        });
    }
    Ok(())
}

fn map_review_state(state: &str) -> String {
    match state {
        "APPROVED" => "approved".to_owned(),
        "CHANGES_REQUESTED" => "changes_requested".to_owned(),
        other => other.to_owned(),
    }
}

fn normalize_reviews(
    pr: &GitHubPullRequestSnapshot,
    page: &GitHubReviewPage,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    let collection = if page.truncated {
        CollectionState::Incomplete
    } else {
        CollectionState::Complete
    };
    for review in &page.reviews {
        require_non_empty(&review.id, "reviews.reviews.id")?;
        require_non_empty(&review.author_login, "reviews.reviews.author_login")?;
        require_non_empty(&review.commit_id, "reviews.reviews.commit_id")?;
        require_non_empty(&review.state, "reviews.reviews.state")?;
        out.push(Observation {
            identity: format!("github:review:{}", review.id),
            obligation: "review".to_owned(),
            producer: review.author_login.clone(),
            repository: pr.repository.clone(),
            pull_request: pr.number,
            target: pr.base_ref.clone(),
            base: pr.base_sha.clone(),
            head: review.commit_id.clone(),
            integration: pr.merge_commit_sha.clone(),
            attempt: 1,
            tick: review.submitted_tick,
            occurrence_tick: OptionalField::Absent,
            collection,
            outcome: map_review_state(&review.state),
        });
    }
    Ok(())
}

fn normalize_threads(
    pr: &GitHubPullRequestSnapshot,
    threads: &GitHubThreadPage,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    require_non_empty(&threads.producer, "threads.producer")?;
    let collection = if threads.truncated {
        CollectionState::Incomplete
    } else {
        CollectionState::Complete
    };
    let outcome = if threads.unresolved_count > 0 {
        "unresolved"
    } else if threads.truncated {
        "incomplete"
    } else {
        "resolved"
    };
    out.push(Observation {
        identity: format!(
            "github:threads:{}#{}@{}:{}",
            pr.repository, pr.number, pr.head_sha, threads.observed_tick
        ),
        obligation: "conversations_resolved".to_owned(),
        producer: threads.producer.clone(),
        repository: pr.repository.clone(),
        pull_request: pr.number,
        target: pr.base_ref.clone(),
        base: pr.base_sha.clone(),
        head: pr.head_sha.clone(),
        integration: pr.merge_commit_sha.clone(),
        attempt: 1,
        tick: threads.observed_tick,
        occurrence_tick: OptionalField::Absent,
        collection,
        outcome: outcome.to_owned(),
    });
    Ok(())
}

/// Normalize a captured [`GitHubSnapshot`] into a conforming [`MergeInput`] bundle.
///
/// # Errors
///
/// Returns [`AdapterError`] if required snapshot fields are empty, numeric bounds
/// are invalid, pagination metadata is malformed, or the observation count exceeds
/// [`MAX_OBSERVATIONS`].
pub fn normalize_github_snapshot(
    snapshot: &GitHubSnapshot,
    policy: Policy,
    context: EvaluationContext,
    grant: Option<ExceptionGrant>,
) -> Result<MergeInput, AdapterError> {
    let pr = &snapshot.pull_request;
    validate_pull_request(pr)?;

    let total_observations = snapshot
        .check_runs
        .runs
        .len()
        .checked_add(snapshot.reviews.reviews.len())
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

    let mut observations = Vec::with_capacity(total_observations);
    normalize_check_runs(pr, &snapshot.check_runs, &mut observations)?;
    normalize_reviews(pr, &snapshot.reviews, &mut observations)?;
    normalize_threads(pr, &snapshot.threads, &mut observations)?;

    Ok(MergeInput {
        schema: INPUT_SCHEMA.to_owned(),
        subject: Subject {
            id: github_subject_id(pr),
            repository: pr.repository.clone(),
            pull_request: pr.number,
            target: pr.base_ref.clone(),
            base: pr.base_sha.clone(),
            head: pr.head_sha.clone(),
            integration: pr.merge_commit_sha.clone(),
        },
        context,
        policy,
        observations,
        grant,
    })
}
