//! Pure, effect-free v1 merge acceptance evaluator.
//!
//! This module owns policy validation, transitive acyclic dependency closure,
//! duplicate-identity refusal, exact subject binding, producer authority, freshness,
//! completeness, attempt supersession, contradiction detection, and exception grants.
#![deny(clippy::arithmetic_side_effects)]

use crate::{
    ERROR_SCHEMA, EVALUATOR_SEMANTICS, INPUT_SCHEMA, MAX_DEPENDENCY_DEPTH, MAX_OBLIGATIONS,
    MAX_OBSERVATIONS, MERGE_EVALUATION_INPUT_DOMAIN, MERGE_PROFILE, RECEIPT_SCHEMA,
    RESULT_KIND_ERROR, RESULT_KIND_RECEIPT,
    contract::{
        AppliedException, CollectionState, EvaluationContext, EvaluationError, EvaluationOutcome,
        ExceptionGrant, MergeInput, MergeReceipt, ObligationOutcome, ObligationState, Observation,
        Policy, Subject, ValidityInterval,
    },
    jcs::{JcsError, cmp_utf16, encode_canonical_jcs, sha256_hex},
    parse::validate_merge_input_structure,
    registry::{ObligationRegistry, OutcomePolarity, RegistryError},
};
use serde::Serialize;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Visiting,
    Visited,
}

#[derive(Serialize)]
struct EvidenceManifest<'a> {
    observations: Vec<&'a Observation>,
}

#[derive(Serialize)]
pub(crate) struct CanonicalEvaluationContext<'a> {
    evaluation_tick: i64,
    window_start_tick: i64,
    window_end_tick: i64,
    trusted_producers: BTreeMap<&'a str, Vec<&'a str>>,
    trusted_grant_issuers: Vec<&'a str>,
}

impl<'a> CanonicalEvaluationContext<'a> {
    pub(crate) fn from_context(context: &'a EvaluationContext) -> Self {
        let mut trusted_producers = BTreeMap::new();
        for (obligation, producers) in &context.trusted_producers {
            let mut sorted_producers: Vec<&'a str> = producers.iter().map(String::as_str).collect();
            sorted_producers.sort_by(|left, right| cmp_utf16(left, right));
            trusted_producers.insert(obligation.as_str(), sorted_producers);
        }
        let mut trusted_grant_issuers: Vec<&'a str> = context
            .trusted_grant_issuers
            .iter()
            .map(String::as_str)
            .collect();
        trusted_grant_issuers.sort_by(|left, right| cmp_utf16(left, right));
        Self {
            evaluation_tick: context.evaluation_tick,
            window_start_tick: context.window_start_tick,
            window_end_tick: context.window_end_tick,
            trusted_producers,
            trusted_grant_issuers,
        }
    }
}

#[derive(Serialize)]
struct MergeEvaluationInputPreimage<'a> {
    domain: &'static str,
    schema: &'a str,
    subject: &'a Subject,
    context: CanonicalEvaluationContext<'a>,
    policy: &'a Policy,
    observations: Vec<&'a Observation>,
    grant: Option<&'a ExceptionGrant>,
}

/// Compute the normative domain-separated SHA-256 hex digest of a [`MergeInput`].
///
/// The canonical preimage uses `"domain": "axio.merge.evaluation_input/1"`, sorts
/// `context.trusted_producers[k]` and `context.trusted_grant_issuers` by UTF-16
/// code-unit order, and sorts `observations` by the normative observation comparison
/// order (preserving 3-state `occurrence_tick` and observation arrival-order invariance).
///
/// # Errors
///
/// Returns [`JcsError`] if canonical RFC 8785 serialization fails.
pub fn compute_merge_evaluation_input_digest(input: &MergeInput) -> Result<String, JcsError> {
    let mut sorted_observations: Vec<&Observation> = input.observations.iter().collect();
    sorted_observations.sort_by(|left, right| compare_observations(left, right));
    let preimage = MergeEvaluationInputPreimage {
        domain: MERGE_EVALUATION_INPUT_DOMAIN,
        schema: &input.schema,
        subject: &input.subject,
        context: CanonicalEvaluationContext::from_context(&input.context),
        policy: &input.policy,
        observations: sorted_observations,
        grant: input.grant.as_ref(),
    };
    let bytes = encode_canonical_jcs(&preimage)?;
    Ok(sha256_hex(&bytes))
}

