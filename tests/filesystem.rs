//! Black-box checks against the portable Keep campaign.
#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "fixed fixture shapes and child process checks"
)]

use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::symlink,
    process::{Command, Output},
};

const PIN: &str = "bbab893f92e393a7c05c535c4d3453e9c87209f4a882de9c11e525eb85063052";
const GOLD: &[u8] = include_bytes!("filesystem/ext4.json");
const PLAN: &[u8] = include_bytes!("filesystem/plan.json");
const CASE: &str = "cases/KEEP-CRASH-048-after-0.json";

fn run(raw: &[u8], plan: &[u8], pin: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("bundle"), raw).unwrap();
    fs::write(dir.path().join("plan"), plan).unwrap();
    invoke(dir.path(), pin)
}
fn invoke(dir: &std::path::Path, pin: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_axio"))
        .current_dir(dir)
        .env_clear()
        .args([
            "evaluate-filesystem",
            "--plan",
            "plan",
            "--plan-blake3",
            pin,
            "--bundle",
            "bundle",
        ])
        .output()
        .unwrap()
}
fn packet() -> Value {
    serde_json::from_slice(GOLD).unwrap()
}
fn canonical(value: &Value) -> Vec<u8> {
    let mut sorted = value.clone();
    sorted.sort_all_objects();
    serde_json::to_vec(&sorted).unwrap()
}
fn digest(value: &Value) -> String {
    blake3::hash(&canonical(value)).to_hex().to_string()
}
fn refresh(p: &mut Value, path: &str) {
    let content = canonical(&p["files"][path]);
    let entry = p["index"]["files"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["path"] == path)
        .unwrap();
    entry["length"] = json!(content.len());
    entry["blake3"] = json!(blake3::hash(&content).to_hex().as_str());
    p["index_blake3"] = json!(digest(&p["index"]));
}
fn evaluate(p: &Value, status: &str) -> Value {
    let output = run(&serde_json::to_vec(p).unwrap(), PLAN, PIN);
    assert_eq!(
        output.status.code(),
        Some(i32::from(status != "ELIGIBLE")),
        "{output:?}"
    );
    let receipt: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(receipt["status"], status, "{receipt}");
    receipt
}
#[test]
fn offline_golden() {
    let p = packet();
    let receipt = evaluate(&p, "ELIGIBLE");
    assert_eq!(receipt["reasons"], json!([]));
    assert_eq!(receipt["plan"], PIN);
    assert_eq!(
        receipt["subject"]["commit"],
        p["files"]["plan.json"]["candidate_commit"]
    );
    assert_eq!(receipt["policy"], "keep.retention-process-death/1");
    assert_eq!(receipt["index"], p["index_blake3"]);
    assert_eq!(receipt["evaluator"], "axio.filesystem/1");
    let bytes = run(GOLD, PLAN, PIN).stdout;
    assert_eq!(bytes, run(GOLD, PLAN, PIN).stdout);
    assert_eq!(
        bytes,
        axio_core::encode_value_jcs(&receipt).unwrap().as_bytes()
    );
}
#[test]
fn incomplete_even_if_green_and_violation_wins() {
    let mut p = packet();
    p["summary"] = json!("ELIGIBLE");
    p["files"][CASE].as_object_mut().unwrap().remove("first");
    refresh(&mut p, CASE);
    let missing = json!({"case":"KEEP-CRASH-048-after-0","field":"first","code":"missing","class":"INCOMPLETE"});
    assert_eq!(evaluate(&p, "INCOMPLETE")["reasons"], json!([missing]));
    let early = "cases/KEEP-CRASH-036-before-0.json";
    p["files"][early]["retry"] = json!("unexpected");
    refresh(&mut p, early);
    let reasons = evaluate(&p, "VIOLATED")["reasons"].clone();
    assert_eq!(reasons[0]["code"], "false-success");
    assert_eq!(reasons[1]["field"], "retry");
    assert_eq!(reasons[2], missing);
}
fn error(output: &Output) {
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, b"");
}
#[test]
fn refuses_invalid_inputs() {
    for raw in [
        b"".as_slice(),
        br#"{"x":0,"x":1}"#,
        &vec![b' '; 16 * 1024 * 1024 + 1],
    ] {
        error(&run(raw, PLAN, PIN));
    }
    error(&run(GOLD, PLAN, &"0".repeat(64)));
    for mode in ["duplicate", "escape", "missing", "oversized"] {
        let mut p = packet();
        let first = p["index"]["files"][0].clone();
        match mode {
            "duplicate" => p["index"]["files"].as_array_mut().unwrap().push(first),
            "escape" => p["index"]["files"][0]["path"] = json!("../escape"),
            "missing" => {
                p["files"].as_object_mut().unwrap().remove(CASE);
            }
            _ => p["files"][CASE] = json!("x".repeat(65537)),
        }
        p["index_blake3"] = json!(digest(&p["index"]));
        error(&run(&serde_json::to_vec(&p).unwrap(), PLAN, PIN));
    }
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("plan"), PLAN).unwrap();
    error(&invoke(dir.path(), PIN));
    fs::write(dir.path().join("real"), GOLD).unwrap();
    symlink("real", dir.path().join("bundle")).unwrap();
    error(&invoke(dir.path(), PIN));
}
#[test]
fn refuses_unknown_plan_predicate() {
    let mut plan: Value = serde_json::from_slice(PLAN).unwrap();
    plan["predicates"] = json!(["trust-producer"]);
    error(&run(
        GOLD,
        &serde_json::to_vec(&plan).unwrap(),
        &digest(&plan),
    ));
}

