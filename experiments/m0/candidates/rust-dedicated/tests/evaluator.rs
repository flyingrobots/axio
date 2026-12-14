#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests fail loudly on unexpected errors"
)]

use axio_m0_rust_dedicated::{
    AppliedException, DiffPolicyError, ErrorCategory, ErrorReason, EvaluationContext,
    EvaluationInput, EvaluationOutcome, ExceptionGrant, ObligationReason, ObligationState,
    Observation, Policy, PolicyDependency, Subject,
    eval::{diff_policy, encode_outcome_jcs, evaluate, verify_bytes},
    jcs::{JCS_MAX_SAFE_INT, JCS_MIN_SAFE_INT, JcsError, JcsValue, to_canonical_string},
};
use std::{collections::BTreeMap, fs, process::Command};
use tempfile::TempDir;

fn default_subject() -> Subject {
    Subject {
        id: "S".to_owned(),
        repository: "example/project".to_owned(),
        pull_request: "7".to_owned(),
        target: "main".to_owned(),
        base: "B2".to_owned(),
        head: "H2".to_owned(),
        integration: "I2".to_owned(),
    }
}

fn default_context() -> EvaluationContext {
    let mut trusted_producers = BTreeMap::new();
    trusted_producers.insert("ci".to_owned(), vec!["runner".to_owned()]);
    trusted_producers.insert("review".to_owned(), vec!["reviewer".to_owned()]);
    EvaluationContext {
        evaluation_tick: 100,
        window_start_tick: 80,
        window_end_tick: 100,
        trusted_producers,
        trusted_grant_issuers: vec!["maintainer".to_owned()],
    }
}

fn standard_policy() -> Policy {
    Policy {
        id: "standard".to_owned(),
        semantics: "baseline".to_owned(),
        required: vec!["ci".to_owned(), "review".to_owned()],
        dependencies: Vec::new(),
        exception_allowed: vec!["ci".to_owned()],
    }
}

fn ci_only_policy() -> Policy {
    Policy {
        id: "ci-only".to_owned(),
        semantics: "baseline".to_owned(),
        required: vec!["ci".to_owned()],
        dependencies: Vec::new(),
        exception_allowed: Vec::new(),
    }
}

fn base_obs(identity: &str, obligation: &str, producer: &str, outcome: &str) -> Observation {
    Observation {
        identity: identity.to_owned(),
        obligation: obligation.to_owned(),
        producer: producer.to_owned(),
        repository: "example/project".to_owned(),
        pull_request: "7".to_owned(),
        target: "main".to_owned(),
        base: "B2".to_owned(),
        head: "H2".to_owned(),
        integration: "I2".to_owned(),
        attempt: 1,
        tick: 92,
        collection: "complete".to_owned(),
        outcome: outcome.to_owned(),
    }
}

fn obs_pass() -> Observation {
    Observation {
        attempt: 2,
        tick: 90,
        ..base_obs("c2", "ci", "runner", "success")
    }
}

fn obs_fail() -> Observation {
    Observation {
        attempt: 2,
        tick: 90,
        ..base_obs("f2", "ci", "runner", "failure")
    }
}

fn obs_ready() -> Observation {
    base_obs("r2", "review", "reviewer", "approved")
}

fn maintainer_grant() -> ExceptionGrant {
    ExceptionGrant {
        issuer: "maintainer".to_owned(),
        policy: "standard".to_owned(),
        subject: "S".to_owned(),
        obligation: "ci".to_owned(),
        first_tick: 95,
        last_tick: 105,
        reason: "runner outage".to_owned(),
        remediation: "rerun before release".to_owned(),
    }
}

fn build_input(
    policy: Policy,
    observations: Vec<Observation>,
    grant: Option<ExceptionGrant>,
) -> EvaluationInput {
    EvaluationInput {
        schema: "axio.m0.2.input/1".to_owned(),
        subject: default_subject(),
        context: default_context(),
        policy,
        observations,
        grant,
    }
}