fn collection_str(state: CollectionState) -> &'static str {
    match state {
        CollectionState::Complete => "complete",
        CollectionState::Incomplete => "incomplete",
    }
}

pub(crate) fn compare_observations(left: &Observation, right: &Observation) -> Ordering {
    cmp_utf16(&left.identity, &right.identity)
        .then_with(|| cmp_utf16(&left.obligation, &right.obligation))
        .then_with(|| cmp_utf16(&left.producer, &right.producer))
        .then_with(|| left.attempt.cmp(&right.attempt))
        .then_with(|| left.tick.cmp(&right.tick))
        .then_with(|| cmp_utf16(&left.head, &right.head))
        .then_with(|| cmp_utf16(&left.integration, &right.integration))
        .then_with(|| {
            cmp_utf16(
                collection_str(left.collection),
                collection_str(right.collection),
            )
        })
        .then_with(|| cmp_utf16(&left.outcome, &right.outcome))
        .then_with(|| cmp_utf16(&left.repository, &right.repository))
        .then_with(|| left.pull_request.cmp(&right.pull_request))
        .then_with(|| cmp_utf16(&left.target, &right.target))
        .then_with(|| cmp_utf16(&left.base, &right.base))
        .then_with(|| left.occurrence_tick.cmp(&right.occurrence_tick))
}

fn build_error(input: &MergeInput, error_category: &str, reason: &str) -> EvaluationOutcome {
    EvaluationOutcome::Error(EvaluationError {
        schema: ERROR_SCHEMA.to_owned(),
        evaluator_semantics: EVALUATOR_SEMANTICS.to_owned(),
        result_kind: RESULT_KIND_ERROR.to_owned(),
        subject_id: (!input.subject.id.is_empty()).then(|| input.subject.id.clone()),
        policy_id: (!input.policy.id.is_empty()).then(|| input.policy.id.clone()),
        error_category: error_category.to_owned(),
        reason: reason.to_owned(),
    })
}

fn has_dependency_cycle(deps: &BTreeMap<String, Vec<String>>) -> bool {
    let mut nodes: BTreeSet<&str> = BTreeSet::new();
    for (from, targets) in deps {
        nodes.insert(from.as_str());
        for to in targets {
            nodes.insert(to.as_str());
        }
    }

    let mut state: BTreeMap<&str, VisitState> = BTreeMap::new();
    for node in nodes {
        if !state.contains_key(node) && dfs_cycle(node, deps, &mut state) {
            return true;
        }
    }
    false
}

fn dfs_cycle<'a>(
    node: &'a str,
    deps: &'a BTreeMap<String, Vec<String>>,
    state: &mut BTreeMap<&'a str, VisitState>,
) -> bool {
    state.insert(node, VisitState::Visiting);
    if let Some(neighbors) = deps.get(node) {
        for next in neighbors {
            match state.get(next.as_str()) {
                Some(VisitState::Visiting) => return true,
                Some(VisitState::Visited) => {}
                None => {
                    if dfs_cycle(next.as_str(), deps, state) {
                        return true;
                    }
                }
            }
        }
    }
    state.insert(node, VisitState::Visited);
    false
}

fn max_dependency_depth(deps: &BTreeMap<String, Vec<String>>) -> Option<usize> {
    fn dfs<'a>(
        node: &'a str,
        deps: &'a BTreeMap<String, Vec<String>>,
        memo: &mut BTreeMap<&'a str, usize>,
    ) -> Option<usize> {
        if let Some(&depth) = memo.get(node) {
            return Some(depth);
        }
        let mut deepest = 0usize;
        if let Some(children) = deps.get(node) {
            for child in children {
                let child_depth = dfs(child.as_str(), deps, memo)?;
                let candidate = child_depth.checked_add(1)?;
                if candidate > deepest {
                    deepest = candidate;
                }
            }
        }
        memo.insert(node, deepest);
        Some(deepest)
    }

    let mut memo = BTreeMap::new();
    let mut overall = 0usize;
    for node in deps.keys() {
        let depth = dfs(node.as_str(), deps, &mut memo)?;
        if depth > overall {
            overall = depth;
        }
    }
    Some(overall)
}

