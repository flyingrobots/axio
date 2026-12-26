//! Mutate real observations independently of the evaluator. Compare the complete reason list.
use super::{CASE, canonical, digest, evaluate, packet, refresh, run};
use serde_json::{Value, json};

const KEY: &str = "KEEP-CRASH-048-after-0";
const ENV: &str = "environment.json";

fn reasons(receipt: &Value, expected: &[(&str, &str, &str)]) {
    let rows: Vec<_> = expected
        .iter()
        .map(|(key, field, code)| {
            json!({
            "case":key,"field":field,"code":code,
            "class":if *code=="missing"{"INCOMPLETE"}else{"VIOLATED"}
            })
        })
        .collect();
    assert_eq!(receipt["reasons"], json!(rows));
}

fn remove(p: &mut Value, path: &str) {
    p["files"].as_object_mut().unwrap().remove(path).unwrap();
    p["index"]["files"]
        .as_array_mut()
        .unwrap()
        .retain(|e| e["path"] != path);
    p["index_blake3"] = json!(digest(&p["index"]));
}

#[test]
fn coordinate_removed() {
    let mut p = packet();
    remove(&mut p, CASE);
    reasons(&evaluate(&p, "INCOMPLETE"), &[(KEY, "case", "missing")]);
}

#[test]
fn count_preserving_duplicate() {
    let mut p = packet();
    let other = "KEEP-CRASH-048-before-0";
    assert_eq!(p["files"][format!("cases/{other}.json")]["key"], other);
    p["files"][CASE]["key"] = json!(other);
    refresh(&mut p, CASE);
    reasons(
        &evaluate(&p, "VIOLATED"),
        &[(KEY, "key", "duplicate-case"), (KEY, "key", "mismatch")],
    );
}

#[test]
fn replacement_plan_cannot_choose_policy_or_binary() {
    for (field, replacement) in [
        ("policy", json!("other/1")),
        ("candidate_binary", json!("3".repeat(64))),
    ] {
        let mut p = packet();
        p["files"]["plan.json"][field] = replacement;
        refresh(&mut p, "plan.json");
        let mut expected = [("", field, "mismatch"), ("", "plan", "mismatch")];
        expected.sort_unstable();
        reasons(&evaluate(&p, "VIOLATED"), &expected);
    }
}

#[test]
fn wrong_volume() {
    let mut p = packet();
    p["files"][CASE]["opened"][0]["mount_id"] = json!("999");
    refresh(&mut p, CASE);
    reasons(
        &evaluate(&p, "VIOLATED"),
        &[(KEY, "opened.mount_id", "mismatch")],
    );
}

#[test]
fn missing_root_stage_sync_observation() {
    // Keep retention-recovery.md assigns 037 to root stage synchronization.
    let mut p = packet();
    let path = "cases/KEEP-CRASH-037-after-0.json";
    let marker = p["files"][path]
        .as_object_mut()
        .unwrap()
        .remove("reached")
        .unwrap();
    remove(&mut p, marker["path"].as_str().unwrap());
    refresh(&mut p, path);
    reasons(
        &evaluate(&p, "INCOMPLETE"),
        &[("KEEP-CRASH-037-after-0", "reached", "missing")],
    );
}

#[test]
fn forged_green_cannot_hide_reversed_recovery() {
    let mut p = packet();
    p["files"][CASE]["recovery"]["steps"]
        .as_array_mut()
        .unwrap()
        .reverse();
    refresh(&mut p, CASE);
    reasons(&evaluate(&p, "VIOLATED"), &[(KEY, "recovery", "mismatch")]);
    p["summary"] = json!("ELIGIBLE");
    reasons(
        &evaluate(&p, "VIOLATED"),
        &[
            ("", "summary", "false-success"),
            (KEY, "recovery", "mismatch"),
        ],
    );
}

#[test]
fn mixed_runs_with_stale_and_fresh_index() {
    let mut p = packet();
    p["files"][CASE]["run"] = json!("7".repeat(64));
    reasons(
        &evaluate(&p, "VIOLATED"),
        &[("", CASE, "integrity"), (KEY, "run", "mismatch")],
    );
    refresh(&mut p, CASE);
    reasons(&evaluate(&p, "VIOLATED"), &[(KEY, "run", "mismatch")]);
}

fn entry(p: &Value, path: &str) -> Value {
    p["index"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["path"] == path)
        .unwrap()
        .clone()
}

