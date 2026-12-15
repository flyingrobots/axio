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
use std::collections::{BTreeMap, BTreeSet};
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
///
/// Under profile `github-merge-v1`, check identity is keyed by `(app_slug, name)`.
/// Because all GitHub Actions workflows in a repository share `app_slug == "github-actions"`
/// and check-run payloads carry no workflow-file identifier, check names MUST be unique
/// per `app_slug` across workflows executing on the pull request; duplicate
/// `(app_slug, name, run_attempt)` records across distinct `id`s fail closed as
/// `CollectionState::Incomplete`.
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
///
/// Per-author supersession selects each trusted reviewer's latest review record by
/// `submitted_tick` on `pull_request.head_sha` across all GitHub review states
/// (`"APPROVED"`, `"CHANGES_REQUESTED"`, `"COMMENTED"`, `"DISMISSED"`). Consequently,
/// a newer `"COMMENTED"` or `"DISMISSED"` review on `head_sha` supersedes that author's
/// prior `"APPROVED"` review and maps to an unrecognized outcome (`unknown` under
/// Decision 5) until a new `"APPROVED"` review is submitted. Under aggregate `"review"`,
/// all permitted reviewers in `context.trusted_producers["review"]` project their latest
/// review onto shared `attempt: 1`, so any permitted reviewer whose latest review on
/// `head_sha` is `"COMMENTED"` or `"DISMISSED"` also causes aggregate `"review"` to
/// evaluate to `unknown`; teams wanting independent per-reviewer streams should declare
/// per-member `review:<login>` obligations in `Policy::required`.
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

/// Expected required check identity for complete member accounting during adapter reduction.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ExpectedCheckMember {
    /// Check bound to an explicit `(app_slug, check_name)` pair.
    Qualified {
        /// GitHub App slug / producer identity.
        producer: String,
        /// Required check-run name.
        name: String,
    },
    /// Check identified by name; becomes unestablished (`Incomplete`) if zero or multiple
    /// distinct candidate-applicable trusted producers report `name`.
    ByName(String),
}

/// Optional explicit required-participant roster for aggregate GitHub snapshot reduction.
///
/// Separates *required participants* (every listed check or reviewer must report on the
/// exact candidate within the freshness window) from [`EvaluationContext::trusted_producers`]
/// (*permitted* evidence authorities).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubRequiredMembers {
    /// Expected required checks that must all be unambiguously present when projecting `"ci"`.
    pub required_checks: Vec<ExpectedCheckMember>,
    /// Mandatory reviewer logins that must all report when projecting `"review"`.
    pub required_reviewers: BTreeSet<String>,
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
/// Enforces [`MAX_INPUT_BYTES`] (`16 MiB`, `16,777,216 bytes`) and standard
/// `serde_json::from_slice` deserialization on raw upstream snapshot JSON; strict
/// duplicate-key, no-float, and safe-integer wire decoding applies to `axio-core`
/// v1 contract bundles (`parse_and_validate_input`), and [`axio_core::evaluate`]
/// validates safe-integer and structural bounds on the normalized [`MergeInput`].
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

fn push_bounded(out: &mut Vec<Observation>, obs: Observation) -> Result<(), AdapterError> {
    if out.len() >= MAX_OBSERVATIONS {
        return Err(AdapterError::TooManyObservations {
            actual: out.len().saturating_add(1),
            limit: MAX_OBSERVATIONS,
        });
    }
    out.push(obs);
    Ok(())
}

pub(crate) fn referenced_policy_obligations(policy: &Policy) -> BTreeSet<&str> {
    let mut refs = BTreeSet::new();
    for req in &policy.required {
        refs.insert(req.as_str());
    }
    for (from, targets) in &policy.dependencies {
        refs.insert(from.as_str());
        for target in targets {
            refs.insert(target.as_str());
        }
    }
    for nw in &policy.nonwaivable {
        refs.insert(nw.as_str());
    }
    refs
}

fn producer_trusted_for(context: &EvaluationContext, obligation: &str, producer: &str) -> bool {
    context
        .trusted_producers
        .get(obligation)
        .is_some_and(|allowed| allowed.iter().any(|item| item == producer))
}

fn tick_in_window(context: &EvaluationContext, tick: i64) -> bool {
    tick >= context.window_start_tick && tick <= context.window_end_tick
}

