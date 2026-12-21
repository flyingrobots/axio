//! RFC III §4. Measure the distribution boundary with a public release-v1 fixture.
//! The independent input uses AX01's public subject under a separate two-collector policy.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

mod hexagon;

use hexagon::{
    Verifier, checker_imports, dependencies, import_jobs, isolated_evaluation, pure_receipt, verify,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const WIRE: &[u8] = include_bytes!("hexagon/public-wire.json");
const JOBS: &[u8] = include_bytes!("hexagon/jobs.json");
const PYTHON: &str = include_str!("../contracts/v1/verify_release_independent.py");
const FIRST_PARTY: &[u8] =
    include_bytes!("../docs/rfc/portable-distribution/fixtures/complete/release-input.json");
const FAMILIES: [&str; 7] = [
    "generation",
    "governance",
    "installation",
    "inventory",
    "isolation",
    "refusal",
    "runtime",
];

fn wire() -> Value {
    serde_json::from_slice(WIRE).unwrap()
}

fn frozen_inputs() -> Value {
    let mut input = wire();
    input
        .as_object_mut()
        .unwrap()
        .remove("observations")
        .unwrap();
    input
}

fn evaluated_receipt(input: &[u8], expected_exit: i32) -> Vec<u8> {
    let run = isolated_evaluation(input);
    assert_eq!(run.status, Some(expected_exit), "isolated evaluate-release");
    assert_eq!(run.stderr, b"");
    let receipt = run.receipt.expect("receipt written by evaluate-release");
    assert_eq!(
        run.stdout.strip_suffix(b"\n").unwrap_or(&run.stdout),
        receipt
    );
    receipt
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn standalone_files_reproduce_the_six_exact_payloads() {
    let receipt = evaluated_receipt(WIRE, 0);
    let (exit, report) = verify(Verifier::Axio, WIRE, &receipt);
    assert_eq!(exit, Some(0), "{report}");
    assert_eq!(report["verified"], true);
    assert_eq!(report["receipt_verified"], true);
    assert_eq!(report["artifacts_verified"], true);
    assert_eq!(
        report["verified_artifacts"],
        json!([
            "archive", "contract", "linux", "macos", "package", "windows"
        ])
    );
    assert_eq!(
        report["actual_receipt_digest"],
        hex::encode(Sha256::digest(&receipt))
    );
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn standalone_verification_refuses_another_receipt_for_the_same_subject() {
    let receipt = evaluated_receipt(WIRE, 0);
    let (exit, report) = verify(Verifier::Axio, FIRST_PARTY, &receipt);
    assert_eq!(exit, Some(1), "{report}");
    assert_eq!(report["verified"], false);
    assert_eq!(report["receipt_verified"], false);
    assert_eq!(report["artifacts_verified"], true);
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn independent_consumer_replays_public_wire_bytes() {
    // contracts/v1/README.md §§1, 2 and 4. Both JSON Schema and an independent replay matter.
    let input_schema: Value =
        serde_json::from_str(include_str!("../contracts/v1/release-input.schema.json")).unwrap();
    jsonschema::validator_for(&input_schema)
        .unwrap()
        .validate(&wire())
        .unwrap();
    let receipt = evaluated_receipt(WIRE, 0);
    let receipt_schema: Value =
        serde_json::from_str(include_str!("../contracts/v1/release-receipt.schema.json")).unwrap();
    jsonschema::validator_for(&receipt_schema)
        .unwrap()
        .validate(&serde_json::from_slice(&receipt).unwrap())
        .unwrap();
    let (exit, report) = verify(Verifier::Python, WIRE, &receipt);
    assert_eq!(exit, Some(0), "{report}");
    assert_eq!(report["verified"], true);
    assert_eq!(report["effective_eligibility"], true);
    assert_eq!(
        report["receipt_sha256"],
        hex::encode(Sha256::digest(&receipt))
    );
    assert_eq!(report["subject_id"], wire()["subject"]["id"]);
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn independent_consumer_rejects_noncanonical_bytes() {
    let mut receipt = evaluated_receipt(WIRE, 0);
    receipt.push(b'\n');
    let (exit, report) = verify(Verifier::Python, WIRE, &receipt);
    assert_eq!(exit, Some(1), "{report}");
    assert_eq!(report["verified"], false);
    assert!(
        report["error"]
            .as_str()
            .unwrap()
            .contains("canonical RFC 8785")
    );
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn independent_consumer_reproduces_an_ineligible_decision() {
    let mut input = wire();
    let fact = input["observations"]
        .as_array_mut()
        .unwrap()
        .first_mut()
        .unwrap();
    fact["outcome"] = json!("fail");
    let bytes = serde_json::to_vec(&input).unwrap();
    let receipt = evaluated_receipt(&bytes, 1);
    let (exit, report) = verify(Verifier::Python, &bytes, &receipt);
    assert_eq!(exit, Some(0), "{report}");
    assert_eq!(report["verified"], true);
    assert_eq!(report["effective_eligibility"], false);
    assert_eq!(
        report["receipt_sha256"],
        hex::encode(Sha256::digest(&receipt))
    );
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn substituting_ci_jobs_preserves_the_file_decision() {
    let jobs: Value = serde_json::from_slice(JOBS).unwrap();
    let imported = import_jobs(frozen_inputs(), &jobs).expect("equivalent job facts");
    assert_eq!(
        evaluated_receipt(&serde_json::to_vec(&imported).unwrap(), 0),
        evaluated_receipt(WIRE, 0)
    );
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn failed_ci_job_cannot_inherit_the_file_success() {
    let mut jobs: Value = serde_json::from_slice(JOBS).unwrap();
    let runtime = jobs["jobs"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|j| j["name"] == "runtime")
        .unwrap();
    runtime["conclusion"] = json!("failure");
    let imported = import_jobs(frozen_inputs(), &jobs).expect("adverse job facts");
    let bytes = evaluated_receipt(&serde_json::to_vec(&imported).unwrap(), 1);
    let receipt: Value = serde_json::from_slice(&bytes).unwrap();
    let runtime = receipt["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "runtime")
        .unwrap();
    assert_eq!(runtime["state"], "failed");
    assert_eq!(runtime["reason"], "evidence.adverse");
    assert_eq!(receipt["ordinary_eligibility"], false);
    assert_eq!(receipt["effective_eligibility"], false);
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn importer_refuses_another_candidate() {
    let mut jobs: Value = serde_json::from_slice(JOBS).unwrap();
    jobs["candidate"] = json!("another-build");
    assert_eq!(
        import_jobs(frozen_inputs(), &jobs),
        Err("candidate mismatch")
    );
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn importer_refuses_another_manifest_for_the_same_candidate() {
    let mut jobs: Value = serde_json::from_slice(JOBS).unwrap();
    jobs["manifest"] = json!("0".repeat(64));
    assert_eq!(
        import_jobs(frozen_inputs(), &jobs),
        Err("manifest mismatch")
    );
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn importer_refuses_unknown_conclusions() {
    let mut jobs: Value = serde_json::from_slice(JOBS).unwrap();
    let job = jobs["jobs"].as_array_mut().unwrap().first_mut().unwrap();
    job["conclusion"] = json!("cancelled");
    assert_eq!(
        import_jobs(frozen_inputs(), &jobs),
        Err("unsupported conclusion")
    );
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn core_closure_contains_only_reviewed_implementation_dependencies() {
    // Ratified design §4.1 IV. Include transitive and build edges, exclude dev edges.
    let packages = dependencies("axio-core");
    assert!(
        packages.contains("serde_json"),
        "missing core dependency inventory"
    );
    let reviewed = [
        "axio-core",
        "block-buffer",
        "cfg-if",
        "const-oid",
        "cpufeatures",
        "crypto-common",
        "digest",
        "hex",
        "hybrid-array",
        "itoa",
        "libc",
        "memchr",
        "proc-macro2",
        "quote",
        "serde",
        "serde_core",
        "serde_derive",
        "serde_json",
        "sha2",
        "syn",
        "thiserror",
        "thiserror-impl",
        "typenum",
        "unicode-ident",
        "zmij",
    ];
    let unexpected: Vec<_> = packages
        .iter()
        .filter(|name| !reviewed.contains(&name.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "unreviewed core dependencies: {unexpected:?}"
    );
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn native_verifier_shares_the_decision_kernel() {
    // Calling verify-release in another process cannot establish independent conformance.
    assert!(
        dependencies("axio").contains("axio-core"),
        "missing shared kernel edge"
    );
}

fn reviewed_modules() -> BTreeSet<String> {
    BTreeSet::from(
        [
            "__future__",
            "argparse",
            "hashlib",
            "json",
            "pathlib",
            "re",
            "sys",
        ]
        .map(String::from),
    )
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn independent_verifier_imports_only_reviewed_standard_modules() {
    assert_eq!(checker_imports(PYTHON), reviewed_modules());
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn checker_importing_the_kernel_under_an_alias_loses_independence() {
    let contaminated = format!("{PYTHON}\nfrom axio_core import evaluate_release as confirm\n");
    let actual = checker_imports(&contaminated);
    let refused = &actual - &reviewed_modules();
    assert_eq!(
        refused,
        BTreeSet::from([String::from("axio_core")]),
        "unreported dependency on evaluator"
    );
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn compatible_producer_upgrade_preserves_v1_outcomes() {
    // v1 §2.1 permits attestation_uri. Its presence changes the evidence identity.
    let mut upgraded = wire();
    for row in upgraded["observations"].as_array_mut().unwrap() {
        row["attestation_uri"] = json!(format!(
            "urn:example:{}",
            row["obligation"].as_str().unwrap()
        ));
    }
    let original: Value = serde_json::from_slice(&evaluated_receipt(WIRE, 0)).unwrap();
    let bytes = evaluated_receipt(&serde_json::to_vec(&upgraded).unwrap(), 0);
    let updated: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(original["obligations"], updated["obligations"]);
    assert_eq!(updated["evaluator_semantics"], "axio.release.eval/1");
    assert_ne!(
        original["evidence_manifest_digest"],
        updated["evidence_manifest_digest"]
    );
    assert_ne!(
        original["evaluation_input_digest"],
        updated["evaluation_input_digest"]
    );
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn unsupported_wire_revision_yields_a_diagnostic_without_a_receipt() {
    let mut newer = wire();
    newer["schema"] = json!("axio.release.input/2");
    let run = isolated_evaluation(&serde_json::to_vec(&newer).unwrap());
    assert_eq!(run.status, Some(2), "unsupported contract revision");
    assert!(run.receipt.is_none());
    assert_eq!(run.stdout, b"");
    let error: Value = serde_json::from_slice(&run.stderr).unwrap();
    assert_eq!(error["error_category"], "unsupported-schema");
    assert_eq!(error["reason"], "input.unsupported_schema");
}

fn compare_origins(base: &Value, state: &str, reason: &str) {
    let mut local = base.clone();
    let saved: Value = serde_json::from_slice(FIRST_PARTY).unwrap();
    assert_eq!(saved["subject"], base["subject"]);
    local["observations"] = saved["observations"].clone();
    let first = pure_receipt(&local);
    let outside = pure_receipt(base);
    assert_eq!(
        first["result_kind"], "receipt",
        "missing first-party evaluation"
    );
    assert_eq!(
        outside["result_kind"], "receipt",
        "missing independent-origin evaluation"
    );
    assert_ne!(
        first["evidence_manifest_digest"],
        outside["evidence_manifest_digest"]
    );
    assert_ne!(
        first["evaluation_input_digest"],
        outside["evaluation_input_digest"]
    );
    for key in ["subject_id", "artifact_manifest_digest", "policy_digest"] {
        assert_eq!(first[key], outside[key]);
    }
    for (receipt, input, producer) in [
        (&first, &local, "fixture-collector"),
        (&outside, base, "outside-collector"),
    ] {
        let rows = input["observations"].as_array().unwrap();
        assert_eq!(rows.len(), FAMILIES.len());
        assert!(
            rows.iter().all(|row| row["producer"] == producer),
            "unexpected origin: {producer}"
        );
        let obligations = receipt["obligations"].as_array().unwrap();
        assert_eq!(obligations.len(), FAMILIES.len());
        for (entry, family) in obligations.iter().zip(FAMILIES) {
            assert_eq!(entry["id"], family);
            assert_eq!(entry["state"], state);
            assert_eq!(entry["reason"], reason);
            let fact = rows.iter().find(|row| row["obligation"] == family).unwrap();
            let evidence = if state == "met" {
                json!([fact["identity"]])
            } else {
                json!([])
            };
            assert_eq!(entry["evidence"], evidence);
        }
        assert_eq!(receipt["ordinary_eligibility"], state == "met");
        assert_eq!(receipt["effective_eligibility"], state == "met");
        assert_eq!(receipt["exception"], Value::Null);
    }
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn equal_trust_establishes_all_seven_families_for_both_origins() {
    compare_origins(&wire(), "met", "evidence.satisfied");
}

#[test]
#[ignore = "AX05 RED, awaiting distribution fitness probes"]
fn withdrawing_authority_leaves_both_origins_unestablished() {
    let mut withdrawn = wire();
    withdrawn["context"]["trusted_producers"] = json!({});
    compare_origins(&withdrawn, "unknown", "evidence.missing");
}