fn validate_policy(
    policy: &Policy,
) -> Result<(ObligationRegistry, Vec<String>), (&'static str, &'static str)> {
    if policy.required.len() > MAX_OBLIGATIONS
        || policy.dependencies.len() > MAX_OBLIGATIONS
        || policy.nonwaivable.len() > MAX_OBLIGATIONS
    {
        return Err((
            "resource-limit-exceeded",
            "policy.obligations_limit_exceeded",
        ));
    }

    if policy.semantics != EVALUATOR_SEMANTICS && policy.semantics != "baseline" {
        return Err(("unsupported-semantics", "policy.unsupported_semantics"));
    }

    let registry = ObligationRegistry::from_policy_specs(policy.obligation_specs.as_ref())
        .map_err(|err| match err {
            RegistryError::LimitExceeded { .. } => (
                "resource-limit-exceeded",
                "policy.obligations_limit_exceeded",
            ),
            RegistryError::InvalidSpec { .. } => {
                ("invalid-policy", "policy.invalid_obligation_spec")
            }
        })?;

    let mut required = BTreeSet::new();
    for id in &policy.required {
        if !registry.contains(id) {
            return Err(("unsupported-semantics", "policy.unsupported_obligation"));
        }
        required.insert(id.clone());
    }

    for (from, targets) in &policy.dependencies {
        if !registry.contains(from) {
            return Err(("invalid-policy", "policy.unknown_dependency"));
        }
        for to in targets {
            if !registry.contains(to) {
                return Err(("invalid-policy", "policy.unknown_dependency"));
            }
        }
    }

    for id in &policy.nonwaivable {
        if !registry.contains(id) {
            return Err(("invalid-policy", "policy.unknown_nonwaivable"));
        }
    }

    if has_dependency_cycle(&policy.dependencies) {
        return Err(("invalid-policy", "policy.dependency_cycle"));
    }

    let Some(depth) = max_dependency_depth(&policy.dependencies) else {
        return Err((
            "resource-limit-exceeded",
            "policy.dependency_depth_exceeded",
        ));
    };
    if depth > MAX_DEPENDENCY_DEPTH {
        return Err((
            "resource-limit-exceeded",
            "policy.dependency_depth_exceeded",
        ));
    }

    let mut worklist: Vec<String> = required.iter().cloned().collect();
    while let Some(current) = worklist.pop() {
        if let Some(prereqs) = policy.dependencies.get(&current) {
            for prereq in prereqs {
                if required.insert(prereq.clone()) {
                    worklist.push(prereq.clone());
                }
            }
        }
    }

    if required.len() > MAX_OBLIGATIONS {
        return Err((
            "resource-limit-exceeded",
            "policy.obligations_limit_exceeded",
        ));
    }

    let mut ordered: Vec<String> = required.into_iter().collect();
    ordered.sort_by(|left, right| cmp_utf16(left, right));
    Ok((registry, ordered))
}

