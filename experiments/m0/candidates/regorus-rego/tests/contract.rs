//! Contract tests for Candidate 2 (`Regorus executing Rego`).
//!
//! Oracle: frozen M0 acceptance semantics (`docs/m0/README.md`, `experiments/m0/README.md`)
//! and RFC 8785 (JCS) canonical JSON rules.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration test code fails loudly on broken contracts"
)]

use axio_m0_regorus::{
    CandidateInput, ContextInput, EvaluationOutput, EvaluatorError, GrantInput, LoadedPolicyEngine,
    ObservationInput, PolicyDependency, PolicyInput, SubjectInput, diff_policy, encode_output_jcs,
    evaluate_input, run_bench, to_jcs_bytes, validate_in_toto_witness, verify_replay,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn default_subject() -> SubjectInput {
    SubjectInput {
        id: "S".to_owned(),
        repository: "example/project".to_owned(),
        pull_request: "7".to_owned(),
        target: "main".to_owned(),
        base: "B2".to_owned(),
        head: "H2".to_owned(),
        integration: "I2".to_owned(),
    }
}

fn default_context() -> ContextInput {
    let mut trusted_producers = BTreeMap::new();
    trusted_producers.insert("ci".to_owned(), vec!["runner".to_owned()]);
    trusted_producers.insert("review".to_owned(), vec!["reviewer".to_owned()]);
    ContextInput {
        evaluation_tick: 100,
        window_start_tick: 80,
        window_end_tick: 100,
        trusted_producers,
        trusted_grant_issuers: vec!["maintainer".to_owned()],
    }
}

fn standard_policy() -> PolicyInput {
    PolicyInput {
        id: "standard".to_owned(),
        semantics: "baseline".to_owned(),
        required: vec!["ci".to_owned(), "review".to_owned()],
        dependencies: Vec::new(),
        exception_allowed: vec!["ci".to_owned()],
    }
}

fn pass_ci() -> ObservationInput {
    let subject = default_subject();
    ObservationInput {
        identity: "c2".to_owned(),
        obligation: "ci".to_owned(),
        producer: "runner".to_owned(),
        repository: subject.repository,
        pull_request: subject.pull_request,
        target: subject.target,
        base: subject.base,
        head: "H2".to_owned(),
        integration: "I2".to_owned(),
        attempt: 2,
        tick: 90,
        collection: "complete".to_owned(),
        outcome: "success".to_owned(),
    }
}

fn fail_ci() -> ObservationInput {
    ObservationInput {
        identity: "f2".to_owned(),
        outcome: "failure".to_owned(),
        ..pass_ci()
    }
}

fn ready_review() -> ObservationInput {
    let subject = default_subject();
    ObservationInput {
        identity: "r2".to_owned(),
        obligation: "review".to_owned(),
        producer: "reviewer".to_owned(),
        repository: subject.repository,
        pull_request: subject.pull_request,
        target: subject.target,
        base: subject.base,
        head: "H2".to_owned(),
        integration: "I2".to_owned(),
        attempt: 1,
        tick: 92,
        collection: "complete".to_owned(),
        outcome: "approved".to_owned(),
    }
}

fn make_input(
    policy: PolicyInput,
    observations: Vec<ObservationInput>,
    grant: Option<GrantInput>,
) -> CandidateInput {
    CandidateInput {
        schema: "axio.m0.2.input/1".to_owned(),
        subject: default_subject(),
        context: default_context(),
        policy,
        observations,
        grant,
    }
}

#[test]
fn evaluate_success_emits_exact_canonical_receipt_without_trailing_newline() {
    let input = make_input(standard_policy(), vec![pass_ci(), ready_review()], None);
    let output = evaluate_input(&input).expect("success evaluation should succeed");
    let bytes = encode_output_jcs(&output).expect("JCS encoding should succeed");
    let expected = r#"{"effective_eligibility":true,"evaluator_semantics":"axio.m0.2.eval/1","exception":null,"obligations":[{"evidence":["c2"],"id":"ci","reason":"evidence.satisfied","state":"met"},{"evidence":["r2"],"id":"review","reason":"evidence.satisfied","state":"met"}],"ordinary_eligibility":true,"policy_id":"standard","result_kind":"receipt","schema":"axio.m0.2.receipt/1","subject_id":"S"}"#;
    assert_eq!(String::from_utf8(bytes).unwrap(), expected);
}

#[test]
fn evaluate_ci_failure_sets_ordinary_and_effective_false() {
    let input = make_input(standard_policy(), vec![fail_ci(), ready_review()], None);
    let EvaluationOutput::Receipt(receipt) = evaluate_input(&input).unwrap() else {
        panic!("expected receipt");
    };
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].id, "ci");
    assert_eq!(receipt.obligations[0].state, "failed");
    assert_eq!(receipt.obligations[0].reason, "evidence.failed");
    assert_eq!(receipt.obligations[0].evidence, vec!["f2"]);
}