fn check_run_collection_state(page: &GitHubCheckRunPage) -> Result<CollectionState, AdapterError> {
    if page.page == 0 || page.pages_total == 0 || page.page > page.pages_total {
        return Err(AdapterError::InvalidPagination {
            page: page.page,
            pages_total: page.pages_total,
        });
    }
    let mut seen_run_attempts: BTreeSet<(&str, i64)> = BTreeSet::new();
    let mut has_duplicate_record = false;
    for run in &page.runs {
        if !seen_run_attempts.insert((run.id.as_str(), run.run_attempt)) {
            has_duplicate_record = true;
        }
    }
    let exact_count_matches = u64::try_from(page.runs.len()).ok() == Some(page.total_count);
    if page.truncated
        || page.page < page.pages_total
        || !exact_count_matches
        || has_duplicate_record
    {
        Ok(CollectionState::Incomplete)
    } else {
        Ok(CollectionState::Complete)
    }
}

fn expected_checks_accounted<'a>(
    expected: &[ExpectedCheckMember],
    applicable_checks: &BTreeSet<(&'a str, &'a str)>,
) -> bool {
    for item in expected {
        match item {
            ExpectedCheckMember::Qualified { producer, name } => {
                if !applicable_checks.contains(&(producer.as_str(), name.as_str())) {
                    return false;
                }
            }
            ExpectedCheckMember::ByName(target_name) => {
                let matches = applicable_checks
                    .iter()
                    .filter(|(_, name)| *name == target_name.as_str())
                    .count();
                if matches != 1 {
                    return false;
                }
            }
        }
    }
    true
}

#[allow(
    clippy::too_many_lines,
    reason = "single pass validates runs, computes candidate-scoped per-check reduction, and emits per-member obligations"
)]
fn normalize_check_runs(
    pr: &GitHubPullRequestSnapshot,
    page: &GitHubCheckRunPage,
    policy_refs: &BTreeSet<&str>,
    context: &EvaluationContext,
    required_checks: &[ExpectedCheckMember],
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    let page_collection = check_run_collection_state(page)?;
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
    }

    let is_ci_applicable = |run: &GitHubCheckRun| -> bool {
        run.head_sha == pr.head_sha
            && run.integration_sha == pr.merge_commit_sha
            && producer_trusted_for(context, "ci", &run.app_slug)
            && tick_in_window(context, run.completed_tick)
    };

    let mut latest_by_check: BTreeMap<(&str, &str), i64> = BTreeMap::new();
    let mut seen_ci_attempts: BTreeMap<(&str, &str, i64), &str> = BTreeMap::new();
    let mut ambiguous_ci_checks: BTreeSet<(&str, &str)> = BTreeSet::new();
    for run in &page.runs {
        if is_ci_applicable(run) {
            let check_key = (run.app_slug.as_str(), run.name.as_str());
            if let Some(&prev_id) =
                seen_ci_attempts.get(&(check_key.0, check_key.1, run.run_attempt))
            {
                if prev_id != run.id.as_str() {
                    ambiguous_ci_checks.insert(check_key);
                }
            } else {
                seen_ci_attempts.insert((check_key.0, check_key.1, run.run_attempt), &run.id);
            }
            latest_by_check
                .entry(check_key)
                .and_modify(|max_att| {
                    if run.run_attempt > *max_att {
                        *max_att = run.run_attempt;
                    }
                })
                .or_insert(run.run_attempt);
        }
    }

    let check_keys: BTreeSet<(&str, &str)> = latest_by_check.keys().copied().collect();
    let members_accounted = expected_checks_accounted(required_checks, &check_keys);
    let aggregate_collection = if page_collection == CollectionState::Complete
        && members_accounted
        && ambiguous_ci_checks.is_empty()
    {
        CollectionState::Complete
    } else {
        CollectionState::Incomplete
    };
    let multi_check = latest_by_check.len() > 1 || required_checks.len() > 1;
    let emit_aggregate_ci = policy_refs.contains("ci")
        || !policy_refs
            .iter()
            .any(|id| id.starts_with("ci:") || id.starts_with("ci/"));

    for run in &page.runs {
        let base_identity = format!("github:check_run:{}:attempt:{}", run.id, run.run_attempt);
        if emit_aggregate_ci {
            let (norm_attempt, identity, row_collection) = if is_ci_applicable(run) {
                let max_att = latest_by_check
                    .get(&(run.app_slug.as_str(), run.name.as_str()))
                    .copied()
                    .unwrap_or(run.run_attempt);
                if multi_check {
                    let gen_attempt = i64::from(run.run_attempt == max_att);
                    let id_with_check =
                        format!("{base_identity}:check:{}/{}", run.app_slug, run.name);
                    (gen_attempt, id_with_check, aggregate_collection)
                } else {
                    (run.run_attempt, base_identity.clone(), aggregate_collection)
                }
            } else {
                (run.run_attempt, base_identity.clone(), page_collection)
            };

            push_bounded(
                out,
                Observation {
                    identity,
                    obligation: "ci".to_owned(),
                    producer: run.app_slug.clone(),
                    repository: pr.repository.clone(),
                    pull_request: pr.number,
                    target: pr.base_ref.clone(),
                    base: pr.base_sha.clone(),
                    head: run.head_sha.clone(),
                    integration: run.integration_sha.clone(),
                    attempt: norm_attempt,
                    tick: run.completed_tick,
                    occurrence_tick: OptionalField::Absent,
                    collection: row_collection,
                    outcome: run.conclusion.clone(),
                },
            )?;
        }
        emit_per_member_github_checks(pr, page, policy_refs, context, run, page_collection, out)?;
    }
    Ok(())
}

