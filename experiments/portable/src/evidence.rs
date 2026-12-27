use crate::retry::decide;
use ring::{digest, signature};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) fn hash(bytes: &[u8]) -> String {
    hex::encode(digest::digest(&digest::SHA256, bytes))
}
#[expect(
    clippy::expect_used,
    reason = "fixture schemas contain only JSON-compatible scalars, arrays and string-keyed maps"
)]
pub(crate) fn bytes<T: Serialize>(v: &T) -> Vec<u8> {
    serde_json::to_vec(v).expect("fixed trial schema")
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Candidate {
    pub repo: String,
    pub target: String,
    pub base: String,
    pub head: String,
    pub integration: String,
    pub tree: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scope {
    pub candidate: Candidate,
    pub job: String,
    pub environment: String,
    pub inputs: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Claim {
    pub version: String,
    pub execution: String,
    pub scope: Scope,
    pub signer: String,
    pub finished: u64,
    pub challenge: Option<String>,
    pub witness_digest: String,
    pub passed: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Witness {
    pub tests: Vec<String>,
    pub failed: Vec<String>,
    pub skipped: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Signed {
    pub claim: Claim,
    pub signature: String,
    pub witness: Option<Witness>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    pub evaluation: String,
    pub at: u64,
    pub pull: u32,
    pub policy: String,
    pub rule: Rule,
    pub scope: Scope,
    pub enrolled: String,
    pub roots: BTreeMap<String, String>,
    pub valid_from: u64,
    pub expires: u64,
    pub revoked: bool,
    pub expected_tests: Vec<String>,
    pub challenge: Option<String>,
    pub history: Option<Vec<String>>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(crate) enum Rule {
    Any,
    Latest,
    All,
    LastThree,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Input {
    pub request: Request,
    pub submitted: Vec<Signed>,
}
pub(crate) fn signable(c: &Claim) -> Vec<u8> {
    bytes(&("axio.execution/1", c))
}
fn check(s: &Signed, r: &Request) -> Value {
    let c = &s.claim;
    let auth = r
        .roots
        .get(&c.signer)
        .and_then(|k| hex::decode(k).ok())
        .zip(hex::decode(&s.signature).ok())
        .is_some_and(|(k, sig)| {
            signature::UnparsedPublicKey::new(&signature::ED25519, k)
                .verify(&signable(c), &sig)
                .is_ok()
        });
    let authorized = c.signer == r.enrolled && c.finished >= r.valid_from && c.finished < r.expires;
    let current = !r.revoked && r.at < r.expires && c.finished <= r.at;
    let applicable = c.scope.candidate == r.scope.candidate
        && c.scope.job == r.scope.job
        && c.scope.environment == r.scope.environment
        && c.scope.inputs == r.scope.inputs
        && r.challenge
            .as_ref()
            .is_none_or(|v| c.challenge.as_ref() == Some(v));
    let complete = s.witness.as_ref().is_some_and(|w| {
        hash(&bytes(w)) == c.witness_digest
            && w.tests == r.expected_tests
            && !w.tests.is_empty()
            && w.skipped == 0
            && w.failed.iter().all(|id| w.tests.contains(id))
            && w.failed.is_empty() == c.passed
    });
    let mut reasons = Vec::new();
    for (ok, reason) in [
        (auth, "signature.invalid"),
        (authorized, "grant.unauthorized"),
        (current, "grant.stale"),
        (applicable, "binding.mismatch"),
        (complete, "witness.incomplete"),
        (
            c.version == "axio.execution/1" && !c.execution.is_empty(),
            "claim.invalid",
        ),
    ] {
        if !ok {
            reasons.push(reason);
        }
    }
    json!({
        "claim_digest":hash(&signable(c)), "execution":c.execution,
        "authentic":auth, "authorized":authorized, "applicable":applicable,
        "complete":complete, "current":current, "passed":c.passed,
        "admissible":reasons.is_empty(), "reasons":reasons
    })
}
pub(crate) fn assess(input: &Input) -> Value {
    let r = &input.request;
    let rows: Vec<_> = input.submitted.iter().map(|s| check(s, r)).collect();
    let mut seen = BTreeMap::new();
    let mut conflict = false;
    for (s, a) in input.submitted.iter().zip(&rows) {
        if a["admissible"] == true {
            let item = (hash(&signable(&s.claim)), s.claim.passed);
            if seen
                .insert(&s.claim.execution, item.clone())
                .is_some_and(|old| old != item)
            {
                conflict = true;
            }
        }
    }
    let mut outcomes: Vec<_> = seen.values().map(|(_, v)| *v).collect();
    let mut coverage = false;
    if let Some(ordered) = &r.history {
        let by_digest: BTreeMap<_, _> = seen.values().cloned().collect();
        let unique: std::collections::BTreeSet<_> = ordered.iter().collect();
        if !conflict
            && ordered.len() == seen.len()
            && unique.len() == ordered.len()
            && ordered.iter().all(|d| by_digest.contains_key(d))
        {
            outcomes = ordered
                .iter()
                .filter_map(|d| by_digest.get(d).copied())
                .collect();
            coverage = true;
        }
    }
    let (state, reason) = if conflict {
        ("unknown", "execution.conflict")
    } else if seen.is_empty() && !rows.is_empty() {
        let reason = rows
            .iter()
            .filter_map(|row| row["reasons"].get(0)?.as_str())
            .min()
            .unwrap_or("claim.invalid");
        ("unknown", reason)
    } else {
        decide(r.rule, &outcomes, coverage)
    };
    let action = match (state, reason) {
        ("met", _) => "none",
        ("failed", _) => "address_failure",
        (_, "history.incomplete") if !seen.is_empty() => "obtain_authoritative_history",
        (_, "execution.conflict") => "resolve_conflict",
        _ => "run_conventional_ci",
    };
    json!({"schema":"axio.assessment/1","verifier":"synthetic/1","evaluation":r.evaluation,
 "request_digest":hash(&bytes(r)),"input_digest":hash(&bytes(input)),"claims":rows,"coverage":coverage,
 "obligation":"portable_test","state":state,"reason":reason,"next":action})
}
/// Emit one policy-aggregated observation. Retain individual outcomes in the assessment.
pub(crate) fn bundle(i: &Input, a: &Value) -> Value {
    let r = &i.request;
    let c = &r.scope.candidate;
    let subject = json!({
        "repository": c.repo, "target": c.target, "pull_request": r.pull,
        "base": c.base, "head": c.head, "integration": c.integration, "id": r.evaluation
    });
    let observations = if a["state"] == "unknown" {
        vec![]
    } else {
        vec![json!({
            "repository": c.repo, "target": c.target, "pull_request": r.pull,
            "base": c.base, "head": c.head, "integration": c.integration,
            "attempt": 1, "tick": r.at, "producer": "offline-verifier",
            "identity": hash(&bytes(a)), "obligation": "portable_test",
            "outcome": a["state"], "collection": "complete"
        })]
    };
    json!({
        "schema":"axio.merge.input/1", "subject":subject, "observations":observations,
        "context":{
            "evaluation_tick":r.at, "window_start_tick":0, "window_end_tick":r.at,
            "trusted_producers":{"portable_test":["offline-verifier"]}, "trusted_grant_issuers":[]
        },
        "policy":{
            "id":r.policy, "semantics":"axio.merge.eval/1", "required":["portable_test"],
            "nonwaivable":["portable_test"], "exception_allowed":false, "dependencies":{},
            "obligation_specs":{"portable_test":{"positive_outcomes":["met"],"adverse_outcomes":["failed"]}}
        },
        "grant":null
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disclosure_cannot_prove_history() {
        assert_eq!(
            [Rule::Any, Rule::Latest, Rule::All, Rule::LastThree].map(|r| decide(
                r,
                &[true],
                false
            )
            .0),
            ["met", "unknown", "unknown", "unknown"]
        );
    }
    #[test]
    fn last_three_must_be_adjacent() {
        assert_eq!(
            decide(Rule::LastThree, &[true, true, false, true], true).0,
            "failed"
        );
    }
    #[test]
    fn prior_failure_does_not_erase_latest_success() {
        assert_eq!(decide(Rule::Latest, &[false, true], true).0, "met");
        assert_eq!(decide(Rule::All, &[false, true], true).0, "failed");
    }
}
