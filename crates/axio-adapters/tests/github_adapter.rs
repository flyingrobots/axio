//! Conformance and interoperability tests for the offline GitHub snapshot adapter.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "integration tests assert loudly on conformance failures"
)]

use axio_adapters::{
    AdapterError, GitHubCheckRun, GitHubCheckRunPage, GitHubPullRequestSnapshot, GitHubReview,
    GitHubReviewPage, GitHubSnapshot, GitHubThreadPage, github_subject_id,
    normalize_github_snapshot, parse_github_snapshot,
};
use axio_core::{
    CollectionState, EVALUATOR_SEMANTICS, EvaluationContext, EvaluationOutcome, MergeReceipt,
    ObligationState, Policy, encode_canonical_jcs, evaluate, parse_and_validate_input,
};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn default_policy() -> Policy {
    Policy {
        id: "merge-policy-v1".to_owned(),
        semantics: EVALUATOR_SEMANTICS.to_owned(),
        required: vec![
            "ci".to_owned(),
            "review".to_owned(),
            "conversations_resolved".to_owned(),
        ],
        dependencies: BTreeMap::new(),
        exception_allowed: false,
        nonwaivable: Vec::new(),
        obligation_specs: None,
    }
}

fn default_context() -> EvaluationContext {
    let mut trusted_producers = BTreeMap::new();
    trusted_producers.insert("ci".to_owned(), vec!["github-actions".to_owned()]);
    trusted_producers.insert("review".to_owned(), vec!["alice".to_owned()]);
    trusted_producers.insert(
        "conversations_resolved".to_owned(),
        vec!["github-graphql".to_owned()],
    );
    EvaluationContext {
        evaluation_tick: 200,
        window_start_tick: 100,
        window_end_tick: 200,
        trusted_producers,
        trusted_grant_issuers: Vec::new(),
    }
}

fn positive_snapshot() -> GitHubSnapshot {
    GitHubSnapshot {
        pull_request: GitHubPullRequestSnapshot {
            repository: "flyingrobots/axio".to_owned(),
            number: 42,
            base_ref: "main".to_owned(),
            base_sha: "B2".to_owned(),
            head_sha: "H2".to_owned(),
            merge_commit_sha: "I2".to_owned(),
            captured_tick: 190,
        },
        check_runs: GitHubCheckRunPage {
            runs: vec![GitHubCheckRun {
                id: "9001".to_owned(),
                name: "ci/test".to_owned(),
                head_sha: "H2".to_owned(),
                integration_sha: "I2".to_owned(),
                app_slug: "github-actions".to_owned(),
                run_attempt: 1,
                completed_tick: 185,
                conclusion: "success".to_owned(),
            }],
            total_count: 1,
            page: 1,
            pages_total: 1,
            truncated: false,
        },
        reviews: GitHubReviewPage {
            reviews: vec![GitHubReview {
                id: "5001".to_owned(),
                author_login: "alice".to_owned(),
                commit_id: "H2".to_owned(),
                state: "APPROVED".to_owned(),
                submitted_tick: 188,
            }],
            truncated: false,
        },
        threads: GitHubThreadPage {
            unresolved_count: 0,
            truncated: false,
            observed_tick: 190,
            producer: "github-graphql".to_owned(),
        },
    }
}

fn expect_receipt(outcome: EvaluationOutcome) -> MergeReceipt {
    match outcome {
        EvaluationOutcome::Receipt(receipt) => receipt,
        EvaluationOutcome::Error(err) => {
            panic!("expected MergeReceipt, got EvaluationError: {err:?}")
        }
    }
}

fn obligation_state(receipt: &MergeReceipt, id: &str) -> ObligationState {
    receipt
        .obligations
        .iter()
        .find(|ob| ob.id == id)
        .unwrap_or_else(|| panic!("missing obligation {id} in receipt"))
        .state
}