#[test]
fn success_establishes_both_obligations_and_eligibility() {
    let input = build_input(standard_policy(), vec![obs_pass(), obs_ready()], None);
    let outcome = evaluate(&input);
    let EvaluationOutcome::Receipt(receipt) = outcome else {
        panic!("expected receipt, got {outcome:?}");
    };
    assert!(receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);
    assert!(receipt.exception.is_none());
    assert_eq!(receipt.obligations.len(), 2);
    assert_eq!(receipt.obligations[0].id, "ci");
    assert_eq!(receipt.obligations[0].state, ObligationState::Met);
    assert_eq!(
        receipt.obligations[0].reason,
        ObligationReason::EvidenceSatisfied
    );
    assert_eq!(receipt.obligations[0].evidence, vec!["c2"]);
    assert_eq!(receipt.obligations[1].id, "review");
    assert_eq!(receipt.obligations[1].state, ObligationState::Met);
    assert_eq!(
        receipt.obligations[1].reason,
        ObligationReason::EvidenceSatisfied
    );
    assert_eq!(receipt.obligations[1].evidence, vec!["r2"]);
}

#[test]
fn ci_failure_blocks_eligibility_even_with_approved_review() {
    let input = build_input(standard_policy(), vec![obs_fail(), obs_ready()], None);
    let EvaluationOutcome::Receipt(receipt) = evaluate(&input) else {
        panic!("expected negative receipt");
    };
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].state, ObligationState::Failed);
    assert_eq!(
        receipt.obligations[0].reason,
        ObligationReason::EvidenceFailed
    );
    assert_eq!(receipt.obligations[1].state, ObligationState::Met);
}

#[test]
fn minimal_policy_omits_non_required_review_obligation() {
    let input = build_input(ci_only_policy(), vec![obs_pass()], None);
    let EvaluationOutcome::Receipt(receipt) = evaluate(&input) else {
        panic!("expected receipt");
    };
    assert!(receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);
    assert_eq!(receipt.obligations.len(), 1);
    assert_eq!(receipt.obligations[0].id, "ci");
    assert_eq!(receipt.obligations[0].state, ObligationState::Met);
}

#[test]
fn subject_head_and_integration_mismatches_leave_obligation_unknown() {
    let wrong_head = Observation {
        head: "H1".to_owned(),
        ..base_obs("r1", "review", "reviewer", "approved")
    };
    let input_head = build_input(standard_policy(), vec![obs_pass(), wrong_head], None);
    let EvaluationOutcome::Receipt(r_head) = evaluate(&input_head) else {
        panic!("expected receipt");
    };
    assert_eq!(r_head.obligations[1].state, ObligationState::Unknown);
    assert_eq!(
        r_head.obligations[1].reason,
        ObligationReason::EvidenceMissing
    );
    assert!(!r_head.ordinary_eligibility);

    let wrong_int = Observation {
        integration: "I3".to_owned(),
        attempt: 2,
        tick: 90,
        ..base_obs("c3", "ci", "runner", "success")
    };
    let input_int = build_input(standard_policy(), vec![wrong_int, obs_ready()], None);
    let EvaluationOutcome::Receipt(r_int) = evaluate(&input_int) else {
        panic!("expected receipt");
    };
    assert_eq!(r_int.obligations[0].state, ObligationState::Unknown);
    assert_eq!(
        r_int.obligations[0].reason,
        ObligationReason::EvidenceMissing
    );
    assert!(!r_int.ordinary_eligibility);
}

#[test]
fn incomplete_collection_untrusted_producer_and_freshness_boundaries_are_enforced() {
    let partial = Observation {
        attempt: 2,
        tick: 90,
        collection: "page1of2".to_owned(),
        ..base_obs("c4", "ci", "runner", "success")
    };
    let EvaluationOutcome::Receipt(r_partial) = evaluate(&build_input(
        standard_policy(),
        vec![partial, obs_ready()],
        None,
    )) else {
        panic!("expected receipt");
    };
    assert_eq!(r_partial.obligations[0].state, ObligationState::Unknown);

    let outsider = base_obs("r3", "review", "guest", "approved");
    let EvaluationOutcome::Receipt(r_outsider) = evaluate(&build_input(
        standard_policy(),
        vec![obs_pass(), outsider],
        None,
    )) else {
        panic!("expected receipt");
    };
    assert_eq!(r_outsider.obligations[1].state, ObligationState::Unknown);

    // Freshness inclusive window [80, 100]: 79 and 101 rejected, 80 and 100 accepted.
    for (tick, expected_state) in [
        (79, ObligationState::Unknown),
        (80, ObligationState::Met),
        (100, ObligationState::Met),
        (101, ObligationState::Unknown),
    ] {
        let rev = Observation {
            tick,
            ..base_obs("r2", "review", "reviewer", "approved")
        };
        let EvaluationOutcome::Receipt(r) =
            evaluate(&build_input(standard_policy(), vec![obs_pass(), rev], None))
        else {
            panic!("expected receipt for tick {tick}");
        };
        assert_eq!(r.obligations[1].state, expected_state, "tick {tick}");
    }
}

