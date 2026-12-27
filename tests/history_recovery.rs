//! Synthetic paired histories at a fixed admission cut.
#![forbid(unsafe_code)]
#![allow(clippy::expect_used, reason = "Fixture setup should fail loudly")]

#[path = "../experiments/history/protocol.rs"]
#[expect(dead_code, reason = "Only share the thread vocabulary")]
mod protocol;
#[path = "../experiments/history/timeline.rs"]
#[expect(
    dead_code,
    reason = "Use the same affirmative timeline as the reference arm"
)]
mod timeline;

#[path = "../experiments/history/recovery.rs"]
mod recovery;
use protocol::{Attempt, Cut, Policy, State};
use recovery::{Access, Archive, Inventory, Issue, Refusal, Row};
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
fn rows(resolved: bool) -> Vec<Row> {
    let mut events = history().to_vec();
    events.push(delivery(
        8,
        Source::Reviewer,
        Fact::Review(Review::Dismissed),
    ));
    events
        .into_iter()
        .map(|delivery| Row {
            state: match delivery.event.sequence {
                1 | 8 => Some(State::Open),
                4 if resolved => Some(State::Resolved),
                _ => None,
            },
            delivery,
        })
        .collect()
}

fn split(resolved: bool, missing: &[u64]) -> (Archive, Vec<Row>) {
    let (late, initial): (Vec<_>, Vec<_>) = rows(resolved)
        .into_iter()
        .partition(|r| missing.contains(&r.delivery.event.sequence));
    let archive = Archive::freeze(REQUEST, INVENTORY, &initial).expect("valid initial history");
    (archive, late)
}

fn repair(original: &Archive, at: u64, late: &[Row]) -> Archive {
    original
        .recover(REQUEST, INVENTORY, Access::Permitted, at, late)
        .expect("matched recovery")
}

#[test]
fn identical_open_snapshots_hide_a_resolution_until_the_missing_row_arrives() {
    for (resolved, state) in [(false, State::Open), (true, State::Resolved)] {
        let (archive, late) = split(resolved, &[4]);
        assert_eq!(archive.state(), State::Indeterminate);
        assert_eq!(repair(&archive, 11, &late).state(), state);
    }
}

#[test]
fn each_missing_position_from_initial_witness_through_tail_blocks_certainty() {
    for n in 1..=7 {
        let (archive, late) = split(true, &[n]);
        assert_eq!(archive.issues(), [Issue::Missing(n)]);
        assert_eq!(archive.state(), State::Indeterminate);
        assert_eq!(repair(&archive, 11, &late).state(), State::Resolved);
    }
}

#[test]
fn partial_then_repeated_recovery_preserves_prior_bytes_and_dates() {
    let (archive, late) = split(true, &[1, 7]);
    let before = archive.bytes().to_vec();
    assert_ne!(before.as_slice(), &[0_u8; 0]);
    assert_eq!(archive.issues(), [Issue::Missing(1), Issue::Missing(7)]);
    let (first, last) = late.split_at(1);
    let partial = repair(&archive, 12, first);
    assert_eq!(partial.issues(), [Issue::Missing(7)]);
    assert_eq!(partial.state(), State::Indeterminate);
    let intermediate = partial.bytes().to_vec();
    let complete = repair(&partial, 14, last);
    let repeated = repair(&complete, 15, last);
    for (record, date) in [(&partial, 12), (&complete, 14), (&repeated, 15)] {
        assert_eq!(record.assessed(), date);
        assert_eq!(record.detected(), Some(10));
        assert!(record.cut() == REQUEST.boundary.expect("cut"));
        assert!(record.source() == INVENTORY);
        assert_eq!(record.cents(), 5);
        assert_ne!(record.bytes(), before);
    }
    assert_eq!(complete.state(), State::Resolved);
    assert_eq!(repeated.state(), State::Resolved);
    assert_eq!(repeated.issues(), []);
    assert_eq!(archive.state(), State::Indeterminate);
    assert_eq!(archive.bytes(), before);
    assert_eq!(partial.bytes(), intermediate);
}