#[test]
fn golden_positive_github_snapshot_evaluates_eligible() {
    // Oracle: Founding Design §§7.2-7.3 — complete, fresh, trusted observations bound to exact head/integration produce positive eligibility.
    let raw = serde_json::to_vec(&positive_snapshot()).expect("serialize fixture");
    let snapshot = parse_github_snapshot(&raw).expect("parse GitHub snapshot JSON");
    let input = normalize_github_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize positive snapshot");

    // Verify normalized output conforms strictly to axio-core v1 wire validation.
    let encoded_input = serde_json::to_vec(&input).expect("serialize MergeInput");
    let validated = parse_and_validate_input(&encoded_input)
        .expect("normalized MergeInput must pass strict axio-core validation");
    assert_eq!(validated, input);

    let receipt = expect_receipt(evaluate(&input));
    assert!(receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);
    assert_eq!(obligation_state(&receipt, "ci"), ObligationState::Met);
    assert_eq!(obligation_state(&receipt, "review"), ObligationState::Met);
    assert_eq!(
        obligation_state(&receipt, "conversations_resolved"),
        ObligationState::Met
    );
}

#[test]
fn golden_negative_github_snapshot_evaluates_ineligible_with_failed_obligations() {
    let mut snapshot = positive_snapshot();
    snapshot.check_runs.runs[0].conclusion = "failure".to_owned();
    snapshot.reviews.reviews[0].state = "CHANGES_REQUESTED".to_owned();

    let input = normalize_github_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize negative snapshot");
    let receipt = expect_receipt(evaluate(&input));

    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_eq!(obligation_state(&receipt, "ci"), ObligationState::Failed);
    assert_eq!(
        obligation_state(&receipt, "review"),
        ObligationState::Failed
    );
    assert_eq!(
        obligation_state(&receipt, "conversations_resolved"),
        ObligationState::Met
    );
}

#[test]
fn truncated_check_run_pagination_emits_incomplete_and_unknown_ci() {
    let mut snapshot = positive_snapshot();
    snapshot.check_runs.truncated = true;

    let input = normalize_github_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize truncated check-run snapshot");

    let ci_obs: Vec<_> = input
        .observations
        .iter()
        .filter(|obs| obs.obligation == "ci")
        .collect();
    assert_eq!(ci_obs.len(), 1);
    assert_eq!(ci_obs[0].collection, CollectionState::Incomplete);

    let receipt = expect_receipt(evaluate(&input));
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_eq!(obligation_state(&receipt, "ci"), ObligationState::Unknown);
}

#[test]
fn partial_check_run_pages_and_short_total_count_emit_incomplete() {
    // Case A: page < pages_total even when truncated == false.
    let mut page_short = positive_snapshot();
    page_short.check_runs.page = 1;
    page_short.check_runs.pages_total = 2;
    page_short.check_runs.truncated = false;

    let input_a = normalize_github_snapshot(&page_short, default_policy(), default_context(), None)
        .expect("normalize page 1 of 2");
    assert_eq!(
        input_a
            .observations
            .iter()
            .find(|obs| obs.obligation == "ci")
            .expect("ci obs")
            .collection,
        CollectionState::Incomplete
    );
    let receipt_a = expect_receipt(evaluate(&input_a));
    assert!(!receipt_a.ordinary_eligibility);
    assert_eq!(obligation_state(&receipt_a, "ci"), ObligationState::Unknown);

    // Case B: runs.len() < total_count even when page == pages_total and truncated == false.
    let mut count_short = positive_snapshot();
    count_short.check_runs.total_count = 3;
    count_short.check_runs.page = 1;
    count_short.check_runs.pages_total = 1;
    count_short.check_runs.truncated = false;

    let input_b =
        normalize_github_snapshot(&count_short, default_policy(), default_context(), None)
            .expect("normalize short total_count");
    assert_eq!(
        input_b
            .observations
            .iter()
            .find(|obs| obs.obligation == "ci")
            .expect("ci obs")
            .collection,
        CollectionState::Incomplete
    );
    let receipt_b = expect_receipt(evaluate(&input_b));
    assert!(!receipt_b.ordinary_eligibility);
    assert_eq!(obligation_state(&receipt_b, "ci"), ObligationState::Unknown);
}

