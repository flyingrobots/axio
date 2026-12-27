//! Arm C controls. Both inventories answer the same historical question.
#[path = "../experiments/history/ordinary.rs"]
mod ordinary;
#[path = "../experiments/history/protocol.rs"]
mod protocol;

use ordinary::{Access, Assessment, Inventory, Record, Request, Score, freeze};
use protocol::{Attempt, Authority, Cut, Evidence, Policy, Refusal, State};

const T: u64 = 100;
const DAY_30: u64 = 2_592_100;
const POLICY: Policy = Policy {
    version: "v1",
    digest: "trusted",
};
const REQUEST: Request = Request {
    subject: Attempt {
        repository: "example/project",
        proposal: 3,
        thread: "a",
        head: "h",
        base: "b",
        integration: "i",
        ordinal: 1,
    },
    cut: Cut {
        time: T,
        sequence: 19,
    },
    authority: Authority::Governing {
        policy: POLICY,
        start: 0,
        end: 101,
    },
};

fn record(at: u64, state: State) -> Record {
    Record {
        revision: "archive-1",
        access: Access::Permitted,
        retrieved_at: Some(at),
        cost_cents: 7,
        snapshot: Some(Evidence {
            subject: REQUEST.subject,
            cut: REQUEST.cut,
            policy: POLICY,
            captured: Some(state),
            complete: true,
        }),
    }
}

fn score(when: Assessment, as_of: u64, records: &[Record]) -> Score {
    freeze(REQUEST, when, Some(Inventory { as_of, records })).score()
}

#[test]
fn inclusive_deadlines_keep_the_same_attempt_boundary() {
    let actual = [
        score(Assessment::Original, T, &[record(T, State::Open)]),
        score(Assessment::Day30, DAY_30, &[record(DAY_30, State::Absent)]),
    ];
    assert_eq!(
        actual,
        [Score::Answer(State::Open), Score::Answer(State::Absent)]
    );
}

#[test]
fn retrieval_one_second_late_cannot_supply_either_answer() {
    let actual = [
        score(Assessment::Original, T, &[record(T + 1, State::Resolved)]),
        score(
            Assessment::Day30,
            DAY_30,
            &[record(DAY_30 + 1, State::Open)],
        ),
    ];
    assert_eq!(actual, [Score::Unavailable, Score::Unavailable]);
}

#[test]
fn correction_changes_only_the_later_score() {
    let mut records = [record(T, State::Open)];
    let original = freeze(
        REQUEST,
        Assessment::Original,
        Some(Inventory {
            as_of: T,
            records: &records,
        }),
    );
    let before = score(Assessment::Day30, DAY_30, &records);
    records.fill(Record {
        revision: "archive-2",
        ..record(DAY_30, State::Resolved)
    });
    let after = score(Assessment::Day30, DAY_30, &records);
    assert_eq!(
        [original.score(), before, after],
        [
            Score::Answer(State::Open),
            Score::Answer(State::Open),
            Score::Answer(State::Resolved)
        ]
    );
    assert_eq!(
        original
            .records()
            .map(|r| (r.revision, r.access, r.retrieved_at, r.cost_cents))
            .collect::<Vec<_>>(),
        [("archive-1", Access::Permitted, Some(T), 7)]
    );
}

#[test]
fn conflicting_corrections_have_no_order_preference() {
    let a = record(DAY_30, State::Open);
    let b = Record {
        revision: "other",
        ..record(DAY_30, State::Resolved)
    };
    assert_eq!(
        [
            score(Assessment::Day30, DAY_30, &[a, b]),
            score(Assessment::Day30, DAY_30, &[b, a])
        ],
        [Score::Conflict, Score::Conflict]
    );
}

