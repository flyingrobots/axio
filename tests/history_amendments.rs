//! Finite public controls for the proposed historical reconstruction protocol.
#![forbid(unsafe_code)]
#![allow(
    clippy::expect_used,
    reason = "Invalid synthetic setup must fail loudly"
)]

#[path = "../experiments/history/amendments.rs"]
mod amendments;
#[path = "../experiments/history/checkpoint.rs"]
#[expect(dead_code, reason = "Accounting lengths are outside the observer view")]
mod checkpoint;
#[path = "../experiments/history/protocol.rs"]
#[expect(dead_code, reason = "Use the common attempt vocabulary")]
mod protocol;
#[path = "../experiments/history/timeline.rs"]
#[expect(dead_code, reason = "Exercise one affirmative attempt")]
mod timeline;

use amendments::{Assessment::*, Contract, Disclosure::*, History, assess};
use checkpoint::{
    Access, Answer, Change, Inventory, Meter, Reason, Refusal, Store, Witness, project,
};
use protocol::{Attempt, Cut, Policy, State};
use timeline::{Admission, Check, Delivery, Event, Fact, Queue, Request, Review, Source};

const SUBJECT: Attempt = Attempt {
    repository: "sample/project",
    proposal: 7,
    thread: "t1",
    head: "h",
    base: "b",
    integration: "integration",
    ordinal: 1,
};
const REQUEST: Request = Request {
    subject: SUBJECT,
    boundary: Some(Cut {
        time: 10,
        sequence: 7,
    }),
    governing: Policy {
        version: "v1",
        digest: "p1",
    },
};

fn delivery(sequence: u64, source: Source, fact: Fact) -> Delivery {
    Delivery {
        id: !sequence,
        observed: 10,
        event: Event {
            subject: SUBJECT,
            sequence,
            time: 10,
            source,
            fact,
        },
    }
}

fn history() -> [Delivery; 7] {
    [
        delivery(
            1,
            Source::Custodian,
            Fact::Policy {
                policy: REQUEST.governing,
                start: 10,
                end: 11,
            },
        ),
        delivery(2, Source::Reviewer, Fact::Review(Review::Approved)),
        delivery(3, Source::Runner, Fact::Check(Check::Passed)),
        delivery(4, Source::Reviewer, Fact::Review(Review::Dismissed)),
        delivery(5, Source::Queue, Fact::Queue(Queue::Entered)),
        delivery(6, Source::Reviewer, Fact::Review(Review::Approved)),
        delivery(
            7,
            Source::Gate,
            Fact::Admission(Admission::AdmittedViaQueue),
        ),
    ]
}

const INVENTORY: Inventory = Inventory {
    revision: "r1",
    locator: "w1",
    custodian: "audit",
    expires: 20,
    cents: 5,
};
const INITIAL: Witness = Witness {
    subject: SUBJECT,
    revision: "r1",
    sequence: 1,
    observed: 10,
    state: State::Open,
};
const READ: Meter = Meter {
    attempted: 1,
    denied: 0,
    fetched: 1,
    cents: 5,
};

fn store() -> Store {
    Store {
        locator: "w1",
        access: Access::Permitted,
        witness: Some(INITIAL),
    }
}

fn row(sequence: u64, state: Option<State>) -> Change {
    Change {
        subject: SUBJECT,
        sequence,
        observed: 10,
        state,
    }
}

fn changes(at_four: Option<State>) -> [Change; 7] {
    [
        row(2, None),
        row(3, None),
        row(4, at_four),
        row(5, None),
        row(6, None),
        row(7, None),
        row(8, Some(State::Open)),
    ]
}

const CLOSED: Contract = Contract {
    protocol: "axio-history/1",
    relation: "identity/1",
    inventory: "checkpoint/1",
    observer: "auditor",
    access: (10, 20),
    closed: true,
};

fn run<C: Eq + Copy, S: Eq + Copy>(
    contract: Contract,
    cases: &[History<C, S>],
) -> amendments::Assessment<C, S> {
    assess(contract, Some(contract), cases)
}

#[test]
fn status_at_cut_distinguishes_deltas_from_initial_state() {
    let mut cases = Vec::new();
    for (delta, initial, truth, answer) in [
        (None, State::Open, false, Answer::Initial(State::Open)),
        (
            Some(State::Resolved),
            State::Open,
            true,
            Answer::Changed(4, State::Resolved),
        ),
        (
            None,
            State::Resolved,
            true,
            Answer::Initial(State::Resolved),
        ),
    ] {
        let mut source = store();
        source.witness = Some(Witness {
            state: initial,
            ..INITIAL
        });
        let projection =
            project(REQUEST, INVENTORY, &history(), &changes(delta)).expect("complete");
        assert_eq!(
            projection.replay(REQUEST, INVENTORY, &source),
            (Ok(answer), READ)
        );
        // All other checkpoint and witness values are constant in this population.
        cases.push(History {
            group: cases.len(),
            checkpoint: delta.map(|s| (4, s)),
            supplement: Available(initial),
            truth: Some(truth),
        });
    }
    let direct = run(CLOSED, cases.get(..2).expect("delta pair"));
    assert!(matches!(direct, Direct(_)));
    for case in cases.iter().take(2) {
        assert_eq!(direct.decode(case.checkpoint, None), case.truth);
    }
    let recovered = run(CLOSED, &cases);
    assert!(matches!(recovered, Recoverable(_)));
    for case in cases {
        assert_eq!(
            recovered.decode(case.checkpoint, case.supplement.value()),
            case.truth
        );
    }
}