#[test]
fn evaluate_minimal_ci_only_omits_non_required_review() {
    let policy = PolicyInput {
        id: "ci-only".to_owned(),
        semantics: "baseline".to_owned(),
        required: vec!["ci".to_owned()],
        dependencies: Vec::new(),
        exception_allowed: Vec::new(),
    };
    let input = make_input(policy, vec![pass_ci()], None);
    let EvaluationOutput::Receipt(receipt) = evaluate_input(&input).unwrap() else {
        panic!("expected receipt");
    };
    assert!(receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);
    assert_eq!(receipt.obligations.len(), 1);
    assert_eq!(receipt.obligations[0].id, "ci");
}

#[test]
fn evaluate_same_attempt_contradiction_leaves_obligation_unknown() {
    let conflicting = ObservationInput {
        identity: "c5".to_owned(),
        outcome: "failure".to_owned(),
        ..pass_ci()
    };
    let input = make_input(
        standard_policy(),
        vec![pass_ci(), conflicting, ready_review()],
        None,
    );
    let EvaluationOutput::Receipt(receipt) = evaluate_input(&input).unwrap() else {
        panic!("expected receipt");
    };
    assert!(!receipt.ordinary_eligibility);
    assert_eq!(receipt.obligations[0].id, "ci");
    assert_eq!(receipt.obligations[0].state, "unknown");
    assert_eq!(receipt.obligations[0].reason, "evidence.contradiction");
    assert_eq!(receipt.obligations[0].evidence, vec!["c2", "c5"]);
}

#[test]
fn evaluate_superseded_attempt_uses_highest_attempt() {
    let first = ObservationInput {
        identity: "c1".to_owned(),
        attempt: 1,
        tick: 85,
        ..pass_ci()
    };
    let input = make_input(
        standard_policy(),
        vec![first, fail_ci(), ready_review()],
        None,
    );
    let EvaluationOutput::Receipt(receipt) = evaluate_input(&input).unwrap() else {
        panic!("expected receipt");
    };
    assert!(!receipt.ordinary_eligibility);
    assert_eq!(receipt.obligations[0].state, "failed");
    assert_eq!(receipt.obligations[0].evidence, vec!["f2"]);
}

#[test]
fn evaluate_freshness_boundaries_respect_inclusive_window() {
    let tick_79 = ObservationInput {
        tick: 79,
        ..ready_review()
    };
    let tick_80 = ObservationInput {
        tick: 80,
        ..ready_review()
    };
    let tick_101 = ObservationInput {
        tick: 101,
        ..ready_review()
    };

    let EvaluationOutput::Receipt(r79) = evaluate_input(&make_input(
        standard_policy(),
        vec![pass_ci(), tick_79],
        None,
    ))
    .unwrap() else {
        panic!("expected receipt");
    };
    assert_eq!(r79.obligations[1].state, "unknown");
    assert_eq!(r79.obligations[1].reason, "evidence.missing");

    let EvaluationOutput::Receipt(r80) = evaluate_input(&make_input(
        standard_policy(),
        vec![pass_ci(), tick_80],
        None,
    ))
    .unwrap() else {
        panic!("expected receipt");
    };
    assert_eq!(r80.obligations[1].state, "met");

    let EvaluationOutput::Receipt(r101) = evaluate_input(&make_input(
        standard_policy(),
        vec![pass_ci(), tick_101],
        None,
    ))
    .unwrap() else {
        panic!("expected receipt");
    };
    assert_eq!(r101.obligations[1].state, "unknown");
}

