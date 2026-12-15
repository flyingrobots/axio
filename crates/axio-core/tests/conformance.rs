//! Conformance test suite for `axio-core` covering contracts/v1 golden vectors,
//! JSON Schema 2020-12 validation, Founding Design §§17.1, 17.2, 17.4, and 17.5.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "integration tests assert loudly on conformance failures"
)]

use axio_core::{
    CollectionState, DiffPolicyError, EvaluationContext, EvaluationOutcome, ExceptionGrant,
    INPUT_SCHEMA, InputError, JCS_MAX_SAFE_INT, JCS_MIN_SAFE_INT, JcsError, MAX_DEPENDENCY_DEPTH,
    MAX_INPUT_BYTES, MAX_OBLIGATIONS, MAX_OBSERVATIONS, MergeInput, MergeReceipt, ObligationSpec,
    ObligationState, Observation, OptionalField, Policy, Subject, build_in_toto_decision_statement,
    diff_policy, diff_policy_batch, diff_policy_inputs, encode_canonical_jcs, encode_value_jcs,
    evaluate, explain_receipt, parse_and_validate_input, sha256_hex, verify_receipt,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn load_schema(filename: &str) -> jsonschema::Validator {
    let path = repo_root().join("contracts/v1").join(filename);
    let raw = fs::read_to_string(&path).expect("read schema file");
    let schema: Value = serde_json::from_str(&raw).expect("parse schema JSON");
    jsonschema::validator_for(&schema).expect("compile JSON Schema 2020-12")
}

fn default_subject() -> Subject {
    Subject {
        id: "S".to_owned(),
        repository: "flyingrobots/axio".to_owned(),
        pull_request: 7,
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
    trusted_producers.insert(
        "conversations_resolved".to_owned(),
        vec!["forge".to_owned()],
    );
    trusted_producers.insert(
        "attestation_present".to_owned(),
        vec!["attestor".to_owned()],
    );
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
        semantics: "axio.merge.eval/1".to_owned(),
        required: vec!["ci".to_owned(), "review".to_owned()],
        dependencies: BTreeMap::new(),
        exception_allowed: true,
        nonwaivable: Vec::new(),
        obligation_specs: None,
    }
}

fn obs(
    identity: &str,
    obligation: &str,
    producer: &str,
    attempt: i64,
    tick: i64,
    outcome: &str,
) -> Observation {
    Observation {
        identity: identity.to_owned(),
        obligation: obligation.to_owned(),
        producer: producer.to_owned(),
        repository: "flyingrobots/axio".to_owned(),
        pull_request: 7,
        target: "main".to_owned(),
        base: "B2".to_owned(),
        head: "H2".to_owned(),
        integration: "I2".to_owned(),
        attempt,
        tick,
        occurrence_tick: OptionalField::Absent,
        collection: CollectionState::Complete,
        outcome: outcome.to_owned(),
    }
}

fn baseline_input(observations: Vec<Observation>) -> MergeInput {
    MergeInput {
        schema: INPUT_SCHEMA.to_owned(),
        subject: default_subject(),
        context: default_context(),
        policy: standard_policy(),
        observations,
        grant: None,
    }
}

fn expect_receipt(outcome: EvaluationOutcome) -> MergeReceipt {
    match outcome {
        EvaluationOutcome::Receipt(receipt) => receipt,
        EvaluationOutcome::Error(err) => {
            panic!(
                "expected MergeReceipt, got EvaluationError: {} ({})",
                err.error_category, err.reason
            )
        }
    }
}

// =========================================================================
// Golden vectors & JSON Schema 2020-12 conformance
// =========================================================================

#[test]
fn golden_vectors_reproduce_canonical_bytes_and_sha256_byte_for_byte() {
    // Oracle: contracts/v1/golden-vectors.json (normative v1 RFC 8785 vectors).
    let path = repo_root().join("contracts/v1/golden-vectors.json");
    let raw = fs::read_to_string(&path).expect("read golden-vectors.json");
    let root: Value = serde_json::from_str(&raw).expect("parse golden-vectors.json");
    let vectors = root["vectors"].as_array().expect("vectors array");
    assert!(vectors.len() >= 6, "expected at least 6 golden vectors");

    for vector in vectors {
        let id = vector["id"].as_str().expect("vector id");
        let expected_canonical = vector["canonical_json"]
            .as_str()
            .expect("expected canonical_json");
        let expected_sha256 = vector["sha256"].as_str().expect("expected sha256");

        let actual_canonical =
            encode_value_jcs(&vector["document"]).expect("encode golden vector document");
        assert_eq!(
            actual_canonical, expected_canonical,
            "golden vector {id} canonical_json mismatch"
        );
        assert_eq!(
            sha256_hex(actual_canonical.as_bytes()),
            expected_sha256,
            "golden vector {id} sha256 mismatch"
        );
    }
}

#[test]
fn emitted_receipt_error_and_in_toto_validate_against_v1_json_schemas() {
    let receipt_validator = load_schema("receipt.schema.json");
    let error_validator = load_schema("evaluation-error.schema.json");
    let in_toto_validator = load_schema("in-toto-decision.schema.json");

    let input = baseline_input(vec![
        obs("c2", "ci", "runner", 2, 90, "success"),
        obs("r2", "review", "reviewer", 1, 92, "approved"),
    ]);
    let receipt = expect_receipt(evaluate(&input));
    let receipt_json = serde_json::to_value(&receipt).expect("receipt to Value");
    assert!(
        receipt_validator.is_valid(&receipt_json),
        "emitted receipt must validate against receipt.schema.json"
    );

    let statement =
        build_in_toto_decision_statement(&input, &receipt).expect("build in-toto statement");
    let statement_json = serde_json::to_value(&statement).expect("statement to Value");
    assert!(
        in_toto_validator.is_valid(&statement_json),
        "emitted in-toto statement must validate against in-toto-decision.schema.json"
    );

    let mut bad_input = input;
    bad_input.policy.semantics = "axio.merge.eval/99".to_owned();
    let EvaluationOutcome::Error(err) = evaluate(&bad_input) else {
        panic!("expected EvaluationError for unsupported semantics");
    };
    let err_json = serde_json::to_value(&err).expect("error to Value");
    assert!(
        error_validator.is_valid(&err_json),
        "emitted evaluation error must validate against evaluation-error.schema.json"
    );
}

// =========================================================================
// Input parsing, duplicate keys, safe integers, resource limits (§17.1)
// =========================================================================

#[test]
fn parser_rejects_oversized_input_before_decoding() {
    let oversized = vec![b' '; MAX_INPUT_BYTES + 1];
    let result = parse_and_validate_input(&oversized);
    assert!(matches!(
        result,
        Err(InputError::InputTooLarge {
            actual,
            limit: MAX_INPUT_BYTES
        }) if actual == MAX_INPUT_BYTES + 1
    ));
    let eval_err = result.unwrap_err().to_evaluation_error();
    assert_eq!(eval_err.subject_id, None);
    assert_eq!(eval_err.policy_id, None);
    assert_eq!(eval_err.error_category, "resource-limit-exceeded");
}

#[test]
fn parser_rejects_duplicate_json_keys() {
    let raw = br#"{"schema":"axio.merge.input/1","schema":"axio.merge.input/1"}"#;
    let result = parse_and_validate_input(raw);
    assert!(matches!(
        result,
        Err(InputError::DuplicateKey { ref key }) if key == "schema"
    ));
}

#[test]
fn parser_rejects_unsupported_schema_version() {
    let mut input = baseline_input(vec![]);
    input.schema = "axio.merge.input/2".to_owned();
    let bytes = serde_json::to_vec(&input).expect("serialize input");
    let result = parse_and_validate_input(&bytes);
    assert!(matches!(
        result,
        Err(InputError::UnsupportedSchema { ref found, .. }) if found == "axio.merge.input/2"
    ));
}

#[test]
fn parser_and_jcs_reject_unsafe_integers_outside_ieee754_bounds() {
    let mut input = baseline_input(vec![]);
    input.context.evaluation_tick = JCS_MAX_SAFE_INT + 1;
    let bytes = serde_json::to_vec(&input).expect("serialize unsafe int input");
    assert!(matches!(
        parse_and_validate_input(&bytes),
        Err(InputError::UnsafeInteger { .. })
    ));

    let jcs_high = encode_value_jcs(&json!({"tick": JCS_MAX_SAFE_INT + 1}));
    assert!(matches!(jcs_high, Err(JcsError::UnsafeInteger { .. })));

    let jcs_low = encode_value_jcs(&json!({"tick": JCS_MIN_SAFE_INT - 1}));
    assert!(matches!(jcs_low, Err(JcsError::UnsafeInteger { .. })));
}

#[test]
fn resource_limits_enforced_for_obligations_observations_and_dependency_depth() {
    // MAX_OBLIGATIONS exceeded
    let mut too_many_obs_policy = baseline_input(vec![]);
    too_many_obs_policy.policy.required = (0..=MAX_OBLIGATIONS)
        .map(|idx| format!("check_{idx}"))
        .collect();
    let bytes = serde_json::to_vec(&too_many_obs_policy).expect("serialize");
    assert!(matches!(
        parse_and_validate_input(&bytes),
        Err(InputError::ResourceLimitExceeded {
            resource: "obligations",
            ..
        })
    ));
    let EvaluationOutcome::Error(err) = evaluate(&too_many_obs_policy) else {
        panic!("evaluate must also enforce MAX_OBLIGATIONS");
    };
    assert_eq!(err.error_category, "resource-limit-exceeded");

    // MAX_OBSERVATIONS exceeded
    let mut too_many_observations = baseline_input(vec![]);
    too_many_observations.observations = (0..=MAX_OBSERVATIONS)
        .map(|idx| obs(&format!("id-{idx}"), "ci", "runner", 1, 90, "success"))
        .collect();
    let bytes = serde_json::to_vec(&too_many_observations).expect("serialize");
    assert!(matches!(
        parse_and_validate_input(&bytes),
        Err(InputError::ResourceLimitExceeded {
            resource: "observations",
            ..
        })
    ));
    let EvaluationOutcome::Error(err) = evaluate(&too_many_observations) else {
        panic!("evaluate must also enforce MAX_OBSERVATIONS");
    };
    assert_eq!(err.error_category, "resource-limit-exceeded");

    // MAX_DEPENDENCY_DEPTH exceeded (chain of 33 edges = depth 33 > 32)
    let mut deep_input = baseline_input(vec![]);
    let mut specs = BTreeMap::new();
    let mut deps = BTreeMap::new();
    let chain_len = MAX_DEPENDENCY_DEPTH + 2;
    for idx in 0..chain_len {
        let name = format!("ob_{idx:02}");
        specs.insert(
            name.clone(),
            ObligationSpec {
                positive_outcomes: vec!["ok".to_owned()],
                adverse_outcomes: vec!["bad".to_owned()],
            },
        );
        if idx + 1 < chain_len {
            deps.insert(name, vec![format!("ob_{:02}", idx + 1)]);
        }
    }
    deep_input.policy.required = vec!["ob_00".to_owned()];
    deep_input.policy.dependencies = deps;
    deep_input.policy.obligation_specs = Some(specs);
    let EvaluationOutcome::Error(err) = evaluate(&deep_input) else {
        panic!("evaluate must enforce MAX_DEPENDENCY_DEPTH");
    };
    assert_eq!(err.error_category, "resource-limit-exceeded");
}

// =========================================================================
// Core evaluation semantics (§17.1 & all 18 M0 cases + v1 extensions)
// =========================================================================

#[test]
fn core_positive_and_negative_receipt_cases() {
    // 1. All applicable obligations met -> positive receipt
    let positive_input = baseline_input(vec![
        obs("c2", "ci", "runner", 2, 90, "success"),
        obs("r2", "review", "reviewer", 1, 92, "approved"),
    ]);
    let receipt = expect_receipt(evaluate(&positive_input));
    assert!(receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);
    assert_eq!(receipt.obligations.len(), 2);
    assert_eq!(receipt.obligations[0].state, ObligationState::Met);
    assert_eq!(receipt.obligations[1].state, ObligationState::Met);

    // Verify normative policy_digest & evidence_manifest_digest preimages
    let expected_policy_digest =
        sha256_hex(&encode_canonical_jcs(&positive_input.policy).expect("jcs policy"));
    assert_eq!(receipt.policy_digest, expected_policy_digest);
    let expected_manifest_digest = sha256_hex(
        &encode_canonical_jcs(&json!({ "observations": positive_input.observations }))
            .expect("jcs evidence manifest"),
    );
    assert_eq!(receipt.evidence_manifest_digest, expected_manifest_digest);

    // Observation input permutation must produce identical evidence_manifest_digest and receipt
    let reversed_input = baseline_input(vec![
        obs("r2", "review", "reviewer", 1, 92, "approved"),
        obs("c2", "ci", "runner", 2, 90, "success"),
    ]);
    let reversed_receipt = expect_receipt(evaluate(&reversed_input));
    assert_eq!(receipt, reversed_receipt);

    // 2. CI failed, review met -> negative receipt
    let ci_failed = baseline_input(vec![
        obs("f2", "ci", "runner", 2, 90, "failure"),
        obs("r2", "review", "reviewer", 1, 92, "approved"),
    ]);
    let receipt = expect_receipt(evaluate(&ci_failed));
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].state, ObligationState::Failed);
    assert_eq!(receipt.obligations[0].reason, "evidence.adverse");

    // 3. Missing CI -> unknown / evidence.missing
    let missing_ci = baseline_input(vec![obs("r2", "review", "reviewer", 1, 92, "approved")]);
    let receipt = expect_receipt(evaluate(&missing_ci));
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].state, ObligationState::Unknown);
    assert_eq!(receipt.obligations[0].reason, "evidence.missing");

    // 4. Wrong head -> ignored, obligation unknown
    let mut wrong_head_obs = obs("r1", "review", "reviewer", 1, 92, "approved");
    wrong_head_obs.head = "H1".to_owned();
    let wrong_head = baseline_input(vec![
        obs("c2", "ci", "runner", 2, 90, "success"),
        wrong_head_obs,
    ]);
    let receipt = expect_receipt(evaluate(&wrong_head));
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[1].state, ObligationState::Unknown);

    // 5. Wrong integration -> ignored, obligation unknown
    let mut wrong_int_obs = obs("c3", "ci", "runner", 2, 90, "success");
    wrong_int_obs.integration = "I3".to_owned();
    let wrong_int = baseline_input(vec![
        wrong_int_obs,
        obs("r2", "review", "reviewer", 1, 92, "approved"),
    ]);
    let receipt = expect_receipt(evaluate(&wrong_int));
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].state, ObligationState::Unknown);

    // 6. Incomplete collection -> ignored, obligation unknown
    let mut partial_obs = obs("c4", "ci", "runner", 2, 90, "success");
    partial_obs.collection = CollectionState::Incomplete;
    let incomplete = baseline_input(vec![
        partial_obs,
        obs("r2", "review", "reviewer", 1, 92, "approved"),
    ]);
    let receipt = expect_receipt(evaluate(&incomplete));
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].state, ObligationState::Unknown);

    // 7. Untrusted producer -> ignored, obligation unknown
    let untrusted = baseline_input(vec![
        obs("c2", "ci", "runner", 2, 90, "success"),
        obs("r3", "review", "outsider", 1, 92, "approved"),
    ]);
    let receipt = expect_receipt(evaluate(&untrusted));
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[1].state, ObligationState::Unknown);

    // 8. Stale observation outside [window_start_tick, window_end_tick] -> unknown
    let stale = baseline_input(vec![
        obs("c2", "ci", "runner", 2, 90, "success"),
        obs("r4", "review", "reviewer", 1, 10, "approved"),
    ]);
    let receipt = expect_receipt(evaluate(&stale));
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[1].state, ObligationState::Unknown);
}

