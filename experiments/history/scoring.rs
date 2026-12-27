//! Synthetic scorecards for the three frozen axio-history/1 reconstructions.
use super::protocol::{Attempt, Cut, State};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
pub(super) struct Explanation {
    pub reasons: &'static [&'static str],
    pub verified: &'static [&'static str],
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Repair {
    pub scope: &'static str,
    pub tick: u64,
}
#[derive(Clone, Copy)]
pub(super) struct Answer {
    pub state: State,
    pub eligible: Option<bool>,
    pub explanation: Option<Explanation>,
    pub repair: Option<Repair>,
}
#[derive(Clone, Copy, Default)]
pub(super) struct Cost {
    pub local_bytes: Option<u64>,
    pub external_bytes: Option<u64>,
    pub attempted: u8,
    pub denied: u8,
    pub fetched: u8,
    pub cents: u64,
}
#[derive(Clone, Copy)]
pub(super) struct Output {
    pub subject: Attempt,
    pub cut: Cut,
    pub answer: Option<Answer>,
    pub cost: Cost,
}
#[derive(Clone, Copy)]
pub(super) struct Review {
    pub first: Answer,
    pub second: Answer,
    pub third: Option<Answer>,
}
#[derive(Clone, Copy)]
pub(super) struct Case {
    pub subject: Attempt,
    pub cut: Cut,
    pub review: Review,
    pub original: [Output; 3],
    pub day30: [Option<Output>; 3],
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Tally {
    pub matched: usize,
    pub known: usize,
}
impl Tally {
    pub(super) fn rate(self) -> Option<(usize, usize)> {
        (self.known > 0).then_some((self.matched, self.known))
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Summary {
    pub count: usize,
    pub dimensions: [Tally; 3],
    pub disagreements: usize,
    pub unresolved: usize,
    pub false_certain: usize,
    pub false_eligible: usize,
    pub lost: usize,
    pub refused: usize,
    pub bytes: Option<u128>,
    pub attempted: u128,
    pub denied: u128,
    pub fetched: u128,
    pub cents: u128,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Card {
    pub total: Summary,
    pub clusters: BTreeMap<(&'static str, u64), Summary>,
    pub attempts: Vec<Summary>,
    pub later: Summary,
    pub recovery: Tally,
}

impl PartialEq for Explanation {
    fn eq(&self, other: &Self) -> bool {
        fn set(values: &[&'static str]) -> BTreeSet<&'static str> {
            values.iter().copied().collect()
        }
        set(self.reasons) == set(other.reasons) && set(self.verified) == set(other.verified)
    }
}
impl Eq for Explanation {}

impl Review {
    // A third vote can settle only a disputed field and must corroborate a vote.
    fn field<T: Copy + Eq>(self, get: impl Fn(Answer) -> Option<T>) -> (Option<T>, bool) {
        let a = get(self.first);
        let b = get(self.second);
        if a == b {
            return (a, false);
        }
        let third = self.third.and_then(get);
        (third.filter(|v| Some(*v) == a || Some(*v) == b), true)
    }
}

fn state(answer: Answer) -> Option<State> {
    (answer.state != State::Indeterminate).then_some(answer.state)
}

struct Truth {
    state: Option<State>,
    eligible: Option<bool>,
    explanation: Option<Explanation>,
    repair: Option<Repair>,
    disputed: bool,
    unresolved: bool,
}
impl From<Review> for Truth {
    fn from(review: Review) -> Self {
        let (state, s) = review.field(state);
        let (eligible, e) = review.field(|a| a.eligible);
        let (explanation, x) = review.field(|a| a.explanation);
        let (repair, r) = review.field(|a| a.repair);
        Self {
            state,
            eligible,
            explanation,
            repair,
            disputed: s || e || x || r,
            unresolved: s && state.is_none()
                || e && eligible.is_none()
                || x && explanation.is_none()
                || r && repair.is_none(),
        }
    }
}

impl Tally {
    fn add(&mut self, known: bool, matched: bool) {
        self.known += usize::from(known);
        self.matched += usize::from(known && matched);
    }
}

impl Summary {
    /// Lower and upper match counts over the full census, with denominator.
    pub(super) fn bounds(&self) -> [Option<(usize, usize, usize)>; 3] {
        self.dimensions.map(|t| {
            (self.count > 0).then_some((t.matched, t.matched + (self.count - t.known), self.count))
        })
    }
    fn charge(&mut self, cost: Cost) {
        // Widen before summing. Each slice entry contributes at most two u64 lengths.
        let bytes = cost
            .local_bytes
            .zip(cost.external_bytes)
            .map(|(a, b)| u128::from(a) + u128::from(b));
        self.bytes = if self.count == 0 {
            bytes
        } else {
            self.bytes.zip(bytes).map(|(a, b)| a + b)
        };
        self.attempted += u128::from(cost.attempted);
        self.denied += u128::from(cost.denied);
        self.fetched += u128::from(cost.fetched);
        self.cents += u128::from(cost.cents);
    }

    fn record(&mut self, truth: &Truth, case: &Case, output: Output) -> (bool, bool) {
        self.charge(output.cost);
        self.count += 1;
        let refused = output.subject != case.subject || output.cut != case.cut;
        let answer = output.answer.filter(|_| !refused);
        let observed = answer.and_then(state);
        let eligible = answer.and_then(|a| a.eligible);
        let known = truth.state.is_some() && truth.eligible.is_some();
        let certain = observed.is_some() && eligible.is_some();
        let exact = known && observed == truth.state && eligible == truth.eligible;
        let [decision, explanation, repair] = &mut self.dimensions;
        decision.add(known, exact);
        explanation.add(
            truth.explanation.is_some(),
            answer.and_then(|a| a.explanation) == truth.explanation,
        );
        repair.add(
            truth.repair.is_some(),
            answer.and_then(|a| a.repair) == truth.repair,
        );
        self.disagreements += usize::from(truth.disputed);
        self.unresolved += usize::from(truth.unresolved);
        self.false_certain += usize::from(
            observed.is_some() && truth.state.is_none()
                || eligible.is_some() && truth.eligible.is_none(),
        );
        self.false_eligible += usize::from(eligible == Some(true) && truth.eligible == Some(false));
        self.lost += usize::from(known && !certain);
        self.refused += usize::from(refused);
        (known && !certain && !refused, exact)
    }
}

/// In census order, compare reference, checkpoint and ordinary outputs to one
/// masked panel. Later observations feed a separate ledger only.
pub(super) fn score(cases: &[Case]) -> [Card; 3] {
    let mut cards: [Card; 3] = Default::default();
    for case in cases {
        let truth = Truth::from(case.review);
        let key = (case.subject.repository, case.subject.proposal);
        for ((card, original), later) in cards.iter_mut().zip(case.original).zip(case.day30) {
            let (recoverable, _) = card.total.record(&truth, case, original);
            card.clusters
                .entry(key)
                .or_default()
                .record(&truth, case, original);
            let mut attempt = Summary::default();
            attempt.record(&truth, case, original);
            card.attempts.push(attempt);
            let recovered = later.is_some_and(|output| card.later.record(&truth, case, output).1);
            card.recovery.add(recoverable, recovered);
        }
    }
    cards
}