#[test]
fn evaluate_authorized_exception_establishes_effective_only() {
    let grant = GrantInput {
        issuer: "maintainer".to_owned(),
        policy: "standard".to_owned(),
        subject: "S".to_owned(),
        obligation: "ci".to_owned(),
        first_tick: 95,
        last_tick: 105,
        reason: "runner outage".to_owned(),
        remediation: "rerun before release".to_owned(),
    };
    let input = make_input(
        standard_policy(),
        vec![fail_ci(), ready_review()],
        Some(grant),
    );
    let EvaluationOutput::Receipt(receipt) = evaluate_input(&input).unwrap() else {
        panic!("expected receipt");
    };
    assert!(!receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);
    let exc = receipt.exception.expect("exception should be populated");
    assert_eq!(exc.grant_issuer, "maintainer");
    assert_eq!(exc.obligation, "ci");
    assert_eq!(exc.original_state, "failed");
    assert_eq!(exc.validity_interval, [95, 105]);
}

#[test]
fn evaluate_unauthorized_grant_is_refused() {
    let grant = GrantInput {
        issuer: "guest".to_owned(),
        policy: "standard".to_owned(),
        subject: "S".to_owned(),
        obligation: "ci".to_owned(),
        first_tick: 95,
        last_tick: 105,
        reason: "runner outage".to_owned(),
        remediation: "rerun before release".to_owned(),
    };
    let input = make_input(
        standard_policy(),
        vec![fail_ci(), ready_review()],
        Some(grant),
    );
    let EvaluationOutput::Receipt(receipt) = evaluate_input(&input).unwrap() else {
        panic!("expected receipt");
    };
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());
}

#[test]
fn evaluate_unsupported_semantics_returns_evaluation_error() {
    let mut policy = standard_policy();
    policy.id = "future".to_owned();
    policy.semantics = "unsupported".to_owned();
    let input = make_input(policy, vec![pass_ci(), ready_review()], None);
    let output = evaluate_input(&input).unwrap();
    let EvaluationOutput::Error(ref err) = output else {
        panic!("expected evaluation error");
    };
    assert_eq!(err.error_category, "unsupported-semantics");
    assert_eq!(err.reason, "policy.unsupported_semantics");
    let bytes = encode_output_jcs(&output).unwrap();
    let expected = r#"{"error_category":"unsupported-semantics","evaluator_semantics":"axio.m0.2.eval/1","policy_id":"future","reason":"policy.unsupported_semantics","result_kind":"evaluation_error","schema":"axio.m0.2.error/1","subject_id":"S"}"#;
    assert_eq!(String::from_utf8(bytes).unwrap(), expected);
}

#[test]
fn evaluate_duplicate_identity_conflict_returns_evaluation_error() {
    let dup = ObservationInput {
        outcome: "failure".to_owned(),
        ..pass_ci()
    };
    let input = make_input(
        standard_policy(),
        vec![pass_ci(), dup, ready_review()],
        None,
    );
    let EvaluationOutput::Error(err) = evaluate_input(&input).unwrap() else {
        panic!("expected evaluation error");
    };
    assert_eq!(err.error_category, "duplicate-identity");
    assert_eq!(err.reason, "evidence.duplicate_identity");
}