#[test]
fn supersession_contradiction_and_unrecognized_newer_attempt() {
    // Higher attempt failure supersedes earlier success
    let superseded = baseline_input(vec![
        obs("c1", "ci", "runner", 1, 85, "success"),
        obs("f2", "ci", "runner", 2, 90, "failure"),
        obs("r2", "review", "reviewer", 1, 92, "approved"),
    ]);
    let receipt = expect_receipt(evaluate(&superseded));
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].state, ObligationState::Failed);
    assert_eq!(receipt.obligations[0].evidence, vec!["f2".to_owned()]);

    // Unrecognized outcome at newer attempt supersedes earlier success -> unknown!
    let unrecognized_newer = baseline_input(vec![
        obs("c1", "ci", "runner", 1, 85, "success"),
        obs("c2", "ci", "runner", 2, 90, "cancelled"),
        obs("r2", "review", "reviewer", 1, 92, "approved"),
    ]);
    let receipt = expect_receipt(evaluate(&unrecognized_newer));
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].state, ObligationState::Unknown);

    // Same-attempt opposing outcomes -> unknown / evidence.contradiction
    let contradiction = baseline_input(vec![
        obs("c2", "ci", "runner", 2, 90, "success"),
        obs("c5", "ci", "runner", 2, 90, "failure"),
        obs("r2", "review", "reviewer", 1, 92, "approved"),
    ]);
    let receipt = expect_receipt(evaluate(&contradiction));
    assert!(!receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].state, ObligationState::Unknown);
    assert_eq!(receipt.obligations[0].reason, "evidence.contradiction");
}