fn emit_per_member_github_checks(
    pr: &GitHubPullRequestSnapshot,
    page: &GitHubCheckRunPage,
    policy_refs: &BTreeSet<&str>,
    context: &EvaluationContext,
    run: &GitHubCheckRun,
    page_collection: CollectionState,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    let qualified_ob = format!("ci:{}/{}", run.app_slug, run.name);
    if policy_refs.contains(qualified_ob.as_str()) {
        emit_qualified_github_check(pr, page, context, run, &qualified_ob, page_collection, out)?;
    }
    let unqualified_ob = format!("ci/{}", run.name);
    if policy_refs.contains(unqualified_ob.as_str()) {
        emit_unqualified_github_check(
            pr,
            page,
            context,
            run,
            &unqualified_ob,
            page_collection,
            out,
        )?;
    }
    Ok(())
}

fn emit_qualified_github_check(
    pr: &GitHubPullRequestSnapshot,
    page: &GitHubCheckRunPage,
    context: &EvaluationContext,
    run: &GitHubCheckRun,
    qualified_ob: &str,
    page_collection: CollectionState,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    let mut distinct_pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut seen_q_attempts: BTreeMap<(&str, &str, i64), &str> = BTreeMap::new();
    let mut has_qualified_collision = false;
    for other in &page.runs {
        if other.head_sha == pr.head_sha
            && other.integration_sha == pr.merge_commit_sha
            && producer_trusted_for(context, qualified_ob, &other.app_slug)
            && tick_in_window(context, other.completed_tick)
            && format!("ci:{}/{}", other.app_slug, other.name) == qualified_ob
        {
            distinct_pairs.insert((other.app_slug.as_str(), other.name.as_str()));
            let key = (
                other.app_slug.as_str(),
                other.name.as_str(),
                other.run_attempt,
            );
            if let Some(&prev_id) = seen_q_attempts.get(&key) {
                if prev_id != other.id.as_str() {
                    has_qualified_collision = true;
                }
            } else {
                seen_q_attempts.insert(key, &other.id);
            }
        }
    }
    let q_collection = if page_collection == CollectionState::Complete
        && distinct_pairs.len() <= 1
        && !has_qualified_collision
    {
        CollectionState::Complete
    } else {
        CollectionState::Incomplete
    };
    push_bounded(
        out,
        Observation {
            identity: format!(
                "github:check_run:{}:attempt:{}:ob:{qualified_ob}",
                run.id, run.run_attempt
            ),
            obligation: qualified_ob.to_owned(),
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
            collection: q_collection,
            outcome: run.conclusion.clone(),
        },
    )
}

