//! Offline synthetic boundary controls for `docs/rfc/causal-evidence/README.md`.
//!
//! This file is explicitly split into two layers to mirror the kernel/profile
//! separation in `docs/rfc/causal-evidence/README.md`:
//!
//! 1. **Kernel boundary primitives** (Stage 1 synthetic limit checks, Stage 2
//!    admission-manifest reconciliation with subject and canonical projection
//!    digest binding, Stage 3 deterministic structural graph validation and
//!    transitive-reduction projection, reachability, scoped maxima, and
//!    RFC Listing 1 adverse-witness extraction).
//! 2. **Illustrative single-key caller profile harness** (`EventKind`,
//!    `ScopeKind::{Review, Challenge}`, `Disposition`, `dismissal_grants`, and
//!    the single-key evaluators). These profile types and conflict rules are
//!    illustrative offline conventions for exercising the kernel primitives in
//!    `tests/causal_kernel_boundary.rs` — they are NOT ratified kernel-level
//!    vocabulary or `flyingrobots/axio#136` wire schema.
//!
//! All controls run synchronously in memory with zero network, Git, filesystem,
//! or wall-clock access.

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

// ============================================================================
// Layer 1: Kernel boundary primitives
// ============================================================================

/// Symbolic event record supplied to the offline boundary controls.
///
/// In the illustrative harness below, `kind` plays the role of the caller
/// profile's opaque fact kind (`docs/rfc/causal-evidence/README.md`, Table 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SourceEvent {
    pub id: &'static str,
    pub producer: &'static str,
    pub kind: EventKind,
    pub parents: Vec<&'static str>,
}

/// Transitive-reduced projected record emitted by [`project_transitive_reduction`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ProjectedEvent {
    pub id: &'static str,
    pub producer: &'static str,
    pub kind: EventKind,
    pub parents: BTreeSet<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CoverageStatus {
    Complete,
    Partial,
}

/// Symbolic Stage 2 admission manifest binding subject, covered tips, coverage
/// status, and the canonical projection digest of the supplied event set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AdmissionManifest {
    pub subject: &'static str,
    pub covered_tips: BTreeSet<&'static str>,
    pub coverage: CoverageStatus,
    pub projection_digest: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct EngineeringLimits {
    pub input_bytes: u64,
    pub json_nesting: usize,
    pub graphs: usize,
    pub events: usize,
    pub edges: usize,
    pub output_bytes: u64,
}

/// Approved initial offline engineering limit defaults (ratified 2026-12-30;
/// benchmarked in `flyingrobots/axio#135`).
pub(super) const REFERENCE_LIMITS: EngineeringLimits = EngineeringLimits {
    input_bytes: 8 * 1024 * 1024,
    json_nesting: 32,
    graphs: 1_024,
    events: 4_096,
    edges: 16_384,
    output_bytes: 16 * 1024 * 1024,
};

/// Synthetic Stage 1 metrics checked against [`EngineeringLimits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct InputMetrics {
    pub input_bytes: u64,
    pub json_nesting: usize,
    pub graphs: usize,
    pub events: usize,
    pub edges: usize,
    pub output_bytes: u64,
}

/// Deterministic typed errors ordered by `(stage, stable_code, typed_key, id)`
/// in unsigned UTF-8 byte order (`docs/rfc/causal-evidence/README.md`, Stage 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum KernelError {
    // Stage 1: admission limits
    InputBytesExceeded {
        limit: u64,
        observed: u64,
    },
    JsonNestingExceeded {
        limit: usize,
        observed: usize,
    },
    GraphCountExceeded {
        limit: usize,
        observed: usize,
    },
    EventCountExceeded {
        limit: usize,
        observed: usize,
    },
    EdgeCountExceeded {
        limit: usize,
        observed: usize,
    },
    OutputBytesExceeded {
        limit: u64,
        observed: u64,
    },
    // Stage 2: admission manifest reconciliation
    SubjectMismatch {
        expected: &'static str,
        observed: &'static str,
    },
    PartialCoverage {
        subject: &'static str,
    },
    MissingSelectedTip {
        tip: &'static str,
    },
    ProjectionDigestMismatch {
        expected: String,
        observed: String,
    },
    // Stage 3: structural graph validation (canonical fixed precedence)
    DuplicateEventId {
        id: &'static str,
    },
    SelfReference {
        id: &'static str,
    },
    DuplicateParent {
        id: &'static str,
        parent: &'static str,
    },
    DanglingParent {
        id: &'static str,
        parent: &'static str,
    },
    CycleDetected,
    RedundantTransitiveEdge {
        id: &'static str,
        redundant_parent: &'static str,
    },
    // Stage 4: profile membership validation
    NonDecisionEventInProjection {
        id: &'static str,
    },
}