#[test]
fn built_in_and_policy_declared_obligations_and_transitive_dependencies() {
    let mut input = baseline_input(vec![
        obs("c1", "ci", "runner", 1, 90, "success"),
        obs("r1", "review", "reviewer", 1, 90, "approved"),
        obs("t1", "conversations_resolved", "forge", 1, 90, "resolved"),
        obs("a1", "attestation_present", "attestor", 1, 90, "verified"),
        obs("s1", "security_scan", "scanner", 1, 90, "clean"),
    ]);
    input.observations[0].occurrence_tick = OptionalField::Value(88);
    input
        .context
        .trusted_producers
        .insert("security_scan".to_owned(), vec!["scanner".to_owned()]);
    input.policy.required = vec!["security_scan".to_owned()];
    input.policy.dependencies.insert(
        "security_scan".to_owned(),
        vec![
            "ci".to_owned(),
            "review".to_owned(),
            "conversations_resolved".to_owned(),
            "attestation_present".to_owned(),
        ],
    );
    let mut specs = BTreeMap::new();
    specs.insert(
        "security_scan".to_owned(),
        ObligationSpec {
            positive_outcomes: vec!["clean".to_owned()],
            adverse_outcomes: vec!["vulnerable".to_owned()],
        },
    );
    input.policy.obligation_specs = Some(specs);

    // Roundtrip through parse_and_validate_input preserves occurrence_tick
    let encoded = serde_json::to_vec(&input).expect("serialize");
    let parsed = parse_and_validate_input(&encoded).expect("parse valid input");
    assert_eq!(
        parsed.observations[0].occurrence_tick,
        OptionalField::Value(88)
    );

    let receipt = expect_receipt(evaluate(&parsed));
    assert!(receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);
    assert_eq!(receipt.obligations.len(), 5);
}

