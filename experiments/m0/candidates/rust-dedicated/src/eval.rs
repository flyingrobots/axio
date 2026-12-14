//! Pure, effect-free typed predicate evaluator for M0.2 merge eligibility.
//!
//! This module owns policy validation, observation applicability, trust, freshness,
//! completeness, attempt supersession, contradiction detection, duplicate-identity refusal,
//! exception grant evaluation, counterfactual policy diffing, and canonical receipt projection.
#![deny(clippy::arithmetic_side_effects)]

use crate::{
    AppliedException, DecisionReceipt, DiffPolicyError, ERROR_SCHEMA, EVALUATOR_SEMANTICS,
    ErrorCategory, ErrorReason, EvaluationContext, EvaluationError, EvaluationInput,
    EvaluationOutcome, ObligationKind, ObligationReason, ObligationResult, ObligationState,
    Observation, ObservationOutcome, Policy, PolicyDiffReport, RECEIPT_SCHEMA, RESULT_KIND_ERROR,
    RESULT_KIND_RECEIPT, Subject, VerificationReport,
    jcs::{JcsError, JcsValue, to_canonical_bytes},
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutcomePolarity {
    Positive,
    Adverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Visiting,
    Visited,
}

fn outcome_polarity(kind: ObligationKind, outcome: &str) -> Option<OutcomePolarity> {
    let parsed = ObservationOutcome::parse(outcome)?;
    match (kind, parsed) {
        (ObligationKind::Ci, ObservationOutcome::Success)
        | (ObligationKind::Review, ObservationOutcome::Approved) => Some(OutcomePolarity::Positive),
        (ObligationKind::Ci, ObservationOutcome::Failure)
        | (ObligationKind::Review, ObservationOutcome::ChangesRequested) => {
            Some(OutcomePolarity::Adverse)
        }
        _ => None,
    }
}

fn build_dependency_graph(
    policy: &Policy,
) -> Result<BTreeMap<ObligationKind, BTreeSet<ObligationKind>>, (ErrorCategory, ErrorReason)> {
    let mut graph: BTreeMap<ObligationKind, BTreeSet<ObligationKind>> = BTreeMap::new();
    for dep in &policy.dependencies {
        let (Some(from), Some(to)) = (
            ObligationKind::parse(&dep.from),
            ObligationKind::parse(&dep.to),
        ) else {
            return Err((
                ErrorCategory::InvalidPolicy,
                ErrorReason::PolicyUnknownDependency,
            ));
        };
        graph.entry(from).or_default().insert(to);
    }
    Ok(graph)
}

fn has_dependency_cycle(graph: &BTreeMap<ObligationKind, BTreeSet<ObligationKind>>) -> bool {
    let mut nodes: BTreeSet<ObligationKind> = BTreeSet::new();
    for (&from, tos) in graph {
        nodes.insert(from);
        for &to in tos {
            nodes.insert(to);
        }
    }

    let mut state: BTreeMap<ObligationKind, VisitState> = BTreeMap::new();
    for node in nodes {
        if !state.contains_key(&node) && dfs_cycle(node, graph, &mut state) {
            return true;
        }
    }
    false
}

fn dfs_cycle(
    node: ObligationKind,
    graph: &BTreeMap<ObligationKind, BTreeSet<ObligationKind>>,
    state: &mut BTreeMap<ObligationKind, VisitState>,
) -> bool {
    state.insert(node, VisitState::Visiting);
    if let Some(neighbors) = graph.get(&node) {
        for &next in neighbors {
            match state.get(&next) {
                Some(VisitState::Visiting) => return true,
                Some(VisitState::Visited) => {}
                None => {
                    if dfs_cycle(next, graph, state) {
                        return true;
                    }
                }
            }
        }
    }
    state.insert(node, VisitState::Visited);
    false
}

fn expand_transitive_prerequisites(
    required: &mut BTreeSet<ObligationKind>,
    graph: &BTreeMap<ObligationKind, BTreeSet<ObligationKind>>,
) {
    let mut worklist: Vec<ObligationKind> = required.iter().copied().collect();
    while let Some(current) = worklist.pop() {
        if let Some(prereqs) = graph.get(&current) {
            for &prereq in prereqs {
                if required.insert(prereq) {
                    worklist.push(prereq);
                }
            }
        }
    }
}

/// Validate policy semantics, obligation vocabulary, and dependency acyclicity,
/// returning the transitive closure of required obligations.
///
/// # Errors
///
/// Returns `(ErrorCategory, ErrorReason)` when policy semantics or obligations are
/// unsupported, when a dependency names an unknown obligation, or when the
/// dependency graph contains a cycle.
pub fn validate_policy(
    policy: &Policy,
) -> Result<Vec<ObligationKind>, (ErrorCategory, ErrorReason)> {
    if policy.semantics != "baseline" {
        return Err((
            ErrorCategory::UnsupportedSemantics,
            ErrorReason::PolicyUnsupportedSemantics,
        ));
    }

    let mut required = BTreeSet::new();
    for token in &policy.required {
        let Some(kind) = ObligationKind::parse(token) else {
            return Err((
                ErrorCategory::UnsupportedSemantics,
                ErrorReason::PolicyUnsupportedSemantics,
            ));
        };
        required.insert(kind);
    }

    let graph = build_dependency_graph(policy)?;
    if has_dependency_cycle(&graph) {
        return Err((
            ErrorCategory::InvalidPolicy,
            ErrorReason::PolicyDependencyCycle,
        ));
    }

    expand_transitive_prerequisites(&mut required, &graph);
    Ok(required.into_iter().collect())
}

fn detect_duplicate_identities(
    observations: &[Observation],
) -> Result<(), (ErrorCategory, ErrorReason)> {
    let mut seen: BTreeMap<&str, &Observation> = BTreeMap::new();
    for obs in observations {
        if let Some(previous) = seen.insert(obs.identity.as_str(), obs)
            && previous != obs
        {
            return Err((
                ErrorCategory::DuplicateIdentity,
                ErrorReason::EvidenceDuplicateIdentity,
            ));
        }
    }
    Ok(())
}

fn subject_matches(obs: &Observation, subject: &Subject) -> bool {
    obs.repository == subject.repository
        && obs.pull_request == subject.pull_request
        && obs.target == subject.target
        && obs.base == subject.base
        && obs.head == subject.head
        && obs.integration == subject.integration
}

fn producer_trusted(kind: ObligationKind, producer: &str, context: &EvaluationContext) -> bool {
    context
        .trusted_producers
        .get(kind.as_str())
        .is_some_and(|allowed| allowed.iter().any(|id| id == producer))
}

fn is_fresh(tick: i64, context: &EvaluationContext) -> bool {
    tick >= context.window_start_tick && tick <= context.window_end_tick
}

fn is_applicable(
    kind: ObligationKind,
    obs: &Observation,
    subject: &Subject,
    context: &EvaluationContext,
) -> bool {
    obs.obligation == kind.as_str()
        && subject_matches(obs, subject)
        && producer_trusted(kind, &obs.producer, context)
        && is_fresh(obs.tick, context)
        && obs.collection == "complete"
}

fn evaluate_obligation(kind: ObligationKind, input: &EvaluationInput) -> ObligationResult {
    // Keep every applicable observation (even with an unrecognized outcome) before
    // computing `max_attempt`, so a newer attempt with an unrecognized outcome
    // supersedes an earlier success instead of falling back to it.
    let applicable: Vec<(&Observation, Option<OutcomePolarity>)> = input
        .observations
        .iter()
        .filter(|obs| is_applicable(kind, obs, &input.subject, &input.context))
        .map(|obs| (obs, outcome_polarity(kind, &obs.outcome)))
        .collect();

    let Some(max_attempt) = applicable.iter().map(|(obs, _)| obs.attempt).max() else {
        return ObligationResult {
            id: kind.as_str().to_owned(),
            state: ObligationState::Unknown,
            reason: ObligationReason::EvidenceMissing,
            evidence: Vec::new(),
        };
    };

    let mut evidence_ids = BTreeSet::new();
    let mut has_positive = false;
    let mut has_adverse = false;
    let mut has_unrecognized = false;
    for (obs, polarity) in applicable {
        if obs.attempt == max_attempt {
            match polarity {
                Some(OutcomePolarity::Positive) => {
                    evidence_ids.insert(obs.identity.clone());
                    has_positive = true;
                }
                Some(OutcomePolarity::Adverse) => {
                    evidence_ids.insert(obs.identity.clone());
                    has_adverse = true;
                }
                None => {
                    has_unrecognized = true;
                }
            }
        }
    }

    let (state, reason) = match (has_positive, has_adverse, has_unrecognized) {
        (true, true, _) => (
            ObligationState::Unknown,
            ObligationReason::EvidenceContradiction,
        ),
        (true, false, false) => (ObligationState::Met, ObligationReason::EvidenceSatisfied),
        (false, true, false) => (ObligationState::Failed, ObligationReason::EvidenceFailed),
        _ => {
            evidence_ids.clear();
            (ObligationState::Unknown, ObligationReason::EvidenceMissing)
        }
    };

    ObligationResult {
        id: kind.as_str().to_owned(),
        state,
        reason,
        evidence: evidence_ids.into_iter().collect(),
    }
}

fn evaluate_exception(
    input: &EvaluationInput,
    obligations: &[ObligationResult],
) -> Option<AppliedException> {
    let grant = input.grant.as_ref()?;
    let issuer_trusted = input
        .context
        .trusted_grant_issuers
        .iter()
        .any(|issuer| issuer == &grant.issuer);
    let policy_allows = input
        .policy
        .exception_allowed
        .iter()
        .any(|ob| ob == &grant.obligation);
    let within_interval = input.context.evaluation_tick >= grant.first_tick
        && input.context.evaluation_tick <= grant.last_tick;
    let obligation_failed = obligations
        .iter()
        .any(|ob| ob.id == grant.obligation && ob.state == ObligationState::Failed);

    if !issuer_trusted
        || grant.policy != input.policy.id
        || grant.subject != input.subject.id
        || !policy_allows
        || !within_interval
        || !obligation_failed
    {
        return None;
    }

    Some(AppliedException {
        grant_issuer: grant.issuer.clone(),
        obligation: grant.obligation.clone(),
        original_state: ObligationState::Failed,
        reason: grant.reason.clone(),
        remediation: grant.remediation.clone(),
        validity_interval: [grant.first_tick, grant.last_tick],
    })
}

fn build_error(
    input: &EvaluationInput,
    error_category: ErrorCategory,
    reason: ErrorReason,
) -> EvaluationOutcome {
    EvaluationOutcome::Error(EvaluationError {
        schema: ERROR_SCHEMA.to_owned(),
        result_kind: RESULT_KIND_ERROR.to_owned(),
        evaluator_semantics: EVALUATOR_SEMANTICS.to_owned(),
        policy_id: input.policy.id.clone(),
        subject_id: input.subject.id.clone(),
        error_category,
        reason,
    })
}

/// Evaluate a self-contained semantic input without I/O, clocks, or ambient state.
pub fn evaluate(input: &EvaluationInput) -> EvaluationOutcome {
    let required = match validate_policy(&input.policy) {
        Ok(kinds) => kinds,
        Err((category, reason)) => return build_error(input, category, reason),
    };

    if let Err((category, reason)) = detect_duplicate_identities(&input.observations) {
        return build_error(input, category, reason);
    }

    let obligations: Vec<ObligationResult> = required
        .into_iter()
        .map(|kind| evaluate_obligation(kind, input))
        .collect();

    let ordinary_eligibility = !obligations.is_empty()
        && obligations
            .iter()
            .all(|ob| ob.state == ObligationState::Met);
    let exception = evaluate_exception(input, &obligations);
    let effective_eligibility = !obligations.is_empty()
        && obligations.iter().all(|ob| {
            ob.state == ObligationState::Met
                || exception.as_ref().is_some_and(|ex| ex.obligation == ob.id)
        });

    EvaluationOutcome::Receipt(DecisionReceipt {
        schema: RECEIPT_SCHEMA.to_owned(),
        result_kind: RESULT_KIND_RECEIPT.to_owned(),
        evaluator_semantics: EVALUATOR_SEMANTICS.to_owned(),
        policy_id: input.policy.id.clone(),
        subject_id: input.subject.id.clone(),
        obligations,
        ordinary_eligibility,
        effective_eligibility,
        exception,
    })
}

fn obligation_to_jcs(ob: &ObligationResult) -> JcsValue {
    let mut evidence = ob.evidence.clone();
    evidence.sort();
    JcsValue::Object(vec![
        (
            "evidence".to_owned(),
            JcsValue::Array(evidence.into_iter().map(JcsValue::String).collect()),
        ),
        ("id".to_owned(), JcsValue::String(ob.id.clone())),
        (
            "reason".to_owned(),
            JcsValue::String(ob.reason.as_str().to_owned()),
        ),
        (
            "state".to_owned(),
            JcsValue::String(ob.state.as_str().to_owned()),
        ),
    ])
}

fn exception_to_jcs(ex: &AppliedException) -> JcsValue {
    JcsValue::Object(vec![
        (
            "grant_issuer".to_owned(),
            JcsValue::String(ex.grant_issuer.clone()),
        ),
        (
            "obligation".to_owned(),
            JcsValue::String(ex.obligation.clone()),
        ),
        (
            "original_state".to_owned(),
            JcsValue::String(ex.original_state.as_str().to_owned()),
        ),
        ("reason".to_owned(), JcsValue::String(ex.reason.clone())),
        (
            "remediation".to_owned(),
            JcsValue::String(ex.remediation.clone()),
        ),
        (
            "validity_interval".to_owned(),
            JcsValue::Array(vec![
                JcsValue::Int(ex.validity_interval[0]),
                JcsValue::Int(ex.validity_interval[1]),
            ]),
        ),
    ])
}

/// Convert an [`EvaluationOutcome`] into its canonical RFC 8785 JCS value tree.
pub fn outcome_to_jcs(outcome: &EvaluationOutcome) -> JcsValue {
    match outcome {
        EvaluationOutcome::Receipt(receipt) => {
            let mut obligations = receipt.obligations.clone();
            obligations.sort_by(|left, right| left.id.cmp(&right.id));
            let exception_val = receipt
                .exception
                .as_ref()
                .map_or(JcsValue::Null, exception_to_jcs);
            JcsValue::Object(vec![
                (
                    "effective_eligibility".to_owned(),
                    JcsValue::Bool(receipt.effective_eligibility),
                ),
                (
                    "evaluator_semantics".to_owned(),
                    JcsValue::String(receipt.evaluator_semantics.clone()),
                ),
                ("exception".to_owned(), exception_val),
                (
                    "obligations".to_owned(),
                    JcsValue::Array(obligations.iter().map(obligation_to_jcs).collect()),
                ),
                (
                    "ordinary_eligibility".to_owned(),
                    JcsValue::Bool(receipt.ordinary_eligibility),
                ),
                (
                    "policy_id".to_owned(),
                    JcsValue::String(receipt.policy_id.clone()),
                ),
                (
                    "result_kind".to_owned(),
                    JcsValue::String(receipt.result_kind.clone()),
                ),
                (
                    "schema".to_owned(),
                    JcsValue::String(receipt.schema.clone()),
                ),
                (
                    "subject_id".to_owned(),
                    JcsValue::String(receipt.subject_id.clone()),
                ),
            ])
        }
        EvaluationOutcome::Error(err) => JcsValue::Object(vec![
            (
                "error_category".to_owned(),
                JcsValue::String(err.error_category.as_str().to_owned()),
            ),
            (
                "evaluator_semantics".to_owned(),
                JcsValue::String(err.evaluator_semantics.clone()),
            ),
            (
                "policy_id".to_owned(),
                JcsValue::String(err.policy_id.clone()),
            ),
            (
                "reason".to_owned(),
                JcsValue::String(err.reason.as_str().to_owned()),
            ),
            (
                "result_kind".to_owned(),
                JcsValue::String(err.result_kind.clone()),
            ),
            ("schema".to_owned(), JcsValue::String(err.schema.clone())),
            (
                "subject_id".to_owned(),
                JcsValue::String(err.subject_id.clone()),
            ),
        ]),
    }
}

/// Encode an [`EvaluationOutcome`] to canonical RFC 8785 bytes with no trailing newline.
///
/// # Errors
///
/// Returns [`JcsError::UnsafeInteger`] if any integer in the outcome lies outside
/// the IEEE-754 exact safe integer range.
pub fn encode_outcome_jcs(outcome: &EvaluationOutcome) -> Result<Vec<u8>, JcsError> {
    to_canonical_bytes(&outcome_to_jcs(outcome))
}

/// Compute the lowercase hex SHA-256 digest of raw canonical bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Replay evaluation offline and verify byte-for-byte reproduction against retained bytes.
///
/// # Errors
///
/// Returns [`JcsError::UnsafeInteger`] if canonical encoding fails.
pub fn verify_bytes(
    input: &EvaluationInput,
    expected_bytes: &[u8],
) -> Result<VerificationReport, JcsError> {
    let outcome = evaluate(input);
    let actual_bytes = encode_outcome_jcs(&outcome)?;
    Ok(VerificationReport {
        verified: actual_bytes == expected_bytes,
        expected_digest: sha256_hex(expected_bytes),
        actual_digest: sha256_hex(&actual_bytes),
        expected_byte_len: expected_bytes.len(),
        actual_byte_len: actual_bytes.len(),
    })
}

fn receipt_obligations(outcome: &EvaluationOutcome) -> BTreeMap<&str, &ObligationResult> {
    match outcome {
        EvaluationOutcome::Receipt(receipt) => receipt
            .obligations
            .iter()
            .map(|ob| (ob.id.as_str(), ob))
            .collect(),
        EvaluationOutcome::Error(_) => BTreeMap::new(),
    }
}

/// Compare two policy evaluations counterfactually while preserving the original decision.
///
/// # Errors
///
/// Returns [`DiffPolicyError::NonPolicyInputMismatch`] if `subject`, `context`,
/// `observations`, or `grant` differ between `from_input` and `to_input`, or
/// [`DiffPolicyError::CanonicalEncode`] if JCS encoding fails.
pub fn diff_policy(
    from_input: &EvaluationInput,
    to_input: &EvaluationInput,
) -> Result<PolicyDiffReport, DiffPolicyError> {
    if from_input.subject != to_input.subject {
        return Err(DiffPolicyError::NonPolicyInputMismatch { field: "subject" });
    }
    if from_input.context != to_input.context {
        return Err(DiffPolicyError::NonPolicyInputMismatch { field: "context" });
    }
    if from_input.observations != to_input.observations {
        return Err(DiffPolicyError::NonPolicyInputMismatch {
            field: "observations",
        });
    }
    if from_input.grant != to_input.grant {
        return Err(DiffPolicyError::NonPolicyInputMismatch { field: "grant" });
    }

    let from_outcome = evaluate(from_input);
    let to_outcome = evaluate(to_input);
    let from_bytes = encode_outcome_jcs(&from_outcome)?;
    let to_bytes = encode_outcome_jcs(&to_outcome)?;

    let from_obs = receipt_obligations(&from_outcome);
    let to_obs = receipt_obligations(&to_outcome);

    let added_obligations: Vec<String> = to_obs
        .keys()
        .filter(|id| !from_obs.contains_key(*id))
        .map(|id| (*id).to_owned())
        .collect();
    let removed_obligations: Vec<String> = from_obs
        .keys()
        .filter(|id| !to_obs.contains_key(*id))
        .map(|id| (*id).to_owned())
        .collect();
    let missing_evidence_obligations: Vec<String> = to_obs
        .values()
        .filter(|ob| ob.reason == ObligationReason::EvidenceMissing)
        .map(|ob| ob.id.clone())
        .collect();

    let (ordinary_eligibility_changed, effective_eligibility_changed) =
        match (&from_outcome, &to_outcome) {
            (EvaluationOutcome::Receipt(from_r), EvaluationOutcome::Receipt(to_r)) => (
                from_r.ordinary_eligibility != to_r.ordinary_eligibility,
                from_r.effective_eligibility != to_r.effective_eligibility,
            ),
            _ => (false, false),
        };

    Ok(PolicyDiffReport {
        from_policy_id: from_input.policy.id.clone(),
        to_policy_id: to_input.policy.id.clone(),
        from_digest: sha256_hex(&from_bytes),
        to_digest: sha256_hex(&to_bytes),
        from_outcome,
        to_outcome,
        added_obligations,
        removed_obligations,
        missing_evidence_obligations,
        ordinary_eligibility_changed,
        effective_eligibility_changed,
    })
}