#[test]
fn legal_root_from_the_wrong_generation() {
    let mut p = packet();
    let reader = "artifacts/KEEP-CRASH-048-after-0-first-reader.json";
    let root = "artifacts/KEEP-CRASH-048-after-0-first-root.bin";
    let replacement = include_str!("generation-two.hex").trim();
    let bytes = hex::decode(replacement).unwrap();
    let mut reference = entry(&p, root);
    reference["length"] = json!(bytes.len());
    reference["blake3"] = json!(blake3::hash(&bytes).to_hex().as_str());
    p["files"][root] = json!(replacement);
    let index = p["index"]["files"].as_array_mut().unwrap();
    *index.iter_mut().find(|e| e["path"] == root).unwrap() = reference.clone();
    p["files"][reader]["root"] = reference;
    refresh(&mut p, reader);
    p["files"][CASE]["first"] = entry(&p, reader);
    refresh(&mut p, CASE);
    reasons(
        &evaluate(&p, "VIOLATED"),
        &[(KEY, "first.root", "illegal-reader")],
    );
}

#[test]
fn unordered_lists_preserve_eligibility() {
    let mut p = packet();
    reasons(&evaluate(&p, "ELIGIBLE"), &[]);
    p["index"]["files"].as_array_mut().unwrap().reverse();
    p["files"][CASE]["opened"].as_array_mut().unwrap().reverse();
    refresh(&mut p, CASE);
    reasons(&evaluate(&p, "ELIGIBLE"), &[]);
}

// Reconstruct a packet for a published observation predating the transport.
// The zero binary ID is a synthetic placeholder, never a measured Keep binary.
#[test]
fn ext2_admission_despite_twelve_green_tests() {
    let history: Value = serde_json::from_str(include_str!("ext2.json")).unwrap();
    let mut p = packet();
    let mut plan = p["files"]["plan.json"].clone();
    plan["candidate_commit"] = history["revision"].clone();
    plan["candidate_binary"] = json!("0".repeat(64));
    let pin = digest(&plan);
    p["plan_blake3"] = json!(pin);
    p["files"]["plan.json"] = plan.clone();
    refresh(&mut p, "plan.json");
    for row in plan["cases"].as_array().unwrap() {
        let path = format!("cases/{}.json", row["key"].as_str().unwrap());
        p["files"][&path]["plan"] = json!(pin);
        refresh(&mut p, &path);
    }
    p["summary"] = history["summary"].clone();
    assert_eq!(
        p["summary"],
        json!({"suite":"catalog_writer","passed":12,"failed":0})
    );
    // ext2 mounted by the ext4 driver. A driver string cannot override the observation.
    assert_eq!(p["files"][ENV]["driver"], "ext4");
    p["files"][ENV]["admission_probe"] = history["probe"].clone();
    refresh(&mut p, ENV);
    let out = run(&canonical(&p), &canonical(&plan), &pin);
    assert_eq!(out.status.code(), Some(1));
    let receipt: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        receipt["subject"]["commit"],
        "a783487f9e7c51577bb673ee392ef81de64e8fb5"
    );
    assert_eq!(receipt["status"], "VIOLATED");
    reasons(
        &receipt,
        &[("", "admission_probe.filesystem", "outside-profile-admitted")],
    );
}

#[test]
fn distinguish_admission_from_filesystem_identity() {
    for (fs, admitted, status, expected) in [
        ("ext4", true, "ELIGIBLE", None),
        (
            "ext4",
            false,
            "VIOLATED",
            Some(("", "admission_probe.admitted", "refused")),
        ),
        (
            "ext2",
            false,
            "VIOLATED",
            Some(("", "admission_probe.filesystem", "outside-profile")),
        ),
        (
            "ext3",
            true,
            "VIOLATED",
            Some(("", "admission_probe.filesystem", "outside-profile-admitted")),
        ),
    ] {
        let mut p = packet();
        p["files"][ENV]["admission_probe"] = json!({"filesystem":fs,"admitted":admitted});
        refresh(&mut p, ENV);
        reasons(&evaluate(&p, status), expected.as_slice());
    }
    let mut p = packet();
    p["files"][ENV]["admission_probe"] = json!({"filesystem":"ext2","admitted":"true"});
    refresh(&mut p, ENV);
    super::error(&run(&canonical(&p), super::PLAN, super::PIN));
}