#[test]
fn refusal_errors_for_duplicate_identity_cycle_unknown_dependency_and_unsupported_semantics() {
    // Duplicate identity with conflicting payload
    let dup = baseline_input(vec![
        obs("c2", "ci", "runner", 2, 90, "success"),
        obs("c2", "ci", "runner", 2, 90, "failure"),
    ]);
    let EvaluationOutcome::Error(err) = evaluate(&dup) else {
        panic!("expected duplicate-identity error");
    };
    assert_eq!(err.error_category, "duplicate-identity");

    // Dependency cycle
    let mut cyclic = baseline_input(vec![]);
    cyclic
        .policy
        .dependencies
        .insert("ci".to_owned(), vec!["review".to_owned()]);
    cyclic
        .policy
        .dependencies
        .insert("review".to_owned(), vec!["ci".to_owned()]);
    let EvaluationOutcome::Error(err) = evaluate(&cyclic) else {
        panic!("expected invalid-policy error on cycle");
    };
    assert_eq!(err.error_category, "invalid-policy");

    // Unknown dependency endpoint
    let mut unknown_dep = baseline_input(vec![]);
    unknown_dep
        .policy
        .dependencies
        .insert("ci".to_owned(), vec!["nonexistent".to_owned()]);
    let EvaluationOutcome::Error(err) = evaluate(&unknown_dep) else {
        panic!("expected invalid-policy error on unknown dependency");
    };
    assert_eq!(err.error_category, "invalid-policy");

    // Unsupported semantics
    let mut unsupported = baseline_input(vec![]);
    unsupported.policy.semantics = "unsupported".to_owned();
    let EvaluationOutcome::Error(err) = evaluate(&unsupported) else {
        panic!("expected unsupported-semantics error");
    };
    assert_eq!(err.error_category, "unsupported-semantics");
}

