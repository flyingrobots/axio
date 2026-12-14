//! Frozen M0 table integrity. The expected decisions are fixture assertions.
#![deny(clippy::arithmetic_side_effects)]

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

// Only these stable categories can cross into a receipt. Parser errors can
// contain copies of fixture values and stay inside this boundary.
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Refusal {
    Ambiguous,
    Counterfactual,
    Coverage,
    Digest,
    Effect,
    Eligibility,
    Evidence,
    Grant,
    Obligation,
    Ordinary,
    Original,
    Policy,
    Provider,
    Subject,
    Table,
    Unreadable,
}
pub(super) type Snapshot = [Option<Vec<u8>>; 5];
type Check<T> = Result<T, Refusal>;
type Rows<T> = BTreeMap<String, T>;
type Fields = BTreeMap<String, String>;

const REQUIRED: [&str; 18] = [
    "success",
    "ci-failure",
    "missing-ci",
    "minimal",
    "missing-review",
    "wrong-head",
    "wrong-integration",
    "incomplete",
    "contradiction",
    "untrusted",
    "stale",
    "superseded",
    "change-request",
    "exception",
    "refusal",
    "unsupported",
    "duplicate",
    "malformed",
];

// The byte digests are independent of semantic validation and apply to the same reads.
pub(super) const FROZEN: [(&str, &str); 4] = [
    (
        "docs/m0/cases.csv",
        "81bf20d20a4b3186d57144720ebea90258e70f80f2f5d94d2cbef0632764290c",
    ),
    (
        "docs/m0/evidence.csv",
        "4188eea728138f98a215648ce207076e85b4264fd2d4790859cbf81006c89859",
    ),
    (
        "docs/m0/grants.csv",
        "a679d96075a1879423423ee76afec1039c9523a3101dccf3b907a058a998434f",
    ),
    (
        "docs/m0/policies.csv",
        "9dea5896ac5934224a716f71175e051238164dca6a0308f0792223a902445930",
    ),
];

fn rows<T: serde::de::DeserializeOwned>(bytes: &[u8], columns: &str) -> Check<Rows<T>> {
    let mut reader = csv::Reader::from_reader(bytes);
    let header = reader.headers().map_err(|_| Refusal::Table)?.clone();
    if !header.iter().eq(columns.split_whitespace()) {
        return Err(Refusal::Table);
    }
    let mut table = Rows::new();
    for row in reader.records() {
        let row = row.map_err(|_| Refusal::Table)?;
        if row.iter().any(|value| value.trim().is_empty()) {
            return Err(Refusal::Table);
        }
        let key = row.get(0).ok_or(Refusal::Table)?;
        let fields = row.deserialize(Some(&header)).map_err(|_| Refusal::Table)?;
        if table.insert(key.to_owned(), fields).is_some() {
            return Err(Refusal::Table);
        }
    }
    Ok(table)
}

#[derive(Deserialize)]
struct Case {
    policy: String,
    evidence: String,
    grant: String,
    ci: String,
    review: String,
    ordinary: String,
    effective: String,
    error: String,
}

pub(super) fn check(snapshot: &Snapshot) -> Check<usize> {
    let [
        Some(cases),
        Some(observations),
        Some(grants),
        Some(policies),
        Some(provider_bytes),
    ] = snapshot
    else {
        return Err(Refusal::Unreadable);
    };
    let inputs = [cases, observations, grants, policies];
    let cases = rows::<Case>(
        cases,
        "case policy evidence grant ci review ordinary effective error rationale",
    )?;
    if cases.len() != REQUIRED.len() || REQUIRED.iter().any(|key| !cases.contains_key(*key)) {
        return Err(Refusal::Coverage);
    }
    let observations = rows::<Fields>(
        observations,
        "row identity obligation producer head integration attempt tick collection outcome",
    )?;
    let grants = rows::<Fields>(
        grants,
        "grant issuer policy subject obligation first_tick last_tick reason remediation",
    )?;
    let policies = rows::<Fields>(policies, "policy semantics required dependencies exception")?;
    for (name, case) in &cases {
        if !policies.contains_key(&case.policy) {
            return Err(Refusal::Policy);
        }
        if case
            .evidence
            .split_whitespace()
            .any(|key| !observations.contains_key(key))
        {
            return Err(Refusal::Evidence);
        }
        if case.grant != "-" && !grants.contains_key(&case.grant) {
            return Err(Refusal::Grant);
        }
        expectation(name, case)?;
    }
    for grant in grants.values() {
        if !grant
            .get("policy")
            .is_some_and(|p| policies.contains_key(p))
            || grant.get("subject").map(String::as_str) != Some("S")
        {
            return Err(Refusal::Grant);
        }
    }
    counterfactual(&cases)?;
    subjects(&cases, &observations)?;
    provider(&cases, provider_bytes)?;
    for ((_, digest), bytes) in FROZEN.iter().zip(inputs) {
        if &hex::encode(Sha256::digest(bytes)) != digest {
            return Err(Refusal::Digest);
        }
    }
    Ok(cases.len())
}

