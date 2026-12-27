//! Synthetic attempt controls for axio-history/1.
#![forbid(unsafe_code)]

#[path = "../experiments/history/protocol.rs"]
#[expect(
    dead_code,
    reason = "Only share attempt, cut and policy with the separate snapshot control"
)]
mod protocol;
#[path = "../experiments/history/timeline.rs"]
mod timeline;

use protocol::{Attempt, Cut, Policy};
use timeline::{
    Admission, Check, Delivery, Event, Fact, Problem, Queue, Refusal, Replay, Request, Review,
    Source, replay,
};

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

const COMPLETE: Replay = Replay::Observed {
    review: Review::Approved,
    check: Check::Passed,
    queue: Queue::Entered,
    admission: Admission::AdmittedViaQueue,
};

#[test]
fn dismissal_survives_on_unchanged_head_until_reapproval() {
    let [policy, approved, check, dismissed, queued, _, admission] = history();
    let still_dismissed = [
        policy,
        approved,
        check,
        dismissed,
        queued,
        delivery(6, Source::Runner, Fact::Check(Check::Failed)),
        admission,
    ];
    assert_eq!(
        replay(REQUEST, &still_dismissed),
        Ok(Replay::Observed {
            review: Review::Dismissed,
            check: Check::Failed,
            queue: Queue::Entered,
            admission: Admission::AdmittedViaQueue
        })
    );
    assert_eq!(replay(REQUEST, &history()), Ok(COMPLETE));
}

#[test]
fn same_time_order_uses_source_sequence_through_the_inclusive_boundary() {
    let mut events = history().to_vec();
    events.push(delivery(
        8,
        Source::Reviewer,
        Fact::Review(Review::Dismissed),
    ));
    for _ in 0..events.len() {
        events.rotate_left(1);
        assert_eq!(replay(REQUEST, &events), Ok(COMPLETE));
    }
}

#[test]
fn delayed_reapproval_leaves_a_gap_at_admission() {
    let mut rows = history();
    let [_, _, _, _, _, late, _] = &mut rows;
    late.observed = 11;
    assert_eq!(
        replay(REQUEST, &rows),
        Ok(Replay::Indeterminate(Problem::Gap(6)))
    );
}

#[test]
fn redelivery_cannot_overwrite_the_original_observation() {
    let [_, _, _, dismissed, _, _, _] = history();
    let mut events = history().to_vec();
    events.extend([
        dismissed,
        Delivery {
            id: 500,
            ..dismissed
        },
        Delivery {
            observed: 11,
            ..dismissed
        },
    ]);
    assert_eq!(replay(REQUEST, &events), Ok(COMPLETE));
}

#[test]
fn conflicting_duplicate_is_visible_in_either_order() {
    let [_, _, _, mut conflict, _, _, _] = history();
    conflict.event.fact = Fact::Review(Review::Approved);
    let mut events = history().to_vec();
    events.push(conflict);
    let expected = Ok(Replay::Indeterminate(Problem::Conflict(4)));
    assert_eq!(replay(REQUEST, &events), expected);
    events.reverse();
    assert_eq!(replay(REQUEST, &events), expected);
}

#[test]
fn different_delivery_ids_cannot_disambiguate_one_source_position() {
    let mut events = history().to_vec();
    events.push(Delivery {
        id: 500,
        ..delivery(5, Source::Queue, Fact::Queue(Queue::Left))
    });
    assert_eq!(
        replay(REQUEST, &events),
        Ok(Replay::Indeterminate(Problem::Conflict(5)))
    );
}

#[test]
fn reused_delivery_id_cannot_authenticate_different_source_positions() {
    let mut rows = history();
    let [_, approved, _, _, _, _, admission] = &mut rows;
    let reused = approved.id;
    admission.id = reused;
    assert_eq!(
        replay(REQUEST, &rows),
        Ok(Replay::Indeterminate(Problem::DeliveryConflict(reused)))
    );
}

#[test]
fn missing_admission_tail_is_indeterminate() {
    let [policy, approved, check, dismissed, queued, reapproved, _] = history();
    assert_eq!(
        replay(
            REQUEST,
            &[policy, approved, check, dismissed, queued, reapproved]
        ),
        Ok(Replay::Indeterminate(Problem::Gap(7)))
    );
}

#[test]
fn complete_sequence_cannot_substitute_for_missing_admission() {
    let [policy, approved, check, dismissed, queued, reapproved, _] = history();
    let exit = delivery(7, Source::Queue, Fact::Queue(Queue::Left));
    assert_eq!(
        replay(
            REQUEST,
            &[policy, approved, check, dismissed, queued, reapproved, exit]
        ),
        Ok(Replay::Indeterminate(Problem::MissingWitness))
    );
}

#[test]
fn absent_boundary_cannot_be_inferred_from_delivery() {
    assert_eq!(
        replay(
            Request {
                boundary: None,
                ..REQUEST
            },
            &history()
        ),
        Ok(Replay::Indeterminate(Problem::NoBoundary))
    );
}

