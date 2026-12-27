//! Public synthetic controls for the proposed historical protocol.
#![forbid(unsafe_code)]

#[path = "../experiments/history/protocol.rs"]
mod protocol;

use protocol::{Attempt, Authority, Cut, Evidence, Policy, Refusal, State, reconstruct};

const ATTEMPT: Attempt = Attempt {
    repository: "sample/project",
    proposal: 7,
    thread: "t1",
    head: "revision-3",
    base: "base-1",
    integration: "candidate-2",
    ordinal: 4,
};
const CUT: Cut = Cut {
    time: 10,
    sequence: 19,
};
const POLICY: Policy = Policy {
    version: "review/v1",
    digest: "fixture-digest",
};
const GOVERNING: Authority = Authority::Governing {
    policy: POLICY,
    start: 5,
    end: 11,
};
const SNAPSHOT: Evidence = Evidence {
    subject: ATTEMPT,
    cut: CUT,
    policy: POLICY,
    captured: Some(State::Open),
    complete: true,
};

#[test]
fn only_exact_cut_replays() {
    assert_eq!(
        reconstruct(ATTEMPT, CUT, GOVERNING, SNAPSHOT),
        Ok(State::Open)
    );
    for cut in [
        Cut { time: 11, ..CUT },
        Cut {
            sequence: 20,
            ..CUT
        },
    ] {
        assert_eq!(
            reconstruct(ATTEMPT, CUT, GOVERNING, Evidence { cut, ..SNAPSHOT }),
            Err(Refusal::Cut)
        );
    }
}

#[test]
fn a_proposal_cannot_supply_even_an_identical_policy() {
    assert_eq!(
        reconstruct(ATTEMPT, CUT, Authority::Proposal, SNAPSHOT),
        Err(Refusal::Authority)
    );
}

#[test]
fn policy_and_effective_interval_are_bound() {
    for policy in [
        Policy {
            version: "v2",
            ..POLICY
        },
        Policy {
            digest: "another",
            ..POLICY
        },
    ] {
        assert_eq!(
            reconstruct(ATTEMPT, CUT, GOVERNING, Evidence { policy, ..SNAPSHOT }),
            Err(Refusal::Policy)
        );
    }
    for (start, end, expected) in [
        (10, 11, Ok(State::Open)),
        (11, 13, Err(Refusal::Authority)),
        (8, 10, Err(Refusal::Authority)),
    ] {
        assert_eq!(
            reconstruct(
                ATTEMPT,
                CUT,
                Authority::Governing {
                    policy: POLICY,
                    start,
                    end
                },
                SNAPSHOT
            ),
            expected,
            "authority interval [{start}, {end})"
        );
    }
}

#[test]
fn a_different_attempt_cannot_reuse_the_snapshot() {
    for subject in [
        Attempt {
            repository: "other",
            ..ATTEMPT
        },
        Attempt {
            proposal: 8,
            ..ATTEMPT
        },
        Attempt {
            thread: "t2",
            ..ATTEMPT
        },
        Attempt {
            head: "new",
            ..ATTEMPT
        },
        Attempt {
            base: "new",
            ..ATTEMPT
        },
        Attempt {
            integration: "new",
            ..ATTEMPT
        },
        Attempt {
            ordinal: 5,
            ..ATTEMPT
        },
    ] {
        assert_eq!(
            reconstruct(
                ATTEMPT,
                CUT,
                GOVERNING,
                Evidence {
                    subject,
                    ..SNAPSHOT
                }
            ),
            Err(Refusal::Subject)
        );
    }
}

#[test]
fn absence_requires_positive_coverage() {
    for captured in [
        None,
        Some(State::Absent),
        Some(State::Resolved),
        Some(State::Open),
    ] {
        for complete in [true, false] {
            let expected = if complete {
                captured.unwrap_or(State::Indeterminate)
            } else {
                State::Indeterminate
            };
            assert_eq!(
                reconstruct(
                    ATTEMPT,
                    CUT,
                    GOVERNING,
                    Evidence {
                        captured,
                        complete,
                        ..SNAPSHOT
                    }
                ),
                Ok(expected)
            );
        }
    }
}