// =========================================================================
// Offline verification & structured explanation (§17.1)
// =========================================================================

#[test]
fn verify_receipt_reproduces_positive_and_negative_and_refuses_mismatch() {
    // Positive receipt replay
    let pos_input = baseline_input(vec![
        obs("c2", "ci", "runner", 2, 90, "success"),
        obs("r2", "review", "reviewer", 1, 92, "approved"),
    ]);
    let pos_input_bytes = serde_json::to_vec(&pos_input).expect("serialize pos input");
    let pos_outcome = evaluate(&pos_input);
    let pos_receipt_bytes = encode_canonical_jcs(&pos_outcome).expect("jcs pos receipt");
    let report = verify_receipt(&pos_input_bytes, &pos_receipt_bytes).expect("verify pos");
    assert!(report.verified);
    assert_eq!(report.expected_digest, report.actual_digest);

    // Negative receipt replay (must also succeed!)
    let neg_input = baseline_input(vec![obs("c2", "ci", "runner", 2, 90, "success")]);
    let neg_input_bytes = serde_json::to_vec(&neg_input).expect("serialize neg input");
    let neg_outcome = evaluate(&neg_input);
    let neg_receipt_bytes = encode_canonical_jcs(&neg_outcome).expect("jcs neg receipt");
    let report = verify_receipt(&neg_input_bytes, &neg_receipt_bytes).expect("verify neg");
    assert!(report.verified);

    // Cross-mismatch (pos input against neg receipt) -> verified == false
    let mismatch = verify_receipt(&pos_input_bytes, &neg_receipt_bytes).expect("verify mismatch");
    assert!(!mismatch.verified);
    assert_ne!(mismatch.expected_digest, mismatch.actual_digest);
    assert!(mismatch.mismatch_reason.is_some());
}