fn emit_unqualified_github_check(
    pr: &GitHubPullRequestSnapshot,
    page: &GitHubCheckRunPage,
    context: &EvaluationContext,
    run: &GitHubCheckRun,
    unqualified_ob: &str,
    page_collection: CollectionState,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    let mut producers_for_name = BTreeSet::new();
    let mut seen_attempts: BTreeMap<(&str, i64), &str> = BTreeMap::new();
    let mut has_attempt_collision = false;
    for other in &page.runs {
        if other.name == run.name
            && other.head_sha == pr.head_sha
            && other.integration_sha == pr.merge_commit_sha
            && producer_trusted_for(context, unqualified_ob, &other.app_slug)
            && tick_in_window(context, other.completed_tick)
        {
            producers_for_name.insert(other.app_slug.as_str());
            if let Some(&prev_id) = seen_attempts.get(&(other.app_slug.as_str(), other.run_attempt))
            {
                if prev_id != other.id.as_str() {
                    has_attempt_collision = true;
                }
            } else {
                seen_attempts.insert((other.app_slug.as_str(), other.run_attempt), &other.id);
            }
        }
    }
    let ob_collection = if page_collection == CollectionState::Complete
        && producers_for_name.len() <= 1
        && !has_attempt_collision
    {
        CollectionState::Complete
    } else {
        CollectionState::Incomplete
    };
    push_bounded(
        out,
        Observation {
            identity: format!(
                "github:check_run:{}:attempt:{}:ob:{unqualified_ob}",
                run.id, run.run_attempt
            ),
            obligation: unqualified_ob.to_owned(),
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
            collection: ob_collection,
            outcome: run.conclusion.clone(),
        },
    )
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
    policy_refs: &BTreeSet<&str>,
    context: &EvaluationContext,
    required_reviewers: &BTreeSet<String>,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    let page_collection = if page.truncated {
        CollectionState::Incomplete
    } else {
        CollectionState::Complete
    };
    for review in &page.reviews {
        require_non_empty(&review.id, "reviews.reviews.id")?;
        require_non_empty(&review.author_login, "reviews.reviews.author_login")?;
        require_non_empty(&review.commit_id, "reviews.reviews.commit_id")?;
        require_non_empty(&review.state, "reviews.reviews.state")?;
    }

    let is_review_applicable = |review: &GitHubReview| -> bool {
        review.commit_id == pr.head_sha
            && producer_trusted_for(context, "review", &review.author_login)
            && tick_in_window(context, review.submitted_tick)
    };

    let mut latest_tick_by_author: BTreeMap<&str, i64> = BTreeMap::new();
    for review in &page.reviews {
        if is_review_applicable(review) {
            latest_tick_by_author
                .entry(review.author_login.as_str())
                .and_modify(|max_tick| {
                    if review.submitted_tick > *max_tick {
                        *max_tick = review.submitted_tick;
                    }
                })
                .or_insert(review.submitted_tick);
        }
    }

    let all_required_reviewers_present = required_reviewers
        .iter()
        .all(|login| latest_tick_by_author.contains_key(login.as_str()));
    let aggregate_collection =
        if page_collection == CollectionState::Complete && all_required_reviewers_present {
            CollectionState::Complete
        } else {
            CollectionState::Incomplete
        };
    let emit_aggregate_review =
        policy_refs.contains("review") || !policy_refs.iter().any(|id| id.starts_with("review:"));

    for review in &page.reviews {
        let base_identity = format!("github:review:{}", review.id);
        let mapped_outcome = map_review_state(&review.state);
        if emit_aggregate_review {
            let (norm_attempt, row_collection) = if is_review_applicable(review) {
                let latest_tick = latest_tick_by_author
                    .get(review.author_login.as_str())
                    .copied()
                    .unwrap_or(review.submitted_tick);
                (
                    i64::from(review.submitted_tick == latest_tick),
                    aggregate_collection,
                )
            } else {
                (1, page_collection)
            };
            push_bounded(
                out,
                Observation {
                    identity: base_identity.clone(),
                    obligation: "review".to_owned(),
                    producer: review.author_login.clone(),
                    repository: pr.repository.clone(),
                    pull_request: pr.number,
                    target: pr.base_ref.clone(),
                    base: pr.base_sha.clone(),
                    head: review.commit_id.clone(),
                    integration: pr.merge_commit_sha.clone(),
                    attempt: norm_attempt,
                    tick: review.submitted_tick,
                    occurrence_tick: OptionalField::Absent,
                    collection: row_collection,
                    outcome: mapped_outcome.clone(),
                },
            )?;
        }

        let qualified_ob = format!("review:{}", review.author_login);
        if policy_refs.contains(qualified_ob.as_str()) {
            emit_qualified_github_review(pr, page, context, review, &qualified_ob, out)?;
        }
    }
    Ok(())
}

