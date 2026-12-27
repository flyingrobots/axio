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
    covered: Result<Covered, Gap>,
}

struct Covered {
    initial_time: u64,
    deltas: Vec<(u64, State)>,
}

use timeline::Problem;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gap {
    Timeline(Problem),
    Missing(u64),
    Conflict(u64),
    Unknown(u64),
}

impl Gap {
    fn record(self) -> (&'static str, Option<u64>) {
        match self {
            Self::Timeline(Problem::NoBoundary) => ("no_boundary", None),
            Self::Timeline(Problem::Gap(n)) => ("timeline_gap", Some(n)),
            Self::Timeline(Problem::Order(n)) => ("timeline_order", Some(n)),
            Self::Timeline(Problem::Conflict(n)) => ("timeline_conflict", Some(n)),
            Self::Timeline(Problem::DeliveryConflict(id)) => ("delivery_conflict", Some(id)),
            Self::Timeline(Problem::MissingWitness) => ("timeline_witness", None),
            Self::Missing(n) => ("change_gap", Some(n)),
            Self::Conflict(n) => ("change_conflict", Some(n)),
            Self::Unknown(n) => ("change_unknown", Some(n)),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Initial(State),
    Changed(u64, State),
    Indeterminate(Reason),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Reason {
    Coverage(Gap),
    Denied,
    Expired,
    MissingWitness,
    LateWitness,
    UnknownWitness,
}

pub(super) fn project(
    request: Request,
    inventory: Inventory,
    log: &[Delivery],
    rows: &[Change],
) -> Result<Projection, Refusal> {
    if rows.len() > 256 || log.len() > 256 {
        return Err(Refusal::Timeline(timeline::Refusal::Capacity));
    }
    // Stabilize which timeline conflict is encountered first across permutations.
    let mut ordered = log.to_vec();
    ordered.sort_by_key(|delivery| (delivery.event.sequence, delivery.id));
    let timeline = timeline::replay(request, &ordered).map_err(Refusal::Timeline)?;
    let covered = match request.boundary {
        None => Err(Gap::Timeline(Problem::NoBoundary)),
        Some(cut) => coverage(request.subject, cut, timeline, &ordered, rows)?,
    };
    Ok(Projection {
        request,
        inventory,
        covered,
    })
}

fn coverage(
    subject: Attempt,
    cut: super::protocol::Cut,
    timeline: timeline::Replay,
    log: &[Delivery],
    rows: &[Change],
) -> Result<Result<Covered, Gap>, Refusal> {
    let visible = rows
        .iter()
        .filter(|row| row.observed <= cut.time && row.sequence <= cut.sequence);
    if visible
        .clone()
        .any(|row| row.subject != subject || row.sequence < 2)
    {
        return Err(Refusal::Binding);
    }
    let mut changes = std::collections::BTreeMap::new();
    for row in visible {
        if log.iter().any(|entry| {
            entry.observed <= cut.time
                && entry.event.sequence == row.sequence
                && entry.event.time > row.observed
        }) {
            return Err(Refusal::Timeline(timeline::Refusal::Clock));
        }
        let value = changes.entry(row.sequence).or_insert(Ok(row.state));
        if *value != Ok(row.state) {
            *value = Err(Gap::Conflict(row.sequence));
        }
    }
    if let timeline::Replay::Indeterminate(problem) = timeline {
        return Ok(Err(Gap::Timeline(problem)));
    }
    // Only a complete timeline can reach this bounded sequence walk.
    let Some(first) = log
        .iter()
        .find(|d| d.event.sequence == 1 && d.observed <= cut.time)
    else {
        return Ok(Err(Gap::Timeline(Problem::Gap(1))));
    };
    let mut deltas = Vec::new();
    for n in 2..=cut.sequence {
        match changes.get(&n) {
            None => return Ok(Err(Gap::Missing(n))),
            Some(Err(gap)) => return Ok(Err(*gap)),
            Some(Ok(Some(State::Indeterminate))) => return Ok(Err(Gap::Unknown(n))),
            Some(Ok(Some(state))) => deltas.push((n, *state)),
            Some(Ok(None)) => {}
        }
    }
    Ok(Ok(Covered {
        initial_time: first.event.time,
        deltas,
    }))
}

impl Projection {
    pub(super) fn replay(
        &self,
        request: Request,
        inventory: Inventory,
        store: &Store,
    ) -> (Result<Answer, Refusal>, Meter) {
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
    ) -> Result<Answer, Refusal> {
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
        let covered = match &self.covered {
            Err(gap) => return Ok(Answer::Indeterminate(Reason::Coverage(*gap))),
            Ok(covered) => covered,
        };
        let cut = request.boundary.ok_or(Refusal::Binding)?;
        meter.attempted = 1;
        if matches!(store.access, Access::Denied) || cut.time >= inventory.expires {
            meter.denied = 1;
            return Ok(Answer::Indeterminate(if cut.time >= inventory.expires {
                Reason::Expired
            } else {
                Reason::Denied
            }));
        }
        let Some(initial) = store.witness else {
            return Ok(Answer::Indeterminate(Reason::MissingWitness));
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
        if initial.observed > cut.time {
            return Ok(Answer::Indeterminate(Reason::LateWitness));
        }
        if initial.state == State::Indeterminate {
            return Ok(Answer::Indeterminate(Reason::UnknownWitness));
        }
        Ok(match covered.deltas.last() {
            Some((n, state)) => Answer::Changed(*n, *state),
            None => Answer::Initial(initial.state),
        })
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
            match &self.covered {
                Err(gap) => serde_json::to_value(gap.record())?,
                Ok(coverage) => serde_json::to_value((
                    coverage.initial_time,
                    coverage
                        .deltas
                        .iter()
                        .map(|(seq, s)| (*seq, label(*s)))
                        .collect::<Vec<_>>(),
                ))?,
            },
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