#[test]
fn explain_receipt_references_exact_obligations_evidence_and_exception() {
    let mut input = baseline_input(vec![
        obs("f2", "ci", "runner", 2, 90, "failure"),
        obs("r2", "review", "reviewer", 1, 92, "approved"),
    ]);
    input.grant = Some(ExceptionGrant {
        issuer: "maintainer".to_owned(),
        policy: "standard".to_owned(),
        subject: "S".to_owned(),
        obligation: "ci".to_owned(),
        first_tick: 95,
        last_tick: 105,
        reason: "runner outage".to_owned(),
        remediation: "rerun before release".to_owned(),
    });
    let receipt = expect_receipt(evaluate(&input));
    let explanation = explain_receipt(&receipt);
    assert_eq!(explanation.subject_id, "S");
    assert!(!explanation.ordinary_eligibility);
    assert!(explanation.effective_eligibility);
    assert!(explanation.applied_exception.is_some());
    assert_eq!(explanation.obligations.len(), 2);
    let ci_exp = &explanation.obligations[0];
    assert_eq!(ci_exp.id, "ci");
    assert_eq!(ci_exp.evidence, vec!["f2".to_owned()]);
    assert!(ci_exp.waived_by_exception);
}

// =========================================================================
// Counterfactual policy evaluation (§17.2)
// =========================================================================

#[test]
fn counterfactual_diff_policy_single_batch_and_drift_refusal() {
    let ci_only_policy = Policy {
        id: "ci-only".to_owned(),
        semantics: "axio.merge.eval/1".to_owned(),
        required: vec!["ci".to_owned()],
        dependencies: BTreeMap::new(),
        exception_allowed: false,
        nonwaivable: Vec::new(),
        obligation_specs: None,
    };
    let mut from_bundle = baseline_input(vec![obs("c2", "ci", "runner", 2, 90, "success")]);
    from_bundle.policy = ci_only_policy;
    let original_snapshot = from_bundle.clone();

    let to_policy = standard_policy();
    let report = diff_policy(&from_bundle, &to_policy).expect("diff_policy");
    // Original bundle and receipt untouched
    assert_eq!(from_bundle, original_snapshot);
    assert!(report.ordinary_eligibility_changed);
    assert!(report.effective_eligibility_changed);
    assert_eq!(report.added_obligations, vec!["review".to_owned()]);
    assert_eq!(report.unestablished_obligations, vec!["review".to_owned()]);

    // Batch diff
    let batch = diff_policy_batch(&[from_bundle.clone(), original_snapshot], &to_policy)
        .expect("diff_policy_batch");
    assert_eq!(batch.total_bundles, 2);
    assert_eq!(batch.effective_changed_count, 2);

    // Non-policy drift refusal
    let mut drifted = from_bundle.clone();
    drifted.subject.head = "H9".to_owned();
    let drift_err = diff_policy_inputs(&from_bundle, &drifted);
    assert!(matches!(
        drift_err,
        Err(DiffPolicyError::NonPolicyInputMismatch { field: "subject" })
    ));
}

// =========================================================================
// Exception conformance (§17.4)
// =========================================================================

#[test]
fn exception_conformance_authorized_expired_untrusted_wrong_subject_nonwaivable_and_disallowed() {
    let base_grant = ExceptionGrant {
        issuer: "maintainer".to_owned(),
        policy: "standard".to_owned(),
        subject: "S".to_owned(),
        obligation: "ci".to_owned(),
        first_tick: 95,
        last_tick: 105,
        reason: "runner outage".to_owned(),
        remediation: "rerun before release".to_owned(),
    };

    let make_input = |grant: ExceptionGrant| {
        let mut input = baseline_input(vec![
            obs("f2", "ci", "runner", 2, 90, "failure"),
            obs("r2", "review", "reviewer", 1, 92, "approved"),
        ]);
        input.grant = Some(grant);
        input
    };

    // 1. Authorized applicable exception -> preserves failed + ordinary=false + effective=true + remediation
    let receipt = expect_receipt(evaluate(&make_input(base_grant.clone())));
    assert!(!receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);
    assert_eq!(receipt.obligations[0].state, ObligationState::Failed);
    let applied = receipt.exception.expect("applied exception");
    assert_eq!(applied.original_state, ObligationState::Failed);
    assert_eq!(applied.remediation, "rerun before release");

    // 2. Expired exception -> refused
    let mut expired_grant = base_grant.clone();
    expired_grant.last_tick = 99;
    let receipt = expect_receipt(evaluate(&make_input(expired_grant)));
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());

    // 3. Untrusted issuer -> refused
    let mut untrusted_grant = base_grant.clone();
    untrusted_grant.issuer = "guest".to_owned();
    let receipt = expect_receipt(evaluate(&make_input(untrusted_grant)));
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());

    // 4. Wrong subject -> refused
    let mut wrong_subject = base_grant.clone();
    wrong_subject.subject = "S-other".to_owned();
    let receipt = expect_receipt(evaluate(&make_input(wrong_subject)));
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());

    // 5. Nonwaivable integrity obligation -> refused
    let mut nonwaivable_input = make_input(base_grant.clone());
    nonwaivable_input.policy.nonwaivable = vec!["ci".to_owned()];
    let receipt = expect_receipt(evaluate(&nonwaivable_input));
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());

    // 6. Exception mechanism disallowed by policy -> refused
    let mut disallowed_input = make_input(base_grant);
    disallowed_input.policy.exception_allowed = false;
    let receipt = expect_receipt(evaluate(&disallowed_input));
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());
}

