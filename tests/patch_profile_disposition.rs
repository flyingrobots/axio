//! Offline profile semantics, disposition table, aggregation precedence, and ratification controls
//! for `flyingrobots/axio#136` (`A02` — Ratify the patch profile and disposition table).
//!
//! Covers the three acceptance criteria from `flyingrobots/axio#136`:
//! 1. Golden path: exact outcomes for withdrawn clearance, grant changes, disposition-kind
//!    isolation (`bD0 -> bP1`), and concurrent rescue (`CX1`–`CX3`, `Attack D`, merged diamonds).
//! 2. Edge and failure control: mixed `Adverse` and `Unknown / evidence.contradiction` precedence
//!    within and across keys (`Review`, `Challenges`, and six-obligation composition), including
//!    failed reruns on contested vs clean challenges, missing required inventory vs unmet quorum,
//!    and Round 7 `F-1`–`F-5` edge seams.
//! 3. Regression: all 24 single-key `examples.py` histories across 946 serialization permutations,
//!    reconciliation of every transferred Gate G3 numbered family (`1`–`10`) and non-numbered
//!    control in the ratified RFC and ADR, index routing, and byte-for-byte freeze of
//!    `crates/axio-core/src/eval.rs` and `crates/axio-core/src/release.rs`.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const EXPECTED_EVAL_RS_SHA256: &str =
    "004f5ab65e3939116202cad387e1adaa5a54d3d11d6c87ecc77efe06cb7a6948";
