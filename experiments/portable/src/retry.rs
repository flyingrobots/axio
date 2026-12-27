use crate::evidence::Rule;
pub(super) fn decide(rule: Rule, visible: &[bool], complete: bool) -> (&'static str, &'static str) {
    if matches!(rule, Rule::Any) && visible.contains(&true) {
        return ("met", "existence.proven");
    }
    if matches!(rule, Rule::All) && visible.contains(&false) {
        return ("failed", "counterexample.proven");
    }
    if !complete {
        return ("unknown", "history.incomplete");
    }
    let Some(last) = visible.last() else {
        return ("unknown", "execution.missing");
    };
    let pass = match rule {
        Rule::Latest => *last,
        Rule::Any => false,
        Rule::All => true,
        Rule::LastThree if visible.len() < 3 => return ("unknown", "streak.insufficient"),
        Rule::LastThree => visible.iter().rev().take(3).all(|p| *p),
    };
    if pass {
        ("met", "rule.satisfied")
    } else {
        ("failed", "rule.failed")
    }
}