/// Kernel adverse-witness sets defined in RFC Listing 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AdverseWitness {
    pub candidates: BTreeSet<&'static str>,
    pub clean: BTreeSet<&'static str>,
    pub contested: BTreeSet<&'static str>,
    pub unseen: BTreeSet<&'static str>,
}

struct ValidatedGraph<'a> {
    by_id: BTreeMap<&'static str, &'a SourceEvent>,
    ancestors: BTreeMap<&'static str, BTreeSet<&'static str>>,
}

impl ValidatedGraph<'_> {
    fn before(&self, earlier: &'static str, later: &'static str) -> bool {
        self.ancestors
            .get(later)
            .is_some_and(|set| set.contains(earlier))
    }

    fn concurrent(&self, left: &'static str, right: &'static str) -> bool {
        left != right && !self.before(left, right) && !self.before(right, left)
    }

    /// Computes `active(S) = {p in S | no q in S satisfies p < q}` for events
    /// grouped by a caller-supplied scope partition (here, same producer).
    fn active_maxima_by_producer(&self) -> BTreeSet<&'static str> {
        self.by_id
            .iter()
            .filter_map(|(&id, ev)| {
                let superseded = self.by_id.iter().any(|(&other_id, other)| {
                    other.producer == ev.producer && self.before(id, other_id)
                });
                (!superseded).then_some(id)
            })
            .collect()
    }

    /// Extracts the four RFC Listing 1 adverse-witness sets for `adverse_id`
    /// using caller-supplied `is_eligible` and `is_contested` predicates.
    fn compute_adverse_witness<FE, FC>(
        &self,
        adverse_id: &'static str,
        positive_active: &BTreeSet<&'static str>,
        is_eligible: FE,
        is_contested: FC,
    ) -> AdverseWitness
    where
        FE: Fn(&'static str, &'static str) -> bool,
        FC: Fn(&'static str) -> bool,
    {
        let eligible: BTreeSet<&'static str> = positive_active
            .iter()
            .copied()
            .filter(|&pos_id| is_eligible(adverse_id, pos_id))
            .collect();
        let candidates: BTreeSet<&'static str> = eligible
            .iter()
            .copied()
            .filter(|&pos_id| self.before(adverse_id, pos_id))
            .collect();
        let clean: BTreeSet<&'static str> = candidates
            .iter()
            .copied()
            .filter(|&pos_id| !is_contested(pos_id))
            .collect();
        let contested: BTreeSet<&'static str> = candidates.difference(&clean).copied().collect();
        let unseen: BTreeSet<&'static str> = eligible
            .iter()
            .copied()
            .filter(|&pos_id| self.concurrent(adverse_id, pos_id))
            .collect();
        AdverseWitness {
            candidates,
            clean,
            contested,
            unseen,
        }
    }
}

fn update_len_prefixed(hasher: &mut Sha256, bytes: &[u8]) {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    hasher.update(len.to_le_bytes());
    hasher.update(bytes);
}