const EXPECTED_RELEASE_RS_SHA256: &str =
    "f58ec6997108a245ca906205f7d3d8e9c209566094481ef8f8d05671352fba36";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Polarity {
    Positive,
    Adverse,
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReviewEventKind {
    Approved,
    ChangesRequested,
    Withdrawn,
    Comment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChallengeEventKind {
    BlockingContested,
    Accepted,
    DismissedWithReason { has_reason: bool },
    Withdrawn,
    Response,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ReviewEvent {
    id: &'static str,
    producer: &'static str,
    kind: ReviewEventKind,
    parents: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ChallengeEvent {
    id: &'static str,
    producer: &'static str,
    kind: ChallengeEventKind,
    parents: Vec<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RerunOutcome {
    Passed,
    Failed,
    Missing,
    Contradiction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrincipalState {
    Positive,
    Adverse,
    Neutral,
    Contradiction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Met,
    FailedAdverse,
    UnknownContradiction,
    UnknownMissing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ProfileError {
    InvalidPolicy(&'static str),
    NonDispositionEvent(&'static str),
    ForeignPrincipalInReview(&'static str),
    MissingDismissalReason(&'static str),
    MalformedDag(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct KeyEvaluation {
    verdict: Verdict,
    diagnostics: BTreeSet<&'static str>,
}

#[derive(Debug, Clone)]
struct ReviewPolicy {
    author_and_aliases: BTreeSet<&'static str>,
    eligible: BTreeSet<&'static str>,
    mandatory: BTreeSet<&'static str>,
    quorum: usize,
}

#[derive(Debug, Clone)]
struct ChallengePolicy {
    required_ids: BTreeSet<&'static str>,
    /// Per-challenge `dismissed_with_reason` grants: `challenge_id -> set of principals`.
    grants_by_challenge: BTreeMap<&'static str, BTreeSet<&'static str>>,
}

fn set(items: &[&'static str]) -> BTreeSet<&'static str> {
    items.iter().copied().collect()
}

fn rev(
    id: &'static str,
    producer: &'static str,
    kind: ReviewEventKind,
    parents: &[&'static str],
) -> ReviewEvent {
    ReviewEvent {
        id,
        producer,
        kind,
        parents: parents.to_vec(),
    }
}

fn ch(
    id: &'static str,
    producer: &'static str,
    kind: ChallengeEventKind,
    parents: &[&'static str],
) -> ChallengeEvent {
    ChallengeEvent {
        id,
        producer,
        kind,
        parents: parents.to_vec(),
    }
}

fn map_review_polarity(kind: ReviewEventKind) -> Result<Polarity, ProfileError> {
    match kind {
        ReviewEventKind::Approved => Ok(Polarity::Positive),
        ReviewEventKind::ChangesRequested => Ok(Polarity::Adverse),
        ReviewEventKind::Withdrawn => Ok(Polarity::Neutral),
        ReviewEventKind::Comment => Err(ProfileError::NonDispositionEvent("review.comment")),
    }
}

fn map_challenge_polarity(kind: ChallengeEventKind) -> Result<Polarity, ProfileError> {
    match kind {
        ChallengeEventKind::BlockingContested => Ok(Polarity::Adverse),
        ChallengeEventKind::Accepted
        | ChallengeEventKind::DismissedWithReason { has_reason: true } => Ok(Polarity::Positive),
        ChallengeEventKind::DismissedWithReason { has_reason: false } => {
            Err(ProfileError::MissingDismissalReason("empty_reason"))
        }
        ChallengeEventKind::Withdrawn => Ok(Polarity::Neutral),
        ChallengeEventKind::Response => {
            Err(ProfileError::NonDispositionEvent("challenge.response"))
        }
    }
}

/// Validates a finite acyclic DAG with unique IDs and closed parent links, returning
/// strict ancestor sets per event ID.
fn build_ancestors(
    nodes: &[(&'static str, &[&'static str])],
) -> Result<BTreeMap<&'static str, BTreeSet<&'static str>>, ProfileError> {
    let mut parents_map: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    for &(id, parents) in nodes {
        if parents_map.contains_key(id) {
            return Err(ProfileError::MalformedDag("duplicate_event_id"));
        }
        let mut seen = BTreeSet::new();
        for &p in parents {
            if p == id {
                return Err(ProfileError::MalformedDag("self_loop"));
            }
            if !seen.insert(p) {
                return Err(ProfileError::MalformedDag("duplicate_parent"));
            }
        }
        parents_map.insert(id, parents.to_vec());
    }
    for parents in parents_map.values() {
        for &p in parents {
            if !parents_map.contains_key(p) {
                return Err(ProfileError::MalformedDag("dangling_parent"));
            }
        }
    }

    // Iterative Kahn topological sort to reject cycles without recursion.
    let mut indegree: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut children: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    for (&id, parents) in &parents_map {
        indegree.insert(id, parents.len());
        children.entry(id).or_default();
        for &p in parents {
            children.entry(p).or_default().push(id);
        }
    }
    let mut queue: Vec<&'static str> = indegree
        .iter()
        .filter_map(|(&id, &deg)| (deg == 0).then_some(id))
        .collect();
    let mut topo = Vec::with_capacity(parents_map.len());
    while let Some(u) = queue.pop() {
        topo.push(u);
        if let Some(nexts) = children.get(u) {
            for &v in nexts {
                if let Some(deg) = indegree.get_mut(v) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        queue.push(v);
                    }
                }
            }
        }
    }
    if topo.len() != parents_map.len() {
        return Err(ProfileError::MalformedDag("cycle"));
    }

    let mut ancestors: BTreeMap<&'static str, BTreeSet<&'static str>> = BTreeMap::new();
    for u in topo {
        let mut set_u = BTreeSet::new();
        if let Some(ps) = parents_map.get(u) {
            for &p in ps {
                set_u.insert(p);
                if let Some(anc_p) = ancestors.get(p) {
                    set_u.extend(anc_p.iter().copied());
                }
            }
        }
        ancestors.insert(u, set_u);
    }
    Ok(ancestors)
}

fn is_before(
    ancestors: &BTreeMap<&'static str, BTreeSet<&'static str>>,
    a: &'static str,
    b: &'static str,
) -> bool {
    ancestors.get(b).is_some_and(|anc| anc.contains(a))
}

fn is_concurrent(
    ancestors: &BTreeMap<&'static str, BTreeSet<&'static str>>,
    a: &'static str,
    b: &'static str,
) -> bool {
    a != b && !is_before(ancestors, a, b) && !is_before(ancestors, b, a)
}

fn evaluate_review_principal(
    principal: &'static str,
    events: &[ReviewEvent],
) -> Result<PrincipalState, ProfileError> {
    let mut pols: BTreeMap<&'static str, Polarity> = BTreeMap::new();
    let mut nodes: Vec<(&'static str, &[&'static str])> = Vec::with_capacity(events.len());
    for ev in events {
        if ev.producer != principal {
            return Err(ProfileError::ForeignPrincipalInReview(ev.id));
        }
        let pol = map_review_polarity(ev.kind)?;
        pols.insert(ev.id, pol);
        nodes.push((ev.id, ev.parents.as_slice()));
    }
    let ancestors = build_ancestors(&nodes)?;

    let maximal: BTreeSet<&'static str> = events
        .iter()
        .filter(|e| {
            !events
                .iter()
                .any(|other| is_before(&ancestors, e.id, other.id))
        })
        .map(|e| e.id)
        .collect();
    let u_pos: BTreeSet<&'static str> = maximal
        .iter()
        .copied()
        .filter(|id| pols.get(id) == Some(&Polarity::Positive))
        .collect();
    let u_adv: BTreeSet<&'static str> = events
        .iter()
        .filter(|e| pols.get(e.id) == Some(&Polarity::Adverse))
        .filter(|a| !u_pos.iter().any(|&p| is_before(&ancestors, a.id, p)))
        .map(|a| a.id)
        .collect();

    let maximal_polarities: BTreeSet<Polarity> = maximal
        .iter()
        .filter_map(|id| pols.get(id).copied())
        .collect();
    let neutral_concurrent_with_active_pos = events
        .iter()
        .filter(|e| pols.get(e.id) == Some(&Polarity::Neutral))
        .any(|n| u_pos.iter().any(|&p| is_concurrent(&ancestors, n.id, p)));

    if (!u_adv.is_empty() && !u_pos.is_empty())
        || maximal_polarities.len() > 1
        || neutral_concurrent_with_active_pos
    {
        return Ok(PrincipalState::Contradiction);
    }
    if !u_adv.is_empty() {
        Ok(PrincipalState::Adverse)
    } else if !u_pos.is_empty() {
        Ok(PrincipalState::Positive)
    } else {
        Ok(PrincipalState::Neutral)
    }
}

fn aggregate_review(
    policy: &ReviewPolicy,
    graphs: &BTreeMap<&'static str, Vec<ReviewEvent>>,
) -> Result<KeyEvaluation, ProfileError> {
    if policy.quorum < 1 || policy.quorum > policy.eligible.len() {
        return Err(ProfileError::InvalidPolicy("invalid_quorum_bounds"));
    }
    if !policy.mandatory.is_subset(&policy.eligible) {
        return Err(ProfileError::InvalidPolicy("mandatory_not_in_eligible"));
    }
    if !policy.author_and_aliases.is_disjoint(&policy.eligible) {
        return Err(ProfileError::InvalidPolicy("author_in_eligible"));
    }

    let mut any_adverse = false;
    let mut any_contradiction = false;
    let mut positive_count = 0usize;
    let mut mandatory_all_positive = true;
    let mut diagnostics = BTreeSet::new();

    for &principal in &policy.eligible {
        let empty = Vec::new();
        let events = graphs.get(principal).unwrap_or(&empty);
        let state = evaluate_review_principal(principal, events)?;
        match state {
            PrincipalState::Adverse => {
                any_adverse = true;
                diagnostics.insert("principal.adverse");
            }
            PrincipalState::Contradiction => {
                any_contradiction = true;
                diagnostics.insert("principal.contradiction");
            }
            PrincipalState::Positive => {
                positive_count = positive_count.saturating_add(1);
            }
            PrincipalState::Neutral => {
                if policy.mandatory.contains(principal) {
                    mandatory_all_positive = false;
                    diagnostics.insert("mandatory.missing");
                }
            }
        }
        if policy.mandatory.contains(principal) && state != PrincipalState::Positive {
            mandatory_all_positive = false;
        }
    }

    let verdict = if any_adverse {
        Verdict::FailedAdverse
    } else if any_contradiction {
        Verdict::UnknownContradiction
    } else if positive_count < policy.quorum || !mandatory_all_positive {
        Verdict::UnknownMissing
    } else {
        Verdict::Met
    };

    Ok(KeyEvaluation {
        verdict,
        diagnostics,
    })
}

fn evaluate_challenge_key(
    events: &[ChallengeEvent],
    dismiss_grants: &BTreeSet<&'static str>,
    rerun: RerunOutcome,
) -> Result<KeyEvaluation, ProfileError> {
    let mut pols: BTreeMap<&'static str, Polarity> = BTreeMap::new();
    let mut nodes: Vec<(&'static str, &[&'static str])> = Vec::with_capacity(events.len());
    for ev in events {
        let pol = map_challenge_polarity(ev.kind)?;
        pols.insert(ev.id, pol);
        nodes.push((ev.id, ev.parents.as_slice()));
    }
    let ancestors = build_ancestors(&nodes)?;

    // Active Positive events scoped per producer: later event by same producer supersedes earlier.
    let active_pos: Vec<&ChallengeEvent> = events
        .iter()
        .filter(|e| pols.get(e.id) == Some(&Polarity::Positive))
        .filter(|p| {
            !events
                .iter()
                .any(|q| q.producer == p.producer && is_before(&ancestors, p.id, q.id))
        })
        .collect();

    let mut any_unresolved = false;
    let mut any_contradiction = false;
    let mut diagnostics = BTreeSet::new();

    for adv in events
        .iter()
        .filter(|e| pols.get(e.id) == Some(&Polarity::Adverse))
    {
        let eligible_pos: Vec<&ChallengeEvent> = active_pos
            .iter()
            .copied()
            .filter(|p| {
                p.producer == adv.producer
                    || (matches!(
                        p.kind,
                        ChallengeEventKind::DismissedWithReason { has_reason: true }
                    ) && dismiss_grants.contains(p.producer))
            })
            .collect();

        let candidates: Vec<&ChallengeEvent> = eligible_pos
            .iter()
            .copied()
            .filter(|p| is_before(&ancestors, adv.id, p.id))
            .collect();

        let has_clean = candidates.iter().any(|p| {
            !events.iter().any(|r| {
                r.producer == p.producer
                    && matches!(pols.get(r.id), Some(Polarity::Neutral | Polarity::Adverse))
                    && is_concurrent(&ancestors, r.id, p.id)
            })
        });

        if has_clean {
            continue;
        }
        any_unresolved = true;
        let has_contested = !candidates.is_empty();
        let has_unseen_eligible = eligible_pos
            .iter()
            .any(|p| is_concurrent(&ancestors, adv.id, p.id));
        if has_contested || has_unseen_eligible {
            any_contradiction = true;
            diagnostics.insert("challenge.contradiction");
        } else {
            diagnostics.insert("challenge.uncleared_adverse");
        }
    }

    match rerun {
        RerunOutcome::Failed => {
            diagnostics.insert("rerun.failed");
        }
        RerunOutcome::Missing => {
            diagnostics.insert("rerun.missing");
        }
        RerunOutcome::Contradiction => {
            diagnostics.insert("rerun.contradiction");
        }
        RerunOutcome::Passed => {}
    }

    // Intra-challenge precedence (Round 7 F-5): resolve objections BEFORE consulting rerun.
    let verdict = if any_unresolved {
        if any_contradiction {
            Verdict::UnknownContradiction
        } else {
            Verdict::FailedAdverse
        }
    } else {
        match rerun {
            RerunOutcome::Passed => Verdict::Met,
            RerunOutcome::Failed => Verdict::FailedAdverse,
            RerunOutcome::Missing => Verdict::UnknownMissing,
            RerunOutcome::Contradiction => Verdict::UnknownContradiction,
        }
    };

    Ok(KeyEvaluation {
        verdict,
        diagnostics,
    })
}

fn aggregate_challenges(
    policy: &ChallengePolicy,
    supplied: &BTreeMap<&'static str, (Vec<ChallengeEvent>, RerunOutcome)>,
) -> Result<KeyEvaluation, ProfileError> {
    let mut keys: BTreeSet<&'static str> = policy.required_ids.clone();
    keys.extend(supplied.keys().copied());

    let mut any_failed = false;
    let mut any_contradiction = false;
    let mut any_missing = false;
    let mut diagnostics = BTreeSet::new();

    for key in keys {
        let grants = policy
            .grants_by_challenge
            .get(key)
            .cloned()
            .unwrap_or_default();
        let Some((events, rerun)) = supplied.get(key) else {
            any_missing = true;
            diagnostics.insert("challenge.required_missing");
            continue;
        };
        let eval = evaluate_challenge_key(events, &grants, *rerun)?;
        diagnostics.extend(eval.diagnostics);
        match eval.verdict {
            Verdict::FailedAdverse => any_failed = true,
            Verdict::UnknownContradiction => any_contradiction = true,
            Verdict::UnknownMissing => any_missing = true,
            Verdict::Met => {}
        }
    }

    let verdict = if any_failed {
        Verdict::FailedAdverse
    } else if any_contradiction {
        Verdict::UnknownContradiction
    } else if any_missing {
        Verdict::UnknownMissing
    } else {
        Verdict::Met
    };

    Ok(KeyEvaluation {
        verdict,
        diagnostics,
    })
}

fn compose_six_obligations(obligations: [Verdict; 6]) -> (Verdict, bool) {
    let verdict = if obligations.contains(&Verdict::FailedAdverse) {
        Verdict::FailedAdverse
    } else if obligations.contains(&Verdict::UnknownContradiction) {
        Verdict::UnknownContradiction
    } else if obligations.contains(&Verdict::UnknownMissing) {
        Verdict::UnknownMissing
    } else {
        Verdict::Met
    };
    // Strictly advisory: even 6 Met never authorizes installation, merge, or release.
    let authorizes_install = false;
    (verdict, authorizes_install)
}

fn sha256_hex(path: &str) -> String {
    let bytes = fs::read(path).expect("baseline file must exist");
    hex::encode(Sha256::digest(&bytes))
}

#[test]
fn disposition_table_maps_polarities_and_rejects_commentary_and_reasonless_dismissal() {
    // Oracle: docs/rfc/causal-evidence/patch-acceptance.md (Disposition table).
    assert_eq!(
        map_review_polarity(ReviewEventKind::Approved),
        Ok(Polarity::Positive)
    );
    assert_eq!(
        map_review_polarity(ReviewEventKind::ChangesRequested),
        Ok(Polarity::Adverse)
    );
    assert_eq!(
        map_review_polarity(ReviewEventKind::Withdrawn),
        Ok(Polarity::Neutral)
    );
    assert_eq!(
        map_review_polarity(ReviewEventKind::Comment),
        Err(ProfileError::NonDispositionEvent("review.comment"))
    );

    assert_eq!(
        map_challenge_polarity(ChallengeEventKind::BlockingContested),
        Ok(Polarity::Adverse)
    );
    assert_eq!(
        map_challenge_polarity(ChallengeEventKind::Accepted),
        Ok(Polarity::Positive)
    );
    assert_eq!(
        map_challenge_polarity(ChallengeEventKind::DismissedWithReason { has_reason: true }),
        Ok(Polarity::Positive)
    );
    assert_eq!(
        map_challenge_polarity(ChallengeEventKind::DismissedWithReason { has_reason: false }),
        Err(ProfileError::MissingDismissalReason("empty_reason"))
    );
    assert_eq!(
        map_challenge_polarity(ChallengeEventKind::Withdrawn),
        Ok(Polarity::Neutral)
    );
    assert_eq!(
        map_challenge_polarity(ChallengeEventKind::Response),
        Err(ProfileError::NonDispositionEvent("challenge.response"))
    );
}

#[test]
fn withdrawn_clearance_restores_objection_unless_another_clean_clearance_survives() {
    // Oracle: Desk RFC 0020 Family 5 (1E) & Family 8 (sticky-Adverse / linear restoration).
    let grants = set(&["bob", "dave"]);

    // 1E: alice Adv -> bob[dismiss] -> bob withdrawn => Failed / evidence.adverse.
    let withdrawn_1e = vec![
        ch("e0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch(
            "e1",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["e0"],
        ),
        ch("e2", "bob", ChallengeEventKind::Withdrawn, &["e1"]),
    ];
    let res_1e = evaluate_challenge_key(&withdrawn_1e, &grants, RerunOutcome::Passed).unwrap();
    assert_eq!(res_1e.verdict, Verdict::FailedAdverse);

    // Multi-dismisser survival: dave's clean clearance survives bob's withdrawal => Met.
    let multi_dismisser = vec![
        ch("e0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch(
            "e1",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["e0"],
        ),
        ch(
            "e2",
            "dave",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["e0"],
        ),
        ch("e3", "bob", ChallengeEventKind::Withdrawn, &["e1"]),
    ];
    let res_multi =
        evaluate_challenge_key(&multi_dismisser, &grants, RerunOutcome::Passed).unwrap();
    assert_eq!(res_multi.verdict, Verdict::Met);

    // Linear Review restoration (Adv -> Pos -> Neutral) and sticky Adverse (Adv -> Neutral).
    let linear_restore = vec![
        rev("r0", "alice", ReviewEventKind::ChangesRequested, &[]),
        rev("r1", "alice", ReviewEventKind::Approved, &["r0"]),
        rev("r2", "alice", ReviewEventKind::Withdrawn, &["r1"]),
    ];
    assert_eq!(
        evaluate_review_principal("alice", &linear_restore),
        Ok(PrincipalState::Adverse)
    );

    let sticky_adv = vec![
        rev("r0", "alice", ReviewEventKind::ChangesRequested, &[]),
        rev("r1", "alice", ReviewEventKind::Withdrawn, &["r0"]),
    ];
    assert_eq!(
        evaluate_review_principal("alice", &sticky_adv),
        Ok(PrincipalState::Adverse)
    );

    // Standalone Positive -> Neutral on Review yields non-blocking Neutral abstention.
    let standalone_withdraw = vec![
        rev("r0", "alice", ReviewEventKind::Approved, &[]),
        rev("r1", "alice", ReviewEventKind::Withdrawn, &["r0"]),
    ];
    assert_eq!(
        evaluate_review_principal("alice", &standalone_withdraw),
        Ok(PrincipalState::Neutral)
    );

    // Withdrawn-only Challenge with zero Adverse events and passing rerun yields Met.
    let withdrawn_only = vec![ch("e0", "alice", ChallengeEventKind::Withdrawn, &[])];
    let res_wo = evaluate_challenge_key(&withdrawn_only, &grants, RerunOutcome::Passed).unwrap();
    assert_eq!(res_wo.verdict, Verdict::Met);
}

#[test]
fn grant_changes_and_disposition_kind_isolation_control_cross_principal_clearance() {
    // Oracle: flyingrobots/axio#136 Acceptance 1, Desk RFC 0020 Family 7, Round 7 F-1 (M1/M9).
    let history = vec![
        ch("a0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch(
            "b0",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["a0"],
        ),
    ];

    // Before grant: bob lacks grant => Failed / evidence.adverse.
    let no_grants = set(&[]);
    assert_eq!(
        evaluate_challenge_key(&history, &no_grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::FailedAdverse
    );

    // After grant added: bob holds grant => Met / evidence.satisfied.
    let bob_grant = set(&["bob"]);
    assert_eq!(
        evaluate_challenge_key(&history, &bob_grant, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::Met
    );

    // Grant revoked on reevaluation: returns to Failed / evidence.adverse without mutating history.
    assert_eq!(
        evaluate_challenge_key(&history, &no_grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::FailedAdverse
    );

    // Per-challenge grant isolation: bob's grant on ch-1 never authorizes dismissing ch-2.
    let policy = ChallengePolicy {
        required_ids: set(&["ch-1", "ch-2"]),
        grants_by_challenge: BTreeMap::from([("ch-1", set(&["bob"]))]),
    };
    let supplied = BTreeMap::from([
        ("ch-1", (history.clone(), RerunOutcome::Passed)),
        ("ch-2", (history, RerunOutcome::Passed)),
    ]);
    assert_eq!(
        aggregate_challenges(&policy, &supplied).unwrap().verdict,
        Verdict::FailedAdverse
    );

    // Ordinary `accepted` by grant-holder bob clears ONLY bob's own objection, never alice's.
    let grant_holder_self_accept = vec![
        ch("a0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch("b0", "bob", ChallengeEventKind::Accepted, &["a0"]),
    ];
    assert_eq!(
        evaluate_challenge_key(&grant_holder_self_accept, &bob_grant, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::FailedAdverse
    );

    // Round 7 F-1 (M1/M9): later ordinary `accepted` supersedes earlier `dismissed_with_reason`
    // by the same producer and CANNOT inherit cross-principal clearance (`aA bD0 bP1` => Failed).
    let supersession_loss = vec![
        ch("a0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch(
            "b0",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["a0"],
        ),
        ch("b1", "bob", ChallengeEventKind::Accepted, &["b0"]),
    ];
    assert_eq!(
        evaluate_challenge_key(&supersession_loss, &bob_grant, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::FailedAdverse
    );
}

#[test]
fn concurrent_g1_g3_g4_and_no_unprivileged_dos_hold() {
    // Oracle: docs/rfc/causal-evidence/patch-acceptance.md (Families 1, 3, 4).
    let grants = set(&["bob", "dave"]);

    // G1 asymmetric (2+1) unmerged concurrent Challenges objection => Contradiction.
    let g1 = vec![
        ch("e0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch(
            "e1",
            "alice",
            ChallengeEventKind::BlockingContested,
            &["e0"],
        ),
        ch(
            "e2",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["e1"],
        ),
        ch(
            "e3",
            "carol",
            ChallengeEventKind::BlockingContested,
            &["e0"],
        ),
    ];
    assert_eq!(
        evaluate_challenge_key(&g1, &grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::UnknownContradiction
    );

    // G3 merged-diamond liveness => Met with zero artificial deadlock.
    let g3 = vec![
        ch("e0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch(
            "e1",
            "alice",
            ChallengeEventKind::BlockingContested,
            &["e0"],
        ),
        ch(
            "e3",
            "carol",
            ChallengeEventKind::BlockingContested,
            &["e0"],
        ),
        ch(
            "e2",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["e1", "e3"],
        ),
    ];
    assert_eq!(
        evaluate_challenge_key(&g3, &grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::Met
    );

    // G4 unauthorized tail after carol's unseen Adverse alongside bob's dismissal => Contradiction,
    // while unauthorized eve concurrent with bob's valid dismissal => Met (no unprivileged DoS).
    let mut g4 = g1;
    g4.push(ch(
        "e4",
        "eve",
        ChallengeEventKind::DismissedWithReason { has_reason: true },
        &["e3"],
    ));
    assert_eq!(
        evaluate_challenge_key(&g4, &grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::UnknownContradiction
    );
    let no_dos = vec![
        ch("e0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch(
            "e1",
            "eve",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["e0"],
        ),
        ch(
            "e2",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["e0"],
        ),
    ];
    assert_eq!(
        evaluate_challenge_key(&no_dos, &grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::Met
    );
}

#[test]
fn concurrent_rescue_cx1_cx2_cx3_and_attack_d_hold() {
    // Oracle: docs/rfc/causal-evidence/patch-acceptance.md (Family 6: CX1–CX3, Attack D).
    let grants = set(&["bob", "dave"]);

    // CX1 contested before rescue, then rescued by bob[dismiss], then Attack D fresh dissent.
    let cx1_contested = vec![
        ch("e0", "eve", ChallengeEventKind::BlockingContested, &[]),
        ch("e1", "eve", ChallengeEventKind::Accepted, &["e0"]),
        ch("e2", "eve", ChallengeEventKind::Withdrawn, &["e0"]),
    ];
    assert_eq!(
        evaluate_challenge_key(&cx1_contested, &grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::UnknownContradiction
    );

    let mut cx1_rescued = cx1_contested;
    cx1_rescued.push(ch(
        "b0",
        "bob",
        ChallengeEventKind::DismissedWithReason { has_reason: true },
        &["e1", "e2"],
    ));
    assert_eq!(
        evaluate_challenge_key(&cx1_rescued, &grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::Met
    );

    let mut attack_d = cx1_rescued;
    attack_d.push(ch(
        "c0",
        "carol",
        ChallengeEventKind::BlockingContested,
        &["b0"],
    ));
    assert_eq!(
        evaluate_challenge_key(&attack_d, &grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::FailedAdverse
    );

    // CX2 ordinary-reviewer split rescued by bob[dismiss].
    let cx2_rescued = vec![
        ch("a0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch("a1", "alice", ChallengeEventKind::Accepted, &["a0"]),
        ch(
            "a2",
            "alice",
            ChallengeEventKind::BlockingContested,
            &["a0"],
        ),
        ch(
            "b0",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["a1", "a2"],
        ),
    ];
    assert_eq!(
        evaluate_challenge_key(&cx2_rescued, &grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::Met
    );

    // CX3 contested dismisser rescued by second dismisser dave.
    let cx3_contested = vec![
        ch("a0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch(
            "b0",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["a0"],
        ),
        ch(
            "b1",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["b0"],
        ),
        ch("b2", "bob", ChallengeEventKind::Withdrawn, &["b0"]),
    ];
    assert_eq!(
        evaluate_challenge_key(&cx3_contested, &grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::UnknownContradiction
    );
    let mut cx3_rescued = cx3_contested;
    cx3_rescued.push(ch(
        "d0",
        "dave",
        ChallengeEventKind::DismissedWithReason { has_reason: true },
        &["b1", "b2"],
    ));
    assert_eq!(
        evaluate_challenge_key(&cx3_rescued, &grants, RerunOutcome::Passed)
            .unwrap()
            .verdict,
        Verdict::Met
    );
}

#[test]
fn review_historical_neutral_and_adverse_neutral_forks_hold() {
    // Oracle: docs/rfc/causal-evidence/patch-acceptance.md (Interpretation F-2).
    // Withdrawal concurrent with an approval followed by a second concurrent approval stays
    // Contradiction even though all maximal events are Positive, then resolves once merged.
    let historical_neutral = vec![
        rev("n0", "alice", ReviewEventKind::Withdrawn, &[]),
        rev("p1", "alice", ReviewEventKind::Approved, &["n0"]),
        rev("p2", "alice", ReviewEventKind::Approved, &[]),
    ];
    assert_eq!(
        evaluate_review_principal("alice", &historical_neutral),
        Ok(PrincipalState::Contradiction)
    );
    let mut merged_neutral = historical_neutral;
    merged_neutral.push(rev("p3", "alice", ReviewEventKind::Approved, &["p1", "p2"]));
    assert_eq!(
        evaluate_review_principal("alice", &merged_neutral),
        Ok(PrincipalState::Positive)
    );

    // Conservative (Adverse, Neutral) incomparable maxima in Review => Contradiction (Round 7 F-2).
    let adv_neutral_fork = vec![
        rev("a0", "alice", ReviewEventKind::ChangesRequested, &[]),
        rev("n0", "alice", ReviewEventKind::Withdrawn, &[]),
    ];
    assert_eq!(
        evaluate_review_principal("alice", &adv_neutral_fork),
        Ok(PrincipalState::Contradiction)
    );
}

#[test]
fn intra_challenge_rerun_precedence_and_malformed_dag_refusals_hold() {
    // Oracle: docs/rfc/causal-evidence/patch-acceptance.md (Round 7 F-5 and DAG validation).
    let grants = set(&["bob"]);

    // Intra-challenge (Round 7 F-5): contested unresolved challenge + FAILED rerun stays
    // Unknown / evidence.contradiction while retaining the rerun.failed diagnostic.
    let contested = vec![
        ch("e0", "eve", ChallengeEventKind::BlockingContested, &[]),
        ch("e1", "eve", ChallengeEventKind::Accepted, &["e0"]),
        ch("e2", "eve", ChallengeEventKind::Withdrawn, &["e0"]),
    ];
    let contested_failed_rerun =
        evaluate_challenge_key(&contested, &grants, RerunOutcome::Failed).unwrap();
    assert_eq!(
        contested_failed_rerun.verdict,
        Verdict::UnknownContradiction
    );
    assert!(contested_failed_rerun.diagnostics.contains("rerun.failed"));
    assert!(
        contested_failed_rerun
            .diagnostics
            .contains("challenge.contradiction")
    );

    // Cleanly cleared challenge with FAILED, MISSING, or CONTRADICTORY rerun.
    let cleared = vec![
        ch("a0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch(
            "b0",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["a0"],
        ),
    ];
    assert_eq!(
        evaluate_challenge_key(&cleared, &grants, RerunOutcome::Failed)
            .unwrap()
            .verdict,
        Verdict::FailedAdverse
    );
    assert_eq!(
        evaluate_challenge_key(&cleared, &grants, RerunOutcome::Missing)
            .unwrap()
            .verdict,
        Verdict::UnknownMissing
    );
    let rerun_conflict =
        evaluate_challenge_key(&cleared, &grants, RerunOutcome::Contradiction).unwrap();
    assert_eq!(rerun_conflict.verdict, Verdict::UnknownContradiction);
    assert!(rerun_conflict.diagnostics.contains("rerun.contradiction"));

    // Malformed DAG inputs fail deterministically before evaluation.
    let self_loop = vec![ch(
        "e0",
        "alice",
        ChallengeEventKind::BlockingContested,
        &["e0"],
    )];
    assert_eq!(
        evaluate_challenge_key(&self_loop, &grants, RerunOutcome::Passed),
        Err(ProfileError::MalformedDag("self_loop"))
    );
    let cycle = vec![
        ch(
            "e0",
            "alice",
            ChallengeEventKind::BlockingContested,
            &["e1"],
        ),
        ch("e1", "alice", ChallengeEventKind::Accepted, &["e0"]),
    ];
    assert_eq!(
        evaluate_challenge_key(&cycle, &grants, RerunOutcome::Passed),
        Err(ProfileError::MalformedDag("cycle"))
    );
    let dangling = vec![ch(
        "e0",
        "alice",
        ChallengeEventKind::BlockingContested,
        &["missing"],
    )];
    assert_eq!(
        evaluate_challenge_key(&dangling, &grants, RerunOutcome::Passed),
        Err(ProfileError::MalformedDag("dangling_parent"))
    );
    let dup_id = vec![
        ch("e0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch("e0", "alice", ChallengeEventKind::Accepted, &[]),
    ];
    assert_eq!(
        evaluate_challenge_key(&dup_id, &grants, RerunOutcome::Passed),
        Err(ProfileError::MalformedDag("duplicate_event_id"))
    );
}

#[test]
fn cross_challenge_aggregation_precedence_holds() {
    // Oracle: docs/rfc/causal-evidence/patch-acceptance.md (4-step Challenges ladder, Family 9).
    let contested = vec![
        ch("e0", "eve", ChallengeEventKind::BlockingContested, &[]),
        ch("e1", "eve", ChallengeEventKind::Accepted, &["e0"]),
        ch("e2", "eve", ChallengeEventKind::Withdrawn, &["e0"]),
    ];
    let cleared = vec![
        ch("a0", "alice", ChallengeEventKind::BlockingContested, &[]),
        ch(
            "b0",
            "bob",
            ChallengeEventKind::DismissedWithReason { has_reason: true },
            &["a0"],
        ),
    ];

    let policy = ChallengePolicy {
        required_ids: set(&["ch-1", "ch-2"]),
        grants_by_challenge: BTreeMap::from([("ch-1", set(&["bob"])), ("ch-2", set(&["bob"]))]),
    };
    let mixed = BTreeMap::from([
        ("ch-1", (contested.clone(), RerunOutcome::Failed)),
        ("ch-2", (cleared, RerunOutcome::Failed)),
    ]);
    let mixed_eval = aggregate_challenges(&policy, &mixed).unwrap();
    assert_eq!(mixed_eval.verdict, Verdict::FailedAdverse);
    assert!(mixed_eval.diagnostics.contains("challenge.contradiction"));
    assert!(mixed_eval.diagnostics.contains("rerun.failed"));

    // Contradiction outranks Missing across challenges.
    let contradiction_vs_missing = BTreeMap::from([("ch-1", (contested, RerunOutcome::Passed))]);
    let cm_eval = aggregate_challenges(&policy, &contradiction_vs_missing).unwrap();
    assert_eq!(cm_eval.verdict, Verdict::UnknownContradiction);
    assert!(cm_eval.diagnostics.contains("challenge.required_missing"));

    // Required challenge absent cannot pass by vacuity => Unknown / evidence.missing.
    let missing_required = aggregate_challenges(&policy, &BTreeMap::new()).unwrap();
    assert_eq!(missing_required.verdict, Verdict::UnknownMissing);

    // Empty required + empty admitted challenge set => Met.
    let empty_policy = ChallengePolicy {
        required_ids: set(&[]),
        grants_by_challenge: BTreeMap::new(),
    };
    assert_eq!(
        aggregate_challenges(&empty_policy, &BTreeMap::new())
            .unwrap()
            .verdict,
        Verdict::Met
    );
}

#[test]
fn review_quorum_aggregation_precedence_holds() {
    // Oracle: docs/rfc/causal-evidence/patch-acceptance.md (4-step Review ladder, Family 9).
    let policy = ReviewPolicy {
        author_and_aliases: set(&["author", "author-bot"]),
        eligible: set(&["alice", "bob", "carol"]),
        mandatory: set(&["alice"]),
        quorum: 2,
    };

    // 2-of-3 satisfied with 1 optional absent/Neutral reviewer => Met (never unanimity).
    let two_of_three = BTreeMap::from([
        (
            "alice",
            vec![rev("a0", "alice", ReviewEventKind::Approved, &[])],
        ),
        (
            "bob",
            vec![rev("b0", "bob", ReviewEventKind::Approved, &[])],
        ),
    ]);
    assert_eq!(
        aggregate_review(&policy, &two_of_three).unwrap().verdict,
        Verdict::Met
    );

    // 2-of-3 satisfied + 1 Contradiction reviewer => Unknown / evidence.contradiction.
    let mut with_contradiction = two_of_three;
    with_contradiction.insert(
        "carol",
        vec![
            rev("c0", "carol", ReviewEventKind::Approved, &[]),
            rev("c1", "carol", ReviewEventKind::Withdrawn, &[]),
        ],
    );
    assert_eq!(
        aggregate_review(&policy, &with_contradiction)
            .unwrap()
            .verdict,
        Verdict::UnknownContradiction
    );

    // 1 Adverse + 1 Contradiction + 1 Positive => Failed / evidence.adverse (retaining Unknown).
    let mut with_adverse = with_contradiction;
    with_adverse.insert(
        "bob",
        vec![rev("b1", "bob", ReviewEventKind::ChangesRequested, &[])],
    );
    let adv_eval = aggregate_review(&policy, &with_adverse).unwrap();
    assert_eq!(adv_eval.verdict, Verdict::FailedAdverse);
    assert!(adv_eval.diagnostics.contains("principal.contradiction"));

    // 2-of-3 Positive (bob + carol) but mandatory alice absent => Unknown / evidence.missing.
    let missing_mandatory = BTreeMap::from([
        (
            "bob",
            vec![rev("b0", "bob", ReviewEventKind::Approved, &[])],
        ),
        (
            "carol",
            vec![rev("c0", "carol", ReviewEventKind::Approved, &[])],
        ),
    ]);
    assert_eq!(
        aggregate_review(&policy, &missing_mandatory)
            .unwrap()
            .verdict,
        Verdict::UnknownMissing
    );
}

#[test]
fn review_policy_preconditions_isolation_and_six_obligation_composition_hold() {
    // Oracle: docs/rfc/causal-evidence/patch-acceptance.md (Round 7 F-4, PR #144 F-10, 6-obligation ladder).
    let policy = ReviewPolicy {
        author_and_aliases: set(&["author", "author-bot"]),
        eligible: set(&["alice", "bob", "carol"]),
        mandatory: set(&["alice"]),
        quorum: 2,
    };
    let two_of_three = BTreeMap::from([
        (
            "alice",
            vec![rev("a0", "alice", ReviewEventKind::Approved, &[])],
        ),
        (
            "bob",
            vec![rev("b0", "bob", ReviewEventKind::Approved, &[])],
        ),
    ]);

    // Foreign producer inside alice's Review graph rejected (closes PR #144 F-10).
    let foreign = BTreeMap::from([(
        "alice",
        vec![rev("b0", "bob", ReviewEventKind::Approved, &[])],
    )]);
    assert_eq!(
        aggregate_review(&policy, &foreign),
        Err(ProfileError::ForeignPrincipalInReview("b0"))
    );

    // Invalid policy preconditions (Round 7 F-4) rejected before aggregation.
    let bad_mandatory = ReviewPolicy {
        mandatory: set(&["outsider"]),
        ..policy.clone()
    };
    assert_eq!(
        aggregate_review(&bad_mandatory, &two_of_three),
        Err(ProfileError::InvalidPolicy("mandatory_not_in_eligible"))
    );

    let author_in_roster = ReviewPolicy {
        eligible: set(&["alice", "author-bot"]),
        ..policy
    };
    assert_eq!(
        aggregate_review(&author_in_roster, &two_of_three),
        Err(ProfileError::InvalidPolicy("author_in_eligible"))
    );

    // Six-obligation composition ladder: Failed > Contradiction > Missing > Met; advisory only.
    assert_eq!(
        compose_six_obligations([
            Verdict::Met,
            Verdict::Met,
            Verdict::Met,
            Verdict::Met,
            Verdict::Met,
            Verdict::Met,
        ]),
        (Verdict::Met, false)
    );
    assert_eq!(
        compose_six_obligations([
            Verdict::Met,
            Verdict::UnknownMissing,
            Verdict::UnknownContradiction,
            Verdict::FailedAdverse,
            Verdict::Met,
            Verdict::Met,
        ]),
        (Verdict::FailedAdverse, false)
    );
    assert_eq!(
        compose_six_obligations([
            Verdict::Met,
            Verdict::UnknownMissing,
            Verdict::UnknownContradiction,
            Verdict::Met,
            Verdict::Met,
            Verdict::Met,
        ]),
        (Verdict::UnknownContradiction, false)
    );
    assert_eq!(
        compose_six_obligations([
            Verdict::Met,
            Verdict::UnknownMissing,
            Verdict::Met,
            Verdict::Met,
            Verdict::Met,
            Verdict::Met,
        ]),
        (Verdict::UnknownMissing, false)
    );
}

const EXAMPLE_IDS: [&str; 6] = ["e0", "e1", "e2", "e3", "e4", "e5"];

fn permute_indices(items: &mut [usize], start: usize, out: &mut Vec<Vec<usize>>) {
    if start == items.len() {
        out.push(items.to_vec());
        return;
    }
    for i in start..items.len() {
        items.swap(start, i);
        permute_indices(items, start.saturating_add(1), out);
        items.swap(start, i);
    }
}

fn eval_single_key_case(
    profile: &str,
    tokens: &[&str],
    perm: &[usize],
    reverse_parents: bool,
    grants: &BTreeSet<&'static str>,
) -> &'static str {
    let parse_parents = |tok: &str| -> Vec<&'static str> {
        let mut parents: Vec<&'static str> = tok
            .as_bytes()
            .get(2..)
            .unwrap_or(&[])
            .iter()
            .map(|b| EXAMPLE_IDS.get(usize::from(b - b'0')).copied().unwrap())
            .collect();
        if reverse_parents {
            parents.reverse();
        }
        parents
    };

    if profile == "R" {
        let events: Vec<ReviewEvent> = perm
            .iter()
            .map(|&idx| {
                let tok = tokens.get(idx).copied().unwrap();
                let kind = match tok.as_bytes().get(1).copied().unwrap() {
                    b'A' => Some(ReviewEventKind::ChangesRequested),
                    b'P' => Some(ReviewEventKind::Approved),
                    b'N' => Some(ReviewEventKind::Withdrawn),
                    _ => None,
                }
                .expect("valid review kind byte");
                ReviewEvent {
                    id: EXAMPLE_IDS.get(idx).copied().unwrap(),
                    producer: "a",
                    kind,
                    parents: parse_parents(tok),
                }
            })
            .collect();
        return match evaluate_review_principal("a", &events).unwrap() {
            PrincipalState::Positive => "met",
            PrincipalState::Adverse => "fail",
            PrincipalState::Neutral => "neutral",
            PrincipalState::Contradiction => "conflict",
        };
    }

    let events: Vec<ChallengeEvent> = perm
        .iter()
        .map(|&idx| {
            let tok = tokens.get(idx).copied().unwrap();
            let producer = match tok.as_bytes().first().copied().unwrap() {
                b'a' => Some("a"),
                b'b' => Some("b"),
                b'c' => Some("c"),
                b'd' => Some("d"),
                b'e' => Some("e"),
                _ => None,
            }
            .expect("valid actor byte");
            let kind = match tok.as_bytes().get(1).copied().unwrap() {
                b'A' => Some(ChallengeEventKind::BlockingContested),
                b'P' => Some(ChallengeEventKind::Accepted),
                b'D' => Some(ChallengeEventKind::DismissedWithReason { has_reason: true }),
                b'N' => Some(ChallengeEventKind::Withdrawn),
                _ => None,
            }
            .expect("valid challenge kind byte");
            ChallengeEvent {
                id: EXAMPLE_IDS.get(idx).copied().unwrap(),
                producer,
                kind,
                parents: parse_parents(tok),
            }
        })
        .collect();
    match evaluate_challenge_key(&events, grants, RerunOutcome::Passed)
        .unwrap()
        .verdict
    {
        Verdict::Met => "met",
        Verdict::FailedAdverse => "fail",
        Verdict::UnknownContradiction => "conflict",
        Verdict::UnknownMissing => "missing",
    }
}

#[test]
fn all_twenty_four_single_key_reference_cases_pass_every_serialization_permutation() {
    // Oracle: docs/rfc/causal-evidence/patch-acceptance.md (24 single-key cases, 946 permutations).
    const CASES: [(&str, &str, &str); 24] = [
        ("R", "aA aP0 aN1", "fail"),
        ("R", "aP aN0", "neutral"),
        ("R", "aA aN0", "fail"),
        ("R", "aA aP0 aA", "conflict"),
        ("R", "aA aP0 aA aP12", "met"),
        ("R", "aP aN", "conflict"),
        ("R", "aP aN aP01", "met"),
        ("C", "aA aA0 bD1 cA0", "conflict"),
        ("C", "aA aA0 cA0 bD12", "met"),
        ("C", "aA eD0", "fail"),
        ("C", "aA eD0 bD0", "met"),
        ("C", "aA bD0 bN1", "fail"),
        ("C", "aA bD0 dD0 bN1", "met"),
        ("C", "eA eP0 eN0", "conflict"),
        ("C", "eA eP0 eN0 bD12", "met"),
        ("C", "eA eP0 eN0 bD12 cA3", "fail"),
        ("C", "aA aP0 aA0 bD12", "met"),
        ("C", "aA bD0 bD1 bN1", "conflict"),
        ("C", "aA bD0 bD1 bN1 dD23", "met"),
        ("C", "aA cA0 aP1", "fail"),
        ("C", "aA cA aP01", "fail"),
        ("C", "aA bP0", "fail"),
        ("C", "aN", "met"),
        ("C", "aA bD0 bP1", "fail"),
    ];

    let grants = set(&["b", "d"]);
    let mut checks = 0usize;

    for (profile, history, expected) in CASES {
        let tokens: Vec<&str> = history.split_whitespace().collect();
        let mut indices: Vec<usize> = (0..tokens.len()).collect();
        let mut perms = Vec::new();
        permute_indices(&mut indices, 0, &mut perms);

        for perm in perms {
            for reverse_parents in [false, true] {
                let actual =
                    eval_single_key_case(profile, &tokens, &perm, reverse_parents, &grants);
                assert_eq!(
                    actual, expected,
                    "case ({profile}, {history}) failed for perm={perm:?} rev={reverse_parents}"
                );
                checks = checks.saturating_add(1);
            }
        }
    }

    assert_eq!(checks, 946, "expected 946 total serialization checks");
}

#[test]
fn ratified_patch_profile_rfc_adr_indexes_and_frozen_baselines_are_consistent() {
    let rfc_path = Path::new("docs/rfc/causal-evidence/patch-acceptance.md");
    let adr_path = Path::new("docs/adr/causal-evidence/patch-profile.md");
    assert!(
        rfc_path.exists(),
        "missing ratified RFC at {}",
        rfc_path.display()
    );
    assert!(
        adr_path.exists(),
        "missing ratified ADR at {}",
        adr_path.display()
    );

    let rfc = fs::read_to_string(rfc_path).unwrap();
    let adr = fs::read_to_string(adr_path).unwrap();
    let rfc_index = fs::read_to_string("docs/rfc/README.md").unwrap();
    let adr_index = fs::read_to_string("docs/adr/README.md").unwrap();
    let docs_spine = fs::read_to_string("docs/README.md").unwrap();

    // Required versioned contracts, obligations, disposition table, aggregation ladders, and Desk transfer links.
    for needle in [
        "2026-12-30",
        "axio.patch.input/1",
        "axio.patch.eval/1",
        "axio.patch.receipt/1",
        "axio.patch.error/1",
        "Source binding",
        "Reproduction",
        "Behavioral contract",
        "Attribution",
        "dismissed with reason",
        "evidence.adverse",
        "evidence.contradiction",
        "evidence.missing",
        "evidence.satisfied",
        "0020-g3-transfer-manifest.md",
        "90bec05248741b97cfe6c19cbd80f028c6473054",
        "f670fa46a2bab4b32723f302803f572c97aaf50a",
        "flyingrobots/axio#135",
        "flyingrobots/axio#143",
        "flyingrobots/desk#150",
        "flyingrobots/desk#156",
        "CX1",
        "CX2",
        "CX3",
        "Attack D",
        "1E",
        "F-1",
        "F-2",
        "F-3",
        "F-4",
        "F-5",
    ] {
        assert!(
            rfc.contains(needle),
            "docs/rfc/causal-evidence/patch-acceptance.md missing `{needle}`"
        );
    }

    for needle in [
        "status: accepted",
        "2026-12-30",
        "flyingrobots/axio#136",
        "dismissed with reason",
        "eval.rs",
        "release.rs",
        "docs/m0",
        "patch-acceptance.md",
        "0020-g3-transfer-manifest.md",
    ] {
        assert!(
            adr.contains(needle),
            "docs/adr/causal-evidence/patch-profile.md missing `{needle}`"
        );
    }

    assert!(
        rfc_index.contains("causal-evidence/patch-acceptance.md"),
        "docs/rfc/README.md must link causal-evidence/patch-acceptance.md"
    );
    assert!(
        adr_index.contains("causal-evidence/patch-profile.md"),
        "docs/adr/README.md must link causal-evidence/patch-profile.md"
    );
    assert!(
        docs_spine.contains("rfc/causal-evidence/patch-acceptance.md"),
        "docs/README.md must link rfc/causal-evidence/patch-acceptance.md"
    );
    assert!(
        docs_spine.contains("adr/causal-evidence/patch-profile.md"),
        "docs/README.md must link adr/causal-evidence/patch-profile.md"
    );

    // Frozen baseline invariant: eval.rs and release.rs remain byte-for-byte unchanged.
    assert_eq!(
        sha256_hex("crates/axio-core/src/eval.rs"),
        EXPECTED_EVAL_RS_SHA256,
        "crates/axio-core/src/eval.rs must stay byte-for-byte frozen"
    );
    assert_eq!(
        sha256_hex("crates/axio-core/src/release.rs"),
        EXPECTED_RELEASE_RS_SHA256,
        "crates/axio-core/src/release.rs must stay byte-for-byte frozen"
    );
}
