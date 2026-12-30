//! Offline synthetic boundary controls for `docs/rfc/causal-evidence/README.md`.
//!
//! This module models single-key causal projection, structural graph validation,
//! admission-manifest tip reconciliation, engineering limit checks, and scoped-maxima
//! witness extraction without network, Git, filesystem, or wall-clock access.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum EventKind {
    Objection,
    Approval,
    ReasonedDismissal,
    Withdrawal,
    Comment,
}

impl EventKind {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SourceEvent {
    pub id: &'static str,
    pub producer: &'static str,
    pub kind: EventKind,
    pub parents: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ProjectedEvent {
    pub id: &'static str,
    pub producer: &'static str,
    pub kind: EventKind,
    pub parents: BTreeSet<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScopeKind {
    Review,
    Challenge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CoverageStatus {
    Complete,
    Partial,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AdmissionManifest {
    pub subject: &'static str,
    pub covered_tips: BTreeSet<&'static str>,
    pub coverage: CoverageStatus,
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

pub(super) const REFERENCE_LIMITS: EngineeringLimits = EngineeringLimits {
    input_bytes: 8 * 1024 * 1024,
    json_nesting: 32,
    graphs: 1_024,
    events: 4_096,
    edges: 16_384,
    output_bytes: 16 * 1024 * 1024,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct InputMetrics {
    pub input_bytes: u64,
    pub json_nesting: usize,
    pub graphs: usize,
    pub events: usize,
    pub edges: usize,
    pub output_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum KernelError {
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
    PartialCoverage {
        subject: &'static str,
    },
    MissingSelectedTip {
        tip: &'static str,
    },
    DuplicateEventId {
        id: &'static str,
    },
    DuplicateParent {
        id: &'static str,
        parent: &'static str,
    },
    SelfReference {
        id: &'static str,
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
    NonDecisionEventInProjection {
        id: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AdverseWitness {
    pub candidates: BTreeSet<&'static str>,
    pub clean: BTreeSet<&'static str>,
    pub contested: BTreeSet<&'static str>,
    pub unseen: BTreeSet<&'static str>,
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
}

fn build_validated_graph(
    events: &[SourceEvent],
    reject_redundant: bool,
) -> Result<ValidatedGraph<'_>, KernelError> {
    let mut by_id: BTreeMap<&'static str, &SourceEvent> = BTreeMap::new();
    for event in events {
        if by_id.insert(event.id, event).is_some() {
            return Err(KernelError::DuplicateEventId { id: event.id });
        }
    }

    let mut indegree: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut children: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    for &id in by_id.keys() {
        indegree.insert(id, 0);
        children.insert(id, Vec::new());
    }

    for (&id, event) in &by_id {
        let mut seen_parents: BTreeSet<&'static str> = BTreeSet::new();
        for &parent in &event.parents {
            if parent == id {
                return Err(KernelError::SelfReference { id });
            }
            if !seen_parents.insert(parent) {
                return Err(KernelError::DuplicateParent { id, parent });
            }
            if !by_id.contains_key(parent) {
                return Err(KernelError::DanglingParent { id, parent });
            }
            if let Some(child_list) = children.get_mut(parent) {
                child_list.push(id);
            }
            if let Some(deg) = indegree.get_mut(id) {
                *deg = deg.saturating_add(1);
            }
        }
    }

    let mut queue: VecDeque<&'static str> = indegree
        .iter()
        .filter_map(|(&id, &deg)| (deg == 0).then_some(id))
        .collect();
    let mut topo_order: Vec<&'static str> = Vec::with_capacity(by_id.len());
    while let Some(node) = queue.pop_front() {
        topo_order.push(node);
        if let Some(child_list) = children.get(node) {
            for &child in child_list {
                if let Some(deg) = indegree.get_mut(child) {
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

    if reject_redundant {
        for (&id, event) in &by_id {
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
    expected_tips: &BTreeSet<&'static str>,
) -> Result<(), KernelError> {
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

fn evaluate_review_scope(
    graph: &ValidatedGraph<'_>,
    active_maximal: BTreeSet<&'static str>,
    positive_active: &BTreeSet<&'static str>,
    adverse_events: &BTreeSet<&'static str>,
) -> EvaluationReport {
    let mut adverse_witnesses: BTreeMap<&'static str, AdverseWitness> = BTreeMap::new();
    let mut unresolved_adverse: BTreeSet<&'static str> = BTreeSet::new();

    for &adv_id in adverse_events {
        let candidates: BTreeSet<&'static str> = positive_active
            .iter()
            .copied()
            .filter(|&pos_id| graph.before(adv_id, pos_id))
            .collect();
        let clean: BTreeSet<&'static str> = candidates
            .iter()
            .copied()
            .filter(|&pos_id| {
                !graph.by_id.iter().any(|(&r_id, r)| {
                    r.kind == EventKind::Withdrawal && graph.concurrent(r_id, pos_id)
                })
            })
            .collect();
        let contested: BTreeSet<&'static str> = candidates.difference(&clean).copied().collect();
        let unseen: BTreeSet<&'static str> = positive_active
            .iter()
            .copied()
            .filter(|&pos_id| graph.concurrent(adv_id, pos_id))
            .collect();
        if candidates.is_empty() {
            unresolved_adverse.insert(adv_id);
        }
        adverse_witnesses.insert(
            adv_id,
            AdverseWitness {
                candidates,
                clean,
                contested,
                unseen,
            },
        );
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
        let eligible: BTreeSet<&'static str> = positive_active
            .iter()
            .copied()
            .filter(|&pos_id| {
                graph.by_id.get(pos_id).is_some_and(|pos| {
                    pos.producer == adv.producer
                        || (pos.kind == EventKind::ReasonedDismissal
                            && dismissal_grants.contains(pos.producer))
                })
            })
            .collect();
        let candidates: BTreeSet<&'static str> = eligible
            .iter()
            .copied()
            .filter(|&pos_id| graph.before(adv_id, pos_id))
            .collect();
        let clean: BTreeSet<&'static str> = candidates
            .iter()
            .copied()
            .filter(|&pos_id| {
                let Some(pos) = graph.by_id.get(pos_id) else {
                    return false;
                };
                !graph.by_id.iter().any(|(&r_id, r)| {
                    r.producer == pos.producer
                        && r.kind.is_contestation()
                        && graph.concurrent(r_id, pos_id)
                })
            })
            .collect();
        let contested: BTreeSet<&'static str> = candidates.difference(&clean).copied().collect();
        let unseen: BTreeSet<&'static str> = eligible
            .iter()
            .copied()
            .filter(|&pos_id| graph.concurrent(adv_id, pos_id))
            .collect();

        if clean.is_empty() {
            unresolved_adverse.insert(adv_id);
            if !candidates.is_empty() || !unseen.is_empty() {
                has_conflict = true;
            } else {
                has_fail = true;
            }
        }

        adverse_witnesses.insert(
            adv_id,
            AdverseWitness {
                candidates,
                clean,
                contested,
                unseen,
            },
        );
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
    for event in events {
        if !event.kind.is_decision() {
            return Err(KernelError::NonDecisionEventInProjection { id: event.id });
        }
    }
    let graph = build_validated_graph(events, true)?;

    let active_maximal: BTreeSet<&'static str> = graph
        .by_id
        .iter()
        .filter_map(|(&id, ev)| {
            let superseded = graph.by_id.iter().any(|(&other_id, other)| {
                other.producer == ev.producer && graph.before(id, other_id)
            });
            (!superseded).then_some(id)
        })
        .collect();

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
    expected_tips: &BTreeSet<&'static str>,
    events: &[SourceEvent],
    scope: ScopeKind,
    dismissal_grants: &BTreeSet<&'static str>,
) -> Result<EvaluationReport, KernelError> {
    validate_admission_manifest(manifest, expected_tips)?;
    evaluate_single_key(events, scope, dismissal_grants)
}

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