fn expectation(name: &str, case: &Case) -> Check<()> {
    let error = match name {
        "unsupported" => "unsupported-semantics",
        "malformed" => "invalid-policy",
        "duplicate" => "duplicate-identity",
        _ => "-",
    };
    let outcomes = [
        case.ci.as_str(),
        case.review.as_str(),
        case.ordinary.as_str(),
        case.effective.as_str(),
    ];
    if case.error != error || (error != "-" && outcomes != ["-"; 4]) {
        return Err(Refusal::Ambiguous);
    }
    if error != "-" {
        return Ok(());
    }
    let [ci, review, ordinary, effective] = outcomes;
    if !matches!(ci, "met" | "failed" | "unknown")
        || !matches!(review, "met" | "failed" | "unknown" | "na")
        || (review == "na") != (case.policy == "ci-only")
    {
        return Err(Refusal::Obligation);
    }
    if matches!(name, "exception" | "refusal") && (ci, review, ordinary) != ("failed", "met", "no")
    {
        return Err(Refusal::Original);
    }
    if !matches!(ordinary, "yes" | "no") || !matches!(effective, "yes" | "no") {
        return Err(Refusal::Eligibility);
    }
    if (ci == "met" && matches!(review, "met" | "na")) != (ordinary == "yes") {
        return Err(Refusal::Ordinary);
    }
    let grant = match name {
        "exception" => "grant",
        "refusal" => "refused",
        _ => "-",
    };
    if case.grant != grant {
        return Err(Refusal::Grant);
    }
    if (ordinary != effective) != (name == "exception") {
        return Err(Refusal::Effect);
    }
    Ok(())
}

fn counterfactual(cases: &Rows<Case>) -> Check<()> {
    let before = cases.get("minimal").ok_or(Refusal::Coverage)?;
    let after = cases.get("missing-review").ok_or(Refusal::Coverage)?;
    if before.evidence != after.evidence
        || before.grant != after.grant
        || before.policy == after.policy
        || before.effective != "yes"
        || after.effective != "no"
    {
        return Err(Refusal::Counterfactual);
    }
    Ok(())
}

fn subjects(cases: &Rows<Case>, observations: &Rows<Fields>) -> Check<()> {
    let baseline = cases
        .get("success")
        .ok_or(Refusal::Coverage)?
        .evidence
        .split_whitespace();
    for (name, expected) in [("wrong-head", "head"), ("wrong-integration", "integration")] {
        let changed = cases
            .get(name)
            .ok_or(Refusal::Coverage)?
            .evidence
            .split_whitespace();
        if baseline.clone().count() != changed.clone().count() {
            return Err(Refusal::Subject);
        }
        let mut differences = Vec::new();
        for (original, other) in baseline.clone().zip(changed) {
            let original = observations.get(original).ok_or(Refusal::Evidence)?;
            let other = observations.get(other).ok_or(Refusal::Evidence)?;
            for (field, value) in original {
                if !matches!(field.as_str(), "identity" | "row") && other.get(field) != Some(value)
                {
                    differences.push(field.as_str());
                }
            }
        }
        if differences != [expected] {
            return Err(Refusal::Subject);
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct Provider {
    scenario: String,
    eligibility_case: String,
    authorization: Value,
    change_request: Value,
    execution: Value,
    merged: bool,
}

fn provider(cases: &Rows<Case>, bytes: &[u8]) -> Check<()> {
    // A derived struct also accepts a positional sequence. Require an object
    // and check every key before nested values can overwrite a duplicate.
    let text = std::str::from_utf8(bytes).map_err(|_| Refusal::Provider)?;
    let fields = parley_vous::messages::from_line(text).map_err(|_| Refusal::Provider)?;
    let scenario: Provider =
        serde_json::from_value(Value::Object(fields)).map_err(|_| Refusal::Provider)?;
    if cases.contains_key(&scenario.scenario)
        || scenario.eligibility_case != "success"
        || cases.get("success").ok_or(Refusal::Coverage)?.effective != "yes"
        || scenario.authorization != json!({"head":"H2","granted":true})
        || scenario.change_request != json!({"head":"H1","open":true})
        || scenario.execution
            != json!({"head":"H2","outcome":"refused","reason":"prior-head-change-request"})
        || scenario.merged
    {
        return Err(Refusal::Provider);
    }
    Ok(())
}