#[test]
fn changed_attempt_on_same_head_is_refused_for_each_observation() {
    for offset in 0..history().len() {
        let mut events = history();
        for (i, event) in events.iter_mut().enumerate() {
            if i == offset {
                event.event.subject.ordinal = 2;
            }
        }
        assert_eq!(replay(REQUEST, &events), Err(Refusal::Subject));
    }
}

#[test]
fn a_proposed_policy_cannot_establish_its_own_authority() {
    let mut rows = history();
    let [policy, _, _, _, _, _, _] = &mut rows;
    policy.event.source = Source::Proposal;
    assert_eq!(replay(REQUEST, &rows), Err(Refusal::Source));
}

#[test]
fn trusted_sources_cannot_speak_for_another_role() {
    let mut rows = history();
    let [_, _, _, _, _, _, admission] = &mut rows;
    admission.event.source = Source::Runner;
    assert_eq!(replay(REQUEST, &rows), Err(Refusal::Source));
}

#[test]
fn expired_policy_is_refused_at_exclusive_end() {
    let [_, approved, check, dismissed, queued, reapproved, admission] = history();
    let expired = delivery(
        1,
        Source::Custodian,
        Fact::Policy {
            policy: REQUEST.governing,
            start: 5,
            end: 10,
        },
    );
    assert_eq!(
        replay(
            REQUEST,
            &[
                expired, approved, check, dismissed, queued, reapproved, admission
            ]
        ),
        Err(Refusal::Policy)
    );
}

#[test]
fn wrong_governing_digest_is_refused() {
    let governing = Policy {
        digest: "other",
        ..REQUEST.governing
    };
    assert_eq!(
        replay(
            Request {
                governing,
                ..REQUEST
            },
            &history()
        ),
        Err(Refusal::Policy)
    );
}

#[test]
fn a_refusal_is_a_witnessed_outcome() {
    let [policy, approved, check, dismissed, queued, reapproved, _] = history();
    let denied = delivery(7, Source::Gate, Fact::Admission(Admission::Refused));
    assert_eq!(
        replay(
            REQUEST,
            &[
                policy, approved, check, dismissed, queued, reapproved, denied
            ]
        ),
        Ok(Replay::Observed {
            review: Review::Approved,
            check: Check::Passed,
            queue: Queue::Entered,
            admission: Admission::Refused
        })
    );
}

#[test]
fn admission_at_a_different_instant_is_refused() {
    let mut rows = history();
    let [_, _, _, _, _, _, admission] = &mut rows;
    admission.event.time = 9;
    assert_eq!(replay(REQUEST, &rows), Err(Refusal::Boundary));
}

#[test]
fn impossible_observation_clock_is_refused() {
    let mut rows = history();
    let [_, approved, _, _, _, _, _] = &mut rows;
    approved.observed = 9;
    assert_eq!(replay(REQUEST, &rows), Err(Refusal::Clock));
}

#[test]
fn missing_prefix_cannot_be_repaired_by_later_state() {
    let [_, approved, check, dismissed, queued, reapproved, admission] = history();
    assert_eq!(
        replay(
            REQUEST,
            &[approved, check, dismissed, queued, reapproved, admission]
        ),
        Ok(Replay::Indeterminate(Problem::Gap(1)))
    );
}

#[test]
fn source_time_regression_leaves_order_indeterminate() {
    let mut rows = history();
    let [_, _, _, dismissed, _, _, _] = &mut rows;
    dismissed.event.time = 9;
    assert_eq!(
        replay(REQUEST, &rows),
        Ok(Replay::Indeterminate(Problem::Order(4)))
    );
}

#[test]
fn excessive_delivery_count_is_refused_before_replay() {
    let [policy, ..] = history();
    assert_eq!(replay(REQUEST, &vec![policy; 257]), Err(Refusal::Capacity));
}

#[test]
fn alternative_policy_revision_with_same_digest_is_refused() {
    let governing = Policy {
        version: "v2",
        ..REQUEST.governing
    };
    assert_eq!(
        replay(
            Request {
                governing,
                ..REQUEST
            },
            &history()
        ),
        Err(Refusal::Policy)
    );
}

#[test]
fn a_late_conflict_cannot_change_the_at_attempt_result() {
    let mut events = history().to_vec();
    events.push(Delivery {
        observed: 11,
        ..delivery(4, Source::Reviewer, Fact::Review(Review::Approved))
    });
    assert_eq!(replay(REQUEST, &events), Ok(COMPLETE));
}

#[test]
fn zero_is_outside_the_one_based_log() {
    let mut rows = history();
    let [first, ..] = &mut rows;
    first.event.sequence = 0;
    assert_eq!(replay(REQUEST, &rows), Err(Refusal::Boundary));
}

#[test]
fn zero_cannot_name_an_admission_position() {
    let request = Request {
        boundary: Some(Cut {
            time: 10,
            sequence: 0,
        }),
        ..REQUEST
    };
    assert_eq!(replay(request, &history()), Err(Refusal::Boundary));
}
