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

#[test]
fn github_duplicate_check_name_and_attempt_across_distinct_run_ids_fails_closed() {
    let seed = ci_input();
    let pr = GitHubPullRequestSnapshot {
        repository: seed.subject.repository.clone(),
        number: seed.subject.pull_request,
        base_ref: seed.subject.target.clone(),
        base_sha: seed.subject.base.clone(),
        head_sha: seed.subject.head.clone(),
        merge_commit_sha: seed.subject.integration.clone(),
        captured_tick: 100,
    };
    let snap = GitHubSnapshot {
        pull_request: pr,
        check_runs: GitHubCheckRunPage {
            runs: vec![
                check("wf1-100", "unit", 1, "success"),
                check("wf2-200", "unit", 1, "success"),
            ],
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

    // Aggregate "ci" must fail closed to Unknown when two distinct run.ids collide on (app_slug, name, run_attempt).
    let agg_input =
        normalize_github_snapshot(&snap, seed.policy.clone(), seed.context.clone(), None)
            .expect("normalize colliding aggregate ci");
    let EvaluationOutcome::Receipt(agg_rec) = evaluate(&agg_input) else {
        panic!("expected receipt");
    };
    assert!(!agg_rec.effective_eligibility);
    assert_eq!(agg_rec.obligations[0].state, ObligationState::Unknown);

    // Per-member qualified "ci:runner/unit" and unqualified "ci/unit" must also fail closed to Unknown.
    for ob_id in ["ci:runner/unit", "ci/unit"] {
        let mut pol = seed.policy.clone();
        pol.required = vec![ob_id.to_owned()];
        pol.nonwaivable = vec![ob_id.to_owned()];
        pol.obligation_specs = Some(BTreeMap::from([(
            ob_id.to_owned(),
            ObligationSpec {
                positive_outcomes: vec!["success".to_owned()],
                adverse_outcomes: vec!["failure".to_owned()],
            },
        )]));
        let mut ctx = seed.context.clone();
        ctx.trusted_producers
            .insert(ob_id.to_owned(), vec!["runner".to_owned()]);
        let member_input = normalize_github_snapshot(&snap, pol, ctx, None)
            .expect("normalize colliding member ci");
        let EvaluationOutcome::Receipt(member_rec) = evaluate(&member_input) else {
            panic!("expected receipt");
        };
        assert!(
            !member_rec.effective_eligibility,
            "duplicate (app_slug, name, run_attempt) must fail closed for {ob_id}"
        );
        assert_eq!(member_rec.obligations[0].state, ObligationState::Unknown);
    }
}

fn assert_cross_surface_eval_error(
    tmp: &std::path::Path,
    label: &str,
    case_input: &MergeInput,
    expected_cat: &str,
    expected_reason: &str,
) {
    use std::process::Command;

    let EvaluationOutcome::Error(typed_err) = evaluate(case_input) else {
        panic!("{label}: typed evaluate must return Error");
    };
    assert_eq!(typed_err.error_category, expected_cat, "{label}");
    assert_eq!(typed_err.reason, expected_reason, "{label}");
    assert_eq!(typed_err.subject_id.as_deref(), Some("S-pos-1"), "{label}");
    assert_eq!(typed_err.policy_id.as_deref(), Some("standard"), "{label}");

    let bundle_path = tmp.join(format!("{label}.json"));
    std::fs::write(&bundle_path, serde_json::to_vec(case_input).unwrap()).unwrap();
    let cli_out = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args(["evaluate", "--bundle", bundle_path.to_str().unwrap()])
        .output()
        .expect("run axio evaluate");
    assert_eq!(cli_out.status.code(), Some(2), "{label}");
    let cli_err: axio_core::EvaluationError =
        serde_json::from_slice(&cli_out.stderr).expect("parse CLI EvaluationError");
    assert_eq!(cli_err, typed_err, "{label}: CLI vs typed mismatch");

    let py_out = Command::new("python3")
        .args([
            "-c",
            "import json, sys; from pathlib import Path; sys.path.insert(0, 'contracts/v1'); \
             import validate_independent as m; \
             reg = json.loads(Path('contracts/v1/obligation-registry.json').read_text()); \
             builtins = reg['evaluator_semantics']['axio.merge.eval/1']['builtin_obligations']; \
             doc = json.loads(Path(sys.argv[1]).read_text()); \
             print(json.dumps(m._evaluate_merge_input_independent(doc, builtins)))",
            bundle_path.to_str().unwrap(),
        ])
        .output()
        .expect("run python _evaluate_merge_input_independent");
    assert!(py_out.status.success(), "{label}: python failed");
    let py_err: axio_core::EvaluationError =
        serde_json::from_slice(&py_out.stdout).expect("parse Python EvaluationError");
    assert_eq!(py_err, typed_err, "{label}: Python vs typed mismatch");
}

#[test]
fn cross_surface_evaluation_errors_match_across_cli_typed_rust_and_python() {
    let tmp = tempfile::TempDir::new().expect("tempdir");

    let mut depth_33 = positive_merge();
    let mut specs = BTreeMap::new();
    let mut deps = BTreeMap::new();
    for idx in 0..=33 {
        let name = format!("ob_{idx:02}");
        specs.insert(
            name.clone(),
            ObligationSpec {
                positive_outcomes: vec!["pass".to_owned()],
                adverse_outcomes: vec!["fail".to_owned()],
            },
        );
        if idx > 0 {
            deps.insert(name, vec![format!("ob_{:02}", idx - 1)]);
        }
    }
    depth_33.policy.required = vec!["ob_33".to_owned()];
    depth_33.policy.nonwaivable = vec!["ob_00".to_owned()];
    depth_33.policy.obligation_specs = Some(specs);
    depth_33.policy.dependencies = deps;

    let mut ob_65 = positive_merge();
    let specs_65: BTreeMap<String, ObligationSpec> = (0..65)
        .map(|idx| {
            (
                format!("ob_{idx:02}"),
                ObligationSpec {
                    positive_outcomes: vec!["pass".to_owned()],
                    adverse_outcomes: vec!["fail".to_owned()],
                },
            )
        })
        .collect();
    ob_65.policy.required = specs_65.keys().cloned().collect();
    ob_65.policy.nonwaivable = vec!["ob_00".to_owned()];
    ob_65.policy.obligation_specs = Some(specs_65);

    let mut issuers_65 = positive_merge();
    issuers_65.context.trusted_grant_issuers = (0..65).map(|idx| format!("issuer-{idx}")).collect();

    let mut bad_window = positive_merge();
    bad_window.context.window_end_tick = bad_window.context.evaluation_tick + 5;

    for (label, case_input, expected_cat, expected_reason) in [
        (
            "dep-depth-33",
            &depth_33,
            "resource-limit-exceeded",
            "policy.dependency_depth_exceeded",
        ),
        (
            "obligations-65",
            &ob_65,
            "resource-limit-exceeded",
            "policy.obligations_limit_exceeded",
        ),
        (
            "issuers-65",
            &issuers_65,
            "resource-limit-exceeded",
            "input.resource_limit_exceeded",
        ),
        (
            "invalid-window",
            &bad_window,
            "invalid-context",
            "context.invalid_window",
        ),
    ] {
        assert_cross_surface_eval_error(
            tmp.path(),
            label,
            case_input,
            expected_cat,
            expected_reason,
        );
    }
}

#[test]
fn python_independent_merge_evaluator_rejects_structural_violations_including_under_optimize() {
    use std::process::Command;

    for flag in ["-B", "-O"] {
        let out = Command::new("python3")
            .args([
                flag,
                "-c",
                r#"
import copy, json
from pathlib import Path
import sys
sys.path.insert(0, "contracts/v1")
import validate_independent as m

reg = json.loads(Path("contracts/v1/obligation-registry.json").read_text())
builtins = reg["evaluator_semantics"]["axio.merge.eval/1"]["builtin_obligations"]
golden = json.loads(Path("contracts/v1/golden-vectors.json").read_text())
base = next(v["document"] for v in golden["vectors"] if v["id"] == "merge-input-valid")

cases = []
c_dup_iss = copy.deepcopy(base)
c_dup_iss["context"]["trusted_grant_issuers"] = ["owner", "owner"]
cases.append(("dup-issuers", c_dup_iss, "invalid-input", "input.validation_failed"))

c_bool = copy.deepcopy(base)
c_bool["context"]["evaluation_tick"] = True
cases.append(("bool-tick", c_bool, "invalid-input", "input.validation_failed"))

c_empty = copy.deepcopy(base)
c_empty["subject"]["repository"] = ""
cases.append(("empty-repo", c_empty, "invalid-input", "input.validation_failed"))

c_unsafe = copy.deepcopy(base)
c_unsafe["context"]["evaluation_tick"] = 9007199254740992
cases.append(("unsafe-tick", c_unsafe, "invalid-input", "input.unsafe_integer"))

for name, doc, exp_cat, exp_reason in cases:
    res = m._evaluate_merge_input_independent(doc, builtins)
    assert res.get("result_kind") == "evaluation_error", f"{name}: got {res}"
    assert res.get("error_category") == exp_cat, f"{name}: got {res}"
    assert res.get("reason") == exp_reason, f"{name}: got {res}"
"#,
            ])
            .output()
            .expect("run python negative check");
        assert!(
            out.status.success(),
            "python3 {flag} negative checks failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

fn run_py_release_verifier(
    receipt: &std::path::Path,
    bundle: Option<&std::path::Path>,
    arts: &std::path::Path,
) -> std::process::Output {
    let mut cmd = std::process::Command::new("python3");
    cmd.args([
        "contracts/v1/verify_release_independent.py",
        "--receipt",
        receipt.to_str().unwrap(),
        "--artifacts-dir",
        arts.to_str().unwrap(),
        "--json",
    ]);
    if let Some(b) = bundle {
        cmd.args(["--bundle", b.to_str().unwrap()]);
    }
    cmd.output().expect("run verify_release_independent.py")
}

#[test]
fn verify_release_independent_replays_bundle_and_rejects_forged_or_cross_subject_receipts() {
    use std::fs;
    use std::process::Command;

    let tmp = tempfile::TempDir::new().expect("tempdir");
    let valid_bundle_path = std::path::Path::new("examples/release-acceptance/release-input.json");
    let valid_art_dir = std::path::Path::new("examples/release-acceptance/artifacts");

    let valid_rec_path = tmp.path().join("valid-rec.json");
    let valid_intoto_path = tmp.path().join("valid-rec.intoto.json");
    let eval_out = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "evaluate-release",
            "--bundle",
            valid_bundle_path.to_str().unwrap(),
            "--out",
            valid_rec_path.to_str().unwrap(),
            "--in-toto",
            valid_intoto_path.to_str().unwrap(),
        ])
        .output()
        .expect("evaluate-release");
    assert_eq!(eval_out.status.code(), Some(0));

    assert!(
        run_py_release_verifier(&valid_rec_path, Some(valid_bundle_path), valid_art_dir)
            .status
            .success()
    );
    assert!(
        run_py_release_verifier(&valid_intoto_path, Some(valid_bundle_path), valid_art_dir)
            .status
            .success()
    );

    // 1. Forged positive receipt on an ineligible ("vulnerable") bundle MUST be rejected.
    let mut vuln_bundle: Value =
        serde_json::from_slice(&fs::read(valid_bundle_path).unwrap()).unwrap();
    vuln_bundle["observations"][0]["outcome"] = serde_json::json!("vulnerable");
    let vuln_bundle_path = tmp.path().join("vuln-bundle.json");
    let vuln_rec_path = tmp.path().join("vuln-rec.json");
    fs::write(&vuln_bundle_path, serde_json::to_vec(&vuln_bundle).unwrap()).unwrap();
    let vuln_eval = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "evaluate-release",
            "--bundle",
            vuln_bundle_path.to_str().unwrap(),
            "--out",
            vuln_rec_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(vuln_eval.status.code(), Some(1));
    let mut forged_rec: Value = serde_json::from_slice(&fs::read(&vuln_rec_path).unwrap()).unwrap();
    forged_rec["ordinary_eligibility"] = serde_json::json!(true);
    forged_rec["effective_eligibility"] = serde_json::json!(true);
    forged_rec["obligations"][0]["state"] = serde_json::json!("met");
    forged_rec["obligations"][0]["reason"] = serde_json::json!("evidence.satisfied");
    let forged_rec_path = tmp.path().join("forged-rec.json");
    fs::write(&forged_rec_path, serde_json::to_vec(&forged_rec).unwrap()).unwrap();
    assert!(
        !run_py_release_verifier(&forged_rec_path, Some(&vuln_bundle_path), valid_art_dir)
            .status
            .success()
    );

    // 2. Cross-subject substitution receipt carrying valid bundle digests MUST be rejected.
    let mut cross_subj_rec: Value =
        serde_json::from_slice(&fs::read(&valid_rec_path).unwrap()).unwrap();
    cross_subj_rec["version"] = serde_json::json!("9.9.9-backdoor");
    let cross_subj_path = tmp.path().join("cross-subj-rec.json");
    fs::write(
        &cross_subj_path,
        serde_json::to_vec(&cross_subj_rec).unwrap(),
    )
    .unwrap();
    assert!(
        !run_py_release_verifier(&cross_subj_path, Some(valid_bundle_path), valid_art_dir)
            .status
            .success()
    );
}

#[test]
fn verify_release_independent_rejects_malformed_bundles_and_undeclared_artifacts_and_matches_permutations()
 {
    use std::fs;
    use std::process::Command;

    let tmp = tempfile::TempDir::new().expect("tempdir");
    let valid_bundle_path = std::path::Path::new("examples/release-acceptance/release-input.json");
    let valid_art_dir = std::path::Path::new("examples/release-acceptance/artifacts");
    let valid_rec_path = tmp.path().join("valid-rec.json");
    let eval_out = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "evaluate-release",
            "--bundle",
            valid_bundle_path.to_str().unwrap(),
            "--out",
            valid_rec_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval_out.status.code(), Some(0));

    let mut null_obs_bundle: Value =
        serde_json::from_slice(&fs::read(valid_bundle_path).unwrap()).unwrap();
    null_obs_bundle["observations"]
        .as_array_mut()
        .unwrap()
        .push(Value::Null);
    let null_obs_path = tmp.path().join("null-obs-bundle.json");
    fs::write(
        &null_obs_path,
        serde_json::to_vec(&null_obs_bundle).unwrap(),
    )
    .unwrap();
    let null_obs_out =
        run_py_release_verifier(&valid_rec_path, Some(&null_obs_path), valid_art_dir);
    assert!(!null_obs_out.status.success());
    let err_json: Value = serde_json::from_slice(&null_obs_out.stderr).unwrap();
    assert_eq!(err_json["verified"], serde_json::json!(false));

    let raw_valid_bundle = fs::read_to_string(valid_bundle_path).unwrap();
    let unsafe_extra_bundle = raw_valid_bundle.replacen(
        "\"schema\": \"axio.release.input/1\"",
        "\"schema\": \"axio.release.input/1\", \"extra_unsafe\": 9007199254740999",
        1,
    );
    let unsafe_extra_path = tmp.path().join("unsafe-extra-bundle.json");
    fs::write(&unsafe_extra_path, unsafe_extra_bundle).unwrap();
    let unsafe_out =
        run_py_release_verifier(&valid_rec_path, Some(&unsafe_extra_path), valid_art_dir);
    assert!(!unsafe_out.status.success());
    let unsafe_err_json: Value = serde_json::from_slice(&unsafe_out.stderr).unwrap();
    assert_eq!(unsafe_err_json["verified"], serde_json::json!(false));

    let polluted_arts = tmp.path().join("polluted-arts");
    fs::create_dir_all(&polluted_arts).unwrap();
    for entry in fs::read_dir(valid_art_dir).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), polluted_arts.join(entry.file_name())).unwrap();
    }
    fs::write(polluted_arts.join("undeclared-trojan.bin"), b"trojan").unwrap();
    assert!(
        !run_py_release_verifier(&valid_rec_path, Some(valid_bundle_path), &polluted_arts)
            .status
            .success()
    );

    let rel_base = parse_and_validate_release_input(&fs::read(valid_bundle_path).unwrap()).unwrap();
    let ReleaseEvaluationOutcome::Receipt(rel_rec_base) = evaluate_release(&rel_base) else {
        panic!("expected release receipt");
    };
    let mut rel_rev = rel_base.clone();
    rel_rev.subject.artifacts.reverse();
    rel_rev.observations.reverse();
    let ReleaseEvaluationOutcome::Receipt(rel_rec_rev) = evaluate_release(&rel_rev) else {
        panic!("expected release receipt");
    };
    assert_eq!(
        rel_rec_base.evaluation_input_digest,
        rel_rec_rev.evaluation_input_digest
    );

    let mut rel_pred_v2 = rel_base;
    rel_pred_v2.observations[0].predicate_type = Some("https://slsa.dev/provenance/v2".to_owned());
    let ReleaseEvaluationOutcome::Receipt(rel_rec_v2) = evaluate_release(&rel_pred_v2) else {
        panic!("expected release receipt");
    };
    assert_ne!(
        rel_rec_base.evaluation_input_digest,
        rel_rec_v2.evaluation_input_digest
    );
    let pred_v2_path = tmp.path().join("rel-pred-v2.json");
    fs::write(&pred_v2_path, serde_json::to_vec(&rel_pred_v2).unwrap()).unwrap();
    let py_digest_out = Command::new("python3")
        .args([
            "-c",
            "import json, sys; from pathlib import Path; sys.path.insert(0, 'contracts/v1'); \
             import verify_release_independent as m; \
             doc = json.loads(Path(sys.argv[1]).read_text()); \
             print(m.compute_release_evaluation_input_digest(doc))",
            pred_v2_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(py_digest_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&py_digest_out.stdout).trim(),
        rel_rec_v2.evaluation_input_digest
    );
}