#[test]
fn golden_merge_input_evaluates_to_positive_merge_receipt_byte_for_byte_and_verifies() {
    // Oracle: contracts/v1/golden-vectors.json (merge-input-valid -> positive-merge-receipt).
    let path = repo_root().join("contracts/v1/golden-vectors.json");
    let raw = fs::read_to_string(&path).expect("read golden-vectors.json");
    let root: Value = serde_json::from_str(&raw).expect("parse golden-vectors.json");
    let vectors = root["vectors"].as_array().expect("vectors array");

    let input_vec = vectors
        .iter()
        .find(|v| v["id"].as_str() == Some("merge-input-valid"))
        .expect("merge-input-valid vector");
    let receipt_vec = vectors
        .iter()
        .find(|v| v["id"].as_str() == Some("positive-merge-receipt"))
        .expect("positive-merge-receipt vector");

    let input_bytes = input_vec["canonical_json"]
        .as_str()
        .expect("merge-input-valid canonical_json")
        .as_bytes();
    let expected_receipt_canonical = receipt_vec["canonical_json"]
        .as_str()
        .expect("positive-merge-receipt canonical_json");
    let expected_receipt_sha256 = receipt_vec["sha256"]
        .as_str()
        .expect("positive-merge-receipt sha256");

    let parsed = parse_and_validate_input(input_bytes).expect("parse merge-input-valid");
    let outcome = evaluate(&parsed);
    let actual_bytes = encode_canonical_jcs(&outcome).expect("encode evaluated receipt");
    assert_eq!(
        std::str::from_utf8(&actual_bytes).expect("utf-8"),
        expected_receipt_canonical,
        "evaluated merge-input-valid must match positive-merge-receipt byte-for-byte"
    );
    assert_eq!(
        sha256_hex(&actual_bytes),
        expected_receipt_sha256,
        "evaluated receipt SHA-256 must match golden positive-merge-receipt"
    );

    let report =
        verify_receipt(input_bytes, expected_receipt_canonical.as_bytes()).expect("verify_receipt");
    assert!(report.verified);
    assert_eq!(report.actual_digest, expected_receipt_sha256);
}

#[test]
fn parser_enforces_trusted_producers_bounds_and_required_grant_field() {
    // Missing required "grant" key must fail validation
    let input = baseline_input(vec![]);
    let mut obj = serde_json::to_value(&input)
        .expect("to Value")
        .as_object()
        .expect("object")
        .clone();
    obj.remove("grant");
    let missing_grant_bytes = serde_json::to_vec(&Value::Object(obj)).expect("serialize");
    assert!(matches!(
        parse_and_validate_input(&missing_grant_bytes),
        Err(InputError::Validation { ref message }) if message.contains("grant")
    ));

    // trusted_producers map keys > MAX_OBLIGATIONS must fail with ResourceLimitExceeded
    let mut too_many_tp_keys = baseline_input(vec![]);
    too_many_tp_keys.context.trusted_producers.clear();
    for idx in 0..=MAX_OBLIGATIONS {
        too_many_tp_keys
            .context
            .trusted_producers
            .insert(format!("ob_{idx}"), vec!["p".to_owned()]);
    }
    let bytes = serde_json::to_vec(&too_many_tp_keys).expect("serialize");
    assert!(matches!(
        parse_and_validate_input(&bytes),
        Err(InputError::ResourceLimitExceeded {
            resource: "trusted_producers",
            ..
        })
    ));

    // trusted_producers value list > MAX_OBLIGATIONS must fail with ResourceLimitExceeded
    let mut too_many_tp_vals = baseline_input(vec![]);
    too_many_tp_vals.context.trusted_producers.insert(
        "ci".to_owned(),
        (0..=MAX_OBLIGATIONS)
            .map(|i| format!("runner_{i}"))
            .collect(),
    );
    let bytes = serde_json::to_vec(&too_many_tp_vals).expect("serialize");
    assert!(matches!(
        parse_and_validate_input(&bytes),
        Err(InputError::ResourceLimitExceeded {
            resource: "trusted_producers",
            ..
        })
    ));
}

