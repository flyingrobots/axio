//! Observer A owns the single-attempt wire record for the offline timeline.
use super::protocol::State;
use super::timeline::{
    self, Admission, Check, Delivery, Event, Fact, Queue, Replay, Request, Review, Source,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Error {
    Capacity,
    Inventory,
    Binding,
    Schema,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Record {
    pub bytes: Vec<u8>,
    pub verdict: Replay,
    pub thread: State,
}

// Declaration order defines the compact encoding. Only the independently
// supplied subject and policy can contribute identifiers to an accepted record.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stream<'a> {
    boundary: Option<Boundary>,
    changes: Vec<Change>,
    deliveries: Vec<Row<'a>>,
    governing: Governing<'a>,
    inventory: Inventory<'a>,
    schema: &'a str,
    subject: Subject<'a>,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Boundary {
    sequence: u64,
    time: u64,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Subject<'a> {
    base: &'a str,
    head: &'a str,
    integration: &'a str,
    ordinal: u64,
    proposal: u64,
    repository: &'a str,
    thread: &'a str,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Governing<'a> {
    digest: &'a str,
    version: &'a str,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory<'a> {
    cents: u64,
    custodian: &'a str,
    expires: u64,
    locator: &'a str,
    revision: &'a str,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row<'a> {
    id: u64,
    observed: u64,
    payload: Payload,
    sequence: u64,
    source: &'a str,
    time: u64,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Payload {
    Policy { end: u64, start: u64 },
    Approved,
    Dismissed,
    Passed,
    Failed,
    Entered,
    Left,
    AdmittedViaQueue,
    Refused,
}

impl Stream<'_> {
    fn check(&self, request: Request) -> Result<(), Error> {
        if self.schema != "axio-history/1/reference/1" {
            return Err(Error::Schema);
        }
        if self.deliveries.len() > 256 || self.changes.len() > 256 {
            return Err(Error::Capacity);
        }
        let attempt = request.subject;
        let subject = Subject {
            base: attempt.base,
            head: attempt.head,
            integration: attempt.integration,
            ordinal: attempt.ordinal,
            proposal: attempt.proposal,
            repository: attempt.repository,
            thread: attempt.thread,
        };
        let boundary = request.boundary.map(|cut| Boundary {
            time: cut.time,
            sequence: cut.sequence,
        });
        if self.subject != subject
            || self.boundary != boundary
            || self.governing.version != request.governing.version
            || self.governing.digest != request.governing.digest
            || self.inventory.custodian != "audit"
            || self.inventory.revision != "r1"
            || self.inventory.locator != "w1"
        {
            return Err(Error::Binding);
        }
        Ok(())
    }
}

impl Row<'_> {
    // Validate provenance even for deliveries invisible at the requested cut.
    fn delivery(&self, request: Request) -> Result<Delivery, Error> {
        let (source, fact) = match (self.source, self.payload) {
            ("custodian", Payload::Policy { start, end }) => (
                Source::Custodian,
                Fact::Policy {
                    policy: request.governing,
                    start,
                    end,
                },
            ),
            ("reviewer", Payload::Approved) => (Source::Reviewer, Fact::Review(Review::Approved)),
            ("reviewer", Payload::Dismissed) => (Source::Reviewer, Fact::Review(Review::Dismissed)),
            ("runner", Payload::Passed) => (Source::Runner, Fact::Check(Check::Passed)),
            ("runner", Payload::Failed) => (Source::Runner, Fact::Check(Check::Failed)),
            ("queue", Payload::Entered) => (Source::Queue, Fact::Queue(Queue::Entered)),
            ("queue", Payload::Left) => (Source::Queue, Fact::Queue(Queue::Left)),
            ("gate", Payload::AdmittedViaQueue) => {
                (Source::Gate, Fact::Admission(Admission::AdmittedViaQueue))
            }
            ("gate", Payload::Refused) => (Source::Gate, Fact::Admission(Admission::Refused)),
            _ => return Err(Error::Binding),
        };
        if self.sequence == 0 || self.time > self.observed {
            return Err(Error::Binding);
        }
        Ok(Delivery {
            id: self.id,
            observed: self.observed,
            event: Event {
                subject: request.subject,
                sequence: self.sequence,
                time: self.time,
                source,
                fact,
            },
        })
    }
}

/// The custodian supplies the expected BLAKE3 digest separately. Never return
/// parser diagnostics or a partial export when an input is refused.
pub(super) fn retain(
    request: Request,
    inventory: blake3::Hash,
    input: &[u8],
) -> Result<Record, Error> {
    if input.len() > 65536 {
        return Err(Error::Capacity);
    }
    let stream: Stream<'_> = serde_json::from_slice(input).map_err(|_| Error::Schema)?;
    stream.check(request)?;
    if blake3::hash(input) != inventory {
        return Err(Error::Inventory);
    }
    let deliveries = stream
        .deliveries
        .iter()
        .map(|row| row.delivery(request))
        .collect::<Result<Vec<_>, _>>()?;
    // Reject alternative representations such as positional arrays for objects.
    let bytes = serde_json::to_vec(&stream).map_err(|_| Error::Schema)?;
    if bytes != input {
        return Err(Error::Schema);
    }
    let verdict = timeline::replay(request, &deliveries).map_err(|_| Error::Binding)?;
    let thread = stream.thread_state(verdict, &deliveries)?;
    Ok(Record {
        bytes,
        verdict,
        thread,
    })
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    observed: u64,
    sequence: u64,
    state: Observation,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Observation {
    Open,
    Resolved,
    Absent,
    Unchanged,
    Indeterminate,
}

impl Stream<'_> {
    fn thread_state(&self, verdict: Replay, deliveries: &[Delivery]) -> Result<State, Error> {
        use std::collections::BTreeMap;
        let Some(cut) = &self.boundary else {
            return Ok(State::Indeterminate);
        };
        let mut positions = BTreeMap::new();
        let mut ambiguous = false;
        for change in &self.changes {
            if change.sequence == 0 {
                return Err(Error::Binding);
            }
            if change.observed > cut.time || change.sequence > cut.sequence {
                continue;
            }
            if deliveries.iter().any(|row| {
                row.event.sequence == change.sequence
                    && row.observed <= cut.time
                    && row.event.time > change.observed
            }) {
                return Err(Error::Binding);
            }
            ambiguous |= positions
                .insert(change.sequence, change.state)
                .is_some_and(|prior| prior != change.state);
        }
        // A later delta cannot supply an absent initial witness or repair a gap.
        if ambiguous
            || matches!(verdict, Replay::Indeterminate(_))
            || !positions.keys().copied().eq(1..=cut.sequence)
        {
            return Ok(State::Indeterminate);
        }
        let mut state = State::Indeterminate;
        for observation in positions.into_values() {
            state = match observation {
                Observation::Open => State::Open,
                Observation::Resolved => State::Resolved,
                Observation::Absent => State::Absent,
                Observation::Unchanged => state,
                Observation::Indeterminate => return Ok(State::Indeterminate),
            };
            if state == State::Indeterminate {
                return Ok(state);
            }
        }
        Ok(state)
    }
}
