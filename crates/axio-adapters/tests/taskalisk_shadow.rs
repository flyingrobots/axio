//! Conformance, shadow-isolation, and HEXAGON substitution tests for the
//! Taskalisk observation bundle adapter and shadow comparison consumer.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "integration tests assert loudly on conformance failures"
)]

use axio_adapters::{
    AdapterError, LegacyAdmissionOutcome, LegacySubjectCoordinates, ShadowAuditSummary,
    ShadowAxioResult, ShadowComparisonClass, ShadowComparisonExpectations, ShadowConsumer,
    TaskaliskCheckKind, TaskaliskCheckState, TaskaliskHeadCheck, TaskaliskObservationAdapter,
    TaskaliskObservationSnapshot, TaskaliskReviewReceipt, TaskaliskReviewScope,
    TaskaliskThreadSummary, normalize_taskalisk_snapshot, parse_taskalisk_snapshot,
    taskalisk_subject_id,
};
use axio_core::{
    CollectionState, ERROR_SCHEMA, EVALUATOR_SEMANTICS, EvaluationContext, EvaluationError,
    EvaluationOutcome, INPUT_SCHEMA, MergeInput, MergeReceipt, ObligationState, Observation,
    OptionalField, Policy, RESULT_KIND_ERROR, Subject, encode_canonical_jcs, evaluate,
    parse_and_validate_input, sha256_hex,
};
use std::collections::BTreeMap;

const HEAD_SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BASE_SHA: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const INTEGRATION_SHA: &str = "cccccccccccccccccccccccccccccccccccccccc";
const OTHER_HEAD_SHA: &str = "dddddddddddddddddddddddddddddddddddddddd";
const OTHER_BASE_SHA: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const OTHER_INTEGRATION_SHA: &str = "1111111111111111111111111111111111111111";

