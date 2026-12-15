//! Offline contract regressions for the workspace's root tests directory.
//! The tests specify expected behavior, with controls to show the sample is usable.
//! No provider access or external repositories are required at runtime.
#![forbid(unsafe_code)]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "fixed fixtures should be valid on the reviewed revision"
)]

use axio_adapters::{
    ExpectedCheckMember, GitHubCheckRun, GitHubCheckRunPage, GitHubPullRequestSnapshot,
    GitHubRequiredMembers, GitHubReview, GitHubReviewPage, GitHubSnapshot, GitHubThreadPage,
    TaskaliskCheckKind, TaskaliskCheckState, TaskaliskHeadCheck, TaskaliskObservationSnapshot,
    TaskaliskRequiredMembers, TaskaliskReviewReceipt, TaskaliskReviewScope, TaskaliskThreadSummary,
    normalize_github_snapshot, normalize_github_snapshot_with_members,
    normalize_taskalisk_snapshot, normalize_taskalisk_snapshot_with_members,
};
use axio_core::{
    EvaluationOutcome, ExceptionGrant, JCS_MAX_SAFE_INT, MergeInput, ObligationSpec,
    ObligationState, ReleaseEvaluationOutcome, ReleaseInput, encode_canonical_jcs, evaluate,
    evaluate_release, parse_and_validate_input, parse_and_validate_release_input, sha256_hex,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

fn positive_merge() -> MergeInput {
    let v: Value = serde_json::from_str(include_str!("../contracts/v1/golden-vectors.json"))
        .expect("valid vectors");
    let doc = v
        .get("vectors")
        .and_then(Value::as_array)
        .and_then(|entries| {
            entries
                .iter()
                .find(|v| v.get("id").and_then(Value::as_str) == Some("merge-input-valid"))
        })
        .and_then(|v| v.get("document"))
        .expect("positive example");
    let input = parse_and_validate_input(&serde_json::to_vec(doc).expect("serialize example"))
        .expect("valid merge input");
    assert!(matches!(
        evaluate(&input),
        EvaluationOutcome::Receipt(r) if r.ordinary_eligibility && r.effective_eligibility
    ));
    input
}

fn positive_release() -> ReleaseInput {
    let input = parse_and_validate_release_input(include_bytes!(
        "../examples/release-acceptance/release-input.json"
    ))
    .expect("valid release input");
    assert!(matches!(
        evaluate_release(&input),
        ReleaseEvaluationOutcome::Receipt(r) if r.ordinary_eligibility && r.effective_eligibility
    ));
    input
}

#[test]
fn typed_merge_and_wire_agree_about_attempt_domain() {
    let mut input = positive_merge();
    let row = input
        .observations
        .iter_mut()
        .find(|x| x.obligation == "ci")
        .expect("ci row");
    row.attempt = -1;
    let wire = serde_json::to_vec(&input).expect("serialize observation");
    assert!(parse_and_validate_input(&wire).is_err());
    assert!(matches!(evaluate(&input), EvaluationOutcome::Error(_)));
}

#[test]
fn typed_release_and_wire_agree_about_attempt_domain() {
    let mut input = positive_release();
    input
        .observations
        .first_mut()
        .expect("release observation")
        .attempt = -1;
    let wire = serde_json::to_vec(&input).expect("serialize observation");
    assert!(parse_and_validate_release_input(&wire).is_err());
    assert!(matches!(
        evaluate_release(&input),
        ReleaseEvaluationOutcome::Error(_)
    ));
}

#[test]
fn release_input_matches_schema_at_issuer_count_boundary() {
    let mut input = positive_release();
    input.context.trusted_grant_issuers = (0..64).map(|n| format!("issuer-{n}")).collect();
    let wire = serde_json::to_vec(&input).expect("serialize at limit");
    assert!(parse_and_validate_release_input(&wire).is_ok());
    input
        .context
        .trusted_grant_issuers
        .push("issuer-64".to_owned());
    let wire = serde_json::to_vec(&input).expect("serialize over limit");
    assert!(parse_and_validate_release_input(&wire).is_err());
}

#[test]
fn typed_release_matches_schema_at_issuer_count_boundary() {
    let mut input = positive_release();
    input.context.trusted_grant_issuers = (0..65).map(|n| format!("issuer-{n}")).collect();
    assert!(matches!(
        evaluate_release(&input),
        ReleaseEvaluationOutcome::Error(_)
    ));
}

#[test]
fn merge_input_and_typed_evaluator_match_schema_at_issuer_count_boundary() {
    let mut input = positive_merge();
    input.context.trusted_grant_issuers = (0..64).map(|n| format!("issuer-{n}")).collect();
    let wire = serde_json::to_vec(&input).expect("serialize merge at limit");
    assert!(parse_and_validate_input(&wire).is_ok());
    assert!(matches!(evaluate(&input), EvaluationOutcome::Receipt(_)));

    input
        .context
        .trusted_grant_issuers
        .push("issuer-64".to_owned());
    let over_wire = serde_json::to_vec(&input).expect("serialize merge over limit");
    assert!(parse_and_validate_input(&over_wire).is_err());
    assert!(matches!(evaluate(&input), EvaluationOutcome::Error(_)));
}

#[test]
fn as_of_context_rejects_window_end_after_evaluation_tick_across_merge_and_release() {
    // Merge: evaluation_tick (94) < window_end_tick (100) must fail closed in both wire and typed APIs.
    let mut merge = positive_merge();
    merge.context.evaluation_tick = 94;
    let merge_wire = serde_json::to_vec(&merge).expect("serialize inconsistent merge context");
    assert!(parse_and_validate_input(&merge_wire).is_err());
    assert!(matches!(
        evaluate(&merge),
        EvaluationOutcome::Error(err) if err.error_category == "invalid-context"
    ));

    // Release: evaluation_tick (950) < window_end_tick (1000) must fail closed in both wire and typed APIs.
    let mut release = positive_release();
    release.context.evaluation_tick = 950;
    let rel_wire = serde_json::to_vec(&release).expect("serialize inconsistent release context");
    assert!(parse_and_validate_release_input(&rel_wire).is_err());
    assert!(matches!(
        evaluate_release(&release),
        ReleaseEvaluationOutcome::Error(err) if err.error_category == "invalid-context"
    ));
}

#[test]
fn receipt_commits_to_full_evaluation_input_digest_while_preserving_observation_order_invariance() {
    let base = positive_merge();
    let base_bytes = encode_canonical_jcs(&evaluate(&base)).expect("encode base receipt");
    let base_digest = sha256_hex(&base_bytes);

    // Permuting observations must preserve byte-identical canonical receipt.
    let mut reversed = base.clone();
    reversed.observations.reverse();
    let reversed_bytes =
        encode_canonical_jcs(&evaluate(&reversed)).expect("encode reversed receipt");
    assert_eq!(base_bytes, reversed_bytes);

    // Adding an unused permitted producer to context.trusted_producers must change the receipt digest.
    let mut extra_producer = base.clone();
    extra_producer
        .context
        .trusted_producers
        .entry("ci".to_owned())
        .or_default()
        .push("unused-second-runner".to_owned());
    let extra_producer_digest = sha256_hex(
        &encode_canonical_jcs(&evaluate(&extra_producer)).expect("encode extra producer receipt"),
    );
    assert_ne!(base_digest, extra_producer_digest);

    // Advancing evaluation_tick (even with identical observation window) must change the receipt digest.
    let mut later_eval = base.clone();
    later_eval.context.evaluation_tick = 150;
    let later_eval_digest = sha256_hex(
        &encode_canonical_jcs(&evaluate(&later_eval)).expect("encode later_eval receipt"),
    );
    assert_ne!(base_digest, later_eval_digest);

    // Supplying an unused grant when exception_allowed == false must change the receipt digest.
    let mut unused_grant = base;
    unused_grant.policy.exception_allowed = false;
    let no_grant_digest =
        sha256_hex(&encode_canonical_jcs(&evaluate(&unused_grant)).expect("encode no_grant"));
    unused_grant.grant = Some(ExceptionGrant {
        issuer: "lead".to_owned(),
        policy: unused_grant.policy.id.clone(),
        subject: unused_grant.subject.id.clone(),
        obligation: "ci".to_owned(),
        first_tick: 80,
        last_tick: 100,
        reason: "unused".to_owned(),
        remediation: "none".to_owned(),
    });
    let with_unused_grant_digest =
        sha256_hex(&encode_canonical_jcs(&evaluate(&unused_grant)).expect("encode unused_grant"));
    assert_ne!(no_grant_digest, with_unused_grant_digest);

    // Release receipts must also commit to unused context changes via evaluation_input_digest.
    let rel_base = positive_release();
    let rel_base_digest =
        sha256_hex(&encode_canonical_jcs(&evaluate_release(&rel_base)).expect("encode rel_base"));
    let mut rel_extra_issuer = rel_base;
    rel_extra_issuer
        .context
        .trusted_grant_issuers
        .push("unused-release-issuer".to_owned());
    let rel_extra_digest = sha256_hex(
        &encode_canonical_jcs(&evaluate_release(&rel_extra_issuer)).expect("encode rel_extra"),
    );
    assert_ne!(rel_base_digest, rel_extra_digest);
}

#[test]
fn typed_evaluators_reject_unsafe_integers_and_empty_strings_uniformly() {
    let mut unsafe_merge = positive_merge();
    unsafe_merge.context.evaluation_tick = JCS_MAX_SAFE_INT + 1;
    assert!(matches!(
        evaluate(&unsafe_merge),
        EvaluationOutcome::Error(_)
    ));

    let mut empty_subject = positive_merge();
    empty_subject.subject.repository.clear();
    assert!(matches!(
        evaluate(&empty_subject),
        EvaluationOutcome::Error(_)
    ));

    let mut unsafe_release = positive_release();
    unsafe_release.context.evaluation_tick = JCS_MAX_SAFE_INT + 1;
    assert!(matches!(
        evaluate_release(&unsafe_release),
        ReleaseEvaluationOutcome::Error(_)
    ));
}

fn ci_input() -> MergeInput {
    let mut input = positive_merge();
    input.policy.required = vec!["ci".to_owned()];
    input.policy.exception_allowed = false;
    input.context.trusted_grant_issuers.clear();
    input
}

fn check(id: &str, name: &str, attempt: i64, outcome: &str) -> GitHubCheckRun {
    GitHubCheckRun {
        id: id.to_owned(),
        name: name.to_owned(),
        head_sha: "H2".to_owned(),
        integration_sha: "I2".to_owned(),
        app_slug: "runner".to_owned(),
        run_attempt: attempt,
        completed_tick: if attempt == 1 { 90 } else { 95 },
        conclusion: outcome.to_owned(),
    }
}

fn github_input(
    runs: Vec<GitHubCheckRun>,
    count: u64,
) -> Result<MergeInput, axio_adapters::AdapterError> {
    let seed = ci_input();
    let snapshot = GitHubSnapshot {
        pull_request: GitHubPullRequestSnapshot {
            repository: seed.subject.repository,
            number: seed.subject.pull_request,
            base_ref: seed.subject.target,
            base_sha: seed.subject.base,
            head_sha: seed.subject.head,
            merge_commit_sha: seed.subject.integration,
            captured_tick: 100,
        },
        check_runs: GitHubCheckRunPage {
            runs,
            total_count: count,
            page: 1,
            pages_total: 1,
            truncated: false,
        },
        reviews: GitHubReviewPage {
            reviews: vec![],
            truncated: false,
        },
        threads: GitHubThreadPage {
            unresolved_count: 0,
            truncated: false,
            observed_tick: 98,
            producer: "threads".to_owned(),
        },
    };
    normalize_github_snapshot(&snapshot, seed.policy, seed.context, None)
}

fn confirms(input: &MergeInput) -> bool {
    matches!(evaluate(input), EvaluationOutcome::Receipt(r) if r.effective_eligibility)
}

#[test]
fn github_same_check_rerun_is_a_positive_control() {
    let input = github_input(
        vec![
            check("10", "unit", 1, "failure"),
            check("11", "unit", 2, "success"),
        ],
        2,
    )
    .expect("complete ci");
    assert!(confirms(&input));
}

#[test]
fn github_a_rerun_does_not_repair_a_different_required_check() {
    // This fixture assumes that the ci projection represents all listed checks.
    let input = github_input(
        vec![
            check("10", "lint", 1, "failure"),
            check("11", "unit", 2, "success"),
        ],
        2,
    );
    assert!(!input.as_ref().is_ok_and(confirms));
}

#[test]
fn github_page_cardinality_requires_equality_in_both_directions() {
    let pair = vec![
        check("10", "lint", 1, "success"),
        check("11", "unit", 1, "success"),
    ];
    assert!(confirms(
        &github_input(pair.clone(), 2).expect("exact count")
    ));
    for total in [3, 1] {
        let input = github_input(pair.clone(), total);
        assert!(
            !input.as_ref().is_ok_and(confirms),
            "observed 2, expected {total}"
        );
    }
}

fn taskalisk_run(
    id: &str,
    name: &str,
    state: TaskaliskCheckState,
    attempt: i64,
) -> TaskaliskHeadCheck {
    TaskaliskHeadCheck {
        id: id.to_owned(),
        name: name.to_owned(),
        kind: TaskaliskCheckKind::CheckRun,
        state,
        producer: "runner".to_owned(),
        head_sha: "H2".to_owned(),
        integration_sha: "I2".to_owned(),
        attempt,
        observed_tick: 95,
        required: true,
        complete: true,
    }
}

fn taskalisk_input(
    checks: Vec<TaskaliskHeadCheck>,
) -> Result<MergeInput, axio_adapters::AdapterError> {
    let seed = ci_input();
    let snapshot = TaskaliskObservationSnapshot {
        repository: seed.subject.repository,
        pull_request: seed.subject.pull_request,
        base_ref: seed.subject.target,
        base_sha: seed.subject.base,
        head_now_sha: seed.subject.head.clone(),
        head_sha: seed.subject.head,
        integration_sha: seed.subject.integration,
        cross_repository: false,
        collection_complete: true,
        captured_tick: 100,
        checks,
        review_receipts: vec![],
        threads: TaskaliskThreadSummary {
            unresolved_count: 0,
            open_review_requests: 0,
            observed_tick: 98,
            producer: "threads".to_owned(),
            complete: true,
        },
    };
    normalize_taskalisk_snapshot(&snapshot, seed.policy, seed.context, None)
}

#[test]
fn taskalisk_supersession_respects_check_identity_and_candidate() {
    let mut rows = vec![
        taskalisk_run("10", "lint", TaskaliskCheckState::Failed, 1),
        taskalisk_run("11", "unit", TaskaliskCheckState::Passed, 1),
    ];
    assert!(!confirms(
        &taskalisk_input(rows.clone()).expect("two checks")
    ));
    let mut rerun = taskalisk_run("12", "lint", TaskaliskCheckState::Passed, 2);
    rows.push(rerun.clone());
    assert!(confirms(
        &taskalisk_input(rows.clone()).expect("same-head rerun")
    ));
    let _ = rows.pop();
    rerun.head_sha = "different-head".to_owned();
    rows.push(rerun);
    assert!(!taskalisk_input(rows).as_ref().is_ok_and(confirms));
}

#[test]
fn taskalisk_multi_reviewer_attempts_do_not_supersede_across_reviewers_or_wrong_heads() {
    let mut seed = positive_merge();
    seed.policy.required = vec!["review".to_owned()];
    seed.policy.exception_allowed = false;
    seed.context.trusted_producers.insert(
        "review".to_owned(),
        vec!["alice".to_owned(), "bob".to_owned()],
    );

    let review_row = |id: &str, reviewer: &str, head: &str, decision: &str, attempt: i64| {
        TaskaliskReviewReceipt {
            id: id.to_owned(),
            reviewer: reviewer.to_owned(),
            head_sha: head.to_owned(),
            decision: decision.to_owned(),
            scope: TaskaliskReviewScope::Full,
            open_findings: Some(0),
            submitted_tick: 95,
            attempt,
            complete: true,
        }
    };

    let build_snap = |receipts: Vec<TaskaliskReviewReceipt>| TaskaliskObservationSnapshot {
        repository: seed.subject.repository.clone(),
        pull_request: seed.subject.pull_request,
        base_ref: seed.subject.target.clone(),
        base_sha: seed.subject.base.clone(),
        head_now_sha: seed.subject.head.clone(),
        head_sha: seed.subject.head.clone(),
        integration_sha: seed.subject.integration.clone(),
        cross_repository: false,
        collection_complete: true,
        captured_tick: 100,
        checks: vec![],
        review_receipts: receipts,
        threads: TaskaliskThreadSummary {
            unresolved_count: 0,
            open_review_requests: 0,
            observed_tick: 98,
            producer: "threads".to_owned(),
            complete: true,
        },
    };

    // Reviewer Bob at attempt 2 must not supersede Reviewer Alice's CHANGES_REQUIRED at attempt 1.
    let snap_cross = build_snap(vec![
        review_row("r1", "alice", "H2", "CHANGES_REQUIRED", 1),
        review_row("r2", "bob", "H2", "READY", 2),
    ]);
    let input_cross =
        normalize_taskalisk_snapshot(&snap_cross, seed.policy.clone(), seed.context.clone(), None)
            .expect("normalize two reviewers");
    assert!(!confirms(&input_cross));

    // Same reviewer Alice rerunning READY at attempt 2 on H2 DOES supersede Alice's attempt 1.
    let snap_same = build_snap(vec![
        review_row("r1", "alice", "H2", "CHANGES_REQUIRED", 1),
        review_row("r2", "bob", "H2", "READY", 1),
        review_row("r3", "alice", "H2", "READY", 2),
    ]);
    let input_same =
        normalize_taskalisk_snapshot(&snap_same, seed.policy.clone(), seed.context.clone(), None)
            .expect("normalize alice rerun on H2");
    assert!(confirms(&input_same));

    // Adding an irrelevant Alice READY at attempt 2 on "different-head" must NOT drop Alice's H2 failure.
    let snap_wrong_head = build_snap(vec![
        review_row("r1", "alice", "H2", "CHANGES_REQUIRED", 1),
        review_row("r2", "bob", "H2", "READY", 1),
        review_row("r3", "alice", "different-head", "READY", 2),
    ]);
    let input_wrong_head =
        normalize_taskalisk_snapshot(&snap_wrong_head, seed.policy, seed.context, None)
            .expect("normalize alice rerun on different-head");
    assert!(!confirms(&input_wrong_head));
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "end-to-end test covers missing required members, ambiguous check names, permitted producers vs required participants, and per-member Policy obligations"
)]
fn decision_5_required_members_permitted_producers_and_ambiguous_mappings_behave_normatively() {
    let seed = ci_input();
    let base_pr = GitHubPullRequestSnapshot {
        repository: seed.subject.repository.clone(),
        number: seed.subject.pull_request,
        base_ref: seed.subject.target.clone(),
        base_sha: seed.subject.base.clone(),
        head_sha: seed.subject.head.clone(),
        merge_commit_sha: seed.subject.integration.clone(),
        captured_tick: 100,
    };

    // 1. Missing required check in expected member roster must keep ci unestablished (Unknown).
    let only_unit = GitHubSnapshot {
        pull_request: base_pr.clone(),
        check_runs: GitHubCheckRunPage {
            runs: vec![check("11", "unit", 1, "success")],
            total_count: 1,
            page: 1,
            pages_total: 1,
            truncated: false,
        },
        reviews: GitHubReviewPage {
            reviews: vec![],
            truncated: false,
        },
        threads: GitHubThreadPage {
            unresolved_count: 0,
            truncated: false,
            observed_tick: 98,
            producer: "threads".to_owned(),
        },
    };
    let expected_two_checks = GitHubRequiredMembers {
        required_checks: vec![
            ExpectedCheckMember::Qualified {
                producer: "runner".to_owned(),
                name: "lint".to_owned(),
            },
            ExpectedCheckMember::Qualified {
                producer: "runner".to_owned(),
                name: "unit".to_owned(),
            },
        ],
        required_reviewers: BTreeSet::new(),
    };
    let missing_lint_input = normalize_github_snapshot_with_members(
        &only_unit,
        seed.policy.clone(),
        seed.context.clone(),
        None,
        &expected_two_checks,
    )
    .expect("normalize missing lint");
    assert!(!confirms(&missing_lint_input));

    // 2. Ambiguous unqualified check name across two permitted producers remains unestablished.
    let mut two_producers_ctx = seed.context.clone();
    two_producers_ctx.trusted_producers.insert(
        "ci".to_owned(),
        vec!["runner".to_owned(), "runner-two".to_owned()],
    );
    let mut second_lint = check("12", "lint", 1, "success");
    second_lint.app_slug = "runner-two".to_owned();
    let ambiguous_snap = GitHubSnapshot {
        pull_request: base_pr.clone(),
        check_runs: GitHubCheckRunPage {
            runs: vec![check("10", "lint", 1, "success"), second_lint],
            total_count: 2,
            page: 1,
            pages_total: 1,
            truncated: false,
        },
        reviews: GitHubReviewPage {
            reviews: vec![],
            truncated: false,
        },
        threads: GitHubThreadPage {
            unresolved_count: 0,
            truncated: false,
            observed_tick: 98,
            producer: "threads".to_owned(),
        },
    };
    let ambiguous_members = GitHubRequiredMembers {
        required_checks: vec![ExpectedCheckMember::ByName("lint".to_owned())],
        required_reviewers: BTreeSet::new(),
    };
    let ambiguous_input = normalize_github_snapshot_with_members(
        &ambiguous_snap,
        seed.policy.clone(),
        two_producers_ctx,
        None,
        &ambiguous_members,
    )
    .expect("normalize ambiguous check name");
    assert!(!confirms(&ambiguous_input));

    // 3. Permitted producers vs. required participants on reviews:
    // Two permitted reviewers in trusted_producers with ONE reporting is Eligible when
    // required_reviewers is empty, and Ineligible when BOTH are required participants.
    let mut review_policy = seed.policy.clone();
    review_policy.required = vec!["review".to_owned()];
    let mut review_ctx = seed.context.clone();
    review_ctx.trusted_producers.insert(
        "review".to_owned(),
        vec!["alice".to_owned(), "bob".to_owned()],
    );
    let one_reviewer_snap = GitHubSnapshot {
        pull_request: base_pr.clone(),
        check_runs: GitHubCheckRunPage {
            runs: vec![],
            total_count: 0,
            page: 1,
            pages_total: 1,
            truncated: false,
        },
        reviews: GitHubReviewPage {
            reviews: vec![GitHubReview {
                id: "rev-1".to_owned(),
                author_login: "alice".to_owned(),
                commit_id: "H2".to_owned(),
                state: "APPROVED".to_owned(),
                submitted_tick: 95,
            }],
            truncated: false,
        },
        threads: GitHubThreadPage {
            unresolved_count: 0,
            truncated: false,
            observed_tick: 98,
            producer: "threads".to_owned(),
        },
    };
    let permitted_only = normalize_github_snapshot(
        &one_reviewer_snap,
        review_policy.clone(),
        review_ctx.clone(),
        None,
    )
    .expect("permitted producers only");
    assert!(confirms(&permitted_only));

    let both_required_members = GitHubRequiredMembers {
        required_checks: vec![],
        required_reviewers: BTreeSet::from(["alice".to_owned(), "bob".to_owned()]),
    };
    let missing_bob = normalize_github_snapshot_with_members(
        &one_reviewer_snap,
        review_policy,
        review_ctx,
        None,
        &both_required_members,
    )
    .expect("both reviewers required");
    assert!(!confirms(&missing_bob));

    // 4. Direct per-member obligation IDs in Policy (`ci:runner/lint`, `ci:runner/unit`) keep
    // distinct attempt sequences, preserve underlying superseded observations, and require both.
    let mut per_check_policy = seed.policy;
    per_check_policy.required = vec!["ci:runner/lint".to_owned(), "ci:runner/unit".to_owned()];
    let check_spec = ObligationSpec {
        positive_outcomes: vec!["success".to_owned(), "pass".to_owned()],
        adverse_outcomes: vec!["failure".to_owned(), "fail".to_owned()],
    };
    per_check_policy.obligation_specs = Some(BTreeMap::from([
        ("ci:runner/lint".to_owned(), check_spec.clone()),
        ("ci:runner/unit".to_owned(), check_spec),
    ]));
    let mut per_check_ctx = seed.context;
    per_check_ctx
        .trusted_producers
        .insert("ci:runner/lint".to_owned(), vec!["runner".to_owned()]);
    per_check_ctx
        .trusted_producers
        .insert("ci:runner/unit".to_owned(), vec!["runner".to_owned()]);

    let per_check_snap = GitHubSnapshot {
        pull_request: base_pr,
        check_runs: GitHubCheckRunPage {
            runs: vec![
                check("10", "lint", 1, "failure"),
                check("11", "unit", 1, "failure"),
                check("12", "unit", 2, "success"),
            ],
            total_count: 3,
            page: 1,
            pages_total: 1,
            truncated: false,
        },
        reviews: GitHubReviewPage {
            reviews: vec![],
            truncated: false,
        },
        threads: GitHubThreadPage {
            unresolved_count: 0,
            truncated: false,
            observed_tick: 98,
            producer: "threads".to_owned(),
        },
    };
    let per_check_input =
        normalize_github_snapshot(&per_check_snap, per_check_policy, per_check_ctx, None)
            .expect("per-check policy normalization");
    // Underlying superseded observation ("11" attempt 1) is preserved in observations for replay!
    assert_eq!(
        per_check_input
            .observations
            .iter()
            .filter(|o| o.obligation.starts_with("ci:runner/"))
            .count(),
        3
    );
    let EvaluationOutcome::Receipt(per_check_receipt) = evaluate(&per_check_input) else {
        panic!("expected receipt");
    };
    assert!(!per_check_receipt.effective_eligibility);
    assert_eq!(
        per_check_receipt
            .obligations
            .iter()
            .find(|o| o.id == "ci:runner/lint")
            .unwrap()
            .state,
        ObligationState::Failed
    );
    assert_eq!(
        per_check_receipt
            .obligations
            .iter()
            .find(|o| o.id == "ci:runner/unit")
            .unwrap()
            .state,
        ObligationState::Met
    );

    // Taskalisk expected-member roster also fails closed when a required check is missing.
    let taskalisk_expected = TaskaliskRequiredMembers {
        required_checks: vec![
            ExpectedCheckMember::Qualified {
                producer: "runner".to_owned(),
                name: "lint".to_owned(),
            },
            ExpectedCheckMember::Qualified {
                producer: "runner".to_owned(),
                name: "unit".to_owned(),
            },
        ],
        required_reviewers: BTreeSet::new(),
    };
    let tk_seed = ci_input();
    let tk_snap = TaskaliskObservationSnapshot {
        repository: tk_seed.subject.repository,
        pull_request: tk_seed.subject.pull_request,
        base_ref: tk_seed.subject.target,
        base_sha: tk_seed.subject.base,
        head_now_sha: tk_seed.subject.head.clone(),
        head_sha: tk_seed.subject.head,
        integration_sha: tk_seed.subject.integration,
        cross_repository: false,
        collection_complete: true,
        captured_tick: 100,
        checks: vec![taskalisk_run("11", "unit", TaskaliskCheckState::Passed, 1)],
        review_receipts: vec![],
        threads: TaskaliskThreadSummary {
            unresolved_count: 0,
            open_review_requests: 0,
            observed_tick: 98,
            producer: "threads".to_owned(),
            complete: true,
        },
    };
    let tk_missing_lint = normalize_taskalisk_snapshot_with_members(
        &tk_snap,
        tk_seed.policy,
        tk_seed.context,
        None,
        &taskalisk_expected,
    )
    .expect("taskalisk missing lint");
    assert!(!confirms(&tk_missing_lint));
}