#[test]
fn late_observation_waits_for_its_actual_date() {
    let (archive, mut late) = split(true, &[4]);
    let row = late.first_mut().expect("missing resolve");
    row.delivery.observed = 13;
    assert_eq!(repair(&archive, 12, &late).state(), State::Indeterminate);
    assert_eq!(repair(&archive, 13, &late).state(), State::Resolved);
    assert!(matches!(
        archive.recover(REQUEST, INVENTORY, Access::Permitted, 10, &late),
        Err(Refusal::Date)
    ));
}

#[test]
fn retries_and_reordering_preserve_the_answer() {
    let (archive, mut late) = split(true, &[1, 2, 3, 4, 5, 6, 7]);
    late.extend_from_within(..);
    for row in late.iter_mut().take(7) {
        row.delivery.id = row.delivery.event.sequence;
    }
    late.reverse();
    for _ in 0..late.len() {
        late.rotate_left(1);
        assert_eq!(repair(&archive, 11, &late).state(), State::Resolved);
    }
}

#[test]
fn contradictory_backfill_remains_unknown_in_both_orders() {
    let (archive, late) = split(true, &[4]);
    let row = *late.first().expect("resolve");
    let mut changed = row;
    changed.state = Some(State::Open);
    changed.delivery.id = 44;
    let mut conflict = row;
    conflict.delivery.event.fact = Fact::Review(Review::Approved);
    let mut reused = row;
    reused.delivery.id = !3;
    for other in [changed, conflict, reused] {
        for pair in [[row, other], [other, row]] {
            let recovered = repair(&archive, 11, &pair);
            assert_eq!(recovered.state(), State::Indeterminate);
            assert_ne!(recovered.issues(), []);
            assert_eq!(repair(&recovered, 12, &late).state(), State::Indeterminate);
        }
    }
}

#[test]
fn mismatched_bindings_refuse_before_access() {
    let (archive, late) = split(true, &[4]);
    for request in [
        Request {
            subject: Attempt {
                ordinal: 2,
                ..SUBJECT
            },
            ..REQUEST
        },
        Request {
            boundary: Some(Cut {
                time: 10,
                sequence: 8,
            }),
            ..REQUEST
        },
        Request {
            governing: Policy {
                version: "v2",
                ..REQUEST.governing
            },
            ..REQUEST
        },
        Request {
            governing: Policy {
                digest: "p2",
                ..REQUEST.governing
            },
            ..REQUEST
        },
    ] {
        assert!(matches!(
            archive.recover(request, INVENTORY, Access::Denied, 11, &late),
            Err(Refusal::Binding)
        ));
    }
    assert!(matches!(
        archive.recover(
            REQUEST,
            Inventory {
                revision: "r2",
                ..INVENTORY
            },
            Access::Denied,
            11,
            &late
        ),
        Err(Refusal::Binding)
    ));
}

#[test]
fn denied_and_expired_reads_leave_the_gap_without_charge() {
    let (archive, late) = split(true, &[4]);
    for (access, at, reason) in [
        (Access::Denied, 11, Issue::Denied),
        (Access::Permitted, 20, Issue::Expired),
    ] {
        let attempt = archive
            .recover(REQUEST, INVENTORY, access, at, &late)
            .expect("valid request");
        assert_eq!(attempt.cents(), 0);
        assert_eq!(attempt.issues(), [Issue::Missing(4), reason]);
        assert_eq!(attempt.state(), State::Indeterminate);
    }
}

#[test]
fn exact_retries_do_not_exhaust_the_archive() {
    let (archive, late) = split(true, &[4]);
    let repeated = vec![*late.first().expect("resolve"); 256];
    assert_eq!(repair(&archive, 11, &repeated).state(), State::Resolved);
}
