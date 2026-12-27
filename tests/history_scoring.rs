//! Synthetic masked adjudications for axio-history/1.
#![forbid(unsafe_code)]

#[path = "../experiments/history/protocol.rs"]
#[expect(dead_code, reason = "Share only attempt, cut and state vocabulary")]
mod protocol;
#[path = "../experiments/history/scoring.rs"]
mod scoring;

use protocol::{Attempt, Cut, State};
use scoring::{Answer, Case, Cost, Explanation, Output, Repair, Review, Tally, score};

const WHY: Explanation = Explanation {
    reasons: &["expired", "resolved"],
    verified: &["grant", "review"],
};
const FIX: Repair = Repair {
    scope: "parser",
    tick: 9,
};
const ANSWER: Answer = Answer {
    state: State::Resolved,
    eligible: Some(false),
    explanation: Some(WHY),
    repair: Some(FIX),
};
const ORIGINAL: Output = Output {
    subject: Attempt {
        repository: "sample/project",
        proposal: 7,
        thread: "t1",
        head: "h",
        base: "b",
        integration: "integration",
        ordinal: 1,
    },
    cut: Cut {
        time: 10,
        sequence: 7,
    },
    answer: Some(ANSWER),
    cost: Cost {
        local_bytes: Some(147),
        external_bytes: Some(68),
        attempted: 1,
        denied: 0,
        fetched: 1,
        cents: 5,
    },
};
const CASE: Case = Case {
    subject: ORIGINAL.subject,
    cut: ORIGINAL.cut,
    review: Review {
        first: ANSWER,
        second: ANSWER,
        third: None,
    },
    original: [ORIGINAL; 3],
    day30: [None; 3],
};
const HIT: Tally = Tally {
    matched: 1,
    known: 1,
};
const MISS: Tally = Tally {
    matched: 0,
    known: 1,
};

#[test]
fn normalized_explanation_requires_all_reasons_and_verified_witnesses() {
    for (why, expected) in [
        (
            Explanation {
                reasons: &["resolved", "expired", "expired"],
                verified: &["review", "grant"],
            },
            HIT,
        ),
        (
            Explanation {
                reasons: &["resolved"],
                ..WHY
            },
            MISS,
        ),
        (
            Explanation {
                verified: &["review"],
                ..WHY
            },
            MISS,
        ),
    ] {
        let mut case = CASE;
        let [_, b, _] = &mut case.original;
        b.answer = Some(Answer {
            explanation: Some(why),
            ..ANSWER
        });
        let [a, b, c] = score(&[case]);
        assert_eq!(a, c);
        assert_eq!(a.total.dimensions, [HIT; 3]);
        assert_eq!(b.total.dimensions, [HIT, expected, HIT]);
    }
}

#[test]
fn wrong_scope_or_repair_time_changes_only_remediation() {
    for repair in [
        Repair {
            scope: "lexer",
            ..FIX
        },
        Repair { tick: 8, ..FIX },
        Repair { tick: 10, ..FIX },
    ] {
        let mut case = CASE;
        let [a, _, _] = &mut case.original;
        a.answer = Some(Answer {
            repair: Some(repair),
            ..ANSWER
        });
        let [a, b, c] = score(&[case]);
        assert_eq!(a.total.dimensions, [HIT, HIT, MISS]);
        assert_eq!(b, c);
        assert_eq!(c.total.dimensions, [HIT; 3]);
    }
}

#[test]
fn mismatches_are_refusals_and_missing_attempts_stay_in_census() {
    let mut case = CASE;
    let [a, b, c] = &mut case.original;
    a.subject.ordinal += 1;
    b.cut.sequence += 1;
    c.answer = None;
    let [a, b, c] = score(&[case]);
    assert_eq!(
        [a.total.refused, b.total.refused, c.total.refused],
        [1, 1, 0]
    );
    for card in [a, b, c] {
        assert_eq!(card.total.dimensions, [MISS; 3]);
        assert_eq!(card.total.lost, 1);
        assert_eq!(card.attempts.len(), 1);
    }
}

#[test]
fn expired_grant_makes_an_eligible_prediction_false() {
    let mut case = CASE;
    let [_, _, c] = &mut case.original;
    c.answer = Some(Answer {
        eligible: Some(true),
        ..ANSWER
    });
    let [a, b, c] = score(&[case]);
    assert_eq!(c.total.false_eligible, 1);
    assert_eq!(c.total.dimensions, [MISS, HIT, HIT]);
    assert_eq!(a, b);
    assert_eq!(a.total.false_eligible, 0);
}

