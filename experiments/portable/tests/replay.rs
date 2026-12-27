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
    // A matching scope survives signature rejection in unverified-latest.
    let mut applicable = 0;
    let mut admissible = 0;
    let mut rejected = Vec::new();
    for entry in fs::read_dir(&cases)? {
        let case = entry?.path();
        if !case.is_dir() {
            continue;
        }
        let assessment: Value = serde_json::from_slice(&fs::read(case.join("assessment.json"))?)?;
        for row in assessment["claims"].as_array().ok_or("missing claims")? {
            if row["passed"] == false {
                applicable += usize::from(row["applicable"] == true);
                admissible += usize::from(row["admissible"] == true);
                if row["applicable"] == true && row["admissible"] == false {
                    rejected.push((
                        case.clone(),
                        row["execution"].clone(),
                        row["authentic"].clone(),
                        row["reasons"].clone(),
                    ));
                }
            }
        }
    }
    assert_eq!((applicable, admissible), (15, 14));
    assert_eq!(
        rejected,
        vec![(
            cases.join("unverified-latest"),
            json!("run-1"),
            json!(false),
            json!(["signature.invalid"])
        )]
    );
    assert_eq!(
        metrics,
        json!({"applicable_failures":applicable,"admissible_failures":admissible,"cases":48,"false_satisfaction":0,"lost_failures":0,"replay_disagreements":0,"unauthorized_accepted":0,"unexplained":0})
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