#[test]
fn validate_wire_contracts() {
    let p = packet();
    let plan: Value = serde_json::from_slice(PLAN).unwrap();
    let input = json!({"plan":plan,"plan_blake3":PIN,"bundle":p});
    let receipt = evaluate(&p, "ELIGIBLE");
    for (schema, value) in [
        (
            include_str!("../contracts/v1/filesystem-input.schema.json"),
            &input,
        ),
        (
            include_str!("../contracts/v1/filesystem-receipt.schema.json"),
            &receipt,
        ),
    ] {
        let validator = jsonschema::validator_for(&serde_json::from_str(schema).unwrap()).unwrap();
        validator.validate(value).unwrap();
        assert!(!validator.is_valid(&json!({})));
    }
}

#[test]
fn reject_directory_syntax_on_files() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("plan"), PLAN).unwrap();
    fs::write(dir.path().join("bundle"), GOLD).unwrap();
    for (plan, bundle) in [
        ("plan", "bundle/"),
        ("plan", "bundle/."),
        ("plan/", "bundle"),
        ("plan/.", "bundle"),
    ] {
        error(
            &Command::new(env!("CARGO_BIN_EXE_axio"))
                .current_dir(dir.path())
                .env_clear()
                .args([
                    "evaluate-filesystem",
                    "--plan",
                    plan,
                    "--plan-blake3",
                    PIN,
                    "--bundle",
                    bundle,
                ])
                .output()
                .unwrap(),
        );
    }
}
#[test]
fn launcher_projection_is_checked_after_rehash() {
    for (from, to) in [
        ("@loop-0", "@loop-xyz"),
        ("@scratch-5775-0", "@scratch-abc-1"),
        ("released @scratch-5775-0\n", "released @scratch-5775-0"),
    ] {
        let mut p = packet();
        let report = p["launcher"]["report"].as_str().unwrap().replace(from, to);
        assert_ne!(report, p["launcher"]["report"]);
        let raw = report
            .replace("@scratch-", "/tmp/keep-fs-")
            .replace("@loop-", "/dev/loop");
        p["launcher"]["report"] = json!(report);
        p["launcher_blake3"] = json!(blake3::hash(raw.as_bytes()).to_hex().as_str());
        assert_eq!(
            evaluate(&p, "VIOLATED")["reasons"],
            json!([{"case":"","field":"launcher.report","code":"placement","class":"VIOLATED"}])
        );
    }
}
#[test]
fn all_missing_launcher_inputs_are_reported() {
    let mut p = packet();
    p["launcher"].as_object_mut().unwrap().remove("report");
    p.as_object_mut().unwrap().remove("launcher_blake3");
    let receipt = evaluate(&p, "INCOMPLETE");
    assert_eq!(receipt["reasons"][0]["field"], "launcher.report");
    assert_eq!(receipt["reasons"][1]["field"], "launcher_blake3");
}
#[test]
fn effect_paths_cannot_escape() {
    let mut p = packet();
    p["files"][CASE]["first_effects"][0]["name"] = json!("../outside");
    refresh(&mut p, CASE);
    error(&run(&canonical(&p), PLAN, PIN));
}
#[test]
fn preservation_requires_observing_the_stage() {
    let mut p = packet();
    let path = "cases/KEEP-CRASH-036-during-0.json";
    for phase in ["first", "recovered", "final"] {
        p["files"][path][format!("{phase}_effects")][0]["name"] = json!("retention/unrelated");
    }
    refresh(&mut p, path);
    assert_eq!(
        evaluate(&p, "INCOMPLETE")["reasons"][0]["field"],
        "final_effects.stage"
    );
}

#[test]
fn broken_output_returns_four() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "evaluate-filesystem",
            "--plan",
            "tests/filesystem/plan.json",
            "--plan-blake3",
            PIN,
            "--bundle",
            "tests/filesystem/ext4.json",
        ])
        .stdout(writer)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(4));
}

#[test]
fn empty_handshake_is_not_a_valid_plan() {
    let mut plan: Value = serde_json::from_slice(PLAN).unwrap();
    plan["termination"]["ready"] = json!("");
    error(&run(GOLD, &canonical(&plan), &digest(&plan)));
}

#[test]
fn wire_contract_accepts_incomplete_packet() {
    let mut p = packet();
    for field in ["launcher", "launcher_blake3", "index_blake3", "plan_blake3"] {
        p.as_object_mut().unwrap().remove(field);
    }
    p["index"].as_object_mut().unwrap().remove("run");
    let plan: Value = serde_json::from_slice(PLAN).unwrap();
    let input = json!({"plan":plan,"plan_blake3":PIN,"bundle":p});
    let schema: Value =
        serde_json::from_str(include_str!("../contracts/v1/filesystem-input.schema.json")).unwrap();
    assert!(jsonschema::is_valid(&schema, &input));
    evaluate(&p, "INCOMPLETE");
}

#[test]
fn exact_lengths_are_portable_across_pattern_engines() {
    for raw in [
        include_str!("../contracts/v1/filesystem-input.schema.json"),
        include_str!("../contracts/v1/filesystem-receipt.schema.json"),
    ] {
        let schema: Value = serde_json::from_str(raw).unwrap();
        for (field, width) in [
            ("/properties/plan_blake3", 64),
            ("/properties/subject/properties/commit", 40),
            ("/properties/plan/properties/candidate_commit", 40),
            ("/properties/index", 64),
        ] {
            if let Some(spec) = schema.pointer(field) {
                assert_eq!(spec["minLength"], width);
                assert_eq!(spec["maxLength"], width);
                assert!(!jsonschema::is_valid(
                    spec,
                    &json!(format!("{}\n", "a".repeat(width)))
                ));
            }
        }
    }
}

#[path = "filesystem/mutations.rs"]
mod mutations;
