//! Arm C ordinary records for a single historical assessment.
use super::protocol::{Attempt, Authority, Cut, Evidence, Refusal, State};

#[derive(Clone, Copy)]
pub(super) struct Request {
    pub subject: Attempt,
    pub cut: Cut,
    pub authority: Authority,
}

#[derive(Clone, Copy)]
pub(super) enum Assessment {
    Original,
    Day30,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Permitted,
    Denied,
    Unknown,
}

#[derive(Clone, Copy)]
pub(super) struct Record {
    pub revision: &'static str,
    pub access: Access,
    pub retrieved_at: Option<u64>,
    pub cost_cents: u64,
    pub snapshot: Option<Evidence>,
}

pub(super) struct Inventory<'a> {
    pub as_of: u64,
    pub records: &'a [Record],
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Score {
    Answer(State),
    Missing,
    Unavailable,
    Conflict,
    WrongInventory,
    Refused(Refusal),
    Overflow,
}

/// One immutable assessment. The source inventory may subsequently change.
pub(super) struct Frozen {
    request: Request,
    deadline: Option<u64>,
    as_of: Option<u64>,
    records: Box<[Record]>,
}

pub(super) fn freeze(
    request: Request,
    when: Assessment,
    inventory: Option<Inventory<'_>>,
) -> Frozen {
    const THIRTY_DAYS: u64 = 30 * 24 * 60 * 60;
    let attempt = request.cut.time;
    let deadline = match when {
        Assessment::Original => Some(attempt),
        Assessment::Day30 => attempt.checked_add(THIRTY_DAYS),
    };
    let as_of = inventory.as_ref().map(|i| i.as_of);
    let records = inventory
        .into_iter()
        .flat_map(|i| i.records)
        .copied()
        .map(|mut record| {
            let timely =
                matches!((record.retrieved_at, deadline), (Some(t), Some(end)) if t <= end);
            if as_of != deadline || record.access != Access::Permitted || !timely {
                record.snapshot = None;
            }
            record
        })
        .collect();
    Frozen {
        request,
        deadline,
        as_of,
        records,
    }
}

impl Frozen {
    pub(super) fn records(&self) -> impl Iterator<Item = &Record> {
        self.records.iter()
    }

    pub(super) fn score(&self) -> Score {
        match (self.deadline, self.as_of) {
            (None, _) => Score::Overflow,
            (_, None) => Score::Missing,
            (Some(end), Some(time)) if time != end => Score::WrongInventory,
            (Some(_), Some(_)) => self.consensus().unwrap_or_else(Score::Refused),
        }
    }

    // Inspect every permitted witness, even after a gap or disagreement.
    // Invalid bindings take precedence over an indeterminate result.
    fn consensus(&self) -> Result<Score, Refusal> {
        let mut answer = None;
        let mut conflict = false;
        let mut gap = false;
        let Request {
            subject,
            cut,
            authority,
        } = self.request;
        for record in self.records() {
            let Some(snapshot) = record.snapshot else {
                gap = true;
                continue;
            };
            match super::protocol::reconstruct(subject, cut, authority, snapshot)? {
                State::Indeterminate => gap = true,
                state => {
                    conflict |= answer.is_some_and(|previous| previous != state);
                    answer = Some(state);
                }
            }
        }
        Ok(if gap {
            Score::Unavailable
        } else if conflict {
            Score::Conflict
        } else {
            answer.map_or(Score::Unavailable, Score::Answer)
        })
    }
}
