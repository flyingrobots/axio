//! A custodian's separate, dated reconstructions of a synthetic admission.
use super::protocol::{Cut, State};
use super::timeline::{self, Delivery, Fact, Problem, Replay, Request};
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Inventory {
    pub revision: &'static str,
    pub locator: &'static str,
    pub custodian: &'static str,
    pub expires: u64,
    pub cents: u64,
}
#[derive(Clone, Copy)]
pub(super) struct Row {
    pub delivery: Delivery,
    pub state: Option<State>,
}
#[derive(Clone, Copy)]
pub(super) enum Access {
    Denied,
    Permitted,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Issue {
    Missing(u64),
    Denied,
    Expired,
    Conflict(u64),
    Unknown(u64),
    Timeline(Problem),
}
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    Binding,
    Date,
    Capacity,
    Timeline(timeline::Refusal),
    Encoding,
}
pub(super) struct Archive {
    request: Request,
    source: Inventory,
    cut: Cut,
    assessed: u64,
    detected: Option<u64>,
    state: State,
    issues: Vec<Issue>,
    cents: u64,
    bytes: Vec<u8>,
    rows: Vec<Row>,
}
impl Archive {
    pub(super) fn state(&self) -> State {
        self.state
    }
    pub(super) fn issues(&self) -> &[Issue] {
        &self.issues
    }
    pub(super) fn assessed(&self) -> u64 {
        self.assessed
    }
    pub(super) fn detected(&self) -> Option<u64> {
        self.detected
    }
    pub(super) fn cut(&self) -> Cut {
        self.cut
    }
    pub(super) fn source(&self) -> Inventory {
        self.source
    }
    pub(super) fn cents(&self) -> u64 {
        self.cents
    }
    pub(super) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub(super) fn freeze(
        request: Request,
        source: Inventory,
        rows: &[Row],
    ) -> Result<Self, Refusal> {
        let cut = request.boundary.ok_or(Refusal::Binding)?;
        let mut archive = Self {
            request,
            source,
            cut,
            assessed: cut.time,
            detected: None,
            state: State::Indeterminate,
            issues: vec![],
            cents: 0,
            bytes: vec![],
            rows: Vec::new(),
        };
        archive.append(rows)?;
        archive.assess(None)
    }

    pub(super) fn recover(
        &self,
        request: Request,
        source: Inventory,
        access: Access,
        at: u64,
        rows: &[Row],
    ) -> Result<Self, Refusal> {
        if request.subject != self.request.subject
            || request.governing != self.request.governing
            || request.boundary != Some(self.cut)
            || source != self.source
        {
            return Err(Refusal::Binding);
        }
        if at <= self.assessed {
            return Err(Refusal::Date);
        }
        let mut next = Self {
            request,
            source,
            cut: self.cut,
            assessed: at,
            detected: self.detected,
            state: State::Indeterminate,
            issues: vec![],
            cents: 0,
            bytes: vec![],
            rows: self.rows.clone(),
        };
        if at >= source.expires {
            return next.assess(Some(Issue::Expired));
        }
        if matches!(access, Access::Denied) {
            return next.assess(Some(Issue::Denied));
        }
        next.append(rows)?;
        next.cents = source.cents;
        next.assess(None)
    }

    fn append(&mut self, rows: &[Row]) -> Result<(), Refusal> {
        if rows.len() > 256 || self.cut.sequence > 256 {
            return Err(Refusal::Capacity);
        }
        for row in rows {
            let d = row.delivery;
            if d.observed > self.assessed || d.event.sequence > self.cut.sequence {
                continue;
            }
            if self.rows.iter().any(|saved| {
                saved.delivery.id == d.id
                    && saved.delivery.observed == d.observed
                    && saved.delivery.event == d.event
                    && saved.state == row.state
            }) {
                continue;
            }
            if self.rows.len() >= 256 {
                return Err(Refusal::Capacity);
            }
            self.rows.push(*row);
        }
        Ok(())
    }

    fn assess(mut self, blocked: Option<Issue>) -> Result<Self, Refusal> {
        self.rows
            .sort_by_key(|r| (r.delivery.event.sequence, r.delivery.id));
        let mut log = Vec::new();
        for row in &self.rows {
            let mut delivery = row.delivery;
            // Only the temporary timeline view uses admission visibility. The actual
            // observation stays in the evidence, including for late transport retries.
            delivery.observed = delivery.observed.min(self.cut.time);
            log.push(delivery);
        }
        let timeline = timeline::replay(self.request, &log).map_err(Refusal::Timeline)?;
        let state = self.thread();
        if let Replay::Indeterminate(problem) = timeline
            && !matches!(problem, Problem::Gap(_))
        {
            self.issues.push(Issue::Timeline(problem));
        }
        if let Some(issue) = blocked {
            self.issues.push(issue);
        }
        if self.issues.is_empty() {
            self.state = state;
        } else {
            self.detected.get_or_insert(self.assessed);
        }
        self.bytes = self.encode().map_err(|_| Refusal::Encoding)?;
        Ok(self)
    }

    fn thread(&mut self) -> State {
        let mut state = State::Indeterminate;
        for n in 1..=self.cut.sequence {
            let mut at = self.rows.iter().filter(|r| r.delivery.event.sequence == n);
            let Some(first) = at.next() else {
                self.issues.push(Issue::Missing(n));
                continue;
            };
            if at.any(|row| row.state != first.state) {
                self.issues.push(Issue::Conflict(n));
                continue;
            }
            match first.state {
                Some(State::Indeterminate) => self.issues.push(Issue::Unknown(n)),
                None if n == 1 => self.issues.push(Issue::Unknown(n)),
                Some(s) => state = s,
                None => {}
            }
        }
        state
    }

    // In-process byte comparison only. Subject and source of each event
    // follow from successful timeline validation and the bound policy.
    fn encode(&self) -> serde_json::Result<Vec<u8>> {
        let subject = self.request.subject;
        let policy = self.request.governing;
        let inventory = self.source;
        let evidence = self
            .rows
            .iter()
            .map(|row| {
                let delivery = row.delivery;
                let event = delivery.event;
                let fact = match event.fact {
                    Fact::Policy { start, end, .. } => format!("policy {start} {end}"),
                    Fact::Admission(a) => format!("admission {a:?}"),
                    Fact::Queue(q) => format!("queue {q:?}"),
                    Fact::Review(r) => format!("review {r:?}"),
                    Fact::Check(c) => format!("check {c:?}"),
                };
                (
                    delivery.id,
                    delivery.observed,
                    event.sequence,
                    event.time,
                    fact,
                    format!("{:?}", row.state),
                )
            })
            .collect::<Vec<_>>();
        serde_json::to_vec(&(
            "axio-history/1/recovery/1",
            (
                subject.repository,
                subject.proposal,
                subject.thread,
                subject.head,
                subject.base,
                subject.integration,
                subject.ordinal,
            ),
            (policy.version, policy.digest),
            (self.cut.time, self.cut.sequence),
            (
                inventory.revision,
                inventory.locator,
                inventory.custodian,
                inventory.expires,
                inventory.cents,
            ),
            self.assessed,
            self.detected,
            self.cents,
            format!("{:?}", self.state),
            format!("{:?}", self.issues),
            evidence,
        ))
    }
}