fn emit_qualified_github_review(
    pr: &GitHubPullRequestSnapshot,
    page: &GitHubReviewPage,
    context: &EvaluationContext,
    review: &GitHubReview,
    qualified_ob: &str,
    out: &mut Vec<Observation>,
) -> Result<(), AdapterError> {
    let page_collection = if page.truncated {
        CollectionState::Incomplete
    } else {
        CollectionState::Complete
    };
    let is_member_app = review.commit_id == pr.head_sha
        && producer_trusted_for(context, qualified_ob, &review.author_login)
        && tick_in_window(context, review.submitted_tick);
    let max_member_tick = page
        .reviews
        .iter()
        .filter(|other| {
            other.author_login == review.author_login
                && other.commit_id == pr.head_sha
                && producer_trusted_for(context, qualified_ob, &other.author_login)
                && tick_in_window(context, other.submitted_tick)
        })
        .map(|other| other.submitted_tick)
        .max()
        .unwrap_or(review.submitted_tick);
    let member_attempt = if is_member_app {
        i64::from(review.submitted_tick == max_member_tick)
    } else {
        1
    };
    push_bounded(
        out,
        Observation {
            identity: format!("github:review:{}:ob:{qualified_ob}", review.id),
            obligation: qualified_ob.to_owned(),
            producer: review.author_login.clone(),
            repository: pr.repository.clone(),
            pull_request: pr.number,
            target: pr.base_ref.clone(),
            base: pr.base_sha.clone(),
            head: review.commit_id.clone(),
            integration: pr.merge_commit_sha.clone(),
            attempt: member_attempt,
            tick: review.submitted_tick,
            occurrence_tick: OptionalField::Absent,
            collection: page_collection,
            outcome: map_review_state(&review.state),
        },
    )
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
    push_bounded(
        out,
        Observation {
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
        },
    )
}

/// Normalize a captured [`GitHubSnapshot`] into a conforming [`MergeInput`] bundle
/// while enforcing an explicit [`GitHubRequiredMembers`] participant roster.
///
/// Any missing or ambiguous required check, duplicate `(app_slug, name, run_attempt)`
/// collision across distinct check-run `id`s, or missing mandatory reviewer marks the
/// observation `CollectionState::Incomplete` so the obligation remains `unknown`.
/// Under `github-merge-v1`, check names MUST be unique per `app_slug` across workflows
/// executing on the pull request.
///
/// # Errors
///
/// Returns [`AdapterError`] if required snapshot fields are empty, numeric bounds
/// are invalid, pagination metadata is malformed, or the observation count exceeds
/// [`MAX_OBSERVATIONS`].
pub fn normalize_github_snapshot_with_members(
    snapshot: &GitHubSnapshot,
    policy: Policy,
    context: EvaluationContext,
    grant: Option<ExceptionGrant>,
    required_members: &GitHubRequiredMembers,
) -> Result<MergeInput, AdapterError> {
    let pr = &snapshot.pull_request;
    validate_pull_request(pr)?;

    let mut observations = Vec::new();
    {
        let policy_refs = referenced_policy_obligations(&policy);
        normalize_check_runs(
            pr,
            &snapshot.check_runs,
            &policy_refs,
            &context,
            &required_members.required_checks,
            &mut observations,
        )?;
        normalize_reviews(
            pr,
            &snapshot.reviews,
            &policy_refs,
            &context,
            &required_members.required_reviewers,
            &mut observations,
        )?;
        normalize_threads(pr, &snapshot.threads, &mut observations)?;
    }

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

/// Normalize a captured [`GitHubSnapshot`] into a conforming [`MergeInput`] bundle
/// using [`GitHubRequiredMembers::default`] (an empty required-member roster).
///
/// # Required-member rosters
///
/// This 4-argument helper passes an empty [`GitHubRequiredMembers`] roster. Call
/// [`normalize_github_snapshot_with_members`] or declare per-member obligation IDs
/// (`ci:<app_slug>/<name>`, `ci/<name>`, `review:<login>`) in [`Policy::required`]
/// when enforcing multi-check or multi-reviewer completeness.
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
    normalize_github_snapshot_with_members(
        snapshot,
        policy,
        context,
        grant,
        &GitHubRequiredMembers::default(),
    )
}
