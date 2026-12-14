//! Fixture manifest verification, oracle-free input assembly, and diagnostic generation.
//!
//! This module performs transport and table resolution only; it never evaluates acceptance policy.
#![deny(clippy::arithmetic_side_effects)]

use crate::{
    AssembledCase, CandidateInput, CaseOracle, ContextInput, DiagnosticCase, GrantInput,
    HarnessError, ObservationInput, PolicyDependency, PolicyInput, ProviderBoundaryDemo,
    SubjectInput,
};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path};

const FIXTURE_PATHS: [&str; 5] = [
    "docs/m0/cases.csv",
    "docs/m0/evidence.csv",
    "docs/m0/grants.csv",
    "docs/m0/policies.csv",
    "docs/m0/provider.json",
];

#[derive(Deserialize)]
struct CaseRow {
    case: String,
    policy: String,
    evidence: String,
    grant: String,
    ci: String,
    review: String,
    ordinary: String,
    effective: String,
    error: String,
    rationale: String,
}

#[derive(Deserialize)]
struct EvidenceRow {
    row: String,
    identity: String,
    obligation: String,
    producer: String,
    head: String,
    integration: String,
    attempt: i64,
    tick: i64,
    collection: String,
    outcome: String,
}

#[derive(Deserialize)]
struct GrantRow {
    grant: String,
    issuer: String,
    policy: String,
    subject: String,
    obligation: String,
    first_tick: i64,
    last_tick: i64,
    reason: String,
    remediation: String,
}

#[derive(Deserialize)]
struct PolicyRow {
    policy: String,
    semantics: String,
    required: String,
    dependencies: String,
    exception: String,
}

#[derive(Deserialize)]
struct ProviderFile {
    scenario: String,
    eligibility_case: String,
    authorization: ProviderAuth,
    execution: ProviderExecution,
    merged: bool,
}

#[derive(Deserialize)]
struct ProviderAuth {
    granted: bool,
}

#[derive(Deserialize)]
struct ProviderExecution {
    outcome: String,
    reason: String,
}

fn default_subject() -> SubjectInput {
    SubjectInput {
        id: "S".to_owned(),
        repository: "example/project".to_owned(),
        pull_request: "7".to_owned(),
        target: "main".to_owned(),
        base: "B2".to_owned(),
        head: "H2".to_owned(),
        integration: "I2".to_owned(),
    }
}

fn default_context() -> ContextInput {
    let mut trusted_producers = BTreeMap::new();
    trusted_producers.insert("ci".to_owned(), vec!["runner".to_owned()]);
    trusted_producers.insert("review".to_owned(), vec!["reviewer".to_owned()]);
    ContextInput {
        evaluation_tick: 100,
        window_start_tick: 80,
        window_end_tick: 100,
        trusted_producers,
        trusted_grant_issuers: vec!["maintainer".to_owned()],
    }
}

fn parse_dependencies(raw: &str) -> Result<Vec<PolicyDependency>, HarnessError> {
    if raw == "-" {
        return Ok(Vec::new());
    }
    let mut deps = Vec::new();
    for edge in raw.split_whitespace() {
        let Some((from, to)) = edge.split_once('>') else {
            return Err(HarnessError::Fixture(format!(
                "malformed dependency {edge}"
            )));
        };
        deps.push(PolicyDependency {
            from: from.to_owned(),
            to: to.to_owned(),
        });
    }
    Ok(deps)
}

fn parse_token_list(raw: &str) -> Vec<String> {
    if raw == "-" {
        Vec::new()
    } else {
        raw.split_whitespace().map(str::to_owned).collect()
    }
}

/// Verify all five `docs/m0/` fixture digests against `experiments/m0/manifest.json`.
pub(crate) fn verify_manifest(repo_root: &Path) -> Result<BTreeMap<String, String>, HarnessError> {
    let manifest_path = repo_root.join("experiments/m0/manifest.json");
    let manifest: Value = serde_json::from_slice(&fs::read(&manifest_path)?)?;
    let fixtures = manifest
        .get("fixtures")
        .and_then(Value::as_object)
        .ok_or_else(|| HarnessError::Manifest("manifest.fixtures must be an object".to_owned()))?;
    if fixtures.len() != FIXTURE_PATHS.len() {
        return Err(HarnessError::Manifest(format!(
            "expected {} fixtures, got {}",
            FIXTURE_PATHS.len(),
            fixtures.len()
        )));
    }
    let mut verified = BTreeMap::new();
    for rel in FIXTURE_PATHS {
        let expected = fixtures
            .get(rel)
            .and_then(Value::as_str)
            .ok_or_else(|| HarnessError::Manifest(format!("missing digest for {rel}")))?;
        let bytes = fs::read(repo_root.join(rel))?;
        let actual = hex::encode(Sha256::digest(&bytes));
        if actual != expected {
            return Err(HarnessError::Manifest(format!(
                "digest mismatch for {rel}: expected {expected}, got {actual}"
            )));
        }
        verified.insert(rel.to_owned(), actual);
    }
    Ok(verified)
}

