//! M2b adversarial provider conformance, privilege isolation, exception hardening,
//! fail-closed refusal, authorized rollback, and batch policy counterfactual tests.
//!
//! Exercises all 10 Founding Design §17.3 provider fixtures and all 7 Founding Design
//! §17.4 exception fixtures plus enforced-mode refusal and rollback invariants.

#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use axio_adapters::{
    AuthoritativeEnforcementContext, EnforcedGateGuard, EnforcedVerdict, EnforcementProfileConfig,
    GateMode, GitHubCheckRun, GitHubCheckRunPage, GitHubPullRequestSnapshot, GitHubReview,
    GitHubReviewPage, GitHubSnapshot, GitHubThreadPage, PolicyAuthoritySource, ProviderCheckStatus,
    ProviderEvent, ProviderEventKind, RefusalCode, RollbackAuthorization, RollbackError,
    StatusPublisher, execute_authorized_rollback, normalize_github_snapshot, reconcile_events,
};
use axio_core::{
    EVALUATOR_SEMANTICS, EvaluationContext, EvaluationOutcome, ExceptionGrant, MergeInput,
    ObligationState, Policy, diff_policy_batch, encode_canonical_jcs, evaluate, sha256_hex,
};
use std::collections::BTreeMap;

fn trusted_profile_config() -> EnforcementProfileConfig {
    EnforcementProfileConfig {
        profile_id: "github-merge-v1".to_owned(),
        policy_authority_source: PolicyAuthoritySource::ProtectedTargetBranch,
        status_publisher: StatusPublisher::TrustedApp,
        required_checks: vec!["ci".to_owned(), "security".to_owned()],
        self_check_name: "axio/acceptance".to_owned(),
        requires_provider_atomicity: false,
        provider_supports_atomicity: false,
    }
}

fn baseline_policy() -> Policy {
    Policy {
        id: "policy:github-merge-v1".to_owned(),
        semantics: EVALUATOR_SEMANTICS.to_owned(),
        required: vec![
            "ci".to_owned(),
            "review".to_owned(),
            "conversations_resolved".to_owned(),
        ],
        dependencies: BTreeMap::new(),
        exception_allowed: true,
        nonwaivable: vec!["review".to_owned()],
        obligation_specs: None,
    }
}

fn baseline_context() -> EvaluationContext {
    let mut trusted_producers = BTreeMap::new();
    trusted_producers.insert("ci".to_owned(), vec!["github-actions".to_owned()]);
    trusted_producers.insert("review".to_owned(), vec!["reviewer-alice".to_owned()]);
    trusted_producers.insert(
        "conversations_resolved".to_owned(),
        vec!["github-threads".to_owned()],
    );
    EvaluationContext {
        evaluation_tick: 100,
        window_start_tick: 50,
        window_end_tick: 100,
        trusted_producers,
        trusted_grant_issuers: vec!["security-lead".to_owned()],
    }
}

fn green_snapshot() -> GitHubSnapshot {
    GitHubSnapshot {
        pull_request: GitHubPullRequestSnapshot {
            repository: "flyingrobots/axio".to_owned(),
            number: 42,
            base_ref: "main".to_owned(),
            base_sha: "base-sha-001".to_owned(),
            head_sha: "head-sha-001".to_owned(),
            merge_commit_sha: "merge-sha-001".to_owned(),
            captured_tick: 95,
        },
        check_runs: GitHubCheckRunPage {
            runs: vec![GitHubCheckRun {
                id: "cr-100".to_owned(),
                name: "ci".to_owned(),
                head_sha: "head-sha-001".to_owned(),
                integration_sha: "merge-sha-001".to_owned(),
                app_slug: "github-actions".to_owned(),
                run_attempt: 1,
                completed_tick: 90,
                conclusion: "success".to_owned(),
            }],
            total_count: 1,
            page: 1,
            pages_total: 1,
            truncated: false,
        },
        reviews: GitHubReviewPage {
            reviews: vec![GitHubReview {
                id: "rev-1".to_owned(),
                author_login: "reviewer-alice".to_owned(),
                commit_id: "head-sha-001".to_owned(),
                state: "APPROVED".to_owned(),
                submitted_tick: 92,
            }],
            truncated: false,
        },
        threads: GitHubThreadPage {
            unresolved_count: 0,
            truncated: false,
            observed_tick: 94,
            producer: "github-threads".to_owned(),
        },
    }
}

fn authoritative_for(input: &MergeInput) -> AuthoritativeEnforcementContext {
    let policy_bytes = encode_canonical_jcs(&input.policy).unwrap();
    AuthoritativeEnforcementContext {
        expected_policy_digest: sha256_hex(&policy_bytes),
        expected_trusted_producers: input.context.trusted_producers.clone(),
        expected_trusted_grant_issuers: input.context.trusted_grant_issuers.clone(),
        expected_window_start_tick: input.context.window_start_tick,
        current_tick: input.context.evaluation_tick,
    }
}

