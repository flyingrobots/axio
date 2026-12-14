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
    AdapterError, LegacyAdmissionOutcome, ShadowAxioResult, ShadowComparisonClass, ShadowConsumer,
    TaskaliskCheckKind, TaskaliskCheckState, TaskaliskHeadCheck, TaskaliskObservationAdapter,
    TaskaliskObservationSnapshot, TaskaliskReviewReceipt, TaskaliskReviewScope,
    TaskaliskThreadSummary, normalize_taskalisk_snapshot, parse_taskalisk_snapshot,
    taskalisk_subject_id,
};
use axio_core::{
    CollectionState, ERROR_SCHEMA, EVALUATOR_SEMANTICS, EvaluationContext, EvaluationError,
    EvaluationOutcome, INPUT_SCHEMA, MergeInput, MergeReceipt, ObligationState, Observation,
    OptionalField, Policy, RESULT_KIND_ERROR, Subject, encode_canonical_jcs, evaluate,
    parse_and_validate_input,
};
use std::collections::BTreeMap;

const HEAD_SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BASE_SHA: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const INTEGRATION_SHA: &str = "cccccccccccccccccccccccccccccccccccccccc";
const OTHER_HEAD_SHA: &str = "dddddddddddddddddddddddddddddddddddddddd";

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

fn legacy_outcome(eligible: bool, refusals: &[&str]) -> LegacyAdmissionOutcome {
    LegacyAdmissionOutcome {
        pull_request: "flyingrobots/axio#29".to_owned(),
        expected_head: HEAD_SHA.to_owned(),
        eligible,
        refusals: refusals.iter().map(|code| (*code).to_owned()).collect(),
    }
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
    let record = ShadowConsumer::compare(&legacy, ShadowAxioResult::ReceiptBytes(receipt_bytes));

    assert_eq!(record.classification, ShadowComparisonClass::Agreement);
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
    let record = ShadowConsumer::compare(&legacy, ShadowAxioResult::ReceiptBytes(receipt_bytes));

    assert_eq!(record.classification, ShadowComparisonClass::Agreement);
    assert!(!record.authoritative_eligible);
    assert_eq!(record.authoritative_eligible, legacy.eligible);
    assert!(!record.authorizes_merge);
    assert_eq!(record.axio_eligible, Some(false));
}

#[test]
fn shadow_isolation_under_axio_outage_preserves_legacy_authority() {
    for eligible in [true, false] {
        let legacy = legacy_outcome(eligible, if eligible { &[] } else { &["ci_not_passed"] });
        let record = ShadowConsumer::compare(
            &legacy,
            ShadowAxioResult::Unavailable {
                reason: "shadow worker timed out".to_owned(),
            },
        );
        assert_eq!(
            record.classification,
            ShadowComparisonClass::AxioUnavailable
        );
        assert_eq!(record.authoritative_eligible, legacy.eligible);
        assert!(!record.authorizes_merge);
        assert_eq!(record.axio_eligible, None);
        assert!(record.detail.is_some());
    }
}

#[test]
fn shadow_isolation_under_axio_evaluation_error_preserves_legacy_authority() {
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
        let record = ShadowConsumer::compare(&legacy, ShadowAxioResult::EvaluationError(eval_err));
        assert_eq!(
            record.classification,
            ShadowComparisonClass::AxioEvaluationError
        );
        assert_eq!(record.authoritative_eligible, legacy.eligible);
        assert!(!record.authorizes_merge);
        assert_eq!(record.axio_eligible, None);
        assert!(record.detail.is_some());
    }
}

#[test]
fn shadow_isolation_under_malformed_receipt_bytes_preserves_legacy_authority() {
    let malformed_payloads: Vec<Vec<u8>> = vec![
        b"{not-valid-json".to_vec(),
        br#"{"schema":"wrong/1","effective_eligibility":true}"#.to_vec(),
        Vec::new(),
    ];

    for payload in malformed_payloads {
        for eligible in [true, false] {
            let legacy = legacy_outcome(eligible, &[]);
            let record =
                ShadowConsumer::compare(&legacy, ShadowAxioResult::ReceiptBytes(payload.clone()));
            assert_eq!(
                record.classification,
                ShadowComparisonClass::AxioMalformedReceipt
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
    let positive_bytes =
        encode_canonical_jcs(&expect_receipt(evaluate(&positive_input))).expect("encode positive");

    // Case 1: Legacy refuses, Axio says eligible -> legacy remains authoritative (false).
    let legacy_refused = legacy_outcome(false, &["draft"]);
    let record_a = ShadowConsumer::compare(
        &legacy_refused,
        ShadowAxioResult::ReceiptBytes(positive_bytes),
    );
    assert_eq!(
        record_a.classification,
        ShadowComparisonClass::Disagreement {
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
    let negative_bytes =
        encode_canonical_jcs(&expect_receipt(evaluate(&negative_input))).expect("encode negative");

    let legacy_admitted = legacy_outcome(true, &[]);
    let record_b = ShadowConsumer::compare(
        &legacy_admitted,
        ShadowAxioResult::ReceiptBytes(negative_bytes),
    );
    assert_eq!(
        record_b.classification,
        ShadowComparisonClass::Disagreement {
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
fn shadow_consumer_classifies_mismatched_subject_as_incomparable() {
    let snapshot = positive_snapshot();
    let input = normalize_taskalisk_snapshot(&snapshot, default_policy(), default_context(), None)
        .expect("normalize snapshot");
    let receipt = expect_receipt(evaluate(&input));
    let receipt_bytes = encode_canonical_jcs(&receipt).expect("encode receipt");

    let legacy_other_head = LegacyAdmissionOutcome {
        pull_request: "flyingrobots/axio#29".to_owned(),
        expected_head: "ffffffffffffffffffffffffffffffffffffffff".to_owned(),
        eligible: true,
        refusals: Vec::new(),
    };
    let record = ShadowConsumer::compare(
        &legacy_other_head,
        ShadowAxioResult::ReceiptBytes(receipt_bytes),
    );
    assert_eq!(record.classification, ShadowComparisonClass::Incomparable);
    assert!(record.authoritative_eligible);
    assert!(!record.authorizes_merge);
    assert!(
        record
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("does not match"))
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