/// Computes a deterministic, permutation-invariant symbolic SHA-256 projection
/// digest over `events` sorted by `(id, producer, kind, sorted_parents)` in
/// unsigned UTF-8 byte order.
pub(super) fn canonical_projection_digest(events: &[SourceEvent]) -> String {
    let mut normalized: Vec<(&'static str, &'static str, u8, Vec<&'static str>)> = events
        .iter()
        .map(|event| {
            let mut sorted_parents = event.parents.clone();
            sorted_parents.sort_unstable();
            (event.id, event.producer, event.kind.tag(), sorted_parents)
        })
        .collect();
    normalized.sort_unstable();

    let mut hasher = Sha256::new();
    hasher.update(b"axio.evidence.causal.control.projection/1\0");
    let count = u64::try_from(normalized.len()).unwrap_or(u64::MAX);
    hasher.update(count.to_le_bytes());
    for (id, producer, kind_tag, parents) in normalized {
        update_len_prefixed(&mut hasher, id.as_bytes());
        update_len_prefixed(&mut hasher, producer.as_bytes());
        hasher.update([kind_tag]);
        let parent_count = u64::try_from(parents.len()).unwrap_or(u64::MAX);
        hasher.update(parent_count.to_le_bytes());
        for parent in parents {
            update_len_prefixed(&mut hasher, parent.as_bytes());
        }
    }
    hex::encode(hasher.finalize())
}

fn index_unique_events(
    events: &[SourceEvent],
) -> Result<BTreeMap<&'static str, &SourceEvent>, KernelError> {
    let mut seen_ids: BTreeSet<&'static str> = BTreeSet::new();
    let mut duplicate_ids: BTreeSet<&'static str> = BTreeSet::new();
    for event in events {
        if !seen_ids.insert(event.id) {
            duplicate_ids.insert(event.id);
        }
    }
    if let Some(&id) = duplicate_ids.first() {
        return Err(KernelError::DuplicateEventId { id });
    }
    Ok(events.iter().map(|event| (event.id, event)).collect())
}

struct AdjacencyIndex {
    indegree: BTreeMap<&'static str, usize>,
    children: BTreeMap<&'static str, BTreeSet<&'static str>>,
}

fn validate_edges_canonically(
    by_id: &BTreeMap<&'static str, &SourceEvent>,
) -> Result<AdjacencyIndex, KernelError> {
    // Fixed Stage 3 precedence in unsigned UTF-8 byte order:
    // SelfReference -> DuplicateParent -> DanglingParent.
    for (&id, event) in by_id {
        if event.parents.contains(&id) {
            return Err(KernelError::SelfReference { id });
        }
    }
    for (&id, event) in by_id {
        let mut seen_parents: BTreeSet<&'static str> = BTreeSet::new();
        let mut duplicate_parents: BTreeSet<&'static str> = BTreeSet::new();
        for &parent in &event.parents {
            if !seen_parents.insert(parent) {
                duplicate_parents.insert(parent);
            }
        }
        if let Some(&parent) = duplicate_parents.first() {
            return Err(KernelError::DuplicateParent { id, parent });
        }
    }
    for (&id, event) in by_id {
        let mut dangling_parents: BTreeSet<&'static str> = BTreeSet::new();
        for &parent in &event.parents {
            if !by_id.contains_key(parent) {
                dangling_parents.insert(parent);
            }
        }
        if let Some(&parent) = dangling_parents.first() {
            return Err(KernelError::DanglingParent { id, parent });
        }
    }

    let mut indegree: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut children: BTreeMap<&'static str, BTreeSet<&'static str>> = BTreeMap::new();
    for &id in by_id.keys() {
        indegree.insert(id, 0);
        children.insert(id, BTreeSet::new());
    }
    for (&id, event) in by_id {
        for &parent in &event.parents {
            if let Some(child_set) = children.get_mut(parent) {
                child_set.insert(id);
            }
            if let Some(deg) = indegree.get_mut(id) {
                *deg = deg.saturating_add(1);
            }
        }
    }
    Ok(AdjacencyIndex { indegree, children })
}