fn evaluate_to_canonical_bytes(input: &MergeInput) -> (Vec<u8>, Vec<u8>, axio_core::MergeReceipt) {
    let input_bytes = encode_canonical_jcs(input).unwrap();
    let outcome = evaluate(input);
    let receipt = match &outcome {
        EvaluationOutcome::Receipt(receipt) => receipt.clone(),
        EvaluationOutcome::Error(err) => {
            panic!(
                "expected receipt, got error: {} ({})",
                err.error_category, err.reason
            )
        }
    };
    let receipt_bytes = encode_canonical_jcs(&outcome).unwrap();
    (input_bytes, receipt_bytes, receipt)
}

#[test]
fn golden_enforced_mode_eligible_keeps_authorizes_merge_false() {
    let input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(decision.verdict, EnforcedVerdict::Eligible);
    assert!(!decision.authorizes_merge);
    assert!(!decision.fallback_to_legacy);
    assert_eq!(decision.check_status, ProviderCheckStatus::Success);
    assert!(decision.receipt_digest.is_some());
}

// ---------------------------------------------------------------------------
// Founding Design §17.3 Provider Conformance Fixtures (10 fixtures)
// ---------------------------------------------------------------------------

#[test]
fn provider_fixture_01_stale_candidate_cannot_establish_acceptance() {
    let mut snapshot = green_snapshot();
    snapshot.check_runs.runs[0].head_sha = "stale-head-sha-000".to_owned();

    let input =
        normalize_github_snapshot(&snapshot, baseline_policy(), baseline_context(), None).unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::Ineligible)
    );
    assert!(!decision.authorizes_merge);
    assert!(!decision.fallback_to_legacy);
    assert_eq!(decision.check_status, ProviderCheckStatus::Failure);
}

#[test]
fn provider_fixture_02_superseded_check_old_attempt_cannot_establish_eligibility() {
    let mut snapshot = green_snapshot();
    snapshot.check_runs.runs.push(GitHubCheckRun {
        id: "cr-100".to_owned(),
        name: "ci".to_owned(),
        head_sha: "head-sha-001".to_owned(),
        integration_sha: "merge-sha-001".to_owned(),
        app_slug: "github-actions".to_owned(),
        run_attempt: 2,
        completed_tick: 93,
        conclusion: "failure".to_owned(),
    });
    snapshot.check_runs.total_count = 2;

    let input =
        normalize_github_snapshot(&snapshot, baseline_policy(), baseline_context(), None).unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::Ineligible)
    );
    assert_eq!(decision.check_status, ProviderCheckStatus::Failure);
}

#[test]
fn provider_fixture_03_incomplete_collection_yields_no_positive_eligibility() {
    let mut snapshot = green_snapshot();
    snapshot.check_runs.total_count = 2;
    snapshot.check_runs.pages_total = 2;
    snapshot.check_runs.truncated = true;

    let input =
        normalize_github_snapshot(&snapshot, baseline_policy(), baseline_context(), None).unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::Ineligible)
    );
    assert_eq!(decision.check_status, ProviderCheckStatus::Failure);
}

#[test]
fn provider_fixture_04_delayed_older_event_cannot_supersede_newer_invalidation() {
    let subject = "github:flyingrobots/axio#42@head-sha-001:merge-sha-001".to_owned();
    let newer_invalidation = ProviderEvent {
        event_id: "evt-2".to_owned(),
        sequence: 2,
        subject_id: subject.clone(),
        attempt: 2,
        logical_tick: 120,
        kind: ProviderEventKind::Invalidated {
            reason: "review withdrawn".to_owned(),
        },
    };
    let delayed_older_success = ProviderEvent {
        event_id: "evt-1".to_owned(),
        sequence: 1,
        subject_id: subject.clone(),
        attempt: 1,
        logical_tick: 110,
        kind: ProviderEventKind::EligibilityEstablished,
    };
    let duplicate_older_success = delayed_older_success.clone();

    let state = reconcile_events(&[
        newer_invalidation.clone(),
        delayed_older_success.clone(),
        duplicate_older_success,
    ]);
    assert!(!state.eligibility_valid);
    assert!(state.invalidated);
    assert_eq!(state.current_attempt, Some(2));
    assert_eq!(state.latest_tick, Some(120));
    assert_eq!(state.duplicate_event_ids, vec!["evt-1".to_owned()]);
    assert_eq!(state.missed_sequences, Vec::<u64>::new());
    assert!(!state.requires_full_reconciliation);

    // Missed-event gap forces fail-closed reconciliation requirement.
    let gap_event = ProviderEvent {
        event_id: "evt-4".to_owned(),
        sequence: 4,
        subject_id: subject,
        attempt: 3,
        logical_tick: 130,
        kind: ProviderEventKind::EligibilityEstablished,
    };
    let gap_state = reconcile_events(&[delayed_older_success, newer_invalidation, gap_event]);
    assert!(!gap_state.eligibility_valid);
    assert_eq!(gap_state.missed_sequences, vec![3]);
    assert!(gap_state.requires_full_reconciliation);
}

