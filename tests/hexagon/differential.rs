//! AX06 compares two observations of the same release without erasing provenance.
use crate::{FAMILIES, evaluated_receipt, isolated_evaluation};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Runtime {
    Pass,
    Fail,
    Missing,
}

use Runtime::{Fail, Missing, Pass};

fn inputs(_file: Runtime, _ci: Runtime, _schema: &str) -> [Value; 2] {
    [Value::Null, Value::Null]
}

fn check(input: &Value, expected: Runtime, producer: &str) -> Value {
    let rows = input["observations"]
        .as_array()
        .expect("adapter observations");
    assert!(rows.iter().all(|row| row["producer"] == producer));
    let bytes = evaluated_receipt(
        &serde_json::to_vec(input).unwrap(),
        i32::from(expected != Pass),
    );
    let receipt: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(receipt["evaluator_semantics"], "axio.release.eval/1");
    assert_eq!(receipt["ordinary_eligibility"], expected == Pass);
    assert_eq!(receipt["effective_eligibility"], expected == Pass);
    assert_eq!(receipt.get("exception"), Some(&Value::Null));
    let obligations = receipt["obligations"].as_array().unwrap();
    assert_eq!(obligations.len(), FAMILIES.len());
    for (entry, family) in obligations.iter().zip(FAMILIES) {
        let state = if family == "runtime" { expected } else { Pass };
        let (status, reason) = match state {
            Pass => ("met", "evidence.satisfied"),
            Fail => ("failed", "evidence.adverse"),
            Missing => ("unknown", "evidence.missing"),
        };
        let evidence: Vec<_> = rows
            .iter()
            .filter(|row| row["obligation"] == family)
            .map(|row| &row["identity"])
            .collect();
        assert_eq!(evidence.len(), usize::from(state != Missing));
        assert_eq!(
            *entry,
            json!({"id":family,"state":status,"reason":reason,"evidence":evidence})
        );
    }
    receipt
}

fn compare(file: Runtime, ci: Runtime) -> [Value; 2] {
    let [a, b] = inputs(file, ci, "axio.release.input/1");
    let left = check(&a, file, "fixture-collector");
    let right = check(&b, ci, "outside-collector");
    assert_eq!(crate::facts(&a) == crate::facts(&b), file == ci);
    for key in ["subject_id", "artifact_manifest_digest", "policy_digest"] {
        assert_eq!(left[key].as_str().unwrap(), right[key]);
    }
    for key in ["evaluation_input_digest", "evidence_manifest_digest"] {
        assert_ne!(left[key].as_str().unwrap(), right[key].as_str().unwrap());
    }
    [a, b]
}

#[test]
#[ignore = "AX06 RED, awaiting paired adapter inputs"]
fn paired_success() {
    compare(Pass, Pass);
}

#[test]
#[ignore = "AX06 RED, awaiting paired adapter inputs"]
fn paired_adverse() {
    compare(Fail, Fail);
}

#[test]
#[ignore = "AX06 RED, awaiting paired adapter inputs"]
fn paired_absence() {
    compare(Missing, Missing);
}

#[test]
#[ignore = "AX06 RED, awaiting paired adapter inputs"]
fn one_sided_failure_changes_only_that_decision() {
    compare(Pass, Fail);
    compare(Fail, Pass);
}

#[test]
#[ignore = "AX06 RED, awaiting paired adapter inputs"]
fn optional_attestation_preserves_both_decisions() {
    for (mut input, producer) in compare(Pass, Pass)
        .into_iter()
        .zip(["fixture-collector", "outside-collector"])
    {
        let before = check(&input, Pass, producer);
        for row in input["observations"].as_array_mut().unwrap() {
            row["attestation_uri"] = json!(format!(
                "urn:example:{}",
                row["obligation"].as_str().unwrap()
            ));
        }
        let after = check(&input, Pass, producer);
        assert_eq!(before["obligations"], after["obligations"]);
        for key in ["evaluation_input_digest", "evidence_manifest_digest"] {
            assert_ne!(before[key], after[key]);
        }
    }
}

#[test]
#[ignore = "AX06 RED, awaiting paired adapter inputs"]
fn unsupported_wire_version_never_yields_a_decision() {
    for input in inputs(Pass, Pass, "axio.release.input/2") {
        assert_eq!(input["schema"], "axio.release.input/2");
        let run = isolated_evaluation(&serde_json::to_vec(&input).unwrap());
        assert_eq!(run.status, Some(2));
        assert!(run.receipt.is_none() && run.stdout.is_empty());
        let error: Value = serde_json::from_slice(&run.stderr).unwrap();
        assert_eq!(error["error_category"], "unsupported-schema");
        assert_eq!(error["reason"], "input.unsupported_schema");
    }
}