#[test]
fn evaluate_and_diff_policy_inputs_refuse_schema_mismatch() {
    let mut bad_schema = baseline_input(vec![]);
    bad_schema.schema = "axio.merge.input/2".to_owned();
    let EvaluationOutcome::Error(err) = evaluate(&bad_schema) else {
        panic!("evaluate must refuse unsupported input.schema");
    };
    assert_eq!(err.error_category, "unsupported-schema");

    let valid = baseline_input(vec![]);
    let drift = diff_policy_inputs(&valid, &bad_schema);
    assert!(matches!(
        drift,
        Err(DiffPolicyError::NonPolicyInputMismatch { field: "schema" })
    ));
}

// =========================================================================
// HEXAGON dependency-direction conformance (§17.5)
// =========================================================================

#[test]
fn hexagon_core_has_zero_adapter_cli_network_fs_or_clock_dependencies() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let cargo_toml =
        fs::read_to_string(crate_dir.join("Cargo.toml")).expect("read axio-core Cargo.toml");
    for forbidden in ["parley-vous", "wesley", "reqwest", "tokio", "hyper", "clap"] {
        assert!(
            !cargo_toml.contains(forbidden),
            "crates/axio-core/Cargo.toml must not depend on adapter/CLI/network crate {forbidden}"
        );
    }

    let src_dir = crate_dir.join("src");
    let entries = fs::read_dir(&src_dir).expect("read crates/axio-core/src");
    let mut inspected = 0usize;
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            inspected += 1;
            let content = fs::read_to_string(&path).expect("read src file");
            for forbidden in [
                "std::fs",
                "std::net",
                "std::env",
                "SystemTime",
                "Instant::now",
                "parley_vous",
                "reqwest",
            ] {
                assert!(
                    !content.contains(forbidden),
                    "{} must not reference forbidden effectful symbol {forbidden}",
                    path.display()
                );
            }
        }
    }
    assert!(inspected >= 8, "expected at least 8 core source files");
}

#[test]
fn parser_handles_negative_zero_and_reserved_key_values_independently_of_feature_unification() {
    let base = baseline_input(vec![obs("c1", "ci", "runner", 1, 95, "success")]);
    let raw = String::from_utf8(serde_json::to_vec(&base).expect("serialize")).expect("utf8");

    // 1. RFC 8259 integer -0 normalizes to 0 identically in standalone axio-core, CLI, and Python.
    let neg_zero = raw.replacen("\"attempt\":1", "\"attempt\":-0", 1);
    assert_ne!(neg_zero, raw);
    let parsed = parse_and_validate_input(neg_zero.as_bytes())
        .expect("standalone axio-core must accept RFC 8259 integer -0 as 0");
    assert_eq!(parsed.observations[0].attempt, 0);

    // 2. Float tokens (-0.0, 0.0, 1e0) remain forbidden.
    for float_token in ["-0.0", "0.0", "1e0"] {
        let with_float = raw.replacen("\"attempt\":1", &format!("\"attempt\":{float_token}"), 1);
        assert!(
            matches!(
                parse_and_validate_input(with_float.as_bytes()),
                Err(InputError::NonIntegerFloat)
            ),
            "float token {float_token} must be rejected as NonIntegerFloat"
        );
    }

    // 3. Legitimate string VALUES containing "$serde_json::private::Number" (including followed by ':')
    // must NOT be falsely rejected as reserved object keys.
    let mut value_control = base.clone();
    value_control.subject.id = "$serde_json::private::Number".to_owned();
    value_control.subject.target = "$serde_json::private::Number:not-a-key".to_owned();
    let value_bytes = serde_json::to_vec(&value_control).expect("serialize value control");
    let parsed_val = parse_and_validate_input(&value_bytes)
        .expect("reserved string used as a string value must be accepted");
    assert_eq!(parsed_val.subject.id, "$serde_json::private::Number");

    // 4. Unicode-escaped duplicate object keys (\u0073chema == "schema") must be rejected.
    let unicode_dup = raw.replacen(
        "\"schema\":\"axio.merge.input/1\"",
        "\"schema\":\"axio.merge.input/1\",\"\\u0073chema\":\"axio.merge.input/1\"",
        1,
    );
    assert!(matches!(
        parse_and_validate_input(unicode_dup.as_bytes()),
        Err(InputError::DuplicateKey { ref key }) if key == "schema"
    ));
}