#[test]
fn provider_fixture_04_stress_all_permutations_never_grant_false_positive_eligibility() {
    let subject = "github:flyingrobots/axio#42@head-sha-001:merge-sha-001".to_owned();
    let base_events = [
        ProviderEvent {
            event_id: "e1".to_owned(),
            sequence: 1,
            subject_id: subject.clone(),
            attempt: 1,
            logical_tick: 10,
            kind: ProviderEventKind::EligibilityEstablished,
        },
        ProviderEvent {
            event_id: "e2".to_owned(),
            sequence: 2,
            subject_id: subject.clone(),
            attempt: 1,
            logical_tick: 20,
            kind: ProviderEventKind::Invalidated {
                reason: "check superseded".to_owned(),
            },
        },
        ProviderEvent {
            event_id: "e3".to_owned(),
            sequence: 3,
            subject_id: subject.clone(),
            attempt: 2,
            logical_tick: 30,
            kind: ProviderEventKind::EligibilityEstablished,
        },
        ProviderEvent {
            event_id: "e4".to_owned(),
            sequence: 4,
            subject_id: subject,
            attempt: 2,
            logical_tick: 30,
            kind: ProviderEventKind::Invalidated {
                reason: "same-tick tie invalidation".to_owned(),
            },
        },
    ];

    // Generate all 24 permutations of the 4 events and assert every permutation fails closed.
    let indices: [[usize; 4]; 24] = [
        [0, 1, 2, 3],
        [0, 1, 3, 2],
        [0, 2, 1, 3],
        [0, 2, 3, 1],
        [0, 3, 1, 2],
        [0, 3, 2, 1],
        [1, 0, 2, 3],
        [1, 0, 3, 2],
        [1, 2, 0, 3],
        [1, 2, 3, 0],
        [1, 3, 0, 2],
        [1, 3, 2, 0],
        [2, 0, 1, 3],
        [2, 0, 3, 1],
        [2, 1, 0, 3],
        [2, 1, 3, 0],
        [2, 3, 0, 1],
        [2, 3, 1, 0],
        [3, 0, 1, 2],
        [3, 0, 2, 1],
        [3, 1, 0, 2],
        [3, 1, 2, 0],
        [3, 2, 0, 1],
        [3, 2, 1, 0],
    ];

    for perm in indices {
        let ordered: Vec<ProviderEvent> =
            perm.iter().map(|&idx| base_events[idx].clone()).collect();
        let state = reconcile_events(&ordered);
        assert!(
            !state.eligibility_valid,
            "permutation {perm:?} granted false-positive eligibility"
        );
        assert!(state.invalidated);
        assert_eq!(state.current_attempt, Some(2));
        assert_eq!(state.latest_tick, Some(30));
    }
}

#[test]
fn provider_fixture_05_candidate_controlled_policy_refused() {
    let input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let (input_bytes, receipt_bytes, _) = evaluate_to_canonical_bytes(&input);

    let mut config = trusted_profile_config();
    config.policy_authority_source = PolicyAuthoritySource::CandidateBranch;

    let decision = EnforcedGateGuard::evaluate_enforced(
        &config,
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::CandidateControlledPolicy)
    );
    assert!(!decision.authorizes_merge);
    assert!(!decision.fallback_to_legacy);
    assert_eq!(decision.check_status, ProviderCheckStatus::Failure);
}

#[test]
fn provider_fixture_06_candidate_controlled_status_publisher_refused() {
    let input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let (input_bytes, receipt_bytes, _) = evaluate_to_canonical_bytes(&input);

    let mut config = trusted_profile_config();
    config.status_publisher = StatusPublisher::CandidateToken;

    let decision = EnforcedGateGuard::evaluate_enforced(
        &config,
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::CandidateControlledPublisher)
    );
    assert!(!decision.authorizes_merge);
    assert!(!decision.fallback_to_legacy);
    assert_eq!(decision.check_status, ProviderCheckStatus::Failure);
}

#[test]
fn provider_fixture_07_recursive_acceptance_check_refused() {
    let input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let (input_bytes, receipt_bytes, _) = evaluate_to_canonical_bytes(&input);

    let mut config = trusted_profile_config();
    config.required_checks.push(config.self_check_name.clone());

    let decision = EnforcedGateGuard::evaluate_enforced(
        &config,
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::RecursiveRequiredCheck)
    );
    assert!(!decision.authorizes_merge);
    assert!(!decision.fallback_to_legacy);
    assert_eq!(decision.check_status, ProviderCheckStatus::Failure);
}

#[test]
fn provider_fixture_08_blocking_conversation_after_receipt_invalidates_eligibility() {
    let mut snapshot = green_snapshot();
    snapshot.threads.unresolved_count = 1;
    snapshot.threads.observed_tick = 99;

    let input =
        normalize_github_snapshot(&snapshot, baseline_policy(), baseline_context(), None).unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::Ineligible)
    );
    assert_eq!(decision.check_status, ProviderCheckStatus::Failure);
}

#[test]
fn provider_fixture_09_candidate_head_base_integration_change_before_execution_refused() {
    let input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let (input_bytes, receipt_bytes, _) = evaluate_to_canonical_bytes(&input);

    let mut changed_head = input.subject.clone();
    changed_head.head = "head-sha-002".to_owned();
    let head_decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &changed_head,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        head_decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::SubjectMismatch)
    );

    let mut changed_base = input.subject.clone();
    changed_base.base = "base-sha-002".to_owned();
    let base_decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &changed_base,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        base_decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::SubjectMismatch)
    );

    let mut changed_integration = input.subject.clone();
    changed_integration.integration = "merge-sha-002".to_owned();
    let integration_decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &changed_integration,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        integration_decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::SubjectMismatch)
    );
}