#[test]
fn evaluate_dependency_cycle_returns_invalid_policy_error() {
    let mut policy = standard_policy();
    policy.id = "cycle".to_owned();
    policy.dependencies = vec![
        PolicyDependency {
            from: "ci".to_owned(),
            to: "review".to_owned(),
        },
        PolicyDependency {
            from: "review".to_owned(),
            to: "ci".to_owned(),
        },
    ];
    let input = make_input(policy, vec![pass_ci(), ready_review()], None);
    let EvaluationOutput::Error(err) = evaluate_input(&input).unwrap() else {
        panic!("expected evaluation error");
    };
    assert_eq!(err.error_category, "invalid-policy");
    assert_eq!(err.reason, "policy.dependency_cycle");
}

#[test]
fn reorder_observations_produces_byte_identical_canonical_receipt() {
    let input_a = make_input(standard_policy(), vec![pass_ci(), ready_review()], None);
    let input_b = make_input(standard_policy(), vec![ready_review(), pass_ci()], None);
    let bytes_a = encode_output_jcs(&evaluate_input(&input_a).unwrap()).unwrap();
    let bytes_b = encode_output_jcs(&evaluate_input(&input_b).unwrap()).unwrap();
    assert_eq!(bytes_a, bytes_b);
}

#[test]
fn jcs_sorts_object_keys_by_utf16_code_units() {
    // Oracle: RFC 8785 §3.2.3 sorting example (\uE000 vs \u{1F600}).
    let value = json!({
        "\u{E000}": 2,
        "\u{1F600}": 1,
        "b": true,
        "a": null
    });
    let bytes = to_jcs_bytes(&value).unwrap();
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        "{\"a\":null,\"b\":true,\"\u{1F600}\":1,\"\u{E000}\":2}"
    );
}

#[test]
fn jcs_canonicalizes_floats_per_rfc8785() {
    // Oracle: RFC 8785 §3.2.2.3 / ECMAScript Number::toString rules.
    assert_eq!(
        String::from_utf8(to_jcs_bytes(&json!(1.0)).unwrap()).unwrap(),
        "1"
    );
    assert_eq!(
        String::from_utf8(to_jcs_bytes(&json!(-0.0)).unwrap()).unwrap(),
        "0"
    );
    assert_eq!(
        String::from_utf8(to_jcs_bytes(&json!(-12.0)).unwrap()).unwrap(),
        "-12"
    );
    assert_eq!(
        String::from_utf8(to_jcs_bytes(&json!(1.5)).unwrap()).unwrap(),
        "1.5"
    );
    assert_eq!(
        String::from_utf8(to_jcs_bytes(&json!(1e20)).unwrap()).unwrap(),
        "100000000000000000000"
    );
    assert_eq!(
        String::from_utf8(to_jcs_bytes(&json!(1e21)).unwrap()).unwrap(),
        "1e+21"
    );
    assert_eq!(
        String::from_utf8(to_jcs_bytes(&json!(1e-6)).unwrap()).unwrap(),
        "0.000001"
    );
    assert_eq!(
        String::from_utf8(to_jcs_bytes(&json!(1e-7)).unwrap()).unwrap(),
        "1e-7"
    );
}

#[test]
fn jcs_enforces_ieee754_safe_integer_bounds() {
    // Oracle: IEEE-754 double-precision safe integer range ±(2^53 - 1) = ±9_007_199_254_740_991.
    assert_eq!(
        String::from_utf8(to_jcs_bytes(&json!(9_007_199_254_740_991_i64)).unwrap()).unwrap(),
        "9007199254740991"
    );
    assert_eq!(
        String::from_utf8(to_jcs_bytes(&json!(-9_007_199_254_740_991_i64)).unwrap()).unwrap(),
        "-9007199254740991"
    );
    assert!(matches!(
        to_jcs_bytes(&json!(9_007_199_254_740_992_i64)),
        Err(EvaluatorError::Jcs(_))
    ));
    assert!(matches!(
        to_jcs_bytes(&json!(-9_007_199_254_740_992_i64)),
        Err(EvaluatorError::Jcs(_))
    ));
    assert!(matches!(
        to_jcs_bytes(&json!(u64::MAX)),
        Err(EvaluatorError::Jcs(_))
    ));
}