#[test]
fn review_submitted_on_prior_commit_id_evaluates_unknown_review() {
    let mut snapshot = positive_snapshot();
    snapshot.pull_request.head_sha = "H2".to_owned();
    snapshot.reviews.reviews[0].commit_id = "H1".to_owned();

    let input = normalize_github_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize stale review snapshot");

    let review_obs = input
        .observations
        .iter()
        .find(|obs| obs.obligation == "review")
        .expect("review observation");
    assert_eq!(review_obs.head, "H1");
    assert_eq!(input.subject.head, "H2");

    let receipt = expect_receipt(evaluate(&input));
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_eq!(
        obligation_state(&receipt, "review"),
        ObligationState::Unknown
    );
}

#[test]
fn unrecognized_review_state_and_check_conclusion_are_preserved_and_unknown() {
    let mut snapshot = positive_snapshot();
    snapshot.check_runs.runs[0].conclusion = "cancelled".to_owned();
    snapshot.reviews.reviews[0].state = "COMMENTED".to_owned();

    let input = normalize_github_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize unrecognized states");

    let ci_obs = input
        .observations
        .iter()
        .find(|obs| obs.obligation == "ci")
        .expect("ci obs");
    assert_eq!(ci_obs.outcome, "cancelled");

    let review_obs = input
        .observations
        .iter()
        .find(|obs| obs.obligation == "review")
        .expect("review obs");
    assert_eq!(review_obs.outcome, "COMMENTED");

    let receipt = expect_receipt(evaluate(&input));
    assert!(!receipt.ordinary_eligibility);
    assert_eq!(obligation_state(&receipt, "ci"), ObligationState::Unknown);
    assert_eq!(
        obligation_state(&receipt, "review"),
        ObligationState::Unknown
    );
}

#[test]
fn unresolved_review_thread_fails_conversations_resolved() {
    let mut snapshot = positive_snapshot();
    snapshot.threads.unresolved_count = 2;

    let input = normalize_github_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize unresolved threads");

    let thread_obs = input
        .observations
        .iter()
        .find(|obs| obs.obligation == "conversations_resolved")
        .expect("thread obs");
    assert_eq!(thread_obs.outcome, "unresolved");
    assert_eq!(thread_obs.collection, CollectionState::Complete);

    let receipt = expect_receipt(evaluate(&input));
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_eq!(
        obligation_state(&receipt, "conversations_resolved"),
        ObligationState::Failed
    );
}

#[test]
fn truncated_thread_page_never_emits_resolved_or_complete() {
    let mut snapshot = positive_snapshot();
    snapshot.threads.unresolved_count = 0;
    snapshot.threads.truncated = true;

    let input = normalize_github_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize truncated threads");

    let thread_obs = input
        .observations
        .iter()
        .find(|obs| obs.obligation == "conversations_resolved")
        .expect("thread obs");
    assert_eq!(thread_obs.collection, CollectionState::Incomplete);
    assert_ne!(thread_obs.outcome, "resolved");

    let receipt = expect_receipt(evaluate(&input));
    assert!(!receipt.ordinary_eligibility);
    assert_eq!(
        obligation_state(&receipt, "conversations_resolved"),
        ObligationState::Unknown
    );
}

#[test]
fn invalid_snapshot_fields_return_typed_adapter_errors() {
    let mut empty_repo = positive_snapshot();
    empty_repo.pull_request.repository = String::new();
    assert!(matches!(
        normalize_github_snapshot(&empty_repo, default_policy(), default_context(), None),
        Err(AdapterError::EmptyField {
            field: "pull_request.repository"
        })
    ));

    let mut bad_pr = positive_snapshot();
    bad_pr.pull_request.number = 0;
    assert!(matches!(
        normalize_github_snapshot(&bad_pr, default_policy(), default_context(), None),
        Err(AdapterError::InvalidPullRequestNumber { number: 0 })
    ));

    let mut neg_attempt = positive_snapshot();
    neg_attempt.check_runs.runs[0].run_attempt = -1;
    assert!(matches!(
        normalize_github_snapshot(&neg_attempt, default_policy(), default_context(), None),
        Err(AdapterError::InvalidAttempt {
            run_attempt: -1,
            ..
        })
    ));

    let mut zero_page = positive_snapshot();
    zero_page.check_runs.page = 0;
    assert!(matches!(
        normalize_github_snapshot(&zero_page, default_policy(), default_context(), None),
        Err(AdapterError::InvalidPagination { page: 0, .. })
    ));
}