#[test]
fn provider_fixture_10_unsupported_atomic_profile_refused() {
    let input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let (input_bytes, receipt_bytes, _) = evaluate_to_canonical_bytes(&input);

    let mut config = trusted_profile_config();
    config.requires_provider_atomicity = true;
    config.provider_supports_atomicity = false;

    let decision = EnforcedGateGuard::evaluate_enforced(
        &config,
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::UnsupportedAtomicityProfile)
    );
    assert!(!decision.authorizes_merge);
    assert!(!decision.fallback_to_legacy);
    assert_eq!(decision.check_status, ProviderCheckStatus::Failure);
}

// ---------------------------------------------------------------------------
// Founding Design §17.4 Exception Conformance Fixtures (7 fixtures)
// ---------------------------------------------------------------------------

fn failed_ci_snapshot() -> GitHubSnapshot {
    let mut snapshot = green_snapshot();
    snapshot.check_runs.runs[0].conclusion = "failure".to_owned();
    snapshot
}

fn valid_ci_grant(subject_id: &str) -> ExceptionGrant {
    ExceptionGrant {
        issuer: "security-lead".to_owned(),
        policy: "policy:github-merge-v1".to_owned(),
        subject: subject_id.to_owned(),
        obligation: "ci".to_owned(),
        first_tick: 90,
        last_tick: 110,
        reason: "emergency hotfix under incident INC-42".to_owned(),
        remediation: "re-run full CI suite in follow-up PR within 24h".to_owned(),
    }
}

#[test]
fn exception_fixture_01_authorized_applicable_preserves_original_adverse_outcome() {
    let snapshot = failed_ci_snapshot();
    let subject_id = axio_adapters::github_subject_id(&snapshot.pull_request);
    let input = normalize_github_snapshot(
        &snapshot,
        baseline_policy(),
        baseline_context(),
        Some(valid_ci_grant(&subject_id)),
    )
    .unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);

    assert!(!receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);
    let ci_outcome = receipt
        .obligations
        .iter()
        .find(|ob| ob.id == "ci")
        .expect("ci obligation present");
    assert_eq!(ci_outcome.state, ObligationState::Failed);
    let applied = receipt.exception.as_ref().expect("applied exception");
    assert_eq!(applied.original_state, ObligationState::Failed);
    assert_eq!(applied.grant_issuer, "security-lead");

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(decision.verdict, EnforcedVerdict::Eligible);
    assert!(!decision.authorizes_merge);
}

#[test]
fn exception_fixture_02_expired_exception_refused() {
    let snapshot = failed_ci_snapshot();
    let subject_id = axio_adapters::github_subject_id(&snapshot.pull_request);
    let mut grant = valid_ci_grant(&subject_id);
    grant.last_tick = 99; // evaluation_tick is 100

    let input = normalize_github_snapshot(
        &snapshot,
        baseline_policy(),
        baseline_context(),
        Some(grant),
    )
    .unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::Ineligible)
    );
}

#[test]
fn exception_fixture_03_wrong_issuer_refused() {
    let snapshot = failed_ci_snapshot();
    let subject_id = axio_adapters::github_subject_id(&snapshot.pull_request);
    let mut grant = valid_ci_grant(&subject_id);
    grant.issuer = "untrusted-actor".to_owned();

    let input = normalize_github_snapshot(
        &snapshot,
        baseline_policy(),
        baseline_context(),
        Some(grant),
    )
    .unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::Ineligible)
    );
}

#[test]
fn exception_fixture_04_different_candidate_refused() {
    let snapshot = failed_ci_snapshot();
    let mut grant = valid_ci_grant("github:flyingrobots/axio#999@other-head:other-merge");
    grant.obligation = "ci".to_owned();

    let input = normalize_github_snapshot(
        &snapshot,
        baseline_policy(),
        baseline_context(),
        Some(grant),
    )
    .unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::Ineligible)
    );
}

#[test]
fn exception_fixture_05_nonwaivable_integrity_obligation_refused() {
    let mut snapshot = green_snapshot();
    snapshot.reviews.reviews[0].state = "CHANGES_REQUESTED".to_owned();
    let subject_id = axio_adapters::github_subject_id(&snapshot.pull_request);
    let mut grant = valid_ci_grant(&subject_id);
    grant.obligation = "review".to_owned(); // listed in policy.nonwaivable

    let input = normalize_github_snapshot(
        &snapshot,
        baseline_policy(),
        baseline_context(),
        Some(grant),
    )
    .unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::Ineligible)
    );
}

#[test]
fn exception_fixture_06_disallowed_exception_mechanism_refused() {
    let snapshot = failed_ci_snapshot();
    let subject_id = axio_adapters::github_subject_id(&snapshot.pull_request);
    let mut policy = baseline_policy();
    policy.exception_allowed = false;

    let input = normalize_github_snapshot(
        &snapshot,
        policy,
        baseline_context(),
        Some(valid_ci_grant(&subject_id)),
    )
    .unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(!receipt.effective_eligibility);
    assert!(receipt.exception.is_none());

    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::Ineligible)
    );
}

