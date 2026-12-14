//! Axio M0 charter and Parley-vous protocol checks against isolated CLI processes.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use parley_vous::{
    NativeEnvironment, NativeFilesystem,
    read::{self, ReadOptions, Source, Validation, Validator},
};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

struct Scene(TempDir);

impl Scene {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let fixture = root.path().join("docs/m0");
        fs::create_dir_all(&fixture).unwrap();
        for file in [
            "cases.csv",
            "grants.csv",
            "policies.csv",
            "evidence.csv",
            "provider.json",
        ] {
            fs::copy(Path::new("docs/m0").join(file), fixture.join(file)).unwrap();
        }
        Self(root)
    }

    fn command(&self) -> Command {
        let root = self.0.path().canonicalize().unwrap();
        let mut cli = Command::new(env!("CARGO_BIN_EXE_axio"));
        cli.current_dir(&root)
            .env_clear()
            .env("HOME", &root)
            .env("XDG_STATE_HOME", root.join("state"));
        cli
    }

    fn mutate(&self, file: &str, before: &str, after: &str) {
        let path = self.0.path().join("docs/m0").join(file);
        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content.matches(before).count(), 1, "{before}");
        fs::write(path, content.replace(before, after)).unwrap();
    }

    fn refuses(&self, reason: &str) {
        let result = self.command().arg("check").output().unwrap();
        assert_eq!(result.status.code(), Some(1), "{reason}: {result:?}");
        let lines = machine(&result);
        assert!(
            lines.iter().any(|line| line["event"] == "result"
                && line["reason"] == reason
                && line["ok"] == false),
            "{reason}: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line["event"] == "end" && line["status"] == 1)
        );
    }

    fn records(&self, dir: &str, source: Source) -> Vec<Value> {
        fs::read_dir(self.0.path().join(dir))
            .expect("missing evidence directory")
            .map(Result::unwrap)
            .map(|entry| entry.path())
            .filter(|p| p.extension().is_some_and(|s| s == "jsonl"))
            .flat_map(|path| {
                let file = read::read_receipt_file(
                    &NativeFilesystem::default(),
                    &NativeEnvironment,
                    path.to_str().unwrap(),
                    &ReadOptions { source, cwd: None },
                )
                .unwrap();
                assert!(file.defects.is_empty(), "{:?}", file.defects);
                file.records.into_iter().map(|record| record.value)
            })
            .collect()
    }
}