fn detect_duplicate_identities(
    observations: &[Observation],
) -> Result<(), (&'static str, &'static str)> {
    let mut seen: BTreeMap<&str, &Observation> = BTreeMap::new();
    for obs in observations {
        if let Some(previous) = seen.insert(obs.identity.as_str(), obs)
            && previous != obs
        {
            return Err(("duplicate-identity", "evidence.duplicate_identity"));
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

fn producer_trusted(obligation_id: &str, producer: &str, context: &EvaluationContext) -> bool {
    context
        .trusted_producers
        .get(obligation_id)
        .is_some_and(|allowed| allowed.iter().any(|item| item == producer))
}

fn is_fresh(tick: i64, context: &EvaluationContext) -> bool {
    tick >= context.window_start_tick && tick <= context.window_end_tick
}

fn is_applicable(
    obligation_id: &str,
    obs: &Observation,
    subject: &Subject,
    context: &EvaluationContext,
) -> bool {
    obs.obligation == obligation_id
        && subject_matches(obs, subject)
        && producer_trusted(obligation_id, &obs.producer, context)
        && is_fresh(obs.tick, context)
}

fn evaluate_obligation(
    obligation_id: &str,
    registry: &ObligationRegistry,
    input: &MergeInput,
) -> ObligationOutcome {
    // Retain every applicable observation (including incomplete collections and
    // unrecognized outcomes) before computing `max_attempt` so a newer incomplete
    // or unrecognized attempt supersedes an older complete attempt.
    let applicable: Vec<(&Observation, Option<OutcomePolarity>)> = input
        .observations
        .iter()
        .filter(|obs| is_applicable(obligation_id, obs, &input.subject, &input.context))
        .map(|obs| (obs, registry.classify(obligation_id, &obs.outcome)))
        .collect();

    let Some(max_attempt) = applicable.iter().map(|(obs, _)| obs.attempt).max() else {
        return ObligationOutcome {
            id: obligation_id.to_owned(),
            state: ObligationState::Unknown,
            reason: "evidence.missing".to_owned(),
            evidence: Vec::new(),
        };
    };

    let mut evidence_set = BTreeSet::new();
    let mut has_positive = false;
    let mut has_adverse = false;
    let mut has_unrecognized = false;
    let mut has_incomplete = false;
    for (obs, polarity) in applicable {
        if obs.attempt == max_attempt {
            if obs.collection == CollectionState::Incomplete {
                has_incomplete = true;
                continue;
            }
            match polarity {
                Some(OutcomePolarity::Positive) => {
                    evidence_set.insert(obs.identity.clone());
                    has_positive = true;
                }
                Some(OutcomePolarity::Adverse) => {
                    evidence_set.insert(obs.identity.clone());
                    has_adverse = true;
                }
                None => {
                    has_unrecognized = true;
                }
            }
        }
    }

    let (state, reason) = if has_incomplete {
        evidence_set.clear();
        (ObligationState::Unknown, "evidence.missing")
    } else {
        match (has_positive, has_adverse, has_unrecognized) {
            (true, true, _) => (ObligationState::Unknown, "evidence.contradiction"),
            (true, false, false) => (ObligationState::Met, "evidence.satisfied"),
            (false, true, false) => (ObligationState::Failed, "evidence.adverse"),
            _ => {
                evidence_set.clear();
                (ObligationState::Unknown, "evidence.missing")
            }
        }
    };

    let mut evidence: Vec<String> = evidence_set.into_iter().collect();
    evidence.sort_by(|left, right| cmp_utf16(left, right));

    ObligationOutcome {
        id: obligation_id.to_owned(),
        state,
        reason: reason.to_owned(),
        evidence,
    }
}

fn evaluate_exception(
    input: &MergeInput,
    obligations: &[ObligationOutcome],
) -> Option<AppliedException> {
    if !input.policy.exception_allowed {
        return None;
    }
    let grant = input.grant.as_ref()?;
    if input
        .policy
        .nonwaivable
        .iter()
        .any(|id| id == &grant.obligation)
    {
        return None;
    }
    let issuer_trusted = input
        .context
        .trusted_grant_issuers
        .iter()
        .any(|issuer| issuer == &grant.issuer);
    let within_interval = input.context.evaluation_tick >= grant.first_tick
        && input.context.evaluation_tick <= grant.last_tick;

    if !issuer_trusted
        || grant.policy != input.policy.id
        || grant.subject != input.subject.id
        || !within_interval
    {
        return None;
    }

    let target = obligations.iter().find(|ob| ob.id == grant.obligation)?;
    if !matches!(
        target.state,
        ObligationState::Failed | ObligationState::Unknown
    ) {
        return None;
    }

    Some(AppliedException {
        grant_issuer: grant.issuer.clone(),
        obligation: grant.obligation.clone(),
        original_state: target.state,
        reason: grant.reason.clone(),
        remediation: grant.remediation.clone(),
        validity_interval: ValidityInterval {
            first_tick: grant.first_tick,
            last_tick: grant.last_tick,
        },
    })
}

/// Evaluate a v1 merge input bundle deterministically without I/O, clocks, or ambient state.
///
/// Enforces all typed structural, domain, temporal (`window_start_tick <= window_end_tick <= evaluation_tick`),
/// IEEE-754 safe-integer, and resource-limit invariants internally via
/// [`crate::validate_merge_input_structure`], returning [`EvaluationOutcome::Error`] with
/// non-empty `subject_id` and `policy_id` preserved (`""` maps to `None`).
///
/// Untrusted raw UTF-8 JSON bytes MUST first enter through [`crate::parse_and_validate_input`]
/// or [`crate::parse_wire_merge_input`] so wire-only lexical hazards (`MAX_INPUT_BYTES`,
/// invalid UTF-8, duplicate object keys, float tokens such as `1.0` or `1e2`, and
/// `$serde_json::private::Number` pseudo-maps) are rejected before typed deserialization.
pub fn evaluate(input: &MergeInput) -> EvaluationOutcome {
    if input.schema != INPUT_SCHEMA {
        return build_error(input, "unsupported-schema", "input.unsupported_schema");
    }

    if input.observations.len() > MAX_OBSERVATIONS {
        return build_error(
            input,
            "resource-limit-exceeded",
            "evidence.observations_limit_exceeded",
        );
    }

    let (registry, required) = match validate_policy(&input.policy) {
        Ok(validated) => validated,
        Err((category, reason)) => return build_error(input, category, reason),
    };

    if let Err((category, reason)) = detect_duplicate_identities(&input.observations) {
        return build_error(input, category, reason);
    }

    if let Err(err) = validate_merge_input_structure(input) {
        let eval_err = err.to_evaluation_error();
        return build_error(input, &eval_err.error_category, &eval_err.reason);
    }

    let Ok(policy_bytes) = encode_canonical_jcs(&input.policy) else {
        return build_error(input, "invalid-input", "policy.canonical_encode_failed");
    };
    let policy_digest = sha256_hex(&policy_bytes);

    let mut sorted_observations: Vec<&Observation> = input.observations.iter().collect();
    sorted_observations.sort_by(|left, right| compare_observations(left, right));
    let manifest = EvidenceManifest {
        observations: sorted_observations,
    };
    let Ok(manifest_bytes) = encode_canonical_jcs(&manifest) else {
        return build_error(input, "invalid-input", "evidence.canonical_encode_failed");
    };
    let evidence_manifest_digest = sha256_hex(&manifest_bytes);

    let Ok(evaluation_input_digest) = compute_merge_evaluation_input_digest(input) else {
        return build_error(input, "invalid-input", "input.canonical_encode_failed");
    };

    let obligations: Vec<ObligationOutcome> = required
        .iter()
        .map(|id| evaluate_obligation(id, &registry, input))
        .collect();

    let ordinary_eligibility = !obligations.is_empty()
        && obligations
            .iter()
            .all(|ob| matches!(ob.state, ObligationState::Met | ObligationState::Na));
    let exception = evaluate_exception(input, &obligations);
    let effective_eligibility = !obligations.is_empty()
        && obligations.iter().all(|ob| {
            matches!(ob.state, ObligationState::Met | ObligationState::Na)
                || exception.as_ref().is_some_and(|ex| ex.obligation == ob.id)
        });

    EvaluationOutcome::Receipt(MergeReceipt {
        schema: RECEIPT_SCHEMA.to_owned(),
        profile: MERGE_PROFILE.to_owned(),
        evaluator_semantics: EVALUATOR_SEMANTICS.to_owned(),
        result_kind: RESULT_KIND_RECEIPT.to_owned(),
        subject_id: input.subject.id.clone(),
        policy_id: input.policy.id.clone(),
        policy_digest,
        evidence_manifest_digest,
        evaluation_input_digest,
        ordinary_eligibility,
        effective_eligibility,
        obligations,
        exception,
    })
}
