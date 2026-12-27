//! Public synthetic controls for a single offline Observer B projection.
#![forbid(unsafe_code)]
#![allow(clippy::expect_used, reason = "Fixture setup should fail loudly")]

#[path = "../experiments/history/checkpoint.rs"]
mod checkpoint;
#[path = "../experiments/history/protocol.rs"]
#[expect(dead_code, reason = "Only share the thread vocabulary")]
mod protocol;
#[path = "../experiments/history/timeline.rs"]
#[expect(
    dead_code,
    reason = "Use the same affirmative timeline as the reference arm"
)]
mod timeline;

use checkpoint::{
    Access, Answer, Change, Gap, Inventory, Meter, Projection, Reason, Refusal, Store, Witness,
    project,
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

fn emit(rows: &[Change]) -> Projection {
    project(REQUEST, INVENTORY, &history(), rows).expect("valid ingress")
}

#[test]
fn current_open_cannot_hide_resolution_before_reopen() {
    // Both histories end open at position eight. Only the first resolved at four.
    let first = emit(&changes(Some(State::Resolved)));
    let second = emit(&changes(None));
    assert_eq!(
        first.replay(REQUEST, INVENTORY, &store()),
        (Ok(Answer::Changed(4, State::Resolved)), READ)
    );
    assert_eq!(
        second.replay(REQUEST, INVENTORY, &store()),
        (Ok(Answer::Initial(State::Open)), READ)
    );
}

#[test]
fn inclusive_cut_uses_source_order() {
    let mut rows = changes(Some(State::Resolved));
    rows[5].state = Some(State::Absent);
    rows.reverse();
    assert_eq!(
        emit(&rows).replay(REQUEST, INVENTORY, &store()),
        (Ok(Answer::Changed(7, State::Absent)), READ)
    );
}

fn unknown_without_lookup(rows: &[Change], gap: Gap) {
    assert_eq!(
        emit(rows).replay(REQUEST, INVENTORY, &store()),
        (
            Ok(Answer::Indeterminate(Reason::Coverage(gap))),
            Meter::default()
        )
    );
}

#[test]
fn late_observation_leaves_a_gap() {
    let mut rows = changes(Some(State::Resolved));
    rows[2].observed = 11;
    unknown_without_lookup(&rows, Gap::Missing(4));
}

#[test]
fn missing_coverage_is_unknown() {
    unknown_without_lookup(&changes(None)[1..], Gap::Missing(2));
}

#[test]
fn ambiguous_position_is_unknown() {
    let mut rows = changes(None).to_vec();
    rows.push(row(4, Some(State::Resolved)));
    unknown_without_lookup(&rows, Gap::Conflict(4));
}

#[test]
fn missing_admission_is_unknown() {
    let p = project(REQUEST, INVENTORY, &history()[..6], &changes(None)).expect("gap");
    assert_eq!(
        p.replay(REQUEST, INVENTORY, &store()),
        (
            Ok(Answer::Indeterminate(Reason::Coverage(Gap::Timeline(
                timeline::Problem::Gap(7)
            )))),
            Meter::default()
        )
    );
}

#[test]
fn missing_initial_witness_has_no_fallback() {
    let empty = Store {
        witness: None,
        ..store()
    };
    assert_eq!(
        emit(&changes(Some(State::Resolved))).replay(REQUEST, INVENTORY, &empty),
        (
            Ok(Answer::Indeterminate(Reason::MissingWitness)),
            Meter {
                attempted: 1,
                ..Meter::default()
            }
        )
    );
}

#[test]
fn denied_read_fetches_nothing() {
    let denied = Store {
        access: Access::Denied,
        ..store()
    };
    assert_eq!(
        emit(&changes(None)).replay(REQUEST, INVENTORY, &denied),
        (
            Ok(Answer::Indeterminate(Reason::Denied)),
            Meter {
                attempted: 1,
                denied: 1,
                ..Meter::default()
            }
        )
    );
}

#[test]
fn undeclared_locator_refused_before_access() {
    let wrong = Store {
        locator: "other",
        ..store()
    };
    assert_eq!(
        emit(&changes(None)).replay(REQUEST, INVENTORY, &wrong),
        (Err(Refusal::Locator), Meter::default())
    );
}

#[test]
fn wrong_witness_revision_refused_after_metered_read() {
    let wrong = Store {
        witness: Some(Witness {
            revision: "r2",
            ..INITIAL
        }),
        ..store()
    };
    assert_eq!(
        emit(&changes(None)).replay(REQUEST, INVENTORY, &wrong),
        (Err(Refusal::Witness), READ)
    );
}

fn refused(request: Request, inventory: Inventory) {
    assert_eq!(
        emit(&changes(None)).replay(request, inventory, &store()),
        (Err(Refusal::Binding), Meter::default())
    );
}

#[test]
fn changed_attempt_is_refused() {
    refused(
        Request {
            subject: Attempt {
                ordinal: 2,
                ..SUBJECT
            },
            ..REQUEST
        },
        INVENTORY,
    );
}

#[test]
fn changed_sequence_is_refused() {
    refused(
        Request {
            boundary: Some(Cut {
                time: 10,
                sequence: 8,
            }),
            ..REQUEST
        },
        INVENTORY,
    );
}

#[test]
fn changed_policy_is_refused() {
    refused(
        Request {
            governing: Policy {
                digest: "p2",
                ..REQUEST.governing
            },
            ..REQUEST
        },
        INVENTORY,
    );
}

#[test]
fn changed_inventory_is_refused() {
    refused(
        REQUEST,
        Inventory {
            custodian: "proposal",
            ..INVENTORY
        },
    );
}

#[test]
fn retained_bytes_include_initial_witness() {
    let p = emit(&changes(Some(State::Resolved)));
    // Independent compact JSON vectors include subject and inventory on the projection.
    let projection = br#"["axio-history/1/checkpoint/1",["sample/project",7,"t1","h","b","integration",1],[10,7],["v1","p1"],["r1","w1","audit",20,5],[10,[[4,"resolved"]]]]"#;
    let witness = br#"[["sample/project",7,"t1","h","b","integration",1],"r1",1,10,"open"]"#;
    assert_eq!(
        p.retained_bytes(&store()).expect("count"),
        (projection.len(), witness.len())
    );
}

#[test]
fn wrong_thread_change_is_refused() {
    let mut rows = changes(None);
    rows[0].subject.thread = "other";
    assert!(matches!(
        project(REQUEST, INVENTORY, &history(), &rows),
        Err(Refusal::Binding)
    ));
}

#[test]
fn expired_inventory_denies_access() {
    let inventory = Inventory {
        expires: 10,
        ..INVENTORY
    };
    let p = project(REQUEST, inventory, &history(), &changes(None)).expect("expired");
    assert_eq!(
        p.replay(REQUEST, inventory, &store()),
        (
            Ok(Answer::Indeterminate(Reason::Expired)),
            Meter {
                attempted: 1,
                denied: 1,
                ..Meter::default()
            }
        )
    );
}

#[test]
fn late_initial_witness_cannot_repair_coverage() {
    let late = Store {
        witness: Some(Witness {
            observed: 11,
            ..INITIAL
        }),
        ..store()
    };
    assert_eq!(
        emit(&changes(None)).replay(REQUEST, INVENTORY, &late),
        (Ok(Answer::Indeterminate(Reason::LateWitness)), READ)
    );
}

#[test]
fn missing_boundary_cannot_synthesize_an_attempt() {
    let request = Request {
        boundary: None,
        ..REQUEST
    };
    let p = project(request, INVENTORY, &history(), &changes(None)).expect("unknown");
    assert_eq!(
        p.replay(request, INVENTORY, &store()),
        (
            Ok(Answer::Indeterminate(Reason::Coverage(Gap::Timeline(
                timeline::Problem::NoBoundary
            )))),
            Meter::default()
        )
    );
}

#[test]
fn incomplete_state_cannot_be_overwritten_by_a_later_change() {
    let mut rows = changes(Some(State::Resolved));
    rows[0].state = Some(State::Indeterminate);
    unknown_without_lookup(&rows, Gap::Unknown(2));
}

#[test]
fn missing_and_conflicting_changes_leave_distinct_evidence_without_access() {
    let missing = emit(&changes(None)[1..]);
    let mut rows = changes(None).to_vec();
    rows.push(row(4, Some(State::Resolved)));
    let conflict = emit(&rows);
    let (gap, gap_meter) = missing.replay(REQUEST, INVENTORY, &store());
    let (dispute, dispute_meter) = conflict.replay(REQUEST, INVENTORY, &store());
    assert_eq!(
        (gap_meter, dispute_meter),
        (Meter::default(), Meter::default())
    );
    assert_ne!(gap, dispute);
    assert_eq!(
        gap,
        Ok(Answer::Indeterminate(Reason::Coverage(Gap::Missing(2))))
    );
    assert_eq!(
        dispute,
        Ok(Answer::Indeterminate(Reason::Coverage(Gap::Conflict(4))))
    );
}

#[test]
fn earliest_thread_defect_is_stable_across_change_order() {
    let mut rows = changes(None).to_vec();
    rows.push(row(4, Some(State::Resolved)));
    rows.push(row(2, Some(State::Indeterminate)));
    let forward = emit(&rows).replay(REQUEST, INVENTORY, &store());
    rows.reverse();
    let reverse = emit(&rows).replay(REQUEST, INVENTORY, &store());
    assert_eq!(forward, reverse);
    assert_eq!(
        forward,
        (
            Ok(Answer::Indeterminate(Reason::Coverage(Gap::Conflict(2)))),
            Meter::default()
        )
    );
    assert_ne!(
        forward,
        emit(&changes(None)[1..]).replay(REQUEST, INVENTORY, &store())
    );
}

#[test]
fn retained_bytes_count_the_gap_reason() {
    let missing = emit(&changes(None)[1..]);
    let projection = br#"["axio-history/1/checkpoint/1",["sample/project",7,"t1","h","b","integration",1],[10,7],["v1","p1"],["r1","w1","audit",20,5],["change_gap",2]]"#;
    assert_eq!(
        missing.retained_bytes(&store()).expect("count"),
        (projection.len(), 68)
    );
}

#[test]
fn earliest_timeline_conflict_is_stable_across_delivery_order() {
    let mut log = history().to_vec();
    log.push(Delivery {
        id: 30,
        ..delivery(3, Source::Runner, Fact::Check(Check::Failed))
    });
    log.push(Delivery {
        id: 50,
        ..delivery(5, Source::Queue, Fact::Queue(Queue::Left))
    });
    let replay = |deliveries: &[Delivery]| {
        project(REQUEST, INVENTORY, deliveries, &changes(None))
            .expect("conflicts are coverage gaps")
            .replay(REQUEST, INVENTORY, &store())
    };
    // Source order puts the failed check before the queue exit in both logs.
    let expected = (
        Ok(Answer::Indeterminate(Reason::Coverage(Gap::Timeline(
            timeline::Problem::Conflict(3),
        )))),
        Meter::default(),
    );
    assert_eq!(replay(&log), expected);
    log.reverse();
    assert_eq!(replay(&log), expected);
}