#[test]
fn verify_replay_matches_exact_bytes_and_rejects_mutation() {
    let input = make_input(standard_policy(), vec![fail_ci(), ready_review()], None);
    let output = evaluate_input(&input).unwrap();
    let mut bytes = encode_output_jcs(&output).unwrap();
    assert!(verify_replay(&input, &bytes).unwrap());
    bytes.push(b'\n');
    assert!(!verify_replay(&input, &bytes).unwrap());
}

#[test]
fn diff_policy_preserves_original_receipt_and_lists_added_missing_obligations() {
    let ci_only = PolicyInput {
        id: "ci-only".to_owned(),
        semantics: "baseline".to_owned(),
        required: vec!["ci".to_owned()],
        dependencies: Vec::new(),
        exception_allowed: Vec::new(),
    };
    let from_input = make_input(ci_only, vec![pass_ci()], None);
    let to_input = make_input(standard_policy(), vec![pass_ci()], None);
    let report = diff_policy(&from_input, &to_input).unwrap();
    assert_eq!(report.from_policy_id, "ci-only");
    assert_eq!(report.to_policy_id, "standard");
    assert_eq!(report.added_obligations, vec!["review"]);
    assert_eq!(report.removed_obligations, Vec::<String>::new());
    assert_eq!(report.missing_evidence_obligations, vec!["review"]);
    assert!(report.ordinary_eligibility_changed);
    assert!(report.effective_eligibility_changed);
    assert_eq!(
        report.original_receipt.get("ordinary_eligibility"),
        Some(&json!(true))
    );
    assert_eq!(
        report.counterfactual_receipt.get("ordinary_eligibility"),
        Some(&json!(false))
    );
}

#[test]
fn bench_reports_separate_policy_load_and_eval_timings() {
    let input = make_input(standard_policy(), vec![pass_ci(), ready_review()], None);
    let report = run_bench(&input, 5).unwrap();
    assert_eq!(report.iterations, 5);
    assert!(report.policy_load_micros > 0 || report.eval_micros > 0);
    assert!(matches!(
        run_bench(&input, 0),
        Err(EvaluatorError::InvalidInput(_))
    ));
}

#[test]
fn constrained_regorus_rejects_disabled_time_builtin_as_engine_error() {
    let bad_rego = r#"
package axio.m0
import rego.v1
result := {"now": time.now_ns()}
"#;
    let loaded = LoadedPolicyEngine::load_source("bad.rego", bad_rego);
    let input = make_input(standard_policy(), vec![pass_ci(), ready_review()], None);
    let err = match loaded {
        Err(err) => err,
        Ok(engine) => engine
            .evaluate(&input)
            .expect_err("time.now_ns must be rejected when time feature is disabled"),
    };
    assert!(
        matches!(err, EvaluatorError::Engine(_)),
        "expected Engine error, got {err:?}"
    );
}

#[test]
fn undefined_rego_result_is_distinct_from_engine_error() {
    let undef_rego = r#"
package axio.m0
import rego.v1
result := {"ok": true} if { false }
"#;
    let engine = LoadedPolicyEngine::load_source("undef.rego", undef_rego)
        .expect("syntactically valid rego loads cleanly");
    let input = make_input(standard_policy(), vec![pass_ci(), ready_review()], None);
    let err = engine
        .evaluate(&input)
        .expect_err("undefined rule must return UndefinedResult");
    assert!(
        matches!(err, EvaluatorError::UndefinedResult { .. }),
        "expected UndefinedResult, got {err:?}"
    );
}

#[test]
fn in_toto_witness_file_conforms_to_statement_v1() {
    let witness_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("in-toto-witness.json");
    let raw = std::fs::read(&witness_path).expect("in-toto-witness.json should exist");
    let summary = validate_in_toto_witness(&raw).expect("witness should validate");
    assert_eq!(summary.statement_type, "https://in-toto.io/Statement/v1");
    assert_eq!(summary.subject_count, 1);
    assert!(summary.evidence_reference_count >= 2);
}