#[test]
fn exception_fixture_07_provider_cannot_enforce_never_claims_executable_authorization() {
    let snapshot = failed_ci_snapshot();
    let subject_id = axio_adapters::github_subject_id(&snapshot.pull_request);
    let input = normalize_github_snapshot(
        &snapshot,
        baseline_policy(),
        baseline_context(),
        Some(valid_ci_grant(&subject_id)),
    )
    .unwrap();
    let (input_bytes, receipt_bytes, receipt) = evaluate_to_canonical_bytes(&input);
    assert!(receipt.effective_eligibility);

    // Even when an exception establishes effective eligibility, an unsupported atomic
    // provider profile is refused and authorizes_merge is strictly false.
    let mut config = trusted_profile_config();
    config.requires_provider_atomicity = true;
    config.provider_supports_atomicity = false;
    let refused = EnforcedGateGuard::evaluate_enforced(
        &config,
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        refused.verdict,
        EnforcedVerdict::Refused(RefusalCode::UnsupportedAtomicityProfile)
    );
    assert!(!refused.authorizes_merge);

    // And under the supported non-atomic profile, authorizes_merge remains strictly false.
    let eligible = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(eligible.verdict, EnforcedVerdict::Eligible);
    assert!(!eligible.authorizes_merge);
}

// ---------------------------------------------------------------------------
// Fail-closed Enforced-Mode Refusal, Rollback, and Batch Counterfactual Diff
// ---------------------------------------------------------------------------

#[test]
fn enforced_mode_fails_closed_on_outage_malformed_version_and_replay_tampering() {
    let input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let (input_bytes, receipt_bytes, _) = evaluate_to_canonical_bytes(&input);
    let config = trusted_profile_config();

    // 1. Outage
    let outage = EnforcedGateGuard::evaluate_enforced(
        &config,
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        None,
    );
    assert_eq!(
        outage.verdict,
        EnforcedVerdict::Refused(RefusalCode::AxioUnavailable)
    );
    assert!(!outage.authorizes_merge);
    assert!(!outage.fallback_to_legacy);
    assert_eq!(outage.check_status, ProviderCheckStatus::Failure);

    // 2. Malformed receipt bytes
    let malformed = EnforcedGateGuard::evaluate_enforced(
        &config,
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(b"{not-valid-json"),
    );
    assert_eq!(
        malformed.verdict,
        EnforcedVerdict::Refused(RefusalCode::InvalidOrMalformedReceipt)
    );
    assert_eq!(malformed.check_status, ProviderCheckStatus::Failure);

    // 3. Unsupported receipt version
    let unsupported_receipt =
        br#"{"schema":"axio.merge.receipt/2","profile":"merge/1","evaluator_semantics":"axio.merge.eval/1","result_kind":"receipt"}"#;
    let unsupported = EnforcedGateGuard::evaluate_enforced(
        &config,
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(unsupported_receipt),
    );
    assert_eq!(
        unsupported.verdict,
        EnforcedVerdict::Refused(RefusalCode::UnsupportedVersion)
    );
    assert_eq!(unsupported.check_status, ProviderCheckStatus::Failure);

    // 4. Tampered receipt fails deterministic replay verification
    let mut tampered: serde_json::Value = serde_json::from_slice(&receipt_bytes).unwrap();
    tampered["policy_digest"] = serde_json::Value::String("0".repeat(64));
    let tampered_bytes = serde_json::to_vec(&tampered).unwrap();
    let replay_failed = EnforcedGateGuard::evaluate_enforced(
        &config,
        &input.subject,
        &authoritative_for(&input),
        &input_bytes,
        Some(&tampered_bytes),
    );
    assert_eq!(
        replay_failed.verdict,
        EnforcedVerdict::Refused(RefusalCode::ReplayVerificationFailed)
    );
    assert_eq!(replay_failed.check_status, ProviderCheckStatus::Failure);
}

#[test]
fn authorized_rollback_requires_explicit_authorization_and_preserves_protections() {
    // Unauthorized rollback is refused.
    assert_eq!(
        execute_authorized_rollback(GateMode::Enforced, None),
        Err(RollbackError::MissingAuthorization)
    );

    // Rollback from shadow mode is refused.
    let valid_auth = RollbackAuthorization {
        authorizer: "repo-owner".to_owned(),
        authorization_ref: "INC-2026-001".to_owned(),
        reason: "revert enforced gate during provider outage".to_owned(),
        authorized_tick: 200,
        preserve_native_protections: true,
    };
    assert_eq!(
        execute_authorized_rollback(GateMode::Shadow, Some(&valid_auth)),
        Err(RollbackError::NotInEnforcedMode {
            current_mode: GateMode::Shadow
        })
    );

    // Rollback that fails to preserve native protections is refused.
    let mut weaken_auth = valid_auth.clone();
    weaken_auth.preserve_native_protections = false;
    assert_eq!(
        execute_authorized_rollback(GateMode::Enforced, Some(&weaken_auth)),
        Err(RollbackError::NativeProtectionsMustBePreserved)
    );

    // Empty metadata field is refused.
    let mut empty_ref_auth = valid_auth.clone();
    empty_ref_auth.authorization_ref.clear();
    assert_eq!(
        execute_authorized_rollback(GateMode::Enforced, Some(&empty_ref_auth)),
        Err(RollbackError::EmptyField {
            field: "authorization_ref"
        })
    );

    // Explicit authorized rollback succeeds with full audit record.
    let record = execute_authorized_rollback(GateMode::Enforced, Some(&valid_auth)).unwrap();
    assert_eq!(record.previous_mode, GateMode::Enforced);
    assert_eq!(record.new_mode, GateMode::Shadow);
    assert_eq!(record.authorizer, "repo-owner");
    assert_eq!(record.authorization_ref, "INC-2026-001");
    assert!(record.native_protections_preserved);
    assert!(!record.silent_fallback);
}