fn route_pair() -> [History<(), bool>; 2] {
    [
        History {
            group: 0,
            checkpoint: (),
            supplement: Omitted,
            truth: Some(false),
        },
        History {
            group: 1,
            checkpoint: (),
            supplement: Omitted,
            truth: Some(true),
        },
    ]
}

#[test]
fn erasure_precedes_answer_separation_even_for_later_pairs() {
    let [a, mut b] = route_pair();
    b.group = 0;
    let erased = Contract {
        relation: "erase-route/1",
        ..CLOSED
    };
    assert_eq!(run(erased, &[a, b]), Incompatible(0, 1));
    for leaked in [
        History {
            supplement: Available(true),
            ..b
        },
        History {
            supplement: Available(false),
            ..a
        },
    ] {
        for order in [[a, b, leaked], [leaked, b, a]] {
            assert!(matches!(run(erased, &order), Violation(..)));
        }
    }
    assert_eq!(
        run(
            erased,
            &[
                History {
                    checkpoint: 1,
                    group: 0,
                    supplement: Omitted::<bool>,
                    truth: a.truth
                },
                History {
                    checkpoint: 2,
                    group: 0,
                    supplement: Omitted,
                    truth: b.truth
                }
            ]
        ),
        Violation(0, 1)
    );
}

#[test]
fn unsupported_inventory_and_missing_priors_never_establish_loss() {
    let [a, b] = route_pair();
    assert_eq!(run(CLOSED, &[a, b]), Irrecoverable(0, 1));
    assert_eq!(
        run(
            Contract {
                closed: false,
                ..CLOSED
            },
            &[a, b]
        ),
        Indeterminate
    );
    assert_eq!(assess(CLOSED, None, &[a, b]), Indeterminate);
    for absent in [
        Contract {
            relation: "",
            ..CLOSED
        },
        Contract {
            inventory: "",
            ..CLOSED
        },
    ] {
        assert_eq!(run(absent, &[a, b]), Indeterminate);
    }
    for access in [(15, 20), (10, 14)] {
        assert_eq!(run(Contract { access, ..CLOSED }, &[a, b]), Indeterminate);
    }
    for changed in [
        Contract {
            protocol: "2",
            ..CLOSED
        },
        Contract {
            relation: "other",
            ..CLOSED
        },
        Contract {
            inventory: "other",
            ..CLOSED
        },
        Contract {
            observer: "other",
            ..CLOSED
        },
        Contract {
            access: (11, 20),
            ..CLOSED
        },
    ] {
        assert_eq!(assess(CLOSED, Some(changed), &[a, b]), Indeterminate);
    }
    // Both prior answers remain possible. One completion is constant, the other collides.
    assert!(matches!(run(CLOSED, &[a, a]), Direct(_)));
    assert_eq!(
        run(CLOSED, &[a, History { truth: None, ..b }]),
        Indeterminate
    );
}

#[test]
fn witness_outages_are_distinct_from_binding_refusal_and_closed_loss() {
    for (source, expiry, reason, denied) in [
        (
            Store {
                access: Access::Denied,
                ..store()
            },
            20,
            Reason::Denied,
            1,
        ),
        (store(), 10, Reason::Expired, 1),
        (
            Store {
                witness: None,
                ..store()
            },
            20,
            Reason::MissingWitness,
            0,
        ),
    ] {
        let inventory = Inventory {
            expires: expiry,
            ..INVENTORY
        };
        let p = project(REQUEST, inventory, &history(), &changes(None)).expect("valid");
        assert_eq!(
            p.replay(REQUEST, inventory, &source),
            (
                Ok(Answer::Indeterminate(reason)),
                Meter {
                    attempted: 1,
                    denied,
                    ..Meter::default()
                }
            )
        );
        assert_eq!(
            p.replay(
                REQUEST,
                Inventory {
                    revision: "other",
                    ..inventory
                },
                &source
            ),
            (Err(Refusal::Binding), Meter::default())
        );
        let cases = route_pair().map(|h| History {
            supplement: Unavailable,
            ..h
        });
        assert_eq!(run(CLOSED, &cases), Indeterminate);
    }
}

