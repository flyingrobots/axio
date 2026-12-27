#![forbid(unsafe_code)]
use ring::digest::{SHA256, digest};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

fn trial() -> Command {
    Command::new(env!("CARGO_BIN_EXE_axio-portable-trial"))
}

#[test]
fn all_cases_match_the_offline_reference_through_axio() -> Result {
    let scratch = tempfile::tempdir()?;
    let cases = scratch.path().join("cases");
    let run = trial().arg("run").arg(&cases).output()?;
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let metrics: Value = serde_json::from_slice(&fs::read(cases.join("metrics.json"))?)?;
    assert_eq!(
        metrics,
        json!({"applicable_failures":14,"cases":48,"false_satisfaction":0,"lost_failures":0,"replay_disagreements":0,"unauthorized_accepted":0,"unexplained":0})
    );
    // Original trial index commits to every input, assessment, receipt, reason and next action.
    let index = fs::read(cases.join("index.json"))?;
    assert_eq!(
        hex::encode(digest(&SHA256, &index)),
        "6742f34f767e9e21b9d03bfd7bb583aed820a5b93138ebe6a6bbb8d1a9b1221f"
    );
    Ok(())
}

fn verify(case: &Path) -> std::io::Result<std::process::Output> {
    trial()
        .arg("verify")
        .arg(case)
        .arg("4d71b4e641672feb495942e6ef857a802ea1b47957a35a2c1c2d72f9c72e5355")
        .output()
}

#[test]
fn replay_rejects_drift_at_each_boundary() -> Result {
    let scratch = tempfile::tempdir()?;
    let cases = scratch.path().join("cases");
    let run = trial().arg("run").arg(&cases).output()?;
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let case = cases.join("preemptive");
    assert!(verify(&case)?.status.success());
    assert_eq!(
        verify(&cases.join("guest"))?.status.code(),
        Some(1),
        "accepted coherent substitution"
    );
    for file in [
        "input.json",
        "claims.json",
        "assessment.json",
        "bundle.json",
        "receipt.json",
    ] {
        let path = case.join(file);
        let original = fs::read(&path)?;
        fs::copy(cases.join("guest").join(file), &path)?;
        let refused = verify(&case)?;
        assert_eq!(
            refused.status.code(),
            Some(1),
            "accepted replacement {file}"
        );
        let response: Value = serde_json::from_slice(&refused.stderr)?;
        assert_eq!(response["status"], "refused");
        fs::write(path, original)?;
    }
    Ok(())
}
