//! Finite control for a retained thread snapshot. All identifiers are synthetic.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Attempt {
    pub repository: &'static str,
    pub proposal: u64,
    pub thread: &'static str,
    pub head: &'static str,
    pub base: &'static str,
    pub integration: &'static str,
    pub ordinal: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Cut {
    pub time: u64,
    pub sequence: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Policy {
    pub version: &'static str,
    pub digest: &'static str,
}

#[derive(Clone, Copy)]
pub(super) enum Authority {
    Governing {
        policy: Policy,
        start: u64,
        end: u64,
    },
    Proposal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    Open,
    Resolved,
    Absent,
    Indeterminate,
}

#[derive(Clone, Copy)]
pub(super) struct Evidence {
    pub subject: Attempt,
    pub cut: Cut,
    pub policy: Policy,
    pub captured: Option<State>,
    pub complete: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    Subject,
    Cut,
    Authority,
    Policy,
}

/// The independent caller supplies the attempt, boundary and source. The
/// snapshot cannot authenticate itself. The model assumes verified provenance.
pub(super) fn reconstruct(
    subject: Attempt,
    cut: Cut,
    source: Authority,
    evidence: Evidence,
) -> Result<State, Refusal> {
    if evidence.subject != subject {
        return Err(Refusal::Subject);
    }
    if evidence.cut != cut {
        return Err(Refusal::Cut);
    }
    let policy = match source {
        Authority::Governing { policy, start, end } if (start..end).contains(&cut.time) => policy,
        Authority::Proposal | Authority::Governing { .. } => return Err(Refusal::Authority),
    };
    if evidence.policy != policy {
        return Err(Refusal::Policy);
    }
    Ok(if evidence.complete {
        evidence.captured.unwrap_or(State::Indeterminate)
    } else {
        State::Indeterminate
    })
}