fn compute_topological_ancestors(
    by_id: &BTreeMap<&'static str, &SourceEvent>,
    mut adjacency: AdjacencyIndex,
) -> Result<BTreeMap<&'static str, BTreeSet<&'static str>>, KernelError> {
    let mut queue: VecDeque<&'static str> = adjacency
        .indegree
        .iter()
        .filter_map(|(&id, &deg)| (deg == 0).then_some(id))
        .collect();
    let mut topo_order: Vec<&'static str> = Vec::with_capacity(by_id.len());
    while let Some(node) = queue.pop_front() {
        topo_order.push(node);
        if let Some(child_set) = adjacency.children.get(node) {
            for &child in child_set {
                if let Some(deg) = adjacency.indegree.get_mut(child) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        queue.push_back(child);
                    }
                }
            }
        }
    }

    if topo_order.len() != by_id.len() {
        return Err(KernelError::CycleDetected);
    }

    let mut ancestors: BTreeMap<&'static str, BTreeSet<&'static str>> = BTreeMap::new();
    for &id in &topo_order {
        let mut acc: BTreeSet<&'static str> = BTreeSet::new();
        if let Some(event) = by_id.get(id) {
            for &parent in &event.parents {
                acc.insert(parent);
                if let Some(parent_anc) = ancestors.get(parent) {
                    acc.extend(parent_anc.iter().copied());
                }
            }
        }
        ancestors.insert(id, acc);
    }
    Ok(ancestors)
}

fn reject_redundant_transitive_edges(
    by_id: &BTreeMap<&'static str, &SourceEvent>,
    ancestors: &BTreeMap<&'static str, BTreeSet<&'static str>>,
) -> Result<(), KernelError> {
    for (&id, event) in by_id {
        let mut sorted_parents: Vec<&'static str> = event.parents.clone();
        sorted_parents.sort_unstable();
        for &candidate in &sorted_parents {
            let shadowed = sorted_parents.iter().any(|&other| {
                other != candidate
                    && ancestors
                        .get(other)
                        .is_some_and(|anc| anc.contains(candidate))
            });
            if shadowed {
                return Err(KernelError::RedundantTransitiveEdge {
                    id,
                    redundant_parent: candidate,
                });
            }
        }
    }
    Ok(())
}

fn build_validated_graph(
    events: &[SourceEvent],
    reject_redundant: bool,
) -> Result<ValidatedGraph<'_>, KernelError> {
    let by_id = index_unique_events(events)?;
    let adjacency = validate_edges_canonically(&by_id)?;
    let ancestors = compute_topological_ancestors(&by_id, adjacency)?;
    if reject_redundant {
        reject_redundant_transitive_edges(&by_id, &ancestors)?;
    }
    Ok(ValidatedGraph { by_id, ancestors })
}

pub(super) fn validate_limits(
    metrics: InputMetrics,
    limits: EngineeringLimits,
) -> Result<(), KernelError> {
    if metrics.input_bytes > limits.input_bytes {
        return Err(KernelError::InputBytesExceeded {
            limit: limits.input_bytes,
            observed: metrics.input_bytes,
        });
    }
    if metrics.json_nesting > limits.json_nesting {
        return Err(KernelError::JsonNestingExceeded {
            limit: limits.json_nesting,
            observed: metrics.json_nesting,
        });
    }
    if metrics.graphs > limits.graphs {
        return Err(KernelError::GraphCountExceeded {
            limit: limits.graphs,
            observed: metrics.graphs,
        });
    }
    if metrics.events > limits.events {
        return Err(KernelError::EventCountExceeded {
            limit: limits.events,
            observed: metrics.events,
        });
    }
    if metrics.edges > limits.edges {
        return Err(KernelError::EdgeCountExceeded {
            limit: limits.edges,
            observed: metrics.edges,
        });
    }
    if metrics.output_bytes > limits.output_bytes {
        return Err(KernelError::OutputBytesExceeded {
            limit: limits.output_bytes,
            observed: metrics.output_bytes,
        });
    }
    Ok(())
}