#[test]
fn hexagon_law_iv_axio_core_does_not_depend_on_axio_adapters() {
    // Oracle: HEXAGON Law IV — inward dependencies only; axio-core must stay provider-free.
    let core_manifest = fs::read_to_string(repo_root().join("crates/axio-core/Cargo.toml"))
        .expect("read crates/axio-core/Cargo.toml");
    assert!(
        !core_manifest.contains("axio-adapters"),
        "crates/axio-core/Cargo.toml must never depend on axio-adapters"
    );
}

#[test]
fn hexagon_law_vi_independent_raw_json_matches_adapter_canonical_receipt_bytes() {
    // Oracle: HEXAGON Law VI — independently authored wire-format MergeInput without using
    // axio-adapters must yield byte-identical canonical receipt bytes to normalize_github_snapshot.
    let snapshot = positive_snapshot();
    let adapter_input =
        normalize_github_snapshot(&snapshot, default_policy(), default_context(), None)
            .expect("normalize snapshot");
    let adapter_receipt = expect_receipt(evaluate(&adapter_input));
    let adapter_bytes =
        encode_canonical_jcs(&adapter_receipt).expect("canonical encode adapter receipt");

    let expected_subject_id = github_subject_id(&snapshot.pull_request);
    assert_eq!(expected_subject_id, "github:flyingrobots/axio#42@H2:I2");

    let raw_json = json!({
        "schema": "axio.merge.input/1",
        "subject": {
            "id": "github:flyingrobots/axio#42@H2:I2",
            "repository": "flyingrobots/axio",
            "pull_request": 42,
            "target": "main",
            "base": "B2",
            "head": "H2",
            "integration": "I2"
        },
        "context": {
            "evaluation_tick": 200,
            "window_start_tick": 100,
            "window_end_tick": 200,
            "trusted_producers": {
                "ci": ["github-actions"],
                "conversations_resolved": ["github-graphql"],
                "review": ["alice"]
            },
            "trusted_grant_issuers": []
        },
        "policy": {
            "id": "merge-policy-v1",
            "semantics": "axio.merge.eval/1",
            "required": ["ci", "review", "conversations_resolved"],
            "dependencies": {},
            "exception_allowed": false,
            "nonwaivable": []
        },
        "observations": [
            {
                "identity": "github:check_run:9001:attempt:1",
                "obligation": "ci",
                "producer": "github-actions",
                "repository": "flyingrobots/axio",
                "pull_request": 42,
                "target": "main",
                "base": "B2",
                "head": "H2",
                "integration": "I2",
                "attempt": 1,
                "tick": 185,
                "collection": "complete",
                "outcome": "success"
            },
            {
                "identity": "github:review:5001",
                "obligation": "review",
                "producer": "alice",
                "repository": "flyingrobots/axio",
                "pull_request": 42,
                "target": "main",
                "base": "B2",
                "head": "H2",
                "integration": "I2",
                "attempt": 1,
                "tick": 188,
                "collection": "complete",
                "outcome": "approved"
            },
            {
                "identity": "github:threads:flyingrobots/axio#42@H2:190",
                "obligation": "conversations_resolved",
                "producer": "github-graphql",
                "repository": "flyingrobots/axio",
                "pull_request": 42,
                "target": "main",
                "base": "B2",
                "head": "H2",
                "integration": "I2",
                "attempt": 1,
                "tick": 190,
                "collection": "complete",
                "outcome": "resolved"
            }
        ],
        "grant": null
    });

    let raw_bytes = serde_json::to_vec(&raw_json).expect("serialize raw JSON");
    let raw_input = parse_and_validate_input(&raw_bytes).expect("parse independent raw JSON");
    let raw_receipt = expect_receipt(evaluate(&raw_input));
    let raw_receipt_bytes =
        encode_canonical_jcs(&raw_receipt).expect("canonical encode raw JSON receipt");

    assert_eq!(adapter_bytes, raw_receipt_bytes);
}
