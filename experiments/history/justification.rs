//! Justification under a fixed finite erasure relation for deferred findings.
use super::amendments::{Assessment, Disclosure};

#[derive(Clone, Copy)]
pub(super) enum Projection {
    None,
    Structured,
    Text,
    LeakingBit,
}

#[derive(Clone, Copy)]
pub(super) enum Access {
    Trusted,
    Denied,
    Expired,
    Unverified,
}

#[derive(Clone, Copy)]
pub(super) enum Claim {
    Recorded,
    Adequate,
}

type Text = Option<&'static str>;
type View = (Option<bool>, Disclosure<Text>);
type Decision = Assessment<Option<bool>, Text>;

pub(super) struct Report {
    pub recorded: Decision,
    pub adequate: Decision,
    pub cents: u8,
    views: [View; 4],
}

impl Report {
    pub(super) fn view(&self, case: usize) -> Option<View> {
        self.views.get(case).copied()
    }

    pub(super) fn answer(&self, case: usize, claim: Claim) -> Option<bool> {
        let (checkpoint, supplement) = self.view(case)?;
        let decision = match claim {
            Claim::Recorded => &self.recorded,
            Claim::Adequate => &self.adequate,
        };
        decision.decode(checkpoint, supplement.value())
    }
}

use super::amendments::{Contract, History, assess};

#[derive(Clone, Copy)]
struct Deferral {
    group: usize,
    permitted: Text,
    erased: Text,
    adequate: bool,
}

// The synthetic policy requires a named dependency and retry trigger.
// Group membership and truth are fixed independently of the projection.
const POPULATION: [Deferral; 4] = [
    Deferral {
        group: 0,
        permitted: None,
        erased: None,
        adequate: false,
    },
    Deferral {
        group: 1,
        permitted: Some("later"),
        erased: None,
        adequate: false,
    },
    Deferral {
        group: 2,
        permitted: Some("retry when build B completes"),
        erased: Some("red"),
        adequate: true,
    },
    Deferral {
        group: 2,
        permitted: Some("retry when build B completes"),
        erased: Some("blue"),
        adequate: true,
    },
];

impl Projection {
    fn inventory(self) -> &'static str {
        match self {
            Self::None => "disposition/1",
            Self::Structured => "recorded-reason/1",
            Self::Text => "auditor/permitted-text/1",
            Self::LeakingBit => "fault/word-bit/1",
        }
    }

    fn project(self, case: Deferral, access: Access) -> View {
        match self {
            Self::None => (None, Disclosure::Omitted),
            Self::Structured => (Some(case.permitted.is_some()), Disclosure::Omitted),
            Self::LeakingBit => (Some(case.erased == Some("blue")), Disclosure::Omitted),
            Self::Text => (
                None,
                match access {
                    Access::Denied | Access::Expired => Disclosure::Unavailable,
                    Access::Unverified => Disclosure::Unverified(case.permitted),
                    Access::Trusted => Disclosure::Available(case.permitted),
                },
            ),
        }
    }
}

pub(super) fn compare(projection: Projection, access: Access) -> Report {
    let contract = Contract {
        protocol: "axio-history/1",
        relation: "erase-word/1",
        inventory: projection.inventory(),
        observer: "auditor",
        access: (10, 20),
        closed: true,
    };
    let views = POPULATION.map(|case| projection.project(case, access));
    let classify = |claim| {
        let histories: Vec<_> = POPULATION
            .into_iter()
            .zip(views)
            .map(|(case, (checkpoint, supplement))| History {
                group: case.group,
                checkpoint,
                supplement,
                truth: Some(match claim {
                    Claim::Recorded => case.permitted.is_some(),
                    Claim::Adequate => case.adequate,
                }),
            })
            .collect();
        assess(contract, Some(contract), &histories)
    };
    // Each case is an alternative world with one read shared across both claims.
    let cents = match (projection, access) {
        (Projection::Text, Access::Trusted | Access::Unverified) => 5,
        _ => 0,
    };
    Report {
        recorded: classify(Claim::Recorded),
        adequate: classify(Claim::Adequate),
        cents,
        views,
    }
}
