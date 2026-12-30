//! Offline synthetic boundary controls for `flyingrobots/axio#134`.
//!
//! Covers the three acceptance criteria from `flyingrobots/axio#134`:
//! 1. Golden path: hidden-comment projection and scalar `(2+1)` counterexample with exact witnesses.
//! 2. Edge and failure control: structurally valid graph with omitted writer lane cannot prove
//!    writer completeness without admission-manifest reconciliation against recipient-selected tips.
//! 3. Regression: engineering limit defaults (pending measurement) and byte-for-byte freeze of
//!    `crates/axio-core/src/eval.rs` and `crates/axio-core/src/release.rs`, plus all 24 single-key
//!    semantic oracle cases across 946 serialization orders.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

#[path = "../experiments/causal-evidence/control.rs"]
mod control;

use control::{
    AdmissionManifest, AdverseWitness, CoverageStatus, Disposition, EventKind, InputMetrics,
    KernelError, REFERENCE_LIMITS, ScopeKind, SourceEvent, evaluate_single_key,
    evaluate_with_manifest, exists_scalar_embedding_for_two_plus_one, project_transitive_reduction,
    validate_admission_manifest, validate_graph_structure, validate_limits,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const EXPECTED_EVAL_RS_SHA256: &str =
    "004f5ab65e3939116202cad387e1adaa5a54d3d11d6c87ecc77efe06cb7a6948";
const EXPECTED_RELEASE_RS_SHA256: &str =
    "f58ec6997108a245ca906205f7d3d8e9c209566094481ef8f8d05671352fba36";
const EXPECTED_EVAL_RS_GIT_BLOB: &str = "41b5dca598d7ab3d130e4eb7c1f383e4459adf85";
const EXPECTED_RELEASE_RS_GIT_BLOB: &str = "0531bf165508a80b1b7df05060639cab7f35973f";

fn set(items: &[&'static str]) -> BTreeSet<&'static str> {
    items.iter().copied().collect()
}

fn sha256_hex(path: &str) -> String {
    let bytes = fs::read(path).expect("baseline file must exist");
    let digest = Sha256::digest(&bytes);
    hex::encode(digest)
}

#[test]
fn hidden_comment_projection_preserves_ancestry_and_concurrent_witnesses() {
    // Oracle: docs/rfc/causal-evidence/README.md ("Graph contract" hidden-comment example).
    // Source history H:
    //   e0: Alice objects (A)
    //   e1: Bob comments (C), parent e0 (intervening non-decision event)
    //   e2: Alice approves (P), parent e1
    //   e3: Alice offline objection (A), parents [] (incomparable concurrent branch)
    let source = vec![
        SourceEvent {
            id: "e0",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
        SourceEvent {
            id: "e1",
            producer: "b",
            kind: EventKind::Comment,
            parents: vec!["e0"],
        },
        SourceEvent {
            id: "e2",
            producer: "a",
            kind: EventKind::Approval,
            parents: vec!["e1"],
        },
        SourceEvent {
            id: "e3",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
    ];

    let projected = project_transitive_reduction(&source).expect("valid source projection");
    assert_eq!(projected.len(), 3, "intervening comment e1 is removed");
    assert_eq!(projected[0].id, "e0");
    assert_eq!(projected[0].parents, set(&[]));
    assert_eq!(projected[1].id, "e2");
    assert_eq!(
        projected[1].parents,
        set(&["e0"]),
        "ancestry e0 < e2 survives removal of Bob's intervening comment e1"
    );
    assert_eq!(projected[2].id, "e3");
    assert_eq!(
        projected[2].parents,
        set(&[]),
        "offline objection e3 remains incomparable; no edge is invented"
    );

    let projected_as_source: Vec<SourceEvent> = projected
        .iter()
        .map(|ev| SourceEvent {
            id: ev.id,
            producer: ev.producer,
            kind: ev.kind,
            parents: ev.parents.iter().copied().collect(),
        })
        .collect();
    let report = evaluate_single_key(&projected_as_source, ScopeKind::Review, &set(&["b", "d"]))
        .expect("projected review graph evaluates");

    assert_eq!(report.disposition, Disposition::Conflict);
    assert_eq!(report.active_maximal, set(&["e2", "e3"]));
    assert_eq!(report.unresolved_adverse, set(&["e3"]));
    assert_eq!(
        report.adverse_witnesses.get("e0"),
        Some(&AdverseWitness {
            candidates: set(&["e2"]),
            clean: set(&["e2"]),
            contested: set(&[]),
            unseen: set(&[]),
        }),
        "e0 is superseded by e2 through the removed comment"
    );
    assert_eq!(
        report.adverse_witnesses.get("e3"),
        Some(&AdverseWitness {
            candidates: set(&[]),
            clean: set(&[]),
            contested: set(&[]),
            unseen: set(&["e2"]),
        }),
        "concurrent approval e2 is recorded as unseen, never as observation of e3"
    );
}

#[test]
fn naive_direct_edge_and_arrival_projections_lose_causal_facts() {
    // Oracle: docs/rfc/causal-evidence/README.md ("Graph contract" hidden-comment contrast).
    // Contrast 1: direct-edge-only projection loses e0 < e2, falsely leaving e0 unresolved.
    let direct_only = vec![
        SourceEvent {
            id: "e0",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
        SourceEvent {
            id: "e2",
            producer: "a",
            kind: EventKind::Approval,
            parents: vec![],
        },
        SourceEvent {
            id: "e3",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
    ];
    let direct_report = evaluate_single_key(&direct_only, ScopeKind::Review, &set(&["b", "d"]))
        .expect("direct-only projection evaluates");
    assert_eq!(direct_report.unresolved_adverse, set(&["e0", "e3"]));

    // Contrast 2: arrival-order linearization invents e2 -> e3, collapsing concurrency into Fail.
    let linearized = vec![
        SourceEvent {
            id: "e0",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
        SourceEvent {
            id: "e2",
            producer: "a",
            kind: EventKind::Approval,
            parents: vec!["e0"],
        },
        SourceEvent {
            id: "e3",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec!["e2"],
        },
    ];
    let linear_report = evaluate_single_key(&linearized, ScopeKind::Review, &set(&["b", "d"]))
        .expect("linearized history evaluates");
    assert_eq!(linear_report.disposition, Disposition::Fail);
    assert_eq!(linear_report.active_maximal, set(&["e3"]));
}

#[test]
fn scalar_two_plus_one_counterexample_has_no_scalar_embedding_and_exact_witnesses() {
    // Oracle: docs/rfc/causal-evidence/README.md ("Alternatives and rollout" (2+1) poset).
    // If concurrency demands equality (a || c => f(a)=f(c), b || c => f(b)=f(c)),
    // transitivity forces f(a) == f(b), contradicting a < b (f(a) < f(b)).
    assert!(
        !exists_scalar_embedding_for_two_plus_one(8),
        "no scalar assignment can represent a < b with c concurrent to both"
    );

    // Kernel evaluation over the (2+1) poset: a (aA) < b (aP), c (aA) concurrent to both.
    let two_plus_one = vec![
        SourceEvent {
            id: "a",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
        SourceEvent {
            id: "b",
            producer: "a",
            kind: EventKind::Approval,
            parents: vec!["a"],
        },
        SourceEvent {
            id: "c",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
    ];
    let report = evaluate_single_key(&two_plus_one, ScopeKind::Review, &set(&["b", "d"]))
        .expect("(2+1) poset evaluates");
    assert_eq!(report.disposition, Disposition::Conflict);
    assert_eq!(report.active_maximal, set(&["b", "c"]));
    assert_eq!(report.unresolved_adverse, set(&["c"]));
    assert_eq!(
        report.adverse_witnesses.get("a"),
        Some(&AdverseWitness {
            candidates: set(&["b"]),
            clean: set(&["b"]),
            contested: set(&[]),
            unseen: set(&[]),
        })
    );
    assert_eq!(
        report.adverse_witnesses.get("c"),
        Some(&AdverseWitness {
            candidates: set(&[]),
            clean: set(&[]),
            contested: set(&[]),
            unseen: set(&["b"]),
        })
    );
}

#[test]
fn structurally_valid_graph_cannot_prove_writer_completeness_without_tip_reconciliation() {
    // Oracle: docs/rfc/causal-evidence/README.md ("Admission and validation" stages 2 and 4).
    // Two writer lanes exist for Alice:
    //   lane-laptop-1 (tip-1): a0 = approval
    //   lane-laptop-2 (tip-2): a1 = offline objection
    // A graph omitting lane-laptop-2 is 100% structurally valid.
    let omitted_lane_graph = vec![SourceEvent {
        id: "a0",
        producer: "a",
        kind: EventKind::Approval,
        parents: vec![],
    }];
    assert_eq!(validate_graph_structure(&omitted_lane_graph), Ok(()));

    // Structural-only evaluation without tip reconciliation falsely reports Met.
    let naive_report =
        evaluate_single_key(&omitted_lane_graph, ScopeKind::Review, &set(&["b", "d"]))
            .expect("structurally valid partial graph evaluates if unguarded");
    assert_eq!(naive_report.disposition, Disposition::Met);

    // Recipient-selected tips require both writer lanes.
    let recipient_tips = set(&["tip-laptop-1", "tip-laptop-2"]);

    // Case A: manifest omits tip-laptop-2 despite claiming Complete coverage.
    let missing_tip_manifest = AdmissionManifest {
        subject: "patch/42",
        covered_tips: set(&["tip-laptop-1"]),
        coverage: CoverageStatus::Complete,
    };
    assert_eq!(
        validate_admission_manifest(&missing_tip_manifest, &recipient_tips),
        Err(KernelError::MissingSelectedTip {
            tip: "tip-laptop-2"
        })
    );
    assert_eq!(
        evaluate_with_manifest(
            &missing_tip_manifest,
            &recipient_tips,
            &omitted_lane_graph,
            ScopeKind::Review,
            &set(&["b", "d"]),
        ),
        Err(KernelError::MissingSelectedTip {
            tip: "tip-laptop-2"
        })
    );

    // Case B: manifest honestly declares Partial coverage; unknown coverage cannot yield Met.
    let partial_manifest = AdmissionManifest {
        subject: "patch/42",
        covered_tips: recipient_tips.clone(),
        coverage: CoverageStatus::Partial,
    };
    assert_eq!(
        evaluate_with_manifest(
            &partial_manifest,
            &recipient_tips,
            &omitted_lane_graph,
            ScopeKind::Review,
            &set(&["b", "d"]),
        ),
        Err(KernelError::PartialCoverage {
            subject: "patch/42"
        })
    );

    // Case C: once both writer lanes are reconciled into the graph, the offline objection surfaces.
    let reconciled_graph = vec![
        SourceEvent {
            id: "a0",
            producer: "a",
            kind: EventKind::Approval,
            parents: vec![],
        },
        SourceEvent {
            id: "a1",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
    ];
    let complete_manifest = AdmissionManifest {
        subject: "patch/42",
        covered_tips: recipient_tips.clone(),
        coverage: CoverageStatus::Complete,
    };
    let reconciled = evaluate_with_manifest(
        &complete_manifest,
        &recipient_tips,
        &reconciled_graph,
        ScopeKind::Review,
        &set(&["b", "d"]),
    )
    .expect("reconciled complete history evaluates");
    assert_eq!(reconciled.disposition, Disposition::Conflict);
    assert_eq!(reconciled.unresolved_adverse, set(&["a1"]));
    assert_eq!(
        reconciled
            .adverse_witnesses
            .get("a1")
            .map(|w| w.unseen.clone()),
        Some(set(&["a0"]))
    );
}

#[test]
fn structural_validation_rejects_duplicates_self_loops_and_dangling_edges() {
    // Oracle: docs/rfc/causal-evidence/README.md ("Admission and validation" stage 3).
    let duplicate_id = vec![
        SourceEvent {
            id: "e0",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
        SourceEvent {
            id: "e0",
            producer: "a",
            kind: EventKind::Approval,
            parents: vec![],
        },
    ];
    assert_eq!(
        validate_graph_structure(&duplicate_id),
        Err(KernelError::DuplicateEventId { id: "e0" })
    );

    let duplicate_parent = vec![
        SourceEvent {
            id: "e0",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
        SourceEvent {
            id: "e1",
            producer: "a",
            kind: EventKind::Approval,
            parents: vec!["e0", "e0"],
        },
    ];
    assert_eq!(
        validate_graph_structure(&duplicate_parent),
        Err(KernelError::DuplicateParent {
            id: "e1",
            parent: "e0"
        })
    );

    let self_ref = vec![SourceEvent {
        id: "e0",
        producer: "a",
        kind: EventKind::Objection,
        parents: vec!["e0"],
    }];
    assert_eq!(
        validate_graph_structure(&self_ref),
        Err(KernelError::SelfReference { id: "e0" })
    );

    let dangling = vec![SourceEvent {
        id: "e1",
        producer: "a",
        kind: EventKind::Approval,
        parents: vec!["missing"],
    }];
    assert_eq!(
        validate_graph_structure(&dangling),
        Err(KernelError::DanglingParent {
            id: "e1",
            parent: "missing"
        })
    );
}

#[test]
fn structural_validation_rejects_cycles_redundant_edges_and_comments() {
    // Oracle: docs/rfc/causal-evidence/README.md ("Admission and validation" stages 3 and 4).
    let cycle = vec![
        SourceEvent {
            id: "e0",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec!["e1"],
        },
        SourceEvent {
            id: "e1",
            producer: "a",
            kind: EventKind::Approval,
            parents: vec!["e0"],
        },
    ];
    assert_eq!(
        validate_graph_structure(&cycle),
        Err(KernelError::CycleDetected)
    );

    // Transitive edge e0 -> e2 when e0 -> e1 -> e2 already exists must be rejected, not repaired.
    let redundant_transitive = vec![
        SourceEvent {
            id: "e0",
            producer: "a",
            kind: EventKind::Objection,
            parents: vec![],
        },
        SourceEvent {
            id: "e1",
            producer: "a",
            kind: EventKind::Approval,
            parents: vec!["e0"],
        },
        SourceEvent {
            id: "e2",
            producer: "a",
            kind: EventKind::Withdrawal,
            parents: vec!["e0", "e1"],
        },
    ];
    assert_eq!(
        validate_graph_structure(&redundant_transitive),
        Err(KernelError::RedundantTransitiveEdge {
            id: "e2",
            redundant_parent: "e0"
        })
    );

    let unprojected_comment = vec![SourceEvent {
        id: "c0",
        producer: "b",
        kind: EventKind::Comment,
        parents: vec![],
    }];
    assert_eq!(
        evaluate_single_key(&unprojected_comment, ScopeKind::Review, &set(&["b", "d"])),
        Err(KernelError::NonDecisionEventInProjection { id: "c0" })
    );
}

#[test]
fn proposed_engineering_limits_reject_overages_at_every_boundary() {
    // Oracle: docs/rfc/causal-evidence/README.md ("Admission and validation" stage 1).
    assert_eq!(REFERENCE_LIMITS.input_bytes, 8 * 1024 * 1024);
    assert_eq!(REFERENCE_LIMITS.json_nesting, 32);
    assert_eq!(REFERENCE_LIMITS.graphs, 1_024);
    assert_eq!(REFERENCE_LIMITS.events, 4_096);
    assert_eq!(REFERENCE_LIMITS.edges, 16_384);
    assert_eq!(REFERENCE_LIMITS.output_bytes, 16 * 1024 * 1024);

    let at_limit = InputMetrics {
        input_bytes: REFERENCE_LIMITS.input_bytes,
        json_nesting: REFERENCE_LIMITS.json_nesting,
        graphs: REFERENCE_LIMITS.graphs,
        events: REFERENCE_LIMITS.events,
        edges: REFERENCE_LIMITS.edges,
        output_bytes: REFERENCE_LIMITS.output_bytes,
    };
    let below_limit = InputMetrics {
        input_bytes: at_limit.input_bytes - 1,
        json_nesting: at_limit.json_nesting - 1,
        graphs: at_limit.graphs - 1,
        events: at_limit.events - 1,
        edges: at_limit.edges - 1,
        output_bytes: at_limit.output_bytes - 1,
    };
    assert_eq!(validate_limits(below_limit, REFERENCE_LIMITS), Ok(()));
    assert_eq!(validate_limits(at_limit, REFERENCE_LIMITS), Ok(()));

    let overages = [
        (
            InputMetrics {
                input_bytes: REFERENCE_LIMITS.input_bytes + 1,
                ..at_limit
            },
            KernelError::InputBytesExceeded {
                limit: REFERENCE_LIMITS.input_bytes,
                observed: REFERENCE_LIMITS.input_bytes + 1,
            },
        ),
        (
            InputMetrics {
                json_nesting: REFERENCE_LIMITS.json_nesting + 1,
                ..at_limit
            },
            KernelError::JsonNestingExceeded {
                limit: REFERENCE_LIMITS.json_nesting,
                observed: REFERENCE_LIMITS.json_nesting + 1,
            },
        ),
        (
            InputMetrics {
                graphs: REFERENCE_LIMITS.graphs + 1,
                ..at_limit
            },
            KernelError::GraphCountExceeded {
                limit: REFERENCE_LIMITS.graphs,
                observed: REFERENCE_LIMITS.graphs + 1,
            },
        ),
        (
            InputMetrics {
                events: REFERENCE_LIMITS.events + 1,
                ..at_limit
            },
            KernelError::EventCountExceeded {
                limit: REFERENCE_LIMITS.events,
                observed: REFERENCE_LIMITS.events + 1,
            },
        ),
        (
            InputMetrics {
                edges: REFERENCE_LIMITS.edges + 1,
                ..at_limit
            },
            KernelError::EdgeCountExceeded {
                limit: REFERENCE_LIMITS.edges,
                observed: REFERENCE_LIMITS.edges + 1,
            },
        ),
        (
            InputMetrics {
                output_bytes: REFERENCE_LIMITS.output_bytes + 1,
                ..at_limit
            },
            KernelError::OutputBytesExceeded {
                limit: REFERENCE_LIMITS.output_bytes,
                observed: REFERENCE_LIMITS.output_bytes + 1,
            },
        ),
    ];
    for (metrics, expected) in overages {
        assert_eq!(validate_limits(metrics, REFERENCE_LIMITS), Err(expected));
    }
}

#[test]
fn existing_merge_release_baselines_and_boundary_docs_remain_frozen() {
    // Oracle: packet baseline table and flyingrobots/axio#134 acceptance criterion 3.
    assert_eq!(
        sha256_hex("crates/axio-core/src/eval.rs"),
        EXPECTED_EVAL_RS_SHA256,
        "crates/axio-core/src/eval.rs must remain byte-for-byte untouched"
    );
    assert_eq!(
        sha256_hex("crates/axio-core/src/release.rs"),
        EXPECTED_RELEASE_RS_SHA256,
        "crates/axio-core/src/release.rs must remain byte-for-byte untouched"
    );

    let rfc_path = Path::new("docs/rfc/causal-evidence/README.md");
    let adr_path = Path::new("docs/adr/causal-evidence/boundary.md");
    assert!(
        rfc_path.exists(),
        "RFC must exist at {}",
        rfc_path.display()
    );
    assert!(
        adr_path.exists(),
        "ADR must exist at {}",
        adr_path.display()
    );

    let rfc = fs::read_to_string(rfc_path).expect("read RFC");
    let adr = fs::read_to_string(adr_path).expect("read ADR");
    assert!(rfc.contains("axio.evidence.causal/1"));
    assert!(rfc.contains("axio.evidence.eval/1"));
    assert!(adr.contains(EXPECTED_EVAL_RS_GIT_BLOB));
    assert!(adr.contains(EXPECTED_RELEASE_RS_GIT_BLOB));
    for limit_token in ["8 MiB", "32", "1,024", "4,096", "16,384", "16 MiB"] {
        assert!(
            rfc.contains(limit_token) && adr.contains(limit_token),
            "both RFC and ADR must record proposed limit `{limit_token}`"
        );
    }
}

fn permutations(n: usize) -> Vec<Vec<usize>> {
    let mut items: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    permute(&mut items, 0, &mut out);
    out
}

fn permute(items: &mut [usize], start: usize, out: &mut Vec<Vec<usize>>) {
    if start == items.len() {
        out.push(items.to_vec());
        return;
    }
    for idx in start..items.len() {
        items.swap(start, idx);
        permute(items, start + 1, out);
        items.swap(start, idx);
    }
}

fn parse_case(spec: &str) -> Vec<SourceEvent> {
    const IDS: [&str; 6] = ["0", "1", "2", "3", "4", "5"];
    spec.split_whitespace()
        .enumerate()
        .map(|(idx, token)| {
            let mut chars = token.chars();
            let producer = match chars.next().expect("producer initial") {
                'a' => "a",
                'b' => "b",
                'c' => "c",
                'd' => "d",
                'e' => "e",
                other => panic!("unexpected producer initial `{other}`"),
            };
            let kind = match chars.next().expect("event kind") {
                'A' => EventKind::Objection,
                'P' => EventKind::Approval,
                'D' => EventKind::ReasonedDismissal,
                'N' => EventKind::Withdrawal,
                other => panic!("unexpected event kind `{other}`"),
            };
            let parents = chars
                .map(|digit| {
                    let parent_idx = usize::try_from(digit.to_digit(10).expect("parent digit"))
                        .expect("digit fits in usize");
                    *IDS.get(parent_idx)
                        .expect("parent index within fixture bounds")
                })
                .collect();
            SourceEvent {
                id: IDS.get(idx).expect("event index within fixture bounds"),
                producer,
                kind,
                parents,
            }
        })
        .collect()
}

#[test]
fn twenty_four_single_key_cases_pass_all_946_serialization_checks() {
    // Oracle: packet `examples.py` (24 single-key cases, 946 permutations x parent directions).
    let cases: &[(ScopeKind, &str, Disposition)] = &[
        (ScopeKind::Review, "aA aP0 aN1", Disposition::Fail),
        (ScopeKind::Review, "aP aN0", Disposition::Neutral),
        (ScopeKind::Review, "aA aN0", Disposition::Fail),
        (ScopeKind::Review, "aA aP0 aA", Disposition::Conflict),
        (ScopeKind::Review, "aA aP0 aA aP12", Disposition::Met),
        (ScopeKind::Review, "aP aN", Disposition::Conflict),
        (ScopeKind::Review, "aP aN aP01", Disposition::Met),
        (
            ScopeKind::Challenge,
            "aA aA0 bD1 cA0",
            Disposition::Conflict,
        ),
        (ScopeKind::Challenge, "aA aA0 cA0 bD12", Disposition::Met),
        (ScopeKind::Challenge, "aA eD0", Disposition::Fail),
        (ScopeKind::Challenge, "aA eD0 bD0", Disposition::Met),
        (ScopeKind::Challenge, "aA bD0 bN1", Disposition::Fail),
        (ScopeKind::Challenge, "aA bD0 dD0 bN1", Disposition::Met),
        (ScopeKind::Challenge, "eA eP0 eN0", Disposition::Conflict),
        (ScopeKind::Challenge, "eA eP0 eN0 bD12", Disposition::Met),
        (
            ScopeKind::Challenge,
            "eA eP0 eN0 bD12 cA3",
            Disposition::Fail,
        ),
        (ScopeKind::Challenge, "aA aP0 aA0 bD12", Disposition::Met),
        (
            ScopeKind::Challenge,
            "aA bD0 bD1 bN1",
            Disposition::Conflict,
        ),
        (
            ScopeKind::Challenge,
            "aA bD0 bD1 bN1 dD23",
            Disposition::Met,
        ),
        (ScopeKind::Challenge, "aA cA0 aP1", Disposition::Fail),
        (ScopeKind::Challenge, "aA cA aP01", Disposition::Fail),
        (ScopeKind::Challenge, "aA bP0", Disposition::Fail),
        (ScopeKind::Challenge, "aN", Disposition::Met),
        (ScopeKind::Challenge, "aA bD0 bP1", Disposition::Fail),
    ];

    let grants = set(&["b", "d"]);
    let mut serialization_checks = 0usize;
    for &(scope, history, expected) in cases {
        let base_rows = parse_case(history);
        for order in permutations(base_rows.len()) {
            for reverse_parents in [false, true] {
                let permuted: Vec<SourceEvent> = order
                    .iter()
                    .map(|&idx| {
                        let mut ev = base_rows[idx].clone();
                        if reverse_parents {
                            ev.parents.reverse();
                        }
                        ev
                    })
                    .collect();
                let report = evaluate_single_key(&permuted, scope, &grants)
                    .unwrap_or_else(|err| panic!("history `{history}` failed: {err:?}"));
                assert_eq!(
                    report.disposition, expected,
                    "history `{history}` order {order:?} reverse={reverse_parents}"
                );
                serialization_checks += 1;
            }
        }
    }
    assert_eq!(cases.len(), 24);
    assert_eq!(serialization_checks, 946);
}