#[test]
fn unresolved_review_preserves_uncertainty_by_proposal() {
    let mut disputed = CASE;
    disputed.subject.ordinal = 2;
    for output in &mut disputed.original {
        output.subject = disputed.subject;
    }
    disputed.review.second.state = State::Open;
    disputed.review.third = Some(Answer {
        state: State::Indeterminate,
        ..ANSWER
    });
    let [a, _, _] = score(&[CASE, disputed]);
    assert_eq!(a.total.disagreements, 1);
    assert_eq!(a.total.unresolved, 1);
    assert_eq!(a.total.false_certain, 1);
    assert_eq!(
        a.total.dimensions,
        [
            HIT,
            Tally {
                matched: 2,
                known: 2
            },
            Tally {
                matched: 2,
                known: 2
            }
        ]
    );
    assert_eq!(a.clusters.len(), 1);
    assert_eq!(a.clusters.get(&("sample/project", 7)), Some(&a.total));
    disputed.review.third = Some(ANSWER);
    let [resolved, _, _] = score(&[disputed]);
    assert_eq!(resolved.total.disagreements, 1);
    assert_eq!(resolved.total.unresolved, 0);
    assert_eq!(resolved.total.dimensions, [HIT; 3]);
}

#[test]
fn empty_rates_are_unavailable() {
    for card in score(&[]) {
        assert_eq!(card.total.dimensions.map(Tally::rate), [None; 3]);
        assert_eq!(card.recovery.rate(), None);
    }
    assert_eq!(HIT.rate(), Some((1, 1)));
    assert_eq!(MISS.rate(), Some((0, 1)));
}

#[test]
fn later_corroboration_cannot_rewrite_original_scores_or_cost() {
    let mut case = CASE;
    let [_, _, c] = &mut case.original;
    c.answer = None;
    c.cost = Cost::default();
    let [_, _, before] = score(&[case]);
    for (state, count) in [
        (State::Resolved, 1),
        (State::Open, 0),
        (State::Indeterminate, 0),
    ] {
        case.day30 = [
            None,
            None,
            Some(Output {
                answer: Some(Answer { state, ..ANSWER }),
                ..ORIGINAL
            }),
        ];
        let [_, _, after] = score(&[case]);
        assert_eq!(after.total, before.total);
        assert_eq!(after.total.dimensions, [MISS; 3]);
        assert_eq!(after.attempts, before.attempts);
        assert_eq!(
            after.recovery,
            Tally {
                matched: count,
                known: 1
            }
        );
        assert_eq!(after.later.cents, 5);
    }
}

#[test]
fn retained_store_and_failed_reads_still_cost() {
    let mut case = CASE;
    let [a, b, c] = &mut case.original;
    a.cost = Cost::default();
    b.answer = None;
    b.cost = Cost {
        denied: 1,
        fetched: 0,
        cents: 0,
        ..ORIGINAL.cost
    };
    c.answer = None;
    let [a, b, c] = score(&[case]);
    assert_eq!(a.total.bytes, None);
    assert_eq!(b.total.bytes, Some(215));
    assert_eq!(
        (
            b.total.attempted,
            b.total.denied,
            b.total.fetched,
            b.total.cents
        ),
        (1, 1, 0, 0)
    );
    assert_eq!(
        (c.total.bytes, c.total.fetched, c.total.cents),
        (Some(215), 1, 5)
    );
}

#[test]
fn unmeasured_bytes_and_unknown_truth_survive_aggregation() {
    let mut other = CASE;
    other.subject.proposal = 8;
    for arm in &mut other.original {
        arm.subject = other.subject;
        arm.cost.local_bytes = None;
    }
    other.review.first.eligible = None;
    other.review.second.eligible = None;
    for cases in [[CASE, other], [other, CASE]] {
        let [a, _, _] = score(&cases);
        assert_eq!(a.total.bytes, None);
        assert_eq!(a.total.cents, 10);
        assert_eq!(a.total.false_certain, 1);
        assert_eq!(a.clusters.len(), 2);
        let [decision, _, _] = a.total.bounds();
        assert_eq!(decision, Some((1, 2, 2)));
        let unknown = a
            .clusters
            .get(&("sample/project", 8))
            .map(|s| (s.dimensions, s.bounds()));
        assert_eq!(
            unknown,
            Some((
                [Tally::default(), HIT, HIT],
                [Some((0, 1, 1)), Some((1, 1, 1)), Some((1, 1, 1))]
            ))
        );
    }
}