#[test]
fn higher_attempt_supersedes_earlier_and_same_attempt_contradiction_leaves_unknown() {
    let first = Observation {
        tick: 85,
        ..base_obs("c1", "ci", "runner", "success")
    };
    let EvaluationOutcome::Receipt(r_sup) = evaluate(&build_input(
        standard_policy(),
        vec![first, obs_fail(), obs_ready()],
        None,
    )) else {
        panic!("expected receipt");
    };
    assert_eq!(r_sup.obligations[0].state, ObligationState::Failed);
    assert_eq!(r_sup.obligations[0].evidence, vec!["f2"]);

    let conflicting = Observation {
        attempt: 2,
        tick: 90,
        ..base_obs("c5", "ci", "runner", "failure")
    };
    let EvaluationOutcome::Receipt(r_con) = evaluate(&build_input(
        standard_policy(),
        vec![conflicting, obs_pass(), obs_ready()],
        None,
    )) else {
        panic!("expected receipt");
    };
    assert_eq!(r_con.obligations[0].state, ObligationState::Unknown);
    assert_eq!(
        r_con.obligations[0].reason,
        ObligationReason::EvidenceContradiction
    );
    assert_eq!(r_con.obligations[0].evidence, vec!["c2", "c5"]);
}

#[test]
fn change_request_fails_review_and_exception_grant_rules_are_enforced() {
    let changes = base_obs("r5", "review", "reviewer", "changes_requested");
    let EvaluationOutcome::Receipt(r_chg) = evaluate(&build_input(
        standard_policy(),
        vec![obs_pass(), changes],
        None,
    )) else {
        panic!("expected receipt");
    };
    assert_eq!(r_chg.obligations[1].state, ObligationState::Failed);
    assert!(!r_chg.ordinary_eligibility);

    // Authorized maintainer grant excuses failed CI for effective eligibility only.
    let EvaluationOutcome::Receipt(r_exc) = evaluate(&build_input(
        standard_policy(),
        vec![obs_fail(), obs_ready()],
        Some(maintainer_grant()),
    )) else {
        panic!("expected receipt");
    };
    assert!(!r_exc.ordinary_eligibility);
    assert!(r_exc.effective_eligibility);
    assert_eq!(
        r_exc.exception,
        Some(AppliedException {
            grant_issuer: "maintainer".to_owned(),
            obligation: "ci".to_owned(),
            original_state: ObligationState::Failed,
            reason: "runner outage".to_owned(),
            remediation: "rerun before release".to_owned(),
            validity_interval: [95, 105],
        })
    );

    // Unauthorized guest issuer or wrong subject has no effect.
    let mut guest_grant = maintainer_grant();
    guest_grant.issuer = "guest".to_owned();
    let EvaluationOutcome::Receipt(r_ref) = evaluate(&build_input(
        standard_policy(),
        vec![obs_fail(), obs_ready()],
        Some(guest_grant),
    )) else {
        panic!("expected receipt");
    };
    assert!(!r_ref.effective_eligibility);
    assert!(r_ref.exception.is_none());

    let mut wrong_subj = maintainer_grant();
    wrong_subj.subject = "S-OTHER".to_owned();
    let EvaluationOutcome::Receipt(r_subj) = evaluate(&build_input(
        standard_policy(),
        vec![obs_fail(), obs_ready()],
        Some(wrong_subj),
    )) else {
        panic!("expected receipt");
    };
    assert!(!r_subj.effective_eligibility);
    assert!(r_subj.exception.is_none());
}

