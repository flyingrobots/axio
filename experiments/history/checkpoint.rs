//! Offline Observer B projection for one synthetic attempt.
use super::protocol::{Attempt, State};
use super::timeline::{self, Delivery, Request};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Inventory {
    pub revision: &'static str,
    pub locator: &'static str,
    pub custodian: &'static str,
    pub expires: u64,
    pub cents: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Change {
    pub subject: Attempt,
    pub sequence: u64,
    pub observed: u64,
    pub state: Option<State>,
}

#[derive(Clone, Copy)]
pub(super) struct Witness {
    pub subject: Attempt,
    pub revision: &'static str,
    pub sequence: u64,
    pub observed: u64,
    pub state: State,
}

pub(super) enum Access {
    Permitted,
    Denied,
}

pub(super) struct Store {
    pub locator: &'static str,
    pub access: Access,
    pub witness: Option<Witness>,
}

#[derive(Debug, PartialEq, Eq, Default)]
pub(super) struct Meter {
    pub attempted: u8,
    pub denied: u8,
    pub fetched: u8,
    pub cents: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    Binding,
    Locator,
    Witness,
    Timeline(timeline::Refusal),
}

const VERSION: &str = "axio-history/1/checkpoint/1";

// Only project can issue this in-memory value. No import of untrusted bytes.
pub(super) struct Projection {
    request: Request,
    inventory: Inventory,
    covered: Option<Covered>,
}

struct Covered {
    initial_time: u64,
    deltas: Vec<(u64, State)>,
}

pub(super) fn project(
    request: Request,
    inventory: Inventory,
    log: &[Delivery],
    rows: &[Change],
) -> Result<Projection, Refusal> {
    if rows.len() > 256 {
        return Err(Refusal::Timeline(timeline::Refusal::Capacity));
    }
    let timeline = timeline::replay(request, log).map_err(Refusal::Timeline)?;
    let mut projection = Projection {
        request,
        inventory,
        covered: None,
    };
    let Some(cut) = request.boundary else {
        return Ok(projection);
    };
    let mut changes = std::collections::BTreeMap::new();
    let mut ambiguous = false;
    for row in rows
        .iter()
        .filter(|row| row.observed <= cut.time && row.sequence <= cut.sequence)
    {
        if row.subject != request.subject || row.sequence < 2 {
            return Err(Refusal::Binding);
        }
        // An explicit unchanged row is required even at a non-review position.
        if let Some(previous) = changes.insert(row.sequence, row.state) {
            ambiguous |= previous != row.state;
        }
        ambiguous |= row.state == Some(State::Indeterminate);
        if log.iter().any(|entry| {
            entry.observed <= cut.time
                && entry.event.sequence == row.sequence
                && entry.event.time > row.observed
        }) {
            return Err(Refusal::Timeline(timeline::Refusal::Clock));
        }
    }
    if ambiguous || matches!(timeline, timeline::Replay::Indeterminate(_)) {
        return Ok(projection);
    }
    // The timeline check bounds this range and guarantees an event at one.
    if let Some(first) = log
        .iter()
        .find(|d| d.event.sequence == 1 && d.observed <= cut.time)
        && changes.keys().copied().eq(2..=cut.sequence)
    {
        projection.covered = Some(Covered {
            initial_time: first.event.time,
            deltas: changes
                .into_iter()
                .filter_map(|(sequence, state)| Some((sequence, state?)))
                .collect(),
        });
    }
    Ok(projection)
}

impl Projection {
    pub(super) fn replay(
        &self,
        request: Request,
        inventory: Inventory,
        store: &Store,
    ) -> (Result<State, Refusal>, Meter) {
        let mut meter = Meter::default();
        let result = self.evaluate(request, inventory, store, &mut meter);
        (result, meter)
    }

    fn evaluate(
        &self,
        request: Request,
        inventory: Inventory,
        store: &Store,
        meter: &mut Meter,
    ) -> Result<State, Refusal> {
        if request.subject != self.request.subject
            || request.boundary != self.request.boundary
            || request.governing != self.request.governing
            || inventory != self.inventory
        {
            return Err(Refusal::Binding);
        }
        if store.locator != inventory.locator {
            return Err(Refusal::Locator);
        }
        let (Some(cut), Some(covered)) = (request.boundary, &self.covered) else {
            return Ok(State::Indeterminate);
        };
        meter.attempted = 1;
        if matches!(store.access, Access::Denied) || cut.time >= inventory.expires {
            meter.denied = 1;
            return Ok(State::Indeterminate);
        }
        let Some(initial) = store.witness else {
            return Ok(State::Indeterminate);
        };
        meter.fetched = 1;
        meter.cents = inventory.cents;
        if initial.subject != request.subject
            || initial.sequence != 1
            || initial.revision != inventory.revision
            || initial.observed < covered.initial_time
        {
            return Err(Refusal::Witness);
        }
        if initial.observed > cut.time || initial.state == State::Indeterminate {
            return Ok(State::Indeterminate);
        }
        // Each change gives the absolute new state, so the last one wins.
        Ok(covered
            .deltas
            .last()
            .map_or(initial.state, |(_, state)| *state))
    }

    /// Custodian accounting outside replay, including even inaccessible bytes.
    pub(super) fn retained_bytes(&self, store: &Store) -> serde_json::Result<(usize, usize)> {
        let request = self.request;
        let policy = request.governing;
        let i = self.inventory;
        let projection = serde_json::to_vec(&(
            VERSION,
            subject_key(request.subject),
            request.boundary.map(|c| (c.time, c.sequence)),
            (policy.version, policy.digest),
            (i.revision, i.locator, i.custodian, i.expires, i.cents),
            self.covered.as_ref().map(|coverage| {
                (
                    coverage.initial_time,
                    coverage
                        .deltas
                        .iter()
                        .map(|(seq, s)| (*seq, label(*s)))
                        .collect::<Vec<_>>(),
                )
            }),
        ))?;
        let witness = store
            .witness
            .map(|w| {
                serde_json::to_vec(&(
                    subject_key(w.subject),
                    w.revision,
                    w.sequence,
                    w.observed,
                    label(w.state),
                ))
            })
            .transpose()?;
        Ok((projection.len(), witness.map_or(0, |bytes| bytes.len())))
    }
}

fn label(state: State) -> &'static str {
    match state {
        State::Open => "open",
        State::Resolved => "resolved",
        State::Absent => "absent",
        State::Indeterminate => "indeterminate",
    }
}

fn subject_key(s: Attempt) -> impl serde::Serialize {
    (
        s.repository,
        s.proposal,
        s.thread,
        s.head,
        s.base,
        s.integration,
        s.ordinal,
    )
}