#[test]
fn batch_policy_impact_counterfactual_comparison_across_retained_bundles() {
    let bundle_green = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let bundle_failed_ci = normalize_github_snapshot(
        &failed_ci_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();

    // Proposed stricter policy adds built-in "attestation_present" obligation not present in bundles.
    let mut stricter_policy = baseline_policy();
    stricter_policy.id = "policy:github-merge-v2-strict".to_owned();
    stricter_policy
        .required
        .push("attestation_present".to_owned());

    let original_green_digest =
        axio_core::sha256_hex(&encode_canonical_jcs(&evaluate(&bundle_green)).unwrap());

    let batch = diff_policy_batch(&[bundle_green.clone(), bundle_failed_ci], &stricter_policy)
        .expect("batch policy diff succeeds");
    assert_eq!(batch.total_bundles, 2);
    assert_eq!(batch.ordinary_changed_count, 1);
    assert_eq!(batch.effective_changed_count, 1);
    assert_eq!(batch.counterfactual_error_count, 0);
    assert_eq!(batch.reports[0].from_digest, original_green_digest);
    assert!(batch.reports[0].ordinary_eligibility_changed);
    assert_eq!(
        batch.reports[0].added_obligations,
        vec!["attestation_present"]
    );
    assert_eq!(
        batch.reports[0].unestablished_obligations,
        vec!["attestation_present"]
    );
    assert!(!batch.reports[1].ordinary_eligibility_changed);
}

#[test]
fn enforced_guard_refuses_superseded_policy_and_revoked_trust_context() {
    let input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let (input_bytes, receipt_bytes, _) = evaluate_to_canonical_bytes(&input);

    // Superseded authoritative policy digest
    let mut wrong_policy = authoritative_for(&input);
    wrong_policy.expected_policy_digest = "0".repeat(64);
    let policy_decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &wrong_policy,
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        policy_decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::PolicyAuthorityMismatch)
    );
    assert!(!policy_decision.authorizes_merge);
    assert_eq!(policy_decision.check_status, ProviderCheckStatus::Failure);

    // Revoked / altered authoritative trusted producers
    let mut revoked_trust = authoritative_for(&input);
    revoked_trust
        .expected_trusted_producers
        .insert("ci".to_owned(), vec!["different-ci-app".to_owned()]);
    let trust_decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &revoked_trust,
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        trust_decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::TrustContextMismatch)
    );
    assert!(!trust_decision.authorizes_merge);
    assert_eq!(trust_decision.check_status, ProviderCheckStatus::Failure);
}

#[test]
fn enforced_guard_refuses_stale_window_or_expired_exception_at_current_tick() {
    // Expired freshness window
    let input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let (input_bytes, receipt_bytes, _) = evaluate_to_canonical_bytes(&input);
    let mut stale_auth = authoritative_for(&input);
    stale_auth.current_tick = 101; // past window_end_tick = 100
    let stale_decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &stale_auth,
        &input_bytes,
        Some(&receipt_bytes),
    );
    assert_eq!(
        stale_decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::StaleEvaluationContext)
    );
    assert!(!stale_decision.authorizes_merge);

    // Expired exception grant at current_tick under valid as-of context (window_end_tick == evaluation_tick == 100)
    let mut snapshot = green_snapshot();
    snapshot.check_runs.runs[0].conclusion = "failure".to_owned();
    let ctx = baseline_context();
    let grant = ExceptionGrant {
        issuer: "security-lead".to_owned(),
        policy: "policy:github-merge-v1".to_owned(),
        subject: "github:flyingrobots/axio#42@head-sha-001:merge-sha-001".to_owned(),
        obligation: "ci".to_owned(),
        first_tick: 90,
        last_tick: 105,
        reason: "emergency-hotfix".to_owned(),
        remediation: "fix-ci-fast".to_owned(),
    };
    let exc_input =
        normalize_github_snapshot(&snapshot, baseline_policy(), ctx, Some(grant)).unwrap();
    let (exc_input_bytes, exc_receipt_bytes, exc_receipt) = evaluate_to_canonical_bytes(&exc_input);
    assert!(exc_receipt.effective_eligibility);
    assert!(exc_receipt.exception.is_some());

    let mut expired_grant_auth = authoritative_for(&exc_input);
    expired_grant_auth.current_tick = 106; // past grant valid_until_tick = 105
    let expired_decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &exc_input.subject,
        &expired_grant_auth,
        &exc_input_bytes,
        Some(&exc_receipt_bytes),
    );
    assert_eq!(
        expired_decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::StaleEvaluationContext)
    );
    assert!(!expired_decision.authorizes_merge);
}