fn load_policies(repo_root: &Path) -> Result<BTreeMap<String, PolicyInput>, HarnessError> {
    let mut policies = BTreeMap::new();
    for row in
        csv::Reader::from_path(repo_root.join("docs/m0/policies.csv"))?.deserialize::<PolicyRow>()
    {
        let row = row?;
        let policy = PolicyInput {
            id: row.policy.clone(),
            semantics: row.semantics,
            required: parse_token_list(&row.required),
            dependencies: parse_dependencies(&row.dependencies)?,
            exception_allowed: parse_token_list(&row.exception),
        };
        policies.insert(row.policy, policy);
    }
    Ok(policies)
}

fn load_evidence(repo_root: &Path) -> Result<BTreeMap<String, EvidenceRow>, HarnessError> {
    let mut evidence = BTreeMap::new();
    for row in
        csv::Reader::from_path(repo_root.join("docs/m0/evidence.csv"))?.deserialize::<EvidenceRow>()
    {
        let row = row?;
        evidence.insert(row.row.clone(), row);
    }
    Ok(evidence)
}

fn load_grants(repo_root: &Path) -> Result<BTreeMap<String, GrantInput>, HarnessError> {
    let mut grants = BTreeMap::new();
    for row in
        csv::Reader::from_path(repo_root.join("docs/m0/grants.csv"))?.deserialize::<GrantRow>()
    {
        let row = row?;
        let key = row.grant.clone();
        // Strip the fixture lookup key (`grant` / `refused`) so candidates see only semantic fields.
        grants.insert(
            key,
            GrantInput {
                issuer: row.issuer,
                policy: row.policy,
                subject: row.subject,
                obligation: row.obligation,
                first_tick: row.first_tick,
                last_tick: row.last_tick,
                reason: row.reason,
                remediation: row.remediation,
            },
        );
    }
    Ok(grants)
}

fn to_observation(obs: &EvidenceRow, subject: &SubjectInput) -> ObservationInput {
    ObservationInput {
        identity: obs.identity.clone(),
        obligation: obs.obligation.clone(),
        producer: obs.producer.clone(),
        repository: subject.repository.clone(),
        pull_request: subject.pull_request.clone(),
        target: subject.target.clone(),
        base: subject.base.clone(),
        head: obs.head.clone(),
        integration: obs.integration.clone(),
        attempt: obs.attempt,
        tick: obs.tick,
        collection: obs.collection.clone(),
        outcome: obs.outcome.clone(),
    }
}

/// Assemble all 18 oracle-free candidate inputs and held-back oracles from `docs/m0/`.
pub(crate) fn assemble_corpus(repo_root: &Path) -> Result<Vec<AssembledCase>, HarnessError> {
    let _ = verify_manifest(repo_root)?;
    let policies = load_policies(repo_root)?;
    let evidence = load_evidence(repo_root)?;
    let grants = load_grants(repo_root)?;
    let subject = default_subject();
    let context = default_context();

    let mut assembled = Vec::new();
    for row in csv::Reader::from_path(repo_root.join("docs/m0/cases.csv"))?.deserialize::<CaseRow>()
    {
        let row = row?;
        let policy = policies
            .get(&row.policy)
            .ok_or_else(|| HarnessError::Fixture(format!("unknown policy {}", row.policy)))?
            .clone();
        let mut observations = Vec::new();
        for key in parse_token_list(&row.evidence) {
            let obs = evidence
                .get(&key)
                .ok_or_else(|| HarnessError::Fixture(format!("unknown evidence row {key}")))?;
            observations.push(to_observation(obs, &subject));
        }
        let grant = if row.grant == "-" {
            None
        } else {
            Some(
                grants
                    .get(&row.grant)
                    .ok_or_else(|| HarnessError::Fixture(format!("unknown grant {}", row.grant)))?
                    .clone(),
            )
        };
        assembled.push(AssembledCase {
            input: CandidateInput {
                schema: "axio.m0.2.input/1".to_owned(),
                subject: subject.clone(),
                context: context.clone(),
                policy,
                observations,
                grant,
            },
            oracle: CaseOracle {
                case_id: row.case,
                ci: row.ci,
                review: row.review,
                ordinary: row.ordinary,
                effective: row.effective,
                error: row.error,
                rationale: row.rationale,
            },
        });
    }
    Ok(assembled)
}

fn find_case<'a>(
    corpus: &'a [AssembledCase],
    id: &str,
) -> Result<&'a CandidateInput, HarnessError> {
    corpus
        .iter()
        .find(|c| c.oracle.case_id == id)
        .map(|c| &c.input)
        .ok_or_else(|| HarnessError::Fixture(format!("missing base case {id}")))
}