fn default_policy() -> Policy {
    Policy {
        id: "taskalisk-shadow-policy-v1".to_owned(),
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
    trusted_producers.insert("review".to_owned(), vec!["reviewer-alice".to_owned()]);
    trusted_producers.insert(
        "conversations_resolved".to_owned(),
        vec!["taskalisk-gate".to_owned()],
    );
    EvaluationContext {
        evaluation_tick: 200,
        window_start_tick: 100,
        window_end_tick: 200,
        trusted_producers,
        trusted_grant_issuers: Vec::new(),
    }
}

fn positive_snapshot() -> TaskaliskObservationSnapshot {
    TaskaliskObservationSnapshot {
        repository: "flyingrobots/axio".to_owned(),
        pull_request: 29,
        base_ref: "main".to_owned(),
        base_sha: BASE_SHA.to_owned(),
        head_sha: HEAD_SHA.to_owned(),
        head_now_sha: HEAD_SHA.to_owned(),
        integration_sha: INTEGRATION_SHA.to_owned(),
        cross_repository: false,
        collection_complete: true,
        captured_tick: 190,
        checks: vec![TaskaliskHeadCheck {
            id: "check-101".to_owned(),
            name: "ci/test".to_owned(),
            kind: TaskaliskCheckKind::CheckRun,
            state: TaskaliskCheckState::Passed,
            producer: "github-actions".to_owned(),
            head_sha: HEAD_SHA.to_owned(),
            integration_sha: INTEGRATION_SHA.to_owned(),
            attempt: 1,
            observed_tick: 185,
            required: true,
            complete: true,
        }],
        review_receipts: vec![TaskaliskReviewReceipt {
            id: "receipt-201".to_owned(),
            reviewer: "reviewer-alice".to_owned(),
            head_sha: HEAD_SHA.to_owned(),
            decision: "READY".to_owned(),
            scope: TaskaliskReviewScope::Full,
            open_findings: Some(0),
            submitted_tick: 188,
            attempt: 1,
            complete: true,
        }],
        threads: TaskaliskThreadSummary {
            unresolved_count: 0,
            open_review_requests: 0,
            observed_tick: 190,
            producer: "taskalisk-gate".to_owned(),
            complete: true,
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

fn default_expectations() -> ShadowComparisonExpectations {
    let policy = default_policy();
    let policy_digest = sha256_hex(&encode_canonical_jcs(&policy).expect("encode default policy"));
    ShadowComparisonExpectations {
        expected_policy_id: policy.id,
        expected_policy_digest: policy_digest,
        expected_trusted_producers: default_context().trusted_producers,
    }
}

fn default_legacy_subject() -> LegacySubjectCoordinates {
    LegacySubjectCoordinates {
        repository: Some("flyingrobots/axio".to_owned()),
        pull_request: Some(29),
        target: Some("main".to_owned()),
        base_sha: Some(BASE_SHA.to_owned()),
        head_sha: Some(HEAD_SHA.to_owned()),
        integration_sha: Some(INTEGRATION_SHA.to_owned()),
    }
}

fn legacy_outcome(eligible: bool, refusals: &[&str]) -> LegacyAdmissionOutcome {
    LegacyAdmissionOutcome {
        pull_request: "flyingrobots/axio#29".to_owned(),
        expected_head: HEAD_SHA.to_owned(),
        subject: default_legacy_subject(),
        collection_complete: true,
        eligible,
        refusals: refusals.iter().map(|code| (*code).to_owned()).collect(),
    }
}

fn encode_input_and_receipt(input: &MergeInput) -> (Vec<u8>, Vec<u8>) {
    let input_bytes = serde_json::to_vec(input).expect("serialize MergeInput");
    let receipt = expect_receipt(evaluate(input));
    let receipt_bytes = encode_canonical_jcs(&receipt).expect("encode receipt JCS");
    (input_bytes, receipt_bytes)
}

#[test]
fn golden_shared_observation_agreement_eligible() {
    let raw = serde_json::to_vec(&positive_snapshot()).expect("serialize snapshot");
    let snapshot = parse_taskalisk_snapshot(&raw).expect("parse Taskalisk snapshot JSON");
    let input = TaskaliskObservationAdapter
        .normalize(&snapshot, default_policy(), default_context(), None)
        .expect("normalize positive snapshot");

    let encoded_input = serde_json::to_vec(&input).expect("serialize MergeInput");
    let validated =
        parse_and_validate_input(&encoded_input).expect("normalized bundle must pass axio-core");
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

    let receipt_bytes = encode_canonical_jcs(&receipt).expect("encode receipt JCS");
    let legacy = legacy_outcome(true, &[]);
    let record = ShadowConsumer::compare(
        &legacy,
        &default_expectations(),
        &encoded_input,
        ShadowAxioResult::ReceiptBytes(receipt_bytes),
    );

    assert_eq!(
        record.classification,
        ShadowComparisonClass::ComparableAgreement
    );
    assert!(record.authoritative_eligible);
    assert_eq!(record.authoritative_eligible, legacy.eligible);
    assert!(!record.authorizes_merge);
    assert_eq!(record.axio_eligible, Some(true));
    assert_eq!(record.axio_ordinary_eligible, Some(true));
    assert_eq!(
        record.axio_subject_id.as_deref(),
        Some(taskalisk_subject_id(&snapshot).as_str())
    );
}

#[test]
fn golden_shared_observation_agreement_ineligible() {
    let mut snapshot = positive_snapshot();
    snapshot.checks[0].state = TaskaliskCheckState::Failed;
    snapshot.review_receipts[0].decision = "CHANGES_REQUIRED".to_owned();
    snapshot.threads.unresolved_count = 2;

    let input = normalize_taskalisk_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize ineligible snapshot");
    let encoded_input = serde_json::to_vec(&input).expect("serialize MergeInput");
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
        ObligationState::Failed
    );

    let receipt_bytes = encode_canonical_jcs(&receipt).expect("encode receipt JCS");
    let legacy = legacy_outcome(
        false,
        &["ci_not_passed", "review_not_ready", "unresolved_threads"],
    );
    let record = ShadowConsumer::compare(
        &legacy,
        &default_expectations(),
        &encoded_input,
        ShadowAxioResult::ReceiptBytes(receipt_bytes),
    );

    assert_eq!(
        record.classification,
        ShadowComparisonClass::ComparableAgreement
    );
    assert!(!record.authoritative_eligible);
    assert_eq!(record.authoritative_eligible, legacy.eligible);
    assert!(!record.authorizes_merge);
    assert_eq!(record.axio_eligible, Some(false));
}

#[test]
fn shadow_isolation_under_axio_outage_preserves_legacy_authority() {
    let input = normalize_taskalisk_snapshot(
        &positive_snapshot(),
        default_policy(),
        default_context(),
        None,
    )
    .expect("normalize positive");
    let encoded_input = serde_json::to_vec(&input).expect("serialize MergeInput");

    for eligible in [true, false] {
        let legacy = legacy_outcome(eligible, if eligible { &[] } else { &["ci_not_passed"] });
        let record = ShadowConsumer::compare(
            &legacy,
            &default_expectations(),
            &encoded_input,
            ShadowAxioResult::Unavailable {
                reason: "shadow worker timed out".to_owned(),
            },
        );
        assert_eq!(record.classification, ShadowComparisonClass::Unavailable);
        assert_eq!(record.authoritative_eligible, legacy.eligible);
        assert!(!record.authorizes_merge);
        assert_eq!(record.axio_eligible, None);
        assert!(record.detail.is_some());
    }
}

#[test]
fn shadow_isolation_under_axio_evaluation_error_preserves_legacy_authority() {
    let input = normalize_taskalisk_snapshot(
        &positive_snapshot(),
        default_policy(),
        default_context(),
        None,
    )
    .expect("normalize positive");
    let encoded_input = serde_json::to_vec(&input).expect("serialize MergeInput");

    for eligible in [true, false] {
        let legacy = legacy_outcome(eligible, if eligible { &[] } else { &["draft"] });
        let eval_err = EvaluationError {
            schema: ERROR_SCHEMA.to_owned(),
            evaluator_semantics: EVALUATOR_SEMANTICS.to_owned(),
            result_kind: RESULT_KIND_ERROR.to_owned(),
            subject_id: Some("taskalisk:flyingrobots/axio#29".to_owned()),
            policy_id: Some("taskalisk-shadow-policy-v1".to_owned()),
            error_category: "unsupported_semantics".to_owned(),
            reason: "policy semantics mismatch".to_owned(),
        };
        let record = ShadowConsumer::compare(
            &legacy,
            &default_expectations(),
            &encoded_input,
            ShadowAxioResult::EvaluationError(eval_err),
        );
        assert_eq!(
            record.classification,
            ShadowComparisonClass::EvaluationError
        );
        assert_eq!(record.authoritative_eligible, legacy.eligible);
        assert!(!record.authorizes_merge);
        assert_eq!(record.axio_eligible, None);
        assert!(record.detail.is_some());
    }
}

#[test]
fn shadow_isolation_under_malformed_receipt_bytes_preserves_legacy_authority() {
    let input = normalize_taskalisk_snapshot(
        &positive_snapshot(),
        default_policy(),
        default_context(),
        None,
    )
    .expect("normalize positive");
    let encoded_input = serde_json::to_vec(&input).expect("serialize MergeInput");

    let malformed_payloads: Vec<Vec<u8>> = vec![
        b"{not-valid-json".to_vec(),
        br#"{"schema":"wrong/1","effective_eligibility":true}"#.to_vec(),
        Vec::new(),
    ];

    for payload in malformed_payloads {
        for eligible in [true, false] {
            let legacy = legacy_outcome(eligible, &[]);
            let record = ShadowConsumer::compare(
                &legacy,
                &default_expectations(),
                &encoded_input,
                ShadowAxioResult::ReceiptBytes(payload.clone()),
            );
            assert_eq!(
                record.classification,
                ShadowComparisonClass::MalformedReceipt
            );
            assert_eq!(record.authoritative_eligible, legacy.eligible);
            assert!(!record.authorizes_merge);
            assert_eq!(record.axio_eligible, None);
            assert!(record.detail.is_some());
        }
    }
}

#[test]
fn shadow_isolation_under_disagreement_preserves_legacy_authority() {
    let positive_input = normalize_taskalisk_snapshot(
        &positive_snapshot(),
        default_policy(),
        default_context(),
        None,
    )
    .expect("normalize positive");
    let (positive_input_bytes, positive_bytes) = encode_input_and_receipt(&positive_input);

    // Case 1: Legacy refuses, Axio says eligible -> legacy remains authoritative (false).
    let legacy_refused = legacy_outcome(false, &["draft"]);
    let record_a = ShadowConsumer::compare(
        &legacy_refused,
        &default_expectations(),
        &positive_input_bytes,
        ShadowAxioResult::ReceiptBytes(positive_bytes),
    );
    assert_eq!(
        record_a.classification,
        ShadowComparisonClass::ComparableDisagreement {
            legacy_eligible: false,
            axio_eligible: true,
        }
    );
    assert!(!record_a.authoritative_eligible);
    assert_eq!(record_a.authoritative_eligible, legacy_refused.eligible);
    assert!(!record_a.authorizes_merge);

    // Case 2: Legacy admits, Axio says ineligible -> legacy remains authoritative (true), authorizes_merge still false.
    let mut neg_snapshot = positive_snapshot();
    neg_snapshot.checks[0].state = TaskaliskCheckState::Failed;
    let negative_input =
        normalize_taskalisk_snapshot(&neg_snapshot, default_policy(), default_context(), None)
            .expect("normalize negative");
    let (negative_input_bytes, negative_bytes) = encode_input_and_receipt(&negative_input);

    let legacy_admitted = legacy_outcome(true, &[]);
    let record_b = ShadowConsumer::compare(
        &legacy_admitted,
        &default_expectations(),
        &negative_input_bytes,
        ShadowAxioResult::ReceiptBytes(negative_bytes),
    );
    assert_eq!(
        record_b.classification,
        ShadowComparisonClass::ComparableDisagreement {
            legacy_eligible: true,
            axio_eligible: false,
        }
    );
    assert!(record_b.authoritative_eligible);
    assert_eq!(record_b.authoritative_eligible, legacy_admitted.eligible);
    assert!(!record_b.authorizes_merge);
}

#[test]
fn hexagon_adapter_substitution_produces_byte_identical_canonical_receipt() {
    // HEXAGON Law III/VI: an independent non-Taskalisk MergeInput carrying the
    // exact same subject, context, policy, and observations produces byte-identical
    // canonical receipt bytes to normalize_taskalisk_snapshot.
    let snapshot = positive_snapshot();
    let adapted_input =
        normalize_taskalisk_snapshot(&snapshot, default_policy(), default_context(), None)
            .expect("normalize Taskalisk snapshot");

    let independent_input = MergeInput {
        schema: INPUT_SCHEMA.to_owned(),
        subject: Subject {
            id: taskalisk_subject_id(&snapshot),
            repository: "flyingrobots/axio".to_owned(),
            pull_request: 29,
            target: "main".to_owned(),
            base: BASE_SHA.to_owned(),
            head: HEAD_SHA.to_owned(),
            integration: INTEGRATION_SHA.to_owned(),
        },
        context: default_context(),
        policy: default_policy(),
        observations: vec![
            Observation {
                identity: "taskalisk:check:check-101:attempt:1".to_owned(),
                obligation: "ci".to_owned(),
                producer: "github-actions".to_owned(),
                repository: "flyingrobots/axio".to_owned(),
                pull_request: 29,
                target: "main".to_owned(),
                base: BASE_SHA.to_owned(),
                head: HEAD_SHA.to_owned(),
                integration: INTEGRATION_SHA.to_owned(),
                attempt: 1,
                tick: 185,
                occurrence_tick: OptionalField::Absent,
                collection: CollectionState::Complete,
                outcome: "success".to_owned(),
            },
            Observation {
                identity: "taskalisk:review:receipt-201:attempt:1".to_owned(),
                obligation: "review".to_owned(),
                producer: "reviewer-alice".to_owned(),
                repository: "flyingrobots/axio".to_owned(),
                pull_request: 29,
                target: "main".to_owned(),
                base: BASE_SHA.to_owned(),
                head: HEAD_SHA.to_owned(),
                integration: INTEGRATION_SHA.to_owned(),
                attempt: 1,
                tick: 188,
                occurrence_tick: OptionalField::Absent,
                collection: CollectionState::Complete,
                outcome: "approved".to_owned(),
            },
            Observation {
                identity: format!("taskalisk:threads:flyingrobots/axio#29@{HEAD_SHA}:190"),
                obligation: "conversations_resolved".to_owned(),
                producer: "taskalisk-gate".to_owned(),
                repository: "flyingrobots/axio".to_owned(),
                pull_request: 29,
                target: "main".to_owned(),
                base: BASE_SHA.to_owned(),
                head: HEAD_SHA.to_owned(),
                integration: INTEGRATION_SHA.to_owned(),
                attempt: 1,
                tick: 190,
                occurrence_tick: OptionalField::Absent,
                collection: CollectionState::Complete,
                outcome: "resolved".to_owned(),
            },
        ],
        grant: None,
    };

    let adapted_receipt = expect_receipt(evaluate(&adapted_input));
    let independent_receipt = expect_receipt(evaluate(&independent_input));

    let adapted_bytes = encode_canonical_jcs(&adapted_receipt).expect("encode adapted receipt");
    let independent_bytes =
        encode_canonical_jcs(&independent_receipt).expect("encode independent receipt");

    assert_eq!(adapted_bytes, independent_bytes);
}

#[test]
fn incomplete_or_head_moved_snapshot_never_produces_positive_eligibility() {
    // Case 1: collection_complete == false
    let mut incomplete_snapshot = positive_snapshot();
    incomplete_snapshot.collection_complete = false;
    let input = normalize_taskalisk_snapshot(
        &incomplete_snapshot,
        default_policy(),
        default_context(),
        None,
    )
    .expect("normalize incomplete snapshot");
    assert!(
        input
            .observations
            .iter()
            .all(|obs| obs.collection == CollectionState::Incomplete)
    );
    let receipt = expect_receipt(evaluate(&input));
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);

    // Case 2: head_now_sha != head_sha (head moved during gate/admit read)
    let mut head_moved = positive_snapshot();
    head_moved.head_now_sha = OTHER_HEAD_SHA.to_owned();
    let input_moved =
        normalize_taskalisk_snapshot(&head_moved, default_policy(), default_context(), None)
            .expect("normalize head-moved snapshot");
    assert!(
        input_moved
            .observations
            .iter()
            .all(|obs| obs.collection == CollectionState::Incomplete)
    );
    let receipt_moved = expect_receipt(evaluate(&input_moved));
    assert!(!receipt_moved.ordinary_eligibility);
    assert!(!receipt_moved.effective_eligibility);

    // Case 3: review receipt with delta scope or open findings never becomes approved
    let mut delta_review = positive_snapshot();
    delta_review.review_receipts[0].scope = TaskaliskReviewScope::Delta;
    let input_delta =
        normalize_taskalisk_snapshot(&delta_review, default_policy(), default_context(), None)
            .expect("normalize delta review");
    let receipt_delta = expect_receipt(evaluate(&input_delta));
    assert!(!receipt_delta.effective_eligibility);
    assert_eq!(
        obligation_state(&receipt_delta, "review"),
        ObligationState::Unknown
    );

    let mut open_findings = positive_snapshot();
    open_findings.review_receipts[0].open_findings = Some(1);
    let input_open =
        normalize_taskalisk_snapshot(&open_findings, default_policy(), default_context(), None)
            .expect("normalize open findings");
    let receipt_open = expect_receipt(evaluate(&input_open));
    assert!(!receipt_open.effective_eligibility);
    assert_eq!(
        obligation_state(&receipt_open, "review"),
        ObligationState::Unknown
    );

    // Case 4: cross-repository CI is never treated as trusted CI
    let mut cross_repo = positive_snapshot();
    cross_repo.cross_repository = true;
    let input_cross =
        normalize_taskalisk_snapshot(&cross_repo, default_policy(), default_context(), None)
            .expect("normalize cross-repo snapshot");
    let receipt_cross = expect_receipt(evaluate(&input_cross));
    assert!(!receipt_cross.effective_eligibility);
    assert_eq!(
        obligation_state(&receipt_cross, "ci"),
        ObligationState::Unknown
    );
}

#[test]
fn validation_rejects_empty_fields_and_invalid_bounds() {
    let mut bad_pr = positive_snapshot();
    bad_pr.pull_request = 0;
    assert_eq!(
        normalize_taskalisk_snapshot(&bad_pr, default_policy(), default_context(), None),
        Err(AdapterError::InvalidPullRequestNumber { number: 0 })
    );

    let mut bad_attempt = positive_snapshot();
    bad_attempt.checks[0].attempt = -1;
    assert_eq!(
        normalize_taskalisk_snapshot(&bad_attempt, default_policy(), default_context(), None),
        Err(AdapterError::InvalidAttempt {
            check_run_id: "check-101".to_owned(),
            run_attempt: -1,
        })
    );

    let mut empty_repo = positive_snapshot();
    empty_repo.repository.clear();
    assert_eq!(
        normalize_taskalisk_snapshot(&empty_repo, default_policy(), default_context(), None),
        Err(AdapterError::EmptyField {
            field: "repository",
        })
    );
}

#[test]
fn unrecognized_review_decision_never_passes_through_as_approved() {
    let mut snapshot = positive_snapshot();
    snapshot.review_receipts[0].decision = "approved".to_owned();
    snapshot.review_receipts[0].scope = TaskaliskReviewScope::Delta;
    snapshot.review_receipts[0].open_findings = Some(1);

    let input = normalize_taskalisk_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize unrecognized decision");
    let review_obs = input
        .observations
        .iter()
        .find(|obs| obs.obligation == "review")
        .expect("review observation");
    assert_eq!(review_obs.outcome, "unrecognized:approved");

    let receipt = expect_receipt(evaluate(&input));
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_eq!(
        obligation_state(&receipt, "review"),
        ObligationState::Unknown
    );
}

#[test]
fn shadow_consumer_classifies_mismatched_subject_as_subject_mismatch() {
    let snapshot = positive_snapshot();
    let input = normalize_taskalisk_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize snapshot");
    let (input_bytes, receipt_bytes) = encode_input_and_receipt(&input);

    let mut legacy_other_head = legacy_outcome(true, &[]);
    legacy_other_head.expected_head = "ffffffffffffffffffffffffffffffffffffffff".to_owned();
    legacy_other_head.subject.head_sha =
        Some("ffffffffffffffffffffffffffffffffffffffff".to_owned());
    let record = ShadowConsumer::compare(
        &legacy_other_head,
        &default_expectations(),
        &input_bytes,
        ShadowAxioResult::ReceiptBytes(receipt_bytes),
    );
    assert_eq!(
        record.classification,
        ShadowComparisonClass::SubjectMismatch
    );
    assert!(record.authoritative_eligible);
    assert!(!record.authorizes_merge);
    assert!(
        record
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("does not match") || d.contains("mismatch"))
    );
}

#[test]
fn changed_integration_candidate_on_same_head_is_subject_mismatch() {
    let snapshot = positive_snapshot();
    let input = normalize_taskalisk_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize snapshot");
    let (input_bytes, receipt_bytes) = encode_input_and_receipt(&input);

    let mut legacy = legacy_outcome(true, &[]);
    legacy.subject.integration_sha = Some(OTHER_INTEGRATION_SHA.to_owned());

    let record = ShadowConsumer::compare(
        &legacy,
        &default_expectations(),
        &input_bytes,
        ShadowAxioResult::ReceiptBytes(receipt_bytes),
    );
    assert_eq!(
        record.classification,
        ShadowComparisonClass::SubjectMismatch
    );
    assert_eq!(record.authoritative_eligible, legacy.eligible);
    assert!(!record.authorizes_merge);
}

#[test]
fn changed_base_commit_on_same_head_is_subject_mismatch() {
    let snapshot = positive_snapshot();
    let input = normalize_taskalisk_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize snapshot");
    let (input_bytes, receipt_bytes) = encode_input_and_receipt(&input);

    let mut legacy = legacy_outcome(true, &[]);
    legacy.subject.base_sha = Some(OTHER_BASE_SHA.to_owned());

    let record = ShadowConsumer::compare(
        &legacy,
        &default_expectations(),
        &input_bytes,
        ShadowAxioResult::ReceiptBytes(receipt_bytes),
    );
    assert_eq!(
        record.classification,
        ShadowComparisonClass::SubjectMismatch
    );
    assert_eq!(record.authoritative_eligible, legacy.eligible);
    assert!(!record.authorizes_merge);
}

#[test]
fn missing_subject_coordinates_is_incomplete_or_incomparable() {
    let snapshot = positive_snapshot();
    let input = normalize_taskalisk_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize snapshot");
    let (input_bytes, receipt_bytes) = encode_input_and_receipt(&input);

    let mut missing_base = legacy_outcome(true, &[]);
    missing_base.subject.base_sha = None;
    let record_missing_base = ShadowConsumer::compare(
        &missing_base,
        &default_expectations(),
        &input_bytes,
        ShadowAxioResult::ReceiptBytes(receipt_bytes.clone()),
    );
    assert_eq!(
        record_missing_base.classification,
        ShadowComparisonClass::IncompleteOrIncomparable
    );
    assert_eq!(
        record_missing_base.authoritative_eligible,
        missing_base.eligible
    );
    assert!(!record_missing_base.authorizes_merge);

    let mut missing_integration = legacy_outcome(true, &[]);
    missing_integration.subject.integration_sha = None;
    let record_missing_integration = ShadowConsumer::compare(
        &missing_integration,
        &default_expectations(),
        &input_bytes,
        ShadowAxioResult::ReceiptBytes(receipt_bytes),
    );
    assert_eq!(
        record_missing_integration.classification,
        ShadowComparisonClass::IncompleteOrIncomparable
    );
    assert_eq!(
        record_missing_integration.authoritative_eligible,
        missing_integration.eligible
    );
    assert!(!record_missing_integration.authorizes_merge);
}

#[test]
fn identical_policy_name_with_different_policy_digest_is_policy_difference() {
    let mut modified_policy = default_policy();
    // Same policy ID ("taskalisk-shadow-policy-v1"), different required obligations -> different policy digest.
    modified_policy.required = vec!["ci".to_owned(), "review".to_owned()];
    assert_eq!(modified_policy.id, default_policy().id);

    let snapshot = positive_snapshot();
    let input = normalize_taskalisk_snapshot(&snapshot, modified_policy, default_context(), None)
        .expect("normalize snapshot with modified policy");
    let (input_bytes, receipt_bytes) = encode_input_and_receipt(&input);

    let legacy = legacy_outcome(true, &[]);
    let record = ShadowConsumer::compare(
        &legacy,
        &default_expectations(),
        &input_bytes,
        ShadowAxioResult::ReceiptBytes(receipt_bytes),
    );
    assert_eq!(
        record.classification,
        ShadowComparisonClass::PolicyDifference
    );
    assert_eq!(record.authoritative_eligible, legacy.eligible);
    assert!(!record.authorizes_merge);
}

#[test]
fn incomplete_collection_never_counts_as_comparable_agreement() {
    let mut incomplete_snapshot = positive_snapshot();
    incomplete_snapshot.collection_complete = false;
    let input = normalize_taskalisk_snapshot(
        &incomplete_snapshot,
        default_policy(),
        default_context(),
        None,
    )
    .expect("normalize incomplete snapshot");
    let (input_bytes, receipt_bytes) = encode_input_and_receipt(&input);

    // Even when both legacy and Axio evaluate to ineligible (false), incomplete
    // collection must NEVER count toward ComparableAgreement.
    let mut legacy = legacy_outcome(false, &["incomplete_collection"]);
    legacy.collection_complete = false;
    let record = ShadowConsumer::compare(
        &legacy,
        &default_expectations(),
        &input_bytes,
        ShadowAxioResult::ReceiptBytes(receipt_bytes),
    );
    assert_eq!(
        record.classification,
        ShadowComparisonClass::IncompleteOrIncomparable
    );
    assert_eq!(record.authoritative_eligible, legacy.eligible);
    assert!(!record.authorizes_merge);
}

#[test]
fn trust_context_mismatch_is_incomplete_or_incomparable() {
    let snapshot = positive_snapshot();
    let input = normalize_taskalisk_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize snapshot");
    let (input_bytes, receipt_bytes) = encode_input_and_receipt(&input);

    let mut different_expectations = default_expectations();
    different_expectations
        .expected_trusted_producers
        .insert("review".to_owned(), vec!["reviewer-bob".to_owned()]);

    let legacy = legacy_outcome(true, &[]);
    let record = ShadowConsumer::compare(
        &legacy,
        &different_expectations,
        &input_bytes,
        ShadowAxioResult::ReceiptBytes(receipt_bytes),
    );
    assert_eq!(
        record.classification,
        ShadowComparisonClass::IncompleteOrIncomparable
    );
    assert_eq!(record.authoritative_eligible, legacy.eligible);
    assert!(!record.authorizes_merge);
}

#[test]
fn unshared_evidence_manifest_and_tampered_receipt_never_count_as_agreement() {
    let snapshot_a = positive_snapshot();
    let input_a =
        normalize_taskalisk_snapshot(&snapshot_a, default_policy(), default_context(), None)
            .expect("normalize snapshot A");
    let (input_a_bytes, receipt_a_bytes) = encode_input_and_receipt(&input_a);

    // Snapshot B has different check observation tick -> different evidence_manifest_digest.
    let mut snapshot_b = positive_snapshot();
    snapshot_b.checks[0].observed_tick = 186;
    let input_b =
        normalize_taskalisk_snapshot(&snapshot_b, default_policy(), default_context(), None)
            .expect("normalize snapshot B");
    let (_input_b_bytes, receipt_b_bytes) = encode_input_and_receipt(&input_b);

    let legacy = legacy_outcome(true, &[]);
    let unshared = ShadowConsumer::compare(
        &legacy,
        &default_expectations(),
        &input_a_bytes,
        ShadowAxioResult::ReceiptBytes(receipt_b_bytes),
    );
    assert_eq!(
        unshared.classification,
        ShadowComparisonClass::IncompleteOrIncomparable
    );
    assert_eq!(unshared.authoritative_eligible, legacy.eligible);
    assert!(!unshared.authorizes_merge);

    // Non-canonical receipt bytes (trailing space) fail byte-for-byte replay -> MalformedReceipt.
    let mut non_canonical = receipt_a_bytes;
    non_canonical.push(b' ');
    let tampered = ShadowConsumer::compare(
        &legacy,
        &default_expectations(),
        &input_a_bytes,
        ShadowAxioResult::ReceiptBytes(non_canonical),
    );
    assert_eq!(
        tampered.classification,
        ShadowComparisonClass::MalformedReceipt
    );
    assert_eq!(tampered.authoritative_eligible, legacy.eligible);
    assert!(!tampered.authorizes_merge);
}

#[test]
fn shadow_audit_summary_separates_denominators_across_all_eight_categories() {
    let expectations = default_expectations();

    let pos_input = normalize_taskalisk_snapshot(
        &positive_snapshot(),
        default_policy(),
        default_context(),
        None,
    )
    .expect("normalize positive");
    let (pos_input_bytes, pos_receipt_bytes) = encode_input_and_receipt(&pos_input);

    let mut neg_snapshot = positive_snapshot();
    neg_snapshot.checks[0].state = TaskaliskCheckState::Failed;
    let neg_input =
        normalize_taskalisk_snapshot(&neg_snapshot, default_policy(), default_context(), None)
            .expect("normalize negative");
    let (neg_input_bytes, neg_receipt_bytes) = encode_input_and_receipt(&neg_input);

    // 1. ComparableAgreement (eligible == eligible)
    let r_agree = ShadowConsumer::compare(
        &legacy_outcome(true, &[]),
        &expectations,
        &pos_input_bytes,
        ShadowAxioResult::ReceiptBytes(pos_receipt_bytes.clone()),
    );

    // 2a. ComparableDisagreement (legacy true, axio false)
    let r_disagree_legacy_true = ShadowConsumer::compare(
        &legacy_outcome(true, &[]),
        &expectations,
        &neg_input_bytes,
        ShadowAxioResult::ReceiptBytes(neg_receipt_bytes),
    );

    // 2b. ComparableDisagreement (legacy false, axio true)
    let r_disagree_legacy_false = ShadowConsumer::compare(
        &legacy_outcome(false, &["draft"]),
        &expectations,
        &pos_input_bytes,
        ShadowAxioResult::ReceiptBytes(pos_receipt_bytes.clone()),
    );

    // 3. PolicyDifference
    let mut alt_policy = default_policy();
    alt_policy.required = vec!["ci".to_owned()];
    let alt_input =
        normalize_taskalisk_snapshot(&positive_snapshot(), alt_policy, default_context(), None)
            .expect("normalize alt policy");
    let (alt_input_bytes, alt_receipt_bytes) = encode_input_and_receipt(&alt_input);
    let r_policy_diff = ShadowConsumer::compare(
        &legacy_outcome(true, &[]),
        &expectations,
        &alt_input_bytes,
        ShadowAxioResult::ReceiptBytes(alt_receipt_bytes),
    );

    // 4. SubjectMismatch
    let mut wrong_base_legacy = legacy_outcome(true, &[]);
    wrong_base_legacy.subject.base_sha = Some(OTHER_BASE_SHA.to_owned());
    let r_subject_mismatch = ShadowConsumer::compare(
        &wrong_base_legacy,
        &expectations,
        &pos_input_bytes,
        ShadowAxioResult::ReceiptBytes(pos_receipt_bytes.clone()),
    );

    // 5. IncompleteOrIncomparable
    let mut missing_integration_legacy = legacy_outcome(true, &[]);
    missing_integration_legacy.subject.integration_sha = None;
    let r_incomplete = ShadowConsumer::compare(
        &missing_integration_legacy,
        &expectations,
        &pos_input_bytes,
        ShadowAxioResult::ReceiptBytes(pos_receipt_bytes),
    );

    // 6. EvaluationError
    let r_eval_err = ShadowConsumer::compare(
        &legacy_outcome(false, &["draft"]),
        &expectations,
        &pos_input_bytes,
        ShadowAxioResult::EvaluationError(EvaluationError {
            schema: ERROR_SCHEMA.to_owned(),
            evaluator_semantics: EVALUATOR_SEMANTICS.to_owned(),
            result_kind: RESULT_KIND_ERROR.to_owned(),
            subject_id: Some("taskalisk:flyingrobots/axio#29".to_owned()),
            policy_id: Some("taskalisk-shadow-policy-v1".to_owned()),
            error_category: "invalid_policy".to_owned(),
            reason: "dependency cycle".to_owned(),
        }),
    );

    // 7. MalformedReceipt
    let r_malformed = ShadowConsumer::compare(
        &legacy_outcome(true, &[]),
        &expectations,
        &pos_input_bytes,
        ShadowAxioResult::ReceiptBytes(b"{bad-json".to_vec()),
    );

    // 8. Unavailable
    let r_unavailable = ShadowConsumer::compare(
        &legacy_outcome(false, &["ci_not_passed"]),
        &expectations,
        &pos_input_bytes,
        ShadowAxioResult::Unavailable {
            reason: "timeout".to_owned(),
        },
    );

    let records = vec![
        r_agree,
        r_disagree_legacy_true,
        r_disagree_legacy_false,
        r_policy_diff,
        r_subject_mismatch,
        r_incomplete,
        r_eval_err,
        r_malformed,
        r_unavailable,
    ];

    // Shadow isolation must hold unconditionally across EVERY category.
    for record in &records {
        assert_eq!(record.authoritative_eligible, record.legacy_eligible);
        assert!(!record.authorizes_merge);
    }

    let summary = ShadowAuditSummary::from_records(&records);
    assert_eq!(summary.total_records, 9);
    assert_eq!(summary.comparable_denominator, 3);
    assert_eq!(summary.non_comparable_count, 3);
    assert_eq!(summary.operational_failure_count, 3);
    assert_eq!(summary.comparable_agreement, 1);
    assert_eq!(summary.comparable_disagreement, 2);
    assert_eq!(summary.legacy_eligible_axio_ineligible, 1);
    assert_eq!(summary.legacy_ineligible_axio_eligible, 1);
    assert_eq!(summary.policy_difference, 1);
    assert_eq!(summary.subject_mismatch, 1);
    assert_eq!(summary.incomplete_or_incomparable, 1);
    assert_eq!(summary.evaluation_error, 1);
    assert_eq!(summary.malformed_receipt, 1);
    assert_eq!(summary.unavailable, 1);
    assert_eq!(
        summary.total_records,
        summary.comparable_denominator
            + summary.non_comparable_count
            + summary.operational_failure_count
    );
}

#[test]
fn independent_checks_at_different_attempts_do_not_supersede_each_other() {
    let mut snapshot = positive_snapshot();
    snapshot.checks = vec![
        TaskaliskHeadCheck {
            id: "check-lint".to_owned(),
            name: "lint".to_owned(),
            kind: TaskaliskCheckKind::CheckRun,
            state: TaskaliskCheckState::Failed,
            producer: "github-actions".to_owned(),
            head_sha: HEAD_SHA.to_owned(),
            integration_sha: INTEGRATION_SHA.to_owned(),
            attempt: 1,
            observed_tick: 180,
            required: true,
            complete: true,
        },
        TaskaliskHeadCheck {
            id: "check-test".to_owned(),
            name: "test".to_owned(),
            kind: TaskaliskCheckKind::CheckRun,
            state: TaskaliskCheckState::Passed,
            producer: "github-actions".to_owned(),
            head_sha: HEAD_SHA.to_owned(),
            integration_sha: INTEGRATION_SHA.to_owned(),
            attempt: 2,
            observed_tick: 185,
            required: true,
            complete: true,
        },
    ];

    let input = normalize_taskalisk_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize multi-check snapshot");
    let receipt = expect_receipt(evaluate(&input));
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_ne!(obligation_state(&receipt, "ci"), ObligationState::Met);
}