#[test]
fn reconcile_events_fails_closed_on_mixed_subjects_or_negative_attempt() {
    let mixed = vec![
        ProviderEvent {
            event_id: "ev-old-head".to_owned(),
            sequence: 1,
            subject_id: "github:flyingrobots/axio#42@head-sha-001:merge-sha-001".to_owned(),
            attempt: 2,
            logical_tick: 100,
            kind: ProviderEventKind::EligibilityEstablished,
        },
        ProviderEvent {
            event_id: "ev-new-head".to_owned(),
            sequence: 2,
            subject_id: "github:flyingrobots/axio#42@head-sha-002:merge-sha-002".to_owned(),
            attempt: 1,
            logical_tick: 110,
            kind: ProviderEventKind::Invalidated {
                reason: "head_changed".to_owned(),
            },
        },
    ];
    let mixed_state = reconcile_events(&mixed);
    assert!(!mixed_state.eligibility_valid);
    assert!(mixed_state.requires_full_reconciliation);
    assert_eq!(mixed_state.subject_id, None);

    let negative_attempt = vec![ProviderEvent {
        event_id: "ev-neg".to_owned(),
        sequence: 1,
        subject_id: "github:flyingrobots/axio#42@head-sha-001:merge-sha-001".to_owned(),
        attempt: -1,
        logical_tick: 100,
        kind: ProviderEventKind::EligibilityEstablished,
    }];
    let neg_state = reconcile_events(&negative_attempt);
    assert!(!neg_state.eligibility_valid);
    assert!(neg_state.requires_full_reconciliation);
}

#[test]
fn enforced_guard_refuses_time_sliced_window_and_candidate_injected_grant_issuers() {
    // (a) Time-sliced window_end_tick = 92 < current_tick = 100 attempting to hide a tick=95 CI failure
    let mut snapshot = green_snapshot();
    snapshot.threads.observed_tick = 91;
    snapshot.check_runs.runs[0].completed_tick = 90;
    snapshot.check_runs.runs[0].run_attempt = 1;
    snapshot.check_runs.runs[0].conclusion = "success".to_owned();
    let mut newer_failed = snapshot.check_runs.runs[0].clone();
    newer_failed.id = "check-ci-2".to_owned();
    newer_failed.run_attempt = 2;
    newer_failed.completed_tick = 95;
    newer_failed.conclusion = "failure".to_owned();
    snapshot.check_runs.runs.push(newer_failed);
    snapshot.check_runs.total_count = 2;

    let mut sliced_ctx = baseline_context();
    sliced_ctx.evaluation_tick = 100;
    sliced_ctx.window_start_tick = 50;
    sliced_ctx.window_end_tick = 92; // excludes tick=95 failure!
    let sliced_input =
        normalize_github_snapshot(&snapshot, baseline_policy(), sliced_ctx, None).unwrap();
    let (sliced_input_bytes, sliced_receipt_bytes, sliced_receipt) =
        evaluate_to_canonical_bytes(&sliced_input);
    // Offline historical as-of evaluation permits window_end_tick=92 <= evaluation_tick=100:
    assert!(sliced_receipt.effective_eligibility);

    // Enforced live admission at current_tick=100 MUST refuse right-truncated window_end_tick=92
    // AND left-truncated window_start_tick=96:
    let auth = authoritative_for(&sliced_input);
    let sliced_decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &sliced_input.subject,
        &auth,
        &sliced_input_bytes,
        Some(&sliced_receipt_bytes),
    );
    assert_eq!(
        sliced_decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::StaleEvaluationContext)
    );
    assert!(!sliced_decision.authorizes_merge);

    let mut left_shifted_ctx = baseline_context();
    left_shifted_ctx.window_start_tick = 96; // hides tick=95 failure while expected_window_start_tick=50
    let mut left_snap = green_snapshot();
    left_snap.check_runs.runs[0].completed_tick = 97;
    left_snap.reviews.reviews[0].submitted_tick = 97;
    left_snap.threads.observed_tick = 97;
    let left_input =
        normalize_github_snapshot(&left_snap, baseline_policy(), left_shifted_ctx, None).unwrap();
    let (left_bytes, left_rec_bytes, _) = evaluate_to_canonical_bytes(&left_input);
    let mut host_window_auth = authoritative_for(&left_input);
    host_window_auth.expected_window_start_tick = 50;
    let left_decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &left_input.subject,
        &host_window_auth,
        &left_bytes,
        Some(&left_rec_bytes),
    );
    assert_eq!(
        left_decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::StaleEvaluationContext)
    );

    // (b) Candidate-injected trusted_grant_issuers = ["mallory"] against host without mallory
    let mut fail_snap = green_snapshot();
    fail_snap.check_runs.runs[0].conclusion = "failure".to_owned();
    let mut mallory_ctx = baseline_context();
    mallory_ctx.trusted_grant_issuers = vec!["mallory".to_owned()];
    let mallory_grant = ExceptionGrant {
        issuer: "mallory".to_owned(),
        policy: "policy:github-merge-v1".to_owned(),
        subject: "github:flyingrobots/axio#42@head-sha-001:merge-sha-001".to_owned(),
        obligation: "ci".to_owned(),
        first_tick: 90,
        last_tick: 105,
        reason: "self-approved".to_owned(),
        remediation: "none".to_owned(),
    };
    let mallory_input = normalize_github_snapshot(
        &fail_snap,
        baseline_policy(),
        mallory_ctx,
        Some(mallory_grant),
    )
    .unwrap();
    let (mallory_bytes, mallory_rec_bytes, mallory_rec) =
        evaluate_to_canonical_bytes(&mallory_input);
    assert!(mallory_rec.effective_eligibility);

    // Host authoritative context from baseline_context() trusts only ["security-lead"], NOT ["mallory"]
    let host_ref_input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let host_auth = authoritative_for(&host_ref_input);
    let mallory_decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &mallory_input.subject,
        &host_auth,
        &mallory_bytes,
        Some(&mallory_rec_bytes),
    );
    assert_eq!(
        mallory_decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::TrustContextMismatch)
    );
    assert!(!mallory_decision.authorizes_merge);
}