pub(super) fn validate_admission_manifest(
    manifest: &AdmissionManifest,
    expected_subject: &'static str,
    expected_tips: &BTreeSet<&'static str>,
    events: &[SourceEvent],
) -> Result<(), KernelError> {
    if manifest.subject != expected_subject {
        return Err(KernelError::SubjectMismatch {
            expected: expected_subject,
            observed: manifest.subject,
        });
    }
    if manifest.coverage != CoverageStatus::Complete {
        return Err(KernelError::PartialCoverage {
            subject: manifest.subject,
        });
    }
    for &tip in expected_tips {
        if !manifest.covered_tips.contains(tip) {
            return Err(KernelError::MissingSelectedTip { tip });
        }
    }
    let observed_digest = canonical_projection_digest(events);
    if manifest.projection_digest != observed_digest {
        return Err(KernelError::ProjectionDigestMismatch {
            expected: manifest.projection_digest.clone(),
            observed: observed_digest,
        });
    }
    Ok(())
}

pub(super) fn validate_graph_structure(events: &[SourceEvent]) -> Result<(), KernelError> {
    let _ = build_validated_graph(events, true)?;
    Ok(())
}

pub(super) fn project_transitive_reduction(
    source: &[SourceEvent],
) -> Result<Vec<ProjectedEvent>, KernelError> {
    let validated = build_validated_graph(source, false)?;
    let retained: BTreeSet<&'static str> = validated
        .by_id
        .iter()
        .filter_map(|(&id, ev)| ev.kind.is_decision().then_some(id))
        .collect();

    let mut projected = Vec::with_capacity(retained.len());
    for &id in &retained {
        let Some(event) = validated.by_id.get(id) else {
            continue;
        };
        let retained_ancestors: BTreeSet<&'static str> = validated
            .ancestors
            .get(id)
            .into_iter()
            .flatten()
            .copied()
            .filter(|anc| retained.contains(anc))
            .collect();
        let immediate_parents: BTreeSet<&'static str> = retained_ancestors
            .iter()
            .copied()
            .filter(|&x| {
                !retained_ancestors
                    .iter()
                    .any(|&z| z != x && validated.before(x, z))
            })
            .collect();
        projected.push(ProjectedEvent {
            id: event.id,
            producer: event.producer,
            kind: event.kind,
            parents: immediate_parents,
        });
    }
    Ok(projected)
}

/// Bounded exhaustive check over `0..domain_size` verifying no scalar assignment
/// satisfies `a < b` while `c` equals both `a` and `b` (the general algebraic
/// proof appears in `docs/rfc/causal-evidence/README.md`, "Alternatives and rollout").
pub(super) fn exists_scalar_embedding_for_two_plus_one(domain_size: u8) -> bool {
    for a in 0..domain_size {
        for b in 0..domain_size {
            for c in 0..domain_size {
                if a < b && a == c && b == c {
                    return true;
                }
            }
        }
    }
    false
}