#[test]
fn adapter_check_collisions_fail_closed_across_reruns_taskalisk_and_slash_delimiters() {
    let seed = ci_input();
    let pr = GitHubPullRequestSnapshot {
        repository: seed.subject.repository.clone(),
        number: seed.subject.pull_request,
        base_ref: seed.subject.target.clone(),
        base_sha: seed.subject.base.clone(),
        head_sha: seed.subject.head.clone(),
        merge_commit_sha: seed.subject.integration.clone(),
        captured_tick: 100,
    };

    // (a) Multi-attempt rerun after same-attempt collision MUST fail closed on qualified ci:runner/unit.
    let snap_rerun = GitHubSnapshot {
        pull_request: pr.clone(),
        check_runs: GitHubCheckRunPage {
            runs: vec![
                check("wf1-100", "unit", 1, "failure"),
                check("wf2-200", "unit", 1, "failure"),
                check("wf2-300", "unit", 2, "success"),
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
    let mut q_pol = seed.policy.clone();
    q_pol.required = vec!["ci:runner/unit".to_owned()];
    q_pol.nonwaivable = vec!["ci:runner/unit".to_owned()];
    q_pol.obligation_specs = Some(BTreeMap::from([(
        "ci:runner/unit".to_owned(),
        ObligationSpec {
            positive_outcomes: vec!["success".to_owned()],
            adverse_outcomes: vec!["failure".to_owned()],
        },
    )]));
    let mut q_ctx = seed.context.clone();
    q_ctx
        .trusted_producers
        .insert("ci:runner/unit".to_owned(), vec!["runner".to_owned()]);
    let q_input = normalize_github_snapshot(&snap_rerun, q_pol.clone(), q_ctx.clone(), None)
        .expect("normalize multi-attempt collision");
    assert!(
        !confirms(&q_input),
        "qualified ci:runner/unit must remain unestablished when workflow collision occurred at attempt 1"
    );

    // (b) Slash delimiter aliasing: ("team", "ci/unit", 1, "failure") vs ("team/ci", "unit", 2, "success")
    let mut r_slash_a = check("s-1", "ci/unit", 1, "failure");
    r_slash_a.app_slug = "team".to_owned();
    let mut r_slash_b = check("s-2", "unit", 2, "success");
    r_slash_b.app_slug = "team/ci".to_owned();
    let snap_slash = GitHubSnapshot {
        pull_request: pr,
        check_runs: GitHubCheckRunPage {
            runs: vec![r_slash_a, r_slash_b],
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
    let mut slash_pol = seed.policy.clone();
    slash_pol.required = vec!["ci:team/ci/unit".to_owned()];
    slash_pol.nonwaivable = vec!["ci:team/ci/unit".to_owned()];
    slash_pol.obligation_specs = Some(BTreeMap::from([(
        "ci:team/ci/unit".to_owned(),
        ObligationSpec {
            positive_outcomes: vec!["success".to_owned()],
            adverse_outcomes: vec!["failure".to_owned()],
        },
    )]));
    let mut slash_ctx = seed.context.clone();
    slash_ctx.trusted_producers.insert(
        "ci:team/ci/unit".to_owned(),
        vec!["team".to_owned(), "team/ci".to_owned()],
    );
    let slash_gh_in =
        normalize_github_snapshot(&snap_slash, slash_pol.clone(), slash_ctx.clone(), None)
            .expect("normalize slash collision");
    assert!(!confirms(&slash_gh_in));
}

#[test]
fn taskalisk_same_attempt_check_id_collisions_fail_closed_across_all_modes() {
    let seed = ci_input();
    let mut q_pol = seed.policy.clone();
    q_pol.required = vec!["ci:runner/unit".to_owned()];
    q_pol.nonwaivable = vec!["ci:runner/unit".to_owned()];
    q_pol.obligation_specs = Some(BTreeMap::from([(
        "ci:runner/unit".to_owned(),
        ObligationSpec {
            positive_outcomes: vec!["success".to_owned()],
            adverse_outcomes: vec!["failure".to_owned()],
        },
    )]));
    let mut q_ctx = seed.context.clone();
    q_ctx
        .trusted_producers
        .insert("ci:runner/unit".to_owned(), vec!["runner".to_owned()]);

    let tk_snap = TaskaliskObservationSnapshot {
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
        checks: vec![
            taskalisk_run("tk-100", "unit", TaskaliskCheckState::Passed, 1),
            taskalisk_run("tk-200", "unit", TaskaliskCheckState::Passed, 1),
        ],
        review_receipts: vec![],
        threads: TaskaliskThreadSummary {
            unresolved_count: 0,
            open_review_requests: 0,
            observed_tick: 98,
            producer: "threads".to_owned(),
            complete: true,
        },
    };
    let tk_agg =
        normalize_taskalisk_snapshot(&tk_snap, seed.policy.clone(), seed.context.clone(), None)
            .unwrap();
    assert!(!confirms(&tk_agg));
    let tk_qual = normalize_taskalisk_snapshot(&tk_snap, q_pol, q_ctx, None).unwrap();
    assert!(!confirms(&tk_qual));

    let mut unq_pol = seed.policy;
    unq_pol.required = vec!["ci/unit".to_owned()];
    unq_pol.nonwaivable = vec!["ci/unit".to_owned()];
    unq_pol.obligation_specs = Some(BTreeMap::from([(
        "ci/unit".to_owned(),
        ObligationSpec {
            positive_outcomes: vec!["success".to_owned()],
            adverse_outcomes: vec!["failure".to_owned()],
        },
    )]));
    let mut unq_ctx = seed.context;
    unq_ctx
        .trusted_producers
        .insert("ci/unit".to_owned(), vec!["runner".to_owned()]);
    let tk_unq = normalize_taskalisk_snapshot(&tk_snap, unq_pol, unq_ctx, None).unwrap();
    assert!(!confirms(&tk_unq));
}

#[test]
fn python_and_rust_agree_on_empty_grant_intervals_baseline_release_semantics_and_malformed_specs() {
    use std::fs;
    use std::process::Command;

    let tmp = tempfile::TempDir::new().expect("tempdir");

    // 1. Merge bundle with grant.first_tick > grant.last_tick produces a valid MergeReceipt (exception: None) in BOTH Rust and Python.
    let mut inv_merge = positive_merge();
    inv_merge.grant = Some(ExceptionGrant {
        issuer: "owner".to_owned(),
        policy: "standard".to_owned(),
        subject: "S-pos-1".to_owned(),
        obligation: "review".to_owned(),
        first_tick: 99,
        last_tick: 90,
        reason: "empty-interval".to_owned(),
        remediation: "none".to_owned(),
    });
    let EvaluationOutcome::Receipt(rust_inv_rec) = evaluate(&inv_merge) else {
        panic!("Rust must return MergeReceipt on empty grant interval first_tick > last_tick");
    };
    assert!(rust_inv_rec.exception.is_none());
    let inv_merge_path = tmp.path().join("inv-merge.json");
    fs::write(&inv_merge_path, serde_json::to_vec(&inv_merge).unwrap()).unwrap();
    let py_inv = Command::new("python3")
        .args([
            "-c",
            "import json, sys; from pathlib import Path; sys.path.insert(0, 'contracts/v1'); \
             import validate_independent as m; \
             reg = json.loads(Path('contracts/v1/obligation-registry.json').read_text()); \
             builtins = reg['evaluator_semantics']['axio.merge.eval/1']['builtin_obligations']; \
             doc = json.loads(Path(sys.argv[1]).read_text()); \
             res = m._evaluate_merge_input_independent(doc, builtins); \
             assert res['result_kind'] == 'receipt' and res['exception'] is None, res; \
             res_null_spec = m._evaluate_merge_input_independent(dict(doc, policy=dict(doc['policy'], obligation_specs=None)), builtins); \
             assert res_null_spec['reason'] == 'input.validation_failed', res_null_spec; \
             bad_spec = dict(doc, policy=dict(doc['policy'], obligation_specs={'ci': {'positive_outcomes': [{}], 'adverse_outcomes': ['fail']}})); \
             res_bad_spec = m._evaluate_merge_input_independent(bad_spec, builtins); \
             assert res_bad_spec['reason'] == 'input.validation_failed', res_bad_spec",
            inv_merge_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        py_inv.status.success(),
        "Python merge parity failed:\n{}",
        String::from_utf8_lossy(&py_inv.stderr)
    );

    // 2. Release bundle with policy.semantics == "baseline" and grant.first_tick > grant.last_tick passes BOTH Rust and Python --bundle!
    let mut base_rel: ReleaseInput = parse_and_validate_release_input(
        &fs::read("examples/release-acceptance/release-input.json").unwrap(),
    )
    .unwrap();
    base_rel.policy.semantics = "baseline".to_owned();
    base_rel.grant = Some(ExceptionGrant {
        issuer: "release-lead".to_owned(),
        policy: base_rel.policy.id.clone(),
        subject: base_rel.subject.id.clone(),
        obligation: "security_scan".to_owned(),
        first_tick: 1200,
        last_tick: 1100,
        reason: "empty-interval".to_owned(),
        remediation: "none".to_owned(),
    });
    let base_rel_path = tmp.path().join("baseline-rel.json");
    let base_rel_rec = tmp.path().join("baseline-rel-rec.json");
    fs::write(&base_rel_path, serde_json::to_vec(&base_rel).unwrap()).unwrap();
    let eval_out = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "evaluate-release",
            "--bundle",
            base_rel_path.to_str().unwrap(),
            "--out",
            base_rel_rec.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval_out.status.code(), Some(0));
    let py_ver = run_py_release_verifier(
        &base_rel_rec,
        Some(&base_rel_path),
        std::path::Path::new("examples/release-acceptance/artifacts"),
    );
    assert!(
        py_ver.status.success(),
        "verify_release_independent.py --bundle must accept baseline semantics & empty grant interval:\n{}",
        String::from_utf8_lossy(&py_ver.stderr)
    );
}

#[test]
fn release_verifiers_enforce_non_null_provenance_raw_jcs_bytes_whitespace_strings_and_huge_ints() {
    use std::fs;
    use std::process::Command;

    let tmp = tempfile::TempDir::new().expect("tempdir");
    let valid_bundle_path = std::path::Path::new("examples/release-acceptance/release-input.json");
    let valid_art_dir = std::path::Path::new("examples/release-acceptance/artifacts");
    let valid_rec_path = tmp.path().join("valid-rec.json");
    let eval_out = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "evaluate-release",
            "--bundle",
            valid_bundle_path.to_str().unwrap(),
            "--out",
            valid_rec_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval_out.status.code(), Some(0));

    // 1. Explicit null on attestation_uri MUST be rejected by verify_release_independent.py (Codex PRRT_kwDOWTHGrc7EMAAw & F-16).
    let mut null_att_bundle: Value =
        serde_json::from_slice(&fs::read(valid_bundle_path).unwrap()).unwrap();
    null_att_bundle["observations"][0]["attestation_uri"] = Value::Null;
    let null_att_path = tmp.path().join("null-att.json");
    fs::write(
        &null_att_path,
        serde_json::to_vec(&null_att_bundle).unwrap(),
    )
    .unwrap();
    let py_null_att = Command::new("python3")
        .args([
            "-c",
            r#"
import json, sys
from pathlib import Path
sys.path.insert(0, "contracts/v1")
import verify_release_independent as m
doc = json.loads(Path(sys.argv[1]).read_text())
try:
    m._evaluate_release_input_independent(doc)
    raise SystemExit("FAILED: accepted null attestation_uri")
except m.ReleaseVerificationError:
    pass
"#,
            null_att_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        py_null_att.status.success(),
        "null attestation_uri must raise ReleaseVerificationError:\n{}",
        String::from_utf8_lossy(&py_null_att.stderr)
    );

    // 2. Pretty-printed standalone release-receipt.json MUST be rejected under --bundle (non-canonical raw bytes).
    let parsed_rec: Value = serde_json::from_slice(&fs::read(&valid_rec_path).unwrap()).unwrap();
    let pretty_rec_path = tmp.path().join("pretty-rec.json");
    fs::write(
        &pretty_rec_path,
        serde_json::to_vec_pretty(&parsed_rec).unwrap(),
    )
    .unwrap();
    assert!(
        !run_py_release_verifier(&pretty_rec_path, Some(valid_bundle_path), valid_art_dir)
            .status
            .success()
    );
}

#[test]
fn release_verifiers_roundtrip_whitespace_strings_and_reject_huge_int_cleanly() {
    use std::fs;
    use std::process::Command;

    let tmp = tempfile::TempDir::new().expect("tempdir");
    let valid_bundle_path = std::path::Path::new("examples/release-acceptance/release-input.json");
    let valid_art_dir = std::path::Path::new("examples/release-acceptance/artifacts");
    let valid_rec_path = tmp.path().join("valid-rec.json");
    assert_eq!(
        Command::new(env!("CARGO_BIN_EXE_axio"))
            .args([
                "evaluate-release",
                "--bundle",
                valid_bundle_path.to_str().unwrap(),
                "--out",
                valid_rec_path.to_str().unwrap(),
            ])
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );

    // 3. Whitespace-only non-empty string (" ", minLength: 1) round-trips consistently across evaluate-release, verify-release, and Python.
    let mut ws_rel: Value = serde_json::from_slice(&fs::read(valid_bundle_path).unwrap()).unwrap();
    ws_rel["subject"]["version"] = serde_json::json!(" ");
    for obs in ws_rel["observations"].as_array_mut().unwrap() {
        obs["version"] = serde_json::json!(" ");
    }
    let ws_bundle_path = tmp.path().join("ws-bundle.json");
    let ws_rec_path = tmp.path().join("ws-rec.json");
    fs::write(&ws_bundle_path, serde_json::to_vec(&ws_rel).unwrap()).unwrap();
    assert_eq!(
        Command::new(env!("CARGO_BIN_EXE_axio"))
            .args([
                "evaluate-release",
                "--bundle",
                ws_bundle_path.to_str().unwrap(),
                "--out",
                ws_rec_path.to_str().unwrap(),
            ])
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        Command::new(env!("CARGO_BIN_EXE_axio"))
            .args([
                "verify-release",
                "--bundle",
                ws_bundle_path.to_str().unwrap(),
                "--receipt",
                ws_rec_path.to_str().unwrap(),
                "--artifacts-dir",
                valid_art_dir.to_str().unwrap(),
            ])
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );
    assert!(
        run_py_release_verifier(&ws_rec_path, Some(&ws_bundle_path), valid_art_dir)
            .status
            .success()
    );

    // 4. 5,000-digit integer token under --json emits valid JSON without Python int_max_str_digits traceback.
    let huge_digits = "9".repeat(5000);
    let huge_bundle = fs::read_to_string(valid_bundle_path).unwrap().replacen(
        "\"evaluation_tick\": 1000",
        &format!("\"evaluation_tick\": {huge_digits}"),
        1,
    );
    let huge_path = tmp.path().join("huge-int.json");
    fs::write(&huge_path, huge_bundle).unwrap();
    let huge_out = run_py_release_verifier(&valid_rec_path, Some(&huge_path), valid_art_dir);
    assert!(!huge_out.status.success());
    let huge_err: Value = serde_json::from_slice(&huge_out.stderr)
        .expect("5000-digit int under --json must emit structured JSON without raw traceback");
    assert_eq!(huge_err["verified"], serde_json::json!(false));
}
