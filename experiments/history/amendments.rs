//! Finite binary questions over synthetic histories under axio-history/1.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Contract {
    pub protocol: &'static str,
    pub relation: &'static str,
    pub inventory: &'static str,
    pub observer: &'static str,
    pub access: (u64, u64),
    pub closed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Disclosure<S> {
    Omitted,
    Available(S),
    Unavailable,
    Unverified(S),
}

impl<S> Disclosure<S> {
    pub(super) fn value(self) -> Option<S> {
        match self {
            Self::Available(value) => Some(value),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct History<C, S> {
    pub group: usize,
    pub checkpoint: C,
    pub supplement: Disclosure<S>,
    pub truth: Option<bool>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Assessment<C, S> {
    Violation(usize, usize),
    Incompatible(usize, usize),
    Direct(Vec<(C, bool)>),
    Recoverable(Vec<(C, Option<S>, bool)>),
    Irrecoverable(usize, usize),
    Indeterminate,
}

impl<C: Eq + Copy, S: Eq + Copy> Assessment<C, S> {
    pub(super) fn decode(&self, checkpoint: C, supplement: Option<S>) -> Option<bool> {
        match self {
            Self::Direct(table) => table
                .iter()
                .find(|(c, _)| *c == checkpoint)
                .map(|row| row.1),
            Self::Recoverable(table) => table
                .iter()
                .find(|(c, s, _)| *c == checkpoint && *s == supplement)
                .map(|row| row.2),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Route {
    Queue,
    Bypass,
}

pub(super) fn applies(route: Option<Route>) -> Option<bool> {
    route.map(|r| r == Route::Queue)
}

pub(super) fn assess<C: Eq + Copy, S: Eq + Copy>(
    frozen: Contract,
    presented: Option<Contract>,
    cases: &[History<C, S>],
) -> Assessment<C, S> {
    use Assessment::{Direct, Incompatible, Indeterminate, Irrecoverable, Recoverable, Violation};
    if presented != Some(frozen)
        || [
            frozen.protocol,
            frozen.inventory,
            frozen.observer,
            frozen.relation,
        ]
        .iter()
        .any(|name| name.trim().is_empty())
        || cases.is_empty()
        || !(frozen.access.0..frozen.access.1).contains(&14)
    {
        return Indeterminate;
    }

    // Scan the entire population for leaks before accepting any migration witness.
    let mut separated = None;
    let mut collision = None;
    let mut needs_supplement = false;
    for (i, a) in cases.iter().enumerate() {
        for (j, b) in cases.iter().enumerate().take(i) {
            let same_checkpoint = a.checkpoint == b.checkpoint;
            let same_view = same_checkpoint && a.supplement == b.supplement;
            if a.group == b.group
                && (!same_checkpoint
                    || (!same_view
                        && !matches!(a.supplement, Disclosure::Unavailable)
                        && !matches!(b.supplement, Disclosure::Unavailable)))
            {
                return Violation(j, i);
            }
            if matches!((a.truth, b.truth), (Some(x), Some(y)) if x != y) {
                if a.group == b.group {
                    separated.get_or_insert((j, i));
                }
                needs_supplement |= same_checkpoint;
                if same_view {
                    collision.get_or_insert((j, i));
                }
            }
        }
    }
    if !frozen.closed
        || cases.iter().any(|c| {
            matches!(
                c.supplement,
                Disclosure::Unavailable | Disclosure::Unverified(_)
            )
        })
    {
        return Indeterminate;
    }
    if let Some((a, b)) = separated {
        return Incompatible(a, b);
    }
    // Unknown binary answers admit both completions. Never pick one to fit a decoder.
    if cases.iter().any(|c| c.truth.is_none()) {
        return Indeterminate;
    }
    if !needs_supplement {
        return Direct(
            cases
                .iter()
                .filter_map(|c| Some((c.checkpoint, c.truth?)))
                .collect(),
        );
    }
    if let Some((a, b)) = collision {
        return Irrecoverable(a, b);
    }
    Recoverable(
        cases
            .iter()
            .filter_map(|c| Some((c.checkpoint, c.supplement.value(), c.truth?)))
            .collect(),
    )
}