// ============================================================================
// Layer 2: Illustrative single-key caller profile harness (non-normative)
// ============================================================================
//
// The types and scope evaluators below model an illustrative single-key caller
// profile used solely to exercise the kernel primitives in offline tests.
// They are NOT ratified kernel vocabulary or `flyingrobots/axio#136` wire
// contracts.
//
// Illustrative profile rules:
// - Decision kinds: `Objection` (adverse), `Approval` (positive),
//   `ReasonedDismissal` (positive), `Withdrawal` (retraction / neutralizer).
//   `Comment` is a non-decision event rejected at Stage 4 if unprojected.
// - Active set: per-producer maximal events (`active_maxima_by_producer`).
// - `ScopeKind::Review` (single-reviewer illustrative scope):
//   * Any positive active event is eligible to resolve an objection `a`.
//   * A candidate `p` is contested if any `Withdrawal` is concurrent with `p`.
//   * `a` stays in `unresolved_adverse` iff `clean(a)` is empty.
//   * Disposition is `Conflict` if (`!unresolved_adverse && !positive_active`
//     is false and both are non-empty), if `active_maximal` has > 1 distinct
//     `EventKind`, or if any `Withdrawal` is concurrent with a `positive_active`
//     event; else `Fail` if `!unresolved_adverse.is_empty()`; else `Met` if
//     `!positive_active.is_empty()`; else `Neutral` (e.g., `aP aN0`).
// - `ScopeKind::Challenge` (multi-participant illustrative scope):
//   * Positive active `p` is eligible for objection `a` iff `p.producer ==
//     a.producer` or (`p.kind == ReasonedDismissal` and `dismissal_grants`
//     contains `p.producer`).
//   * A candidate `p` is contested if any same-producer `Withdrawal` or
//     `Objection` is concurrent with `p`.
//   * `a` stays in `unresolved_adverse` iff `clean(a)` is empty; an unresolved
//     objection yields `Conflict` if `candidates(a)` or `unseen(a)` is
//     non-empty, otherwise `Fail`.
//   * Disposition is `Conflict` if any unresolved objection conflicts, else
//     `Fail` if any unresolved objection fails, else `Met` (including
//     objection-free challenge histories such as `aN`).

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum EventKind {
    Objection,
    Approval,
    ReasonedDismissal,
    Withdrawal,
    Comment,
}

impl EventKind {
    const fn tag(self) -> u8 {
        match self {
            Self::Objection => 0,
            Self::Approval => 1,
            Self::ReasonedDismissal => 2,
            Self::Withdrawal => 3,
            Self::Comment => 4,
        }
    }

    const fn is_decision(self) -> bool {
        !matches!(self, Self::Comment)
    }

    const fn is_positive(self) -> bool {
        matches!(self, Self::Approval | Self::ReasonedDismissal)
    }