#[test]
fn error_boundaries_produce_typed_evaluation_errors_not_receipts() {
    let mut future = standard_policy();
    future.id = "future".to_owned();
    future.semantics = "unsupported".to_owned();
    let EvaluationOutcome::Error(err_unsup) =
        evaluate(&build_input(future, vec![obs_pass(), obs_ready()], None))
    else {
        panic!("expected unsupported-semantics error");
    };
    assert_eq!(
        err_unsup.error_category,
        ErrorCategory::UnsupportedSemantics
    );
    assert_eq!(err_unsup.reason, ErrorReason::PolicyUnsupportedSemantics);

    let mut cycle = standard_policy();
    cycle.id = "cycle".to_owned();
    cycle.dependencies = vec![
        PolicyDependency {
            from: "ci".to_owned(),
            to: "review".to_owned(),
        },
        PolicyDependency {
            from: "review".to_owned(),
            to: "ci".to_owned(),
        },
    ];
    let EvaluationOutcome::Error(err_cyc) =
        evaluate(&build_input(cycle, vec![obs_pass(), obs_ready()], None))
    else {
        panic!("expected invalid-policy error");
    };
    assert_eq!(err_cyc.error_category, ErrorCategory::InvalidPolicy);
    assert_eq!(err_cyc.reason, ErrorReason::PolicyDependencyCycle);

    let dup = Observation {
        attempt: 2,
        tick: 90,
        ..base_obs("c2", "ci", "runner", "failure")
    };
    let EvaluationOutcome::Error(err_dup) = evaluate(&build_input(
        standard_policy(),
        vec![obs_pass(), dup, obs_ready()],
        None,
    )) else {
        panic!("expected duplicate-identity error");
    };
    assert_eq!(err_dup.error_category, ErrorCategory::DuplicateIdentity);
    assert_eq!(err_dup.reason, ErrorReason::EvidenceDuplicateIdentity);
}

#[test]
fn jcs_serializer_enforces_rfc8785_utf16_key_order_escaping_and_canonical_receipt_bytes() {
    // RFC 8785 §3.2.3: U+10000 (UTF-16 surrogate pair 0xD800 0xDC00) sorts BEFORE U+E000 (0xE000).
    let val = JcsValue::Object(vec![
        ("\u{E000}".to_owned(), JcsValue::Int(2)),
        ("\u{10000}".to_owned(), JcsValue::Int(1)),
        (
            "a".to_owned(),
            JcsValue::String("x\n\t\"\\\u{0001}".to_owned()),
        ),
    ]);
    assert_eq!(
        to_canonical_string(&val).unwrap(),
        "{\"a\":\"x\\n\\t\\\"\\\\\\u0001\",\"\u{10000}\":1,\"\u{E000}\":2}"
    );

    let input = build_input(standard_policy(), vec![obs_pass(), obs_ready()], None);
    let bytes = encode_outcome_jcs(&evaluate(&input)).unwrap();
    let expected = concat!(
        r#"{"effective_eligibility":true,"#,
        r#""evaluator_semantics":"axio.m0.2.eval/1","#,
        r#""exception":null,"#,
        r#""obligations":["#,
        r#"{"evidence":["c2"],"id":"ci","reason":"evidence.satisfied","state":"met"},"#,
        r#"{"evidence":["r2"],"id":"review","reason":"evidence.satisfied","state":"met"}"#,
        r#"],"#,
        r#""ordinary_eligibility":true,"#,
        r#""policy_id":"standard","#,
        r#""result_kind":"receipt","#,
        r#""schema":"axio.m0.2.receipt/1","#,
        r#""subject_id":"S"}"#,
    );
    assert_eq!(String::from_utf8(bytes.clone()).unwrap(), expected);
    assert!(!bytes.ends_with(b"\n"));

    // Reordering observations produces byte-identical canonical bytes.
    let reversed = build_input(standard_policy(), vec![obs_ready(), obs_pass()], None);
    assert_eq!(bytes, encode_outcome_jcs(&evaluate(&reversed)).unwrap());
}

#[test]
fn offline_verify_and_counterfactual_diff_preserve_original_receipt() {
    let from = build_input(ci_only_policy(), vec![obs_pass()], None);
    let to = build_input(standard_policy(), vec![obs_pass()], None);

    let from_bytes = encode_outcome_jcs(&evaluate(&from)).unwrap();
    assert!(verify_bytes(&from, &from_bytes).unwrap().verified);
    assert!(!verify_bytes(&from, b"{}").unwrap().verified);

    let diff = diff_policy(&from, &to).unwrap();
    assert_eq!(diff.from_policy_id, "ci-only");
    assert_eq!(diff.to_policy_id, "standard");
    assert_eq!(diff.added_obligations, vec!["review"]);
    assert_eq!(diff.removed_obligations, Vec::<String>::new());
    assert_eq!(diff.missing_evidence_obligations, vec!["review"]);
    assert!(diff.ordinary_eligibility_changed);
    assert!(diff.effective_eligibility_changed);
}