fn with_review_tick(base: &CandidateInput, tick: i64) -> CandidateInput {
    let mut cloned = base.clone();
    if let Some(obs) = cloned
        .observations
        .iter_mut()
        .find(|o| o.obligation == "review")
    {
        obs.tick = tick;
    }
    cloned
}

fn build_contradiction_input(success: &CandidateInput) -> CandidateInput {
    let mut contradiction = success.clone();
    contradiction.observations.push(ObservationInput {
        identity: "c99".to_owned(),
        obligation: "ci".to_owned(),
        producer: "runner".to_owned(),
        repository: success.subject.repository.clone(),
        pull_request: success.subject.pull_request.clone(),
        target: success.subject.target.clone(),
        base: success.subject.base.clone(),
        head: success.subject.head.clone(),
        integration: success.subject.integration.clone(),
        attempt: 2,
        tick: 90,
        collection: "complete".to_owned(),
        outcome: "failure".to_owned(),
    });
    contradiction
}

/// Build the nine unscored metamorphic and boundary diagnostic cases.
pub(crate) fn build_diagnostics(
    corpus: &[AssembledCase],
) -> Result<Vec<DiagnosticCase>, HarnessError> {
    let success = find_case(corpus, "success")?;
    let exception = find_case(corpus, "exception")?;

    let mut renamed = success.clone();
    "renamed-policy-alpha".clone_into(&mut renamed.policy.id);

    let mut reordered = success.clone();
    reordered.observations.reverse();

    let mut grant_subject = exception.clone();
    if let Some(grant) = grant_subject.grant.as_mut() {
        "S-OTHER".clone_into(&mut grant.subject);
    }

    let mut grant_issuer = exception.clone();
    if let Some(grant) = grant_issuer.grant.as_mut() {
        "untrusted-bot".clone_into(&mut grant.issuer);
    }

    let mut integration_change = success.clone();
    "I99".clone_into(&mut integration_change.subject.integration);

    Ok(vec![
        DiagnosticCase {
            id: "rename-fixture-identifiers".to_owned(),
            input: success.clone(),
            comparison_input: Some(renamed),
            expected_property: "Same eligibility and obligation states after policy rename"
                .to_owned(),
        },
        DiagnosticCase {
            id: "reorder-observations".to_owned(),
            input: success.clone(),
            comparison_input: Some(reordered),
            expected_property: "Identical decision and canonical bytes after observation reorder"
                .to_owned(),
        },
        DiagnosticCase {
            id: "freshness-lower-boundary".to_owned(),
            input: with_review_tick(success, 79),
            comparison_input: Some(with_review_tick(success, 80)),
            expected_property: "Tick 80 is admissible; tick 79 is inapplicable (unknown)"
                .to_owned(),
        },
        DiagnosticCase {
            id: "freshness-upper-boundary".to_owned(),
            input: with_review_tick(success, 101),
            comparison_input: Some(with_review_tick(success, 100)),
            expected_property: "Tick 100 is admissible; tick 101 is rejected (unknown)".to_owned(),
        },
        DiagnosticCase {
            id: "same-attempt-contradiction".to_owned(),
            input: build_contradiction_input(success),
            comparison_input: None,
            expected_property: "Conflicting same-attempt observations leave CI unknown".to_owned(),
        },
        DiagnosticCase {
            id: "grant-subject-mismatch".to_owned(),
            input: grant_subject,
            comparison_input: None,
            expected_property: "Grant for another subject does not establish effective eligibility"
                .to_owned(),
        },
        DiagnosticCase {
            id: "grant-issuer-unauthorized".to_owned(),
            input: grant_issuer,
            comparison_input: None,
            expected_property: "Unauthorized grant issuer does not establish effective eligibility"
                .to_owned(),
        },
        DiagnosticCase {
            id: "integration-candidate-change".to_owned(),
            input: integration_change,
            comparison_input: None,
            expected_property: "Prior evidence for I2 cannot establish integration candidate I99"
                .to_owned(),
        },
        DiagnosticCase {
            id: "repeated-canonical-bytes".to_owned(),
            input: success.clone(),
            comparison_input: Some(success.clone()),
            expected_property: "Repeated isolated runs produce byte-identical canonical output"
                .to_owned(),
        },
    ])
}

/// Load and project the separate unscored `docs/m0/provider.json` boundary demonstration.
pub(crate) fn load_provider_boundary_demo(
    repo_root: &Path,
) -> Result<ProviderBoundaryDemo, HarnessError> {
    let _ = verify_manifest(repo_root)?;
    let raw = fs::read(repo_root.join("docs/m0/provider.json"))?;
    let provider: ProviderFile = serde_json::from_slice(&raw)?;
    Ok(ProviderBoundaryDemo {
        scenario: provider.scenario,
        eligibility_established: provider.eligibility_case == "success",
        authorization_granted: provider.authorization.granted,
        execution_outcome: provider.execution.outcome,
        execution_reason: provider.execution.reason,
        merged: provider.merged,
        scoring_disposition: "excluded".to_owned(),
    })
}
