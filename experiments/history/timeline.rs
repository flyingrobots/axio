//! Offline, single-attempt event replay for axio-history/1.
use super::protocol::{Attempt, Cut, Policy};

#[derive(Clone, Copy)]
pub(super) struct Request {
    pub subject: Attempt,
    pub boundary: Option<Cut>,
    pub governing: Policy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Review {
    Approved,
    Dismissed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Check {
    Passed,
    Failed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Queue {
    Entered,
    Left,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admission {
    AdmittedViaQueue,
    Refused,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    Reviewer,
    Custodian,
    Queue,
    Gate,
    Runner,
    Proposal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fact {
    Review(Review),
    Policy {
        policy: Policy,
        start: u64,
        end: u64,
    },
    Queue(Queue),
    Check(Check),
    Admission(Admission),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Event {
    pub subject: Attempt,
    pub sequence: u64,
    pub time: u64,
    pub source: Source,
    pub fact: Fact,
}

#[derive(Clone, Copy)]
pub(super) struct Delivery {
    pub id: u64,
    pub observed: u64,
    pub event: Event,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) enum Replay {
    Observed {
        review: Review,
        check: Check,
        queue: Queue,
        admission: Admission,
    },
    Indeterminate(Problem),
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) enum Problem {
    NoBoundary,
    Gap(u64),
    Order(u64),
    Conflict(u64),
    DeliveryConflict(u64),
    MissingWitness,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    Subject,
    Source,
    Policy,
    Boundary,
    Clock,
    Capacity,
}

impl Fact {
    fn source(self) -> Source {
        match self {
            Self::Review(_) => Source::Reviewer,
            Self::Policy { .. } => Source::Custodian,
            Self::Queue(_) => Source::Queue,
            Self::Check(_) => Source::Runner,
            Self::Admission(_) => Source::Gate,
        }
    }
}

impl Delivery {
    fn validate(self, request: Request, cut: Cut) -> Result<(), Refusal> {
        let event = self.event;
        if event.subject != request.subject {
            return Err(Refusal::Subject);
        }
        if event.source != event.fact.source() {
            return Err(Refusal::Source);
        }
        if event.time > self.observed {
            return Err(Refusal::Clock);
        }
        match event.fact {
            Fact::Policy { policy, start, end }
                if policy != request.governing || !(start..end).contains(&cut.time) =>
            {
                Err(Refusal::Policy)
            }
            Fact::Admission(_) if event.time != cut.time || event.sequence != cut.sequence => {
                Err(Refusal::Boundary)
            }
            _ if event.sequence == 0 => Err(Refusal::Boundary),
            _ => Ok(()),
        }
    }
}

#[derive(Default)]
struct Witnesses {
    review: Option<Review>,
    check: Option<Check>,
    queue: Option<Queue>,
    admission: Option<Admission>,
    policy: Option<Policy>,
}

impl Witnesses {
    fn apply(&mut self, fact: Fact) {
        match fact {
            Fact::Policy { policy, .. } => self.policy = Some(policy),
            Fact::Review(review) => self.review = Some(review),
            Fact::Check(check) => self.check = Some(check),
            Fact::Queue(queue) => self.queue = Some(queue),
            Fact::Admission(admission) => self.admission = Some(admission),
        }
    }

    fn result(self) -> Replay {
        match (
            self.review,
            self.check,
            self.queue,
            self.admission,
            self.policy,
        ) {
            (Some(review), Some(check), Some(queue), Some(admission), Some(_)) => {
                Replay::Observed {
                    review,
                    check,
                    queue,
                    admission,
                }
            }
            _ => Replay::Indeterminate(Problem::MissingWitness),
        }
    }
}

/// Replay only deliveries visible at the independently supplied cut. Each
/// attempt has one contiguous source log beginning at one. Transport retries
/// can have new delivery IDs and observation times without changing an event.
pub(super) fn replay(request: Request, input: &[Delivery]) -> Result<Replay, Refusal> {
    use std::collections::BTreeMap;

    let Some(cut) = request.boundary else {
        return Ok(Replay::Indeterminate(Problem::NoBoundary));
    };
    if input.len() > 256 {
        return Err(Refusal::Capacity);
    }
    if cut.sequence == 0 {
        return Err(Refusal::Boundary);
    }
    let visible = input
        .iter()
        .filter(|row| row.observed <= cut.time && row.event.sequence <= cut.sequence);
    // Check bindings before interpreting any gaps or duplicate evidence.
    for row in visible.clone() {
        row.validate(request, cut)?;
    }
    let mut deliveries = BTreeMap::new();
    let mut events = BTreeMap::new();
    for row in visible {
        let sequence = row.event.sequence;
        if events
            .insert(sequence, row.event)
            .is_some_and(|prior| prior != row.event)
        {
            return Ok(Replay::Indeterminate(Problem::Conflict(sequence)));
        }
        if deliveries
            .insert(row.id, sequence)
            .is_some_and(|prior| prior != sequence)
        {
            return Ok(Replay::Indeterminate(Problem::DeliveryConflict(row.id)));
        }
    }
    let mut witnesses = Witnesses::default();
    let mut last_time = 0;
    // The first missing position stops even a cut with an enormous sequence.
    for sequence in 1..=cut.sequence {
        let Some(event) = events.get(&sequence) else {
            return Ok(Replay::Indeterminate(Problem::Gap(sequence)));
        };
        if event.time < last_time {
            return Ok(Replay::Indeterminate(Problem::Order(sequence)));
        }
        last_time = event.time;
        witnesses.apply(event.fact);
    }
    Ok(witnesses.result())
}