fn machine(output: &Output) -> Vec<Value> {
    let validator = Validator::shipped();
    let lines: Vec<Value> = [&output.stdout, &output.stderr]
        .into_iter()
        .flat_map(|bytes| std::str::from_utf8(bytes).unwrap().lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(!lines.is_empty(), "expected JSON Lines on stdout or stderr");
    for line in &lines {
        if line["_schema"]["id"] == "axio.check.result" {
            let document = fs::read("schemas/check.json").unwrap();
            let schema: Value = serde_json::from_slice(&document).unwrap();
            jsonschema::validator_for(&schema)
                .unwrap()
                .validate(line)
                .unwrap();
        } else {
            assert!(
                matches!(validator.validate(line), Validation::Validated { .. }),
                "{line}"
            );
        }
    }
    lines
}

#[test]
fn complete_comparison_set() {
    let output = Scene::new().command().arg("check").output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let lines = machine(&output);
    assert!(lines.iter().any(|line| line["event"] == "result"
        && line["ok"] == true
        && line["cases"] == 18
        && line["reason"] == "verified"));
}

#[test]
fn removing_any_required_case_breaks_coverage() {
    let cases = fs::read_to_string("docs/m0/cases.csv").unwrap();
    assert_eq!(cases.lines().skip(1).count(), 18);
    for row in cases.lines().skip(1) {
        let scene = Scene::new();
        scene.mutate("cases.csv", &format!("{row}\n"), "");
        scene.refuses("coverage");
    }
}

#[test]
fn missing_reference() {
    for (row, reason) in [
        ("success,absent,pass ready,-", "policy"),
        ("success,standard,absent,-", "evidence"),
        ("success,standard,pass ready,absent", "grant"),
    ] {
        let scene = Scene::new();
        scene.mutate("cases.csv", "success,standard,pass ready,-", row);
        scene.refuses(reason);
    }
}

fn refuses_case(before: &str, after: &str, reason: &str) {
    let scene = Scene::new();
    scene.mutate("cases.csv", before, after);
    scene.refuses(reason);
}

#[test]
fn errors_cannot_also_return_receipts() {
    refuses_case("yes,yes,-,Both", "yes,yes,invalid-policy,Both", "ambiguous");
}

#[test]
fn policy_comparison_requires_identical_evidence() {
    refuses_case(
        "missing-review,standard,pass,",
        "missing-review,standard,pass ready,",
        "counterfactual",
    );
}

#[test]
fn exception_cannot_erase_original_failure() {
    refuses_case(
        "grant,failed,met,no,yes",
        "grant,met,met,yes,yes",
        "original",
    );
}

#[test]
fn failed_ci_cannot_declare_ordinary_eligibility() {
    refuses_case("no,no,-,A positive", "yes,yes,-,A positive", "ordinary");
}

#[test]
fn grant_must_remain_bound_to_the_exception_case() {
    refuses_case("grant,failed,met,no,yes", "-,failed,met,no,yes", "grant");
}

#[test]
fn duplicate_identity_stays_a_receipt_free_error() {
    refuses_case("-,duplicate-identity", "no,duplicate-identity", "ambiguous");
}

#[test]
fn revision_of_frozen_inputs_requires_an_explicit_update() {
    for file in ["cases.csv", "grants.csv", "policies.csv", "evidence.csv"] {
        let scene = Scene::new();
        let path = scene.0.path().join("docs/m0").join(file);
        let text = fs::read_to_string(&path).unwrap();
        fs::write(path, text.replace('\n', "\r\n")).unwrap();
        scene.refuses("digest");
    }
}

#[test]
fn prior_head_request_can_block_authorized_delivery() {
    for (original, changed) in [
        ("prior-head-refusal", "success"),
        ("success", "minimal"),
        ("granted\": true", "granted\": false"),
        ("H1", "H2"),
        ("refused", "allowed"),
        ("merged\": false", "merged\": true"),
    ] {
        let scene = Scene::new();
        scene.mutate("provider.json", original, changed);
        scene.refuses("provider");
    }
}

#[test]
fn subject_mismatches_isolate_one_field_each() {
    for (original, changed) in [("H1,I2", "H1,I9"), ("H2,I3", "H9,I3")] {
        let scene = Scene::new();
        scene.mutate("evidence.csv", original, changed);
        scene.refuses("subject");
    }
}

#[test]
fn malformed_inputs_leave_no_raw_content() {
    let scene = Scene::new();
    scene.mutate("cases.csv", "success,standard", "private-witness");
    scene.refuses("table");
    let receipts = scene.records(".parley-vous/receipts", Source::Receipt);
    assert!(receipts.iter().any(|line| line["event"] == "result"));
    assert!(!json!(receipts).to_string().contains("private-witness"));
}

#[test]
fn discovery_describes_the_declared_command_and_schema() {
    for args in [&["--schema"][..], &["--help"], &["check", "--help"]] {
        let output = Scene::new().command().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let lines = machine(&output);
        assert!(lines.iter().any(|line| line["event"] == "command"
            && line["name"] == "check"
            && line["effects"]["network"] == false));
        assert!(lines.iter().any(|line| line["event"] == "schema"
            && line["id"] == "axio.check.result"
            && line["version"] == "1.0.0"));
    }
}

#[test]
fn human_mode_explains_the_outcome() {
    for flag in ["--human", "--humanize"] {
        let output = Scene::new()
            .command()
            .args(["check", flag])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains("Verified 18 M0 cases")
        );
    }
}

#[test]
fn no_history_configuration_keeps_local_receipts() {
    let scene = Scene::new();
    let output = scene.command().arg("check").output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(!scene.0.path().join("state/parley-vous/history").exists());
    let receipts = scene.records(".parley-vous/receipts", Source::Receipt);
    assert!(
        receipts
            .iter()
            .any(|line| line["event"] == "end" && line["status"] == 0)
    );
}

#[test]
fn fresh_reader_distinguishes_runs_without_retaining_rejected_arguments() {
    let scene = Scene::new();
    let history = scene.0.path().canonicalize().unwrap().join("history");
    let invoke = |args: &[&str]| {
        scene
            .command()
            .env("PARLEY_VOUS_HISTORY", &history)
            .args(args)
            .output()
            .unwrap()
    };
    let success = invoke(&["check"]);
    let failure = invoke(&["check", "private-witness"]);
    let receipts = scene.records(".parley-vous/receipts", Source::Receipt);
    let shared = scene.records("history", Source::History);
    assert_eq!(success.status.code(), Some(0));
    assert_eq!(failure.status.code(), Some(2));
    for (output, status) in [(&success, 0), (&failure, 2)] {
        let lines = machine(output);
        let run = lines.iter().find(|v| v["event"] == "run").unwrap()["run"]
            .as_str()
            .unwrap();
        for evidence in [&receipts, &shared, &lines] {
            assert!(!json!(evidence).to_string().contains("private-witness"));
            assert!(
                evidence
                    .iter()
                    .any(|v| v["run"] == run && v["event"] == "end" && v["status"] == status)
            );
            assert!(
                evidence
                    .iter()
                    .any(|v| v["run"] == run && v["event"] == "result" && v["ok"] == (status == 0))
            );
        }
    }
}