fn raw_control<T: Eq + Copy>(inventory: &'static str, facts: &[(T, bool)]) {
    // Each row has the same successful checkpoint, admission and initial witness.
    let cases: Vec<_> = facts
        .iter()
        .enumerate()
        .map(|(group, &(field, truth))| History {
            group,
            checkpoint: (),
            supplement: Available(field),
            truth: Some(truth),
        })
        .collect();
    let declared = Contract {
        inventory,
        ..CLOSED
    };
    let decoder = run(declared, &cases);
    assert!(matches!(decoder, Recoverable(_)), "{inventory}");
    for &(field, expected) in facts {
        assert_eq!(
            decoder.decode((), Some(field)),
            Some(expected),
            "{inventory}"
        );
    }
    let omitted: Vec<_> = cases
        .iter()
        .map(|&case| History {
            supplement: Omitted,
            ..case
        })
        .collect();
    // First two rows always form a differing-answer pair.
    assert!(
        matches!(run(CLOSED, &omitted), Irrecoverable(0, 1)),
        "{inventory}"
    );
}

#[test]
fn publication_target_repair_authority_and_deferral_need_independent_facts() {
    // Merge at 12. All publication records observed at 14, after merge.
    raw_control(
        "publication/1",
        &[((11, 14), true), ((12, 14), false), ((13, 14), false)],
    );
    raw_control("review-target/1", &[("earlier", false), ("h", true)]);
    // Fixed resolved state with and without a technical repair.
    raw_control(
        "repair/1",
        &[(Some(12), true), (Some(13), false), (None, false)],
    );
    // Disposition at 10. Same principal, action and subject. Start, expiry, revocation.
    raw_control(
        "grant/1",
        &[
            ((10, 11, None), true),
            ((9, 10, None), false),
            ((9, 11, Some(10)), false),
            ((11, 12, None), false),
            ((9, 11, Some(11)), true),
        ],
    );
    raw_control("recorded-reason/1", &[(None, false), (Some("later"), true)]);
}

#[test]
fn bypass_and_observation_faults_defeat_inference_from_admission() {
    use Route::{Bypass, Queue};
    use amendments::{Route, applies};
    let contract = Contract {
        inventory: "route/1",
        ..CLOSED
    };
    let [bypass, queue] = route_pair();
    // Enforced institution admits only queue attempts. A bypass breaks that implication.
    assert!(matches!(run(CLOSED, &[queue]), Direct(_)));
    assert_eq!(run(CLOSED, &[bypass, queue]), Irrecoverable(0, 1));
    raw_control("route/1", &[(Bypass, false), (Queue, true)]);
    let mut observations = Vec::new();
    for case in [queue, bypass] {
        for observed in [Queue, Bypass] {
            observations.push(History {
                checkpoint: (),
                group: observations.len(),
                supplement: Available(observed),
                truth: case.truth,
            });
        }
    }
    assert_eq!(run(contract, &observations), Irrecoverable(0, 2));
    assert_eq!(applies(None), None);
    assert_eq!(applies(Some(Queue)), Some(true));
    assert_eq!(applies(Some(Bypass)), Some(false));
    // An unverified "compliant" bit cannot substitute for the route witness.
    let untrusted = [queue, bypass].map(|h| History {
        supplement: Unverified(h.truth.expect("known synthetic truth")),
        ..h
    });
    assert_eq!(run(contract, &untrusted), Indeterminate);
    let [bit, other] = untrusted;
    assert_eq!(run(contract, &[bit, bypass]), Indeterminate);
    let erased = Contract {
        relation: "erase-route/1",
        ..contract
    };
    assert_eq!(
        run(
            erased,
            &[
                bit,
                History {
                    group: bit.group,
                    ..other
                }
            ]
        ),
        Violation(0, 1)
    );
}

#[test]
fn repair_is_independent_of_resolution_in_both_directions() {
    let repairs = [(None, false), (Some(12), true)];
    let mut cases = Vec::new();
    for delta in [None, Some(State::Resolved)] {
        for (repair, truth) in repairs {
            cases.push(History {
                group: cases.len(),
                checkpoint: delta,
                supplement: Available(repair),
                truth: Some(truth),
            });
        }
    }
    let decoder = run(
        Contract {
            inventory: "repair/1",
            ..CLOSED
        },
        &cases,
    );
    assert!(matches!(decoder, Recoverable(_)));
    for c in &cases {
        assert_eq!(decoder.decode(c.checkpoint, c.supplement.value()), c.truth);
    }
    let omitted: Vec<_> = cases
        .into_iter()
        .map(|c| History {
            supplement: Omitted,
            ..c
        })
        .collect();
    assert_eq!(run(CLOSED, &omitted), Irrecoverable(0, 1));
}