#[test]
fn unknown_original_access_stays_unknown_even_with_later_proof() {
    let later = record(DAY_30, State::Resolved);
    let unknown = Record {
        access: Access::Unknown,
        ..record(T, State::Resolved)
    };
    assert_eq!(
        [
            score(Assessment::Original, T, &[unknown]),
            score(Assessment::Day30, DAY_30, &[later])
        ],
        [Score::Unavailable, Score::Answer(State::Resolved)]
    );
}

#[test]
fn unavailable_witness_blocks_certainty() {
    let a = record(T, State::Resolved);
    let denied = Record {
        access: Access::Denied,
        snapshot: None,
        ..a
    };
    let undated = Record {
        retrieved_at: None,
        ..a
    };
    let missing = Record {
        snapshot: None,
        ..a
    };
    assert_eq!(
        [
            score(Assessment::Original, T, &[a, denied]),
            score(Assessment::Original, T, &[undated]),
            score(Assessment::Original, T, &[missing]),
            score(Assessment::Original, T, &[])
        ],
        [
            Score::Unavailable,
            Score::Unavailable,
            Score::Unavailable,
            Score::Unavailable
        ]
    );
}

#[test]
fn missing_original_inventory_cannot_borrow_later_proof() {
    let original = freeze(REQUEST, Assessment::Original, None);
    let later = score(Assessment::Day30, DAY_30, &[record(T, State::Open)]);
    assert_eq!(
        [original.score(), later],
        [Score::Missing, Score::Answer(State::Open)]
    );
}

#[test]
fn later_inventory_cannot_be_relabelled_as_original() {
    assert_eq!(
        score(Assessment::Original, DAY_30, &[record(T, State::Resolved)]),
        Score::WrongInventory
    );
}

#[test]
fn incomplete_snapshot_cannot_prove_absence() {
    let mut a = record(T, State::Absent);
    if let Some(e) = &mut a.snapshot {
        e.complete = false;
    }
    assert_eq!(score(Assessment::Original, T, &[a]), Score::Unavailable);
}

#[test]
fn invalid_binding_survives_a_conflict() {
    let mut bad = record(T, State::Open);
    if let Some(e) = &mut bad.snapshot {
        e.cut.sequence = 20;
    }
    assert_eq!(
        score(
            Assessment::Original,
            T,
            &[record(T, State::Resolved), record(T, State::Open), bad]
        ),
        Score::Refused(Refusal::Cut)
    );
}

#[test]
fn proposal_authority_is_refused() {
    let records = [record(T, State::Resolved)];
    let result = freeze(
        Request {
            authority: Authority::Proposal,
            ..REQUEST
        },
        Assessment::Original,
        Some(Inventory {
            as_of: T,
            records: &records,
        }),
    );
    assert_eq!(result.score(), Score::Refused(Refusal::Authority));
}

#[test]
fn unrepresentable_follow_up_cannot_wrap() {
    let request = Request {
        cut: Cut {
            time: u64::MAX,
            sequence: 1,
        },
        ..REQUEST
    };
    assert_eq!(
        freeze(request, Assessment::Day30, None).score(),
        Score::Overflow
    );
}

#[test]
fn excluded_payloads_leave_only_retrieval_metadata() {
    let a = record(T, State::Open);
    let records = [
        Record {
            access: Access::Denied,
            ..a
        },
        Record {
            access: Access::Unknown,
            ..a
        },
        Record {
            retrieved_at: None,
            ..a
        },
        record(T + 1, State::Open),
    ];
    let original = freeze(
        REQUEST,
        Assessment::Original,
        Some(Inventory {
            as_of: T,
            records: &records,
        }),
    );
    assert_eq!(
        original
            .records()
            .map(|r| (r.access, r.retrieved_at, r.cost_cents, r.snapshot.is_some()))
            .collect::<Vec<_>>(),
        [
            (Access::Denied, Some(T), 7, false),
            (Access::Unknown, Some(T), 7, false),
            (Access::Permitted, None, 7, false),
            (Access::Permitted, Some(T + 1), 7, false)
        ]
    );
}