#[test]
fn acyclic_policy_dependencies_require_transitive_prerequisites_and_reject_unknown_endpoints() {
    // Acyclic dependency `ci>review` pulls `review` into evaluation even when only `ci` is listed in `required`.
    let mut dep_policy = ci_only_policy();
    dep_policy.id = "ci-requires-review".to_owned();
    dep_policy.dependencies = vec![PolicyDependency {
        from: "ci".to_owned(),
        to: "review".to_owned(),
    }];
    let EvaluationOutcome::Receipt(missing_prereq) =
        evaluate(&build_input(dep_policy.clone(), vec![obs_pass()], None))
    else {
        panic!("expected receipt for acyclic dependency policy");
    };
    assert_eq!(missing_prereq.obligations.len(), 2);
    assert_eq!(missing_prereq.obligations[0].id, "ci");
    assert_eq!(missing_prereq.obligations[0].state, ObligationState::Met);
    assert_eq!(missing_prereq.obligations[1].id, "review");
    assert_eq!(
        missing_prereq.obligations[1].state,
        ObligationState::Unknown
    );
    assert!(!missing_prereq.ordinary_eligibility);
    assert!(!missing_prereq.effective_eligibility);

    // Providing review evidence satisfies the transitive prerequisite.
    let EvaluationOutcome::Receipt(satisfied_prereq) = evaluate(&build_input(
        dep_policy,
        vec![obs_pass(), obs_ready()],
        None,
    )) else {
        panic!("expected receipt");
    };
    assert!(satisfied_prereq.ordinary_eligibility);
    assert!(satisfied_prereq.effective_eligibility);

    // Unknown obligation in a dependency endpoint is rejected as `invalid-policy`.
    let mut bad_dep = ci_only_policy();
    bad_dep.dependencies = vec![PolicyDependency {
        from: "ci".to_owned(),
        to: "deploy".to_owned(),
    }];
    let EvaluationOutcome::Error(err) = evaluate(&build_input(bad_dep, vec![obs_pass()], None))
    else {
        panic!("expected invalid-policy error for unknown dependency endpoint");
    };
    assert_eq!(err.error_category, ErrorCategory::InvalidPolicy);
    assert_eq!(err.reason, ErrorReason::PolicyUnknownDependency);
}

#[test]
fn jcs_rejects_integers_outside_ieee754_safe_range() {
    assert_eq!(
        to_canonical_string(&JcsValue::Int(JCS_MAX_SAFE_INT)).unwrap(),
        "9007199254740991"
    );
    assert_eq!(
        to_canonical_string(&JcsValue::Int(JCS_MIN_SAFE_INT)).unwrap(),
        "-9007199254740991"
    );

    let too_large = JCS_MAX_SAFE_INT + 1;
    assert_eq!(
        to_canonical_string(&JcsValue::Int(too_large)),
        Err(JcsError::UnsafeInteger {
            value: too_large,
            min: JCS_MIN_SAFE_INT,
            max: JCS_MAX_SAFE_INT,
        })
    );

    let too_small = JCS_MIN_SAFE_INT - 1;
    assert_eq!(
        to_canonical_string(&JcsValue::Int(too_small)),
        Err(JcsError::UnsafeInteger {
            value: too_small,
            min: JCS_MIN_SAFE_INT,
            max: JCS_MAX_SAFE_INT,
        })
    );
}