    const fn is_contestation(self) -> bool {
        matches!(self, Self::Withdrawal | Self::Objection)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScopeKind {
    Review,
    Challenge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Disposition {
    Met,
    Fail,
    Conflict,
    Neutral,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EvaluationReport {
    pub disposition: Disposition,
    pub active_maximal: BTreeSet<&'static str>,
    pub unresolved_adverse: BTreeSet<&'static str>,
    pub adverse_witnesses: BTreeMap<&'static str, AdverseWitness>,
}

fn evaluate_review_scope(
    graph: &ValidatedGraph<'_>,
    active_maximal: BTreeSet<&'static str>,
    positive_active: &BTreeSet<&'static str>,
    adverse_events: &BTreeSet<&'static str>,
) -> EvaluationReport {
    let mut adverse_witnesses: BTreeMap<&'static str, AdverseWitness> = BTreeMap::new();
    let mut unresolved_adverse: BTreeSet<&'static str> = BTreeSet::new();

    for &adv_id in adverse_events {
        let witness = graph.compute_adverse_witness(
            adv_id,
            positive_active,
            |_, _| true,
            |pos_id| {
                graph.by_id.iter().any(|(&r_id, r)| {
                    r.kind == EventKind::Withdrawal && graph.concurrent(r_id, pos_id)
                })
            },
        );
        if witness.clean.is_empty() {
            unresolved_adverse.insert(adv_id);
        }
        adverse_witnesses.insert(adv_id, witness);
    }

    let maximal_kinds: BTreeSet<EventKind> = active_maximal
        .iter()
        .filter_map(|id| graph.by_id.get(id).map(|ev| ev.kind))
        .collect();
    let concurrent_withdrawal = positive_active.iter().any(|&pos_id| {
        graph
            .by_id
            .iter()
            .any(|(&n_id, n)| n.kind == EventKind::Withdrawal && graph.concurrent(n_id, pos_id))
    });

    let disposition = if (!unresolved_adverse.is_empty() && !positive_active.is_empty())
        || maximal_kinds.len() > 1
        || concurrent_withdrawal
    {
        Disposition::Conflict
    } else if !unresolved_adverse.is_empty() {
        Disposition::Fail
    } else if !positive_active.is_empty() {
        Disposition::Met
    } else {
        Disposition::Neutral
    };

    EvaluationReport {
        disposition,
        active_maximal,
        unresolved_adverse,
        adverse_witnesses,
    }
}

fn evaluate_challenge_scope(
    graph: &ValidatedGraph<'_>,
    active_maximal: BTreeSet<&'static str>,
    positive_active: &BTreeSet<&'static str>,
    adverse_events: &BTreeSet<&'static str>,
    dismissal_grants: &BTreeSet<&'static str>,
) -> EvaluationReport {
    let mut adverse_witnesses: BTreeMap<&'static str, AdverseWitness> = BTreeMap::new();
    let mut unresolved_adverse: BTreeSet<&'static str> = BTreeSet::new();
    let mut has_conflict = false;
    let mut has_fail = false;

    for &adv_id in adverse_events {
        let Some(adv) = graph.by_id.get(adv_id) else {
            continue;
        };
        let witness = graph.compute_adverse_witness(
            adv_id,
            positive_active,
            |_, pos_id| {
                graph.by_id.get(pos_id).is_some_and(|pos| {
                    pos.producer == adv.producer
                        || (pos.kind == EventKind::ReasonedDismissal
                            && dismissal_grants.contains(pos.producer))
                })
            },
            |pos_id| {
                let Some(pos) = graph.by_id.get(pos_id) else {
                    return false;
                };
                graph.by_id.iter().any(|(&r_id, r)| {
                    r.producer == pos.producer
                        && r.kind.is_contestation()
                        && graph.concurrent(r_id, pos_id)
                })
            },
        );

        if witness.clean.is_empty() {
            unresolved_adverse.insert(adv_id);
            if !witness.candidates.is_empty() || !witness.unseen.is_empty() {
                has_conflict = true;
            } else {
                has_fail = true;
            }
        }

        adverse_witnesses.insert(adv_id, witness);
    }

    let disposition = if has_conflict {
        Disposition::Conflict
    } else if has_fail {
        Disposition::Fail
    } else {
        Disposition::Met
    };

    EvaluationReport {
        disposition,
        active_maximal,
        unresolved_adverse,
        adverse_witnesses,
    }
}

pub(super) fn evaluate_single_key(
    events: &[SourceEvent],
    scope: ScopeKind,
    dismissal_grants: &BTreeSet<&'static str>,
) -> Result<EvaluationReport, KernelError> {
    // Stage 3 structural validation MUST precede Stage 4 profile membership.
    let graph = build_validated_graph(events, true)?;

    // Stage 4 profile membership check in canonical unsigned UTF-8 ID order.
    for (&id, event) in &graph.by_id {
        if !event.kind.is_decision() {
            return Err(KernelError::NonDecisionEventInProjection { id });
        }
    }

    let active_maximal = graph.active_maxima_by_producer();
    let positive_active: BTreeSet<&'static str> = active_maximal
        .iter()
        .copied()
        .filter(|id| graph.by_id.get(id).is_some_and(|ev| ev.kind.is_positive()))
        .collect();
    let adverse_events: BTreeSet<&'static str> = graph
        .by_id
        .iter()
        .filter_map(|(&id, ev)| (ev.kind == EventKind::Objection).then_some(id))
        .collect();

    Ok(match scope {
        ScopeKind::Review => {
            evaluate_review_scope(&graph, active_maximal, &positive_active, &adverse_events)
        }
        ScopeKind::Challenge => evaluate_challenge_scope(
            &graph,
            active_maximal,
            &positive_active,
            &adverse_events,
            dismissal_grants,
        ),
    })
}

pub(super) fn evaluate_with_manifest(
    manifest: &AdmissionManifest,
    expected_subject: &'static str,
    expected_tips: &BTreeSet<&'static str>,
    events: &[SourceEvent],
    scope: ScopeKind,
    dismissal_grants: &BTreeSet<&'static str>,
) -> Result<EvaluationReport, KernelError> {
    validate_admission_manifest(manifest, expected_subject, expected_tips, events)?;
    evaluate_single_key(events, scope, dismissal_grants)
}