#[test]
fn input_identity_follows_the_checked_bytes() {
    use sha2::{Digest, Sha256};
    let scene = Scene::new();
    let check = || {
        let output = scene.command().arg("check").output().unwrap();
        assert_eq!(output.status.code(), Some(0));
        let records = scene.records(".parley-vous/receipts", Source::Receipt);
        let lines = machine(&output);
        let run = &lines.iter().find(|v| v["event"] == "run").unwrap()["run"];
        let settled = records
            .iter()
            .find(|v| v["event"] == "receipt.inputs" && &v["run"] == run)
            .expect("missing receipt.inputs");
        let inputs = settled["inputs"].as_array().unwrap();
        assert_eq!(inputs.len(), 5);
        for name in [
            "cases.csv",
            "policies.csv",
            "evidence.csv",
            "grants.csv",
            "provider.json",
        ] {
            let path = format!("docs/m0/{name}");
            let bytes = fs::read(scene.0.path().join(&path)).unwrap();
            let digest = hex::encode(Sha256::digest(bytes));
            assert!(
                inputs.contains(&json!({"path":path,"sha256":digest})),
                "{path}"
            );
        }
        settled["inv"].as_str().unwrap().to_owned()
    };
    let first = check();
    assert_eq!(first, check());
    // Insignificant whitespace keeps the provider example valid but changes its bytes.
    scene.mutate("provider.json", "\"merged\": false", "\"merged\":  false");
    assert_ne!(first, check());
}

#[test]
fn unavailable_input_never_claims_a_digest() {
    let scene = Scene::new();
    fs::remove_file(scene.0.path().join("docs/m0/provider.json")).unwrap();
    scene.refuses("unreadable");
    let records = scene.records(".parley-vous/receipts", Source::Receipt);
    let settled = records
        .iter()
        .find(|v| v["event"] == "receipt.inputs")
        .expect("missing receipt.inputs");
    assert!(
        settled["inputs"]
            .as_array()
            .unwrap()
            .contains(&json!({"path":"docs/m0/provider.json","error":"input.unreadable"}))
    );
}

#[test]
fn bare_invocation_describes_the_command_without_running_it() {
    let output = Scene::new().command().output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let lines = machine(&output);
    assert!(
        lines
            .iter()
            .any(|v| v["event"] == "command" && v["name"] == "check")
    );
    assert!(lines.iter().all(|v| v["event"] != "result"));
}

fn rejects_provider_document(document: &str) {
    let scene = Scene::new();
    fs::write(scene.0.path().join("docs/m0/provider.json"), document).unwrap();
    scene.refuses("provider");
    let receipts = scene.records(".parley-vous/receipts", Source::Receipt);
    let result = receipts
        .iter()
        .find(|line| line["event"] == "result")
        .unwrap();
    assert_eq!(result["reason"], "provider");
    assert_eq!(result["ok"], false);
    assert!(
        receipts.iter().any(|line| line["run"] == result["run"]
            && line["event"] == "end"
            && line["status"] == 1)
    );
}

#[test]
fn positional_values_cannot_stand_in_for_provider_fields() {
    let fixture: Value = serde_json::from_str(include_str!("../docs/m0/provider.json")).unwrap();
    let positional = json!([
        fixture["scenario"],
        fixture["eligibility_case"],
        fixture["authorization"],
        fixture["change_request"],
        fixture["execution"],
        fixture["merged"]
    ]);
    rejects_provider_document(&positional.to_string());
}

#[test]
fn duplicate_provider_fields_cannot_hide_conflicting_values() {
    let fixture = include_str!("../docs/m0/provider.json");
    rejects_provider_document(
        &fixture.replace(r#""merged": false"#, r#""merged": true, "merged": false"#),
    );
    rejects_provider_document(
        &fixture.replace(r#""granted": true"#, r#""granted": false, "granted": true"#),
    );
}
