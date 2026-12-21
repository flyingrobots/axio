//! Import the synthetic job report against a separately supplied release subject and policy.

use axio_core::{ReleaseSubject, compute_artifact_manifest_digest};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    issuer: String,
    candidate: String,
    manifest: String,
    attempt: u64,
    tick: i64,
    jobs: Vec<Job>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    name: String,
    id: String,
    conclusion: String,
}

pub(super) fn import_jobs(mut frozen: Value, jobs: &Value) -> Result<Value, &'static str> {
    let run = Run::deserialize(jobs).map_err(|_| "invalid job report")?;
    let subject = ReleaseSubject::deserialize(&frozen["subject"]).map_err(|_| "invalid subject")?;
    if run.candidate != subject.id {
        return Err("candidate mismatch");
    }
    let manifest =
        compute_artifact_manifest_digest(&subject.artifacts).map_err(|_| "invalid manifest")?;
    if run.manifest != manifest {
        return Err("manifest mismatch");
    }
    // A missing job stays missing. Never construct observations from the policy's expected list.
    let mut seen = BTreeSet::new();
    let mut observations = Vec::new();
    for job in &run.jobs {
        if !seen.insert(&job.name) {
            return Err("duplicate job");
        }
        let outcome = match job.conclusion.as_str() {
            "success" => "pass",
            "failure" => "fail",
            _ => return Err("unsupported conclusion"),
        };
        observations.push(json!({
            "identity": job.id, "obligation": job.name, "producer": run.issuer,
            "subject_id": run.candidate, "repository": subject.repository, "version": subject.version,
            "source_commit": subject.source_commit, "target_registry": subject.target_registry,
            "artifact_manifest_digest": run.manifest, "attempt": run.attempt, "tick": run.tick,
            "collection": "complete", "outcome": outcome,
        }));
    }
    frozen["observations"] = Value::Array(observations);
    Ok(frozen)
}