#[test]
fn reconcile_events_fails_closed_independently_of_order_on_conflicting_duplicate_event_id() {
    let pass_ev = ProviderEvent {
        event_id: "ev-collision-1".to_owned(),
        sequence: 1,
        subject_id: "github:flyingrobots/axio#42@head-sha-001:merge-sha-001".to_owned(),
        attempt: 1,
        logical_tick: 100,
        kind: ProviderEventKind::EligibilityEstablished,
    };
    let fail_ev_same_id = ProviderEvent {
        event_id: "ev-collision-1".to_owned(),
        sequence: 1,
        subject_id: "github:flyingrobots/axio#42@head-sha-001:merge-sha-001".to_owned(),
        attempt: 1,
        logical_tick: 100,
        kind: ProviderEventKind::Invalidated {
            reason: "corrupted_redelivery".to_owned(),
        },
    };

    let state_a = reconcile_events(&[pass_ev.clone(), fail_ev_same_id.clone()]);
    let state_b = reconcile_events(&[fail_ev_same_id, pass_ev.clone()]);
    assert!(!state_a.eligibility_valid);
    assert!(state_a.requires_full_reconciliation);
    assert!(!state_b.eligibility_valid);
    assert!(state_b.requires_full_reconciliation);
    assert_eq!(
        state_a, state_b,
        "ReconciledState must be completely permutation-invariant on conflicting duplicate event_ids"
    );

    // True idempotent webhook redelivery (identical payload) continues to succeed cleanly.
    let idempotent = reconcile_events(&[pass_ev.clone(), pass_ev]);
    assert!(idempotent.eligibility_valid);
    assert!(!idempotent.requires_full_reconciliation);
    assert_eq!(idempotent.duplicate_event_ids, vec!["ev-collision-1"]);
}

#[test]
fn enforced_guard_and_shadow_consumer_reject_omitted_exception_field_upfront() {
    use axio_adapters::{
        LegacyAdmissionOutcome, LegacySubjectCoordinates, ShadowAxioResult, ShadowComparisonClass,
        ShadowComparisonExpectations, ShadowConsumer,
    };

    let input = normalize_github_snapshot(
        &green_snapshot(),
        baseline_policy(),
        baseline_context(),
        None,
    )
    .unwrap();
    let (input_bytes, receipt_bytes, _) = evaluate_to_canonical_bytes(&input);
    let receipt_str = std::str::from_utf8(&receipt_bytes).unwrap();
    let without_exception = receipt_str.replacen(",\"exception\":null", "", 1);
    assert_ne!(without_exception, receipt_str);

    let auth = authoritative_for(&input);
    let decision = EnforcedGateGuard::evaluate_enforced(
        &trusted_profile_config(),
        &input.subject,
        &auth,
        &input_bytes,
        Some(without_exception.as_bytes()),
    );
    assert_eq!(
        decision.verdict,
        EnforcedVerdict::Refused(RefusalCode::InvalidOrMalformedReceipt)
    );

    let legacy = LegacyAdmissionOutcome {
        pull_request: format!(
            "{}#{}",
            input.subject.repository, input.subject.pull_request
        ),
        expected_head: input.subject.head.clone(),
        eligible: true,
        subject: LegacySubjectCoordinates {
            repository: Some(input.subject.repository.clone()),
            pull_request: Some(input.subject.pull_request),
            target: Some(input.subject.target.clone()),
            base_sha: Some(input.subject.base.clone()),
            head_sha: Some(input.subject.head.clone()),
            integration_sha: Some(input.subject.integration.clone()),
        },
        collection_complete: true,
        refusals: Vec::new(),
    };
    let expectations = ShadowComparisonExpectations {
        expected_policy_id: input.policy.id.clone(),
        expected_policy_digest: auth.expected_policy_digest,
        expected_trusted_producers: auth.expected_trusted_producers,
    };
    let shadow_rec = ShadowConsumer::compare(
        &legacy,
        &expectations,
        &input_bytes,
        ShadowAxioResult::ReceiptBytes(without_exception.into_bytes()),
    );
    assert_eq!(
        shadow_rec.classification,
        ShadowComparisonClass::MalformedReceipt
    );
    assert!(
        shadow_rec
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("exception"),
        "expected upfront missing-exception detail, got {:?}",
        shadow_rec.detail
    );
}