#[test]
fn diff_policy_rejects_differing_non_policy_inputs() {
    let from = build_input(ci_only_policy(), vec![obs_pass()], None);

    let mut diff_subject = build_input(standard_policy(), vec![obs_pass()], None);
    diff_subject.subject.head = "H99".to_owned();
    assert_eq!(
        diff_policy(&from, &diff_subject),
        Err(DiffPolicyError::NonPolicyInputMismatch { field: "subject" })
    );

    let mut diff_context = build_input(standard_policy(), vec![obs_pass()], None);
    diff_context.context.evaluation_tick = 101;
    assert_eq!(
        diff_policy(&from, &diff_context),
        Err(DiffPolicyError::NonPolicyInputMismatch { field: "context" })
    );

    let diff_observations = build_input(standard_policy(), vec![obs_pass(), obs_ready()], None);
    assert_eq!(
        diff_policy(&from, &diff_observations),
        Err(DiffPolicyError::NonPolicyInputMismatch {
            field: "observations"
        })
    );

    let diff_grant = build_input(
        standard_policy(),
        vec![obs_pass()],
        Some(maintainer_grant()),
    );
    assert_eq!(
        diff_policy(&from, &diff_grant),
        Err(DiffPolicyError::NonPolicyInputMismatch { field: "grant" })
    );
}

#[test]
fn unrecognized_newer_attempt_supersedes_earlier_success() {
    let mut attempt1 = obs_pass();
    attempt1.identity = "c1".to_owned();
    attempt1.attempt = 1;
    let mut attempt2 = obs_pass();
    attempt2.identity = "c2".to_owned();
    attempt2.attempt = 2;
    attempt2.outcome = "cancelled".to_owned();

    let EvaluationOutcome::Receipt(receipt) = evaluate(&build_input(
        ci_only_policy(),
        vec![attempt1, attempt2],
        None,
    )) else {
        panic!("expected negative receipt when newer attempt has unrecognized outcome");
    };
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].state, ObligationState::Unknown);
    assert_eq!(
        receipt.obligations[0].reason,
        ObligationReason::EvidenceMissing
    );
}

#[test]
fn cli_supports_evaluate_verify_diff_policy_and_bench() {
    let bin = env!("CARGO_BIN_EXE_axio-m0-rust-dedicated");
    let dir = TempDir::new().unwrap();
    let from_path = dir.path().join("from.json");
    let to_path = dir.path().join("to.json");
    let err_path = dir.path().join("err.json");
    let receipt_path = dir.path().join("receipt.json");

    let from = build_input(ci_only_policy(), vec![obs_pass()], None);
    let to = build_input(standard_policy(), vec![obs_pass()], None);
    let mut unsupported = standard_policy();
    unsupported.id = "future".to_owned();
    unsupported.semantics = "unsupported".to_owned();
    let err_input = build_input(unsupported, vec![obs_pass(), obs_ready()], None);

    fs::write(&from_path, serde_json::to_vec(&from).unwrap()).unwrap();
    fs::write(&to_path, serde_json::to_vec(&to).unwrap()).unwrap();
    fs::write(&err_path, serde_json::to_vec(&err_input).unwrap()).unwrap();

    let eval_ok = Command::new(bin)
        .args(["evaluate", from_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(eval_ok.status.code(), Some(0));
    assert!(!eval_ok.stdout.ends_with(b"\n"));
    fs::write(&receipt_path, &eval_ok.stdout).unwrap();

    let eval_err = Command::new(bin)
        .args(["evaluate", err_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(eval_err.status.code(), Some(1));
    assert!(!eval_err.stdout.ends_with(b"\n"));

    let verify_ok = Command::new(bin)
        .args([
            "verify",
            from_path.to_str().unwrap(),
            receipt_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(verify_ok.status.code(), Some(0));

    let diff_ok = Command::new(bin)
        .args([
            "diff-policy",
            from_path.to_str().unwrap(),
            to_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(diff_ok.status.code(), Some(0));
    let diff_json: serde_json::Value = serde_json::from_slice(&diff_ok.stdout).unwrap();
    assert_eq!(
        diff_json["added_obligations"],
        serde_json::json!(["review"])
    );

    let bench_ok = Command::new(bin)
        .args(["bench", from_path.to_str().unwrap(), "5"])
        .output()
        .unwrap();
    assert_eq!(bench_ok.status.code(), Some(0));
    let bench_json: serde_json::Value = serde_json::from_slice(&bench_ok.stdout).unwrap();
    assert!(bench_json.get("policy_load_micros").is_some());
    assert!(bench_json.get("eval_micros").is_some());
    assert!(bench_json.get("receipt_encode_micros").is_some());
    assert!(bench_json.get("verify_micros").is_some());
}
