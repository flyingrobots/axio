//! Conformance tests for ADR 0001 discrepancies D1.1–D1.4 (`flyingrobots/axio#42`):
//!
//! - D1.1: Canonical identity for absent vs explicit `null` vs value `occurrence_tick`
//!   and full optional-field audit across merge and release contracts.
//! - D1.2: Per-command CLI exit-code (0/1/2/3/4) and stdout/stderr stream conformance,
//!   reconciled with ADR 0001 Decision 8.
//! - D1.3: Automated field-level GraphQL SDL <-> JSON Schema 2020-12 drift detection,
//!   Founding Design §20 schema-authoring comparison, and contract identity binding.
//! - D1.4: Pilot exception disablement policy, pre-enforcement prerequisites, and
//!   preserved `proposed — awaiting owner sign-off` status in ADR 0001.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use axio_core::{
    EvaluationOutcome, MergeInput, encode_canonical_jcs, evaluate, parse_and_validate_input,
    parse_and_validate_release_input, parse_observed_publication, parse_publication_authorization,
    parse_release_receipt, sha256_hex, verify_receipt,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

const ADR_PATH: &str = "docs/adr/0001-m0-3-minimum-contract.md";
const CONTRACTS_README_PATH: &str = "contracts/v1/README.md";
const GOLDEN_VECTORS_PATH: &str = "contracts/v1/golden-vectors.json";
const GRAPHQL_SDL_PATH: &str = "contracts/v1/axio-v1.graphql";
const INDEPENDENT_VALIDATOR_PATH: &str = "contracts/v1/validate_independent.py";

fn axio_bin() -> &'static str {
    env!("CARGO_BIN_EXE_axio")
}

fn run_axio(args: &[&str]) -> Output {
    Command::new(axio_bin())
        .args(args)
        .output()
        .expect("failed to invoke axio binary")
}

fn load_json(path: &str) -> Value {
    let raw = fs::read_to_string(path).expect("fixture JSON must be readable");
    serde_json::from_str(&raw).expect("fixture must be valid JSON")
}

fn merge_input_valid_doc() -> Value {
    let payload = load_json(GOLDEN_VECTORS_PATH);
    payload["vectors"]
        .as_array()
        .expect("vectors array")
        .iter()
        .find(|v| v["id"].as_str() == Some("merge-input-valid"))
        .expect("merge-input-valid vector")
        .get("document")
        .expect("vector document")
        .clone()
}

fn write_json(dir: &TempDir, name: &str, value: &Value) -> std::path::PathBuf {
    let path = dir.path().join(name);
    fs::write(
        &path,
        serde_json::to_vec_pretty(value).expect("serialize fixture"),
    )
    .expect("write fixture");
    path
}

// ---------------------------------------------------------------------------
// D1.1 — Canonical identity: absent vs explicit null vs value & optional audit
// ---------------------------------------------------------------------------

#[test]
fn d1_1_occurrence_tick_absent_null_and_integer_produce_distinct_independent_digests() {
    let base = merge_input_valid_doc();

    // 1. Absent occurrence_tick
    let absent_bytes = serde_json::to_vec(&base).expect("serialize absent");
    let absent_input = parse_and_validate_input(&absent_bytes).expect("parse absent");
    let EvaluationOutcome::Receipt(absent_receipt) = evaluate(&absent_input) else {
        panic!("expected receipt for absent occurrence_tick");
    };
    assert!(
        absent_receipt
            .evidence_manifest_digest
            .starts_with("ea6612386599"),
        "absent occurrence_tick digest must start with ea6612386599, got {}",
        absent_receipt.evidence_manifest_digest
    );

    // 2. Explicit null occurrence_tick
    let mut with_null = base.clone();
    with_null["observations"][0]["occurrence_tick"] = Value::Null;
    let null_bytes = serde_json::to_vec(&with_null).expect("serialize null");
    let null_input = parse_and_validate_input(&null_bytes).expect("parse explicit null");
    let EvaluationOutcome::Receipt(null_receipt) = evaluate(&null_input) else {
        panic!("expected receipt for explicit null occurrence_tick");
    };
    assert!(
        null_receipt
            .evidence_manifest_digest
            .starts_with("e0f92dc936ac"),
        "explicit null occurrence_tick digest must start with e0f92dc936ac, got {}",
        null_receipt.evidence_manifest_digest
    );

    // 3. Integer 95 occurrence_tick
    let mut with_int = base;
    with_int["observations"][0]["occurrence_tick"] = json!(95);
    let int_bytes = serde_json::to_vec(&with_int).expect("serialize int 95");
    let int_input = parse_and_validate_input(&int_bytes).expect("parse int 95");
    let EvaluationOutcome::Receipt(int_receipt) = evaluate(&int_input) else {
        panic!("expected receipt for integer 95 occurrence_tick");
    };
    assert!(
        int_receipt
            .evidence_manifest_digest
            .starts_with("fbbecac0c3b2"),
        "integer 95 occurrence_tick digest must start with fbbecac0c3b2, got {}",
        int_receipt.evidence_manifest_digest
    );

    // All three digests and canonical JCS encodings must be strictly distinct
    assert_ne!(
        absent_receipt.evidence_manifest_digest,
        null_receipt.evidence_manifest_digest
    );
    assert_ne!(
        null_receipt.evidence_manifest_digest,
        int_receipt.evidence_manifest_digest
    );
    assert_ne!(
        absent_receipt.evidence_manifest_digest,
        int_receipt.evidence_manifest_digest
    );

    // Round-trip JCS of MergeInput must preserve explicit null vs absent
    let absent_jcs = String::from_utf8(encode_canonical_jcs(&absent_input).unwrap()).unwrap();
    let null_jcs = String::from_utf8(encode_canonical_jcs(&null_input).unwrap()).unwrap();
    let int_jcs = String::from_utf8(encode_canonical_jcs(&int_input).unwrap()).unwrap();
    assert!(!absent_jcs.contains("\"occurrence_tick\""));
    assert!(null_jcs.contains("\"occurrence_tick\":null"));
    assert!(int_jcs.contains("\"occurrence_tick\":95"));
}

#[test]
fn d1_1_golden_vectors_include_all_three_occurrence_tick_representations() {
    let payload = load_json(GOLDEN_VECTORS_PATH);
    let vectors = payload["vectors"].as_array().expect("vectors array");

    let find_sha = |id: &str| -> String {
        vectors
            .iter()
            .find(|v| v["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("missing golden vector {id:?}"))
            .get("sha256")
            .and_then(Value::as_str)
            .expect("sha256 string")
            .to_owned()
    };

    let absent_sha = find_sha("evidence-manifest");
    let null_sha = find_sha("evidence-manifest-occurrence-tick-null");
    let int_sha = find_sha("evidence-manifest-occurrence-tick-int");

    assert!(absent_sha.starts_with("ea6612386599"));
    assert!(null_sha.starts_with("e0f92dc936ac"));
    assert!(int_sha.starts_with("fbbecac0c3b2"));
}

#[test]
fn d1_1_optional_field_audit_rejects_disallowed_nulls_and_missing_required_nullables() {
    // 1. Policy.obligation_specs: schema allows omission or object, forbids explicit null
    let mut null_specs = merge_input_valid_doc();
    null_specs["policy"]["obligation_specs"] = Value::Null;
    let err = parse_and_validate_input(&serde_json::to_vec(&null_specs).unwrap());
    assert!(
        err.is_err(),
        "policy.obligation_specs: null must be rejected (schema only allows omission or object)"
    );

    // 2. MergeInput.grant: schema requires key (null or object), forbids omission
    let mut missing_grant = merge_input_valid_doc();
    missing_grant.as_object_mut().unwrap().remove("grant");
    assert!(
        parse_and_validate_input(&serde_json::to_vec(&missing_grant).unwrap()).is_err(),
        "MergeInput missing required grant must be rejected"
    );

    // 3. MergeReceipt.exception: schema requires key (null or object), forbids omission
    let input_doc = merge_input_valid_doc();
    let input_bytes = serde_json::to_vec(&input_doc).unwrap();
    let input: MergeInput = parse_and_validate_input(&input_bytes).unwrap();
    let EvaluationOutcome::Receipt(receipt) = evaluate(&input) else {
        panic!("expected receipt");
    };
    let mut receipt_val = serde_json::to_value(&receipt).unwrap();
    receipt_val.as_object_mut().unwrap().remove("exception");
    let bad_receipt_bytes = serde_json::to_vec(&receipt_val).unwrap();
    assert!(
        verify_receipt(&input_bytes, &bad_receipt_bytes).is_err(),
        "MergeReceipt missing required exception field must be rejected"
    );

    // 4. ReleaseInput: policy.obligation_specs: null, attestation_uri: null, predicate_type: null
    let release_doc = load_json("examples/release-acceptance/release-input.json");
    assert!(
        parse_and_validate_release_input(&serde_json::to_vec(&release_doc).unwrap()).is_ok(),
        "baseline release-input.json must parse"
    );

    let mut rel_null_specs = release_doc.clone();
    rel_null_specs["policy"]["obligation_specs"] = Value::Null;
    assert!(
        parse_and_validate_release_input(&serde_json::to_vec(&rel_null_specs).unwrap()).is_err(),
        "ReleaseInput policy.obligation_specs: null must be rejected"
    );

    let mut rel_null_att = release_doc.clone();
    rel_null_att["observations"][0]["attestation_uri"] = Value::Null;
    assert!(
        parse_and_validate_release_input(&serde_json::to_vec(&rel_null_att).unwrap()).is_err(),
        "ReleaseObservation attestation_uri: null must be rejected"
    );

    let mut rel_null_pred = release_doc.clone();
    rel_null_pred["observations"][0]["predicate_type"] = Value::Null;
    assert!(
        parse_and_validate_release_input(&serde_json::to_vec(&rel_null_pred).unwrap()).is_err(),
        "ReleaseObservation predicate_type: null must be rejected"
    );

    let mut rel_missing_grant = release_doc.clone();
    rel_missing_grant.as_object_mut().unwrap().remove("grant");
    assert!(
        parse_and_validate_release_input(&serde_json::to_vec(&rel_missing_grant).unwrap()).is_err(),
        "ReleaseInput missing required grant must be rejected"
    );

    // 5. ReleaseReceipt.exception: required (null or object), forbids omission
    let rel_input =
        parse_and_validate_release_input(&serde_json::to_vec(&release_doc).unwrap()).unwrap();
    let axio_core::ReleaseEvaluationOutcome::Receipt(rel_receipt) =
        axio_core::evaluate_release(&rel_input)
    else {
        panic!("expected release receipt");
    };
    let mut rel_receipt_val = serde_json::to_value(&rel_receipt).unwrap();
    rel_receipt_val.as_object_mut().unwrap().remove("exception");
    assert!(
        parse_release_receipt(&serde_json::to_vec(&rel_receipt_val).unwrap()).is_err(),
        "ReleaseReceipt missing required exception field must be rejected"
    );

    // 6. PublicationAuthorization.reason: optional string, forbids explicit null
    let mut auth_doc = load_json("examples/release-acceptance/authorization.json");
    auth_doc["reason"] = Value::Null;
    assert!(
        parse_publication_authorization(&serde_json::to_vec(&auth_doc).unwrap()).is_err(),
        "PublicationAuthorization reason: null must be rejected"
    );

    // 7. ObservedPublication.detail: optional string, forbids explicit null
    let mut pub_doc = load_json("examples/release-acceptance/publication-published.json");
    pub_doc["detail"] = Value::Null;
    assert!(
        parse_observed_publication(&serde_json::to_vec(&pub_doc).unwrap()).is_err(),
        "ObservedPublication detail: null must be rejected"
    );
}

// ---------------------------------------------------------------------------
// D1.2 — CLI contract reconciliation & per-command exit-code/stream tests
// ---------------------------------------------------------------------------

#[test]
fn d1_2_per_command_exit_codes_and_streams_conform() {
    let tmp = TempDir::new().expect("tempdir");

    // Prepare positive & negative merge bundles and receipts
    let pos_bundle_doc = merge_input_valid_doc();
    let pos_bundle = write_json(&tmp, "pos-bundle.json", &pos_bundle_doc);

    let mut neg_bundle_doc = pos_bundle_doc.clone();
    neg_bundle_doc["observations"].as_array_mut().unwrap().pop();
    let neg_bundle = write_json(&tmp, "neg-bundle.json", &neg_bundle_doc);

    let bad_json = tmp.path().join("bad.json");
    fs::write(&bad_json, b"{not valid json").unwrap();
    let missing_file = tmp.path().join("does-not-exist.json");

    let pos_receipt = tmp.path().join("pos-receipt.json");
    let neg_receipt = tmp.path().join("neg-receipt.json");

    // --- 1. evaluate ---
    let out = run_axio(&[
        "evaluate",
        "--bundle",
        pos_bundle.to_str().unwrap(),
        "--out",
        pos_receipt.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0), "evaluate positive -> 0");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&[
        "evaluate",
        "--bundle",
        neg_bundle.to_str().unwrap(),
        "--out",
        neg_receipt.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1), "evaluate negative -> 1");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&["evaluate", "--bundle", bad_json.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2), "evaluate malformed -> 2");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());
    let err_json: Value = serde_json::from_slice(&out.stderr).expect("eval error JSON on stderr");
    assert_eq!(err_json["result_kind"], "evaluation_error");

    let out = run_axio(&["evaluate"]);
    assert_eq!(out.status.code(), Some(3), "evaluate usage -> 3");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&["evaluate", "--bundle", missing_file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4), "evaluate I/O -> 4");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    // --- 2. verify (including successful verification of negative receipt -> 0) ---
    let out = run_axio(&[
        "verify",
        "--bundle",
        pos_bundle.to_str().unwrap(),
        "--receipt",
        pos_receipt.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0), "verify positive -> 0");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&[
        "verify",
        "--bundle",
        neg_bundle.to_str().unwrap(),
        "--receipt",
        neg_receipt.to_str().unwrap(),
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "verify valid negative receipt -> 0"
    );
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&[
        "verify",
        "--bundle",
        pos_bundle.to_str().unwrap(),
        "--receipt",
        neg_receipt.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1), "verify mismatch -> 1");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&[
        "verify",
        "--bundle",
        pos_bundle.to_str().unwrap(),
        "--receipt",
        bad_json.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2), "verify invalid receipt -> 2");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&["verify"]);
    assert_eq!(out.status.code(), Some(3), "verify usage -> 3");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&[
        "verify",
        "--bundle",
        missing_file.to_str().unwrap(),
        "--receipt",
        pos_receipt.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(4), "verify I/O -> 4");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    // --- 3. explain ---
    let out = run_axio(&["explain", "--receipt", pos_receipt.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "explain -> 0");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&["explain", "--receipt", bad_json.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2), "explain invalid receipt -> 2");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&["explain"]);
    assert_eq!(out.status.code(), Some(3), "explain usage -> 3");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&["explain", "--receipt", missing_file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(4), "explain I/O -> 4");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    // --- 4. diff-policy ---
    let policy_path = write_json(&tmp, "to-policy.json", &pos_bundle_doc["policy"]);
    let out = run_axio(&[
        "diff-policy",
        "--bundle",
        pos_bundle.to_str().unwrap(),
        "--to-policy",
        policy_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0), "diff-policy -> 0");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&[
        "diff-policy",
        "--bundle",
        pos_bundle.to_str().unwrap(),
        "--to-policy",
        bad_json.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2), "diff-policy invalid -> 2");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&["diff-policy"]);
    assert_eq!(out.status.code(), Some(3), "diff-policy usage -> 3");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&[
        "diff-policy",
        "--bundle",
        missing_file.to_str().unwrap(),
        "--to-policy",
        policy_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(4), "diff-policy I/O -> 4");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    // --- 5. evaluate-release ---
    let rel_pos_path = Path::new("examples/release-acceptance/release-input.json");
    let rel_pos_receipt = tmp.path().join("rel-pos-receipt.json");
    let out = run_axio(&[
        "evaluate-release",
        "--bundle",
        rel_pos_path.to_str().unwrap(),
        "--out",
        rel_pos_receipt.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0), "evaluate-release positive -> 0");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let mut rel_neg_doc = load_json(rel_pos_path.to_str().unwrap());
    rel_neg_doc["observations"].as_array_mut().unwrap().clear();
    let rel_neg_path = write_json(&tmp, "rel-neg-input.json", &rel_neg_doc);
    let rel_neg_receipt = tmp.path().join("rel-neg-receipt.json");
    let out = run_axio(&[
        "evaluate-release",
        "--bundle",
        rel_neg_path.to_str().unwrap(),
        "--out",
        rel_neg_receipt.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1), "evaluate-release negative -> 1");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&["evaluate-release", "--bundle", bad_json.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2), "evaluate-release error -> 2");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&["evaluate-release"]);
    assert_eq!(out.status.code(), Some(3), "evaluate-release usage -> 3");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&[
        "evaluate-release",
        "--bundle",
        missing_file.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(4), "evaluate-release I/O -> 4");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    // --- 6. verify-release ---
    let artifacts_dir = "examples/release-acceptance/artifacts";
    let out = run_axio(&[
        "verify-release",
        "--bundle",
        rel_pos_path.to_str().unwrap(),
        "--receipt",
        rel_pos_receipt.to_str().unwrap(),
        "--artifacts-dir",
        artifacts_dir,
    ]);
    assert_eq!(out.status.code(), Some(0), "verify-release ok -> 0");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let empty_artifacts = tmp.path().join("empty-artifacts");
    fs::create_dir(&empty_artifacts).unwrap();
    let out = run_axio(&[
        "verify-release",
        "--bundle",
        rel_pos_path.to_str().unwrap(),
        "--receipt",
        rel_pos_receipt.to_str().unwrap(),
        "--artifacts-dir",
        empty_artifacts.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1), "verify-release mismatch -> 1");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&[
        "verify-release",
        "--bundle",
        rel_pos_path.to_str().unwrap(),
        "--receipt",
        bad_json.to_str().unwrap(),
        "--artifacts-dir",
        artifacts_dir,
    ]);
    assert_eq!(out.status.code(), Some(2), "verify-release error -> 2");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&["verify-release"]);
    assert_eq!(out.status.code(), Some(3), "verify-release usage -> 3");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&[
        "verify-release",
        "--bundle",
        rel_pos_path.to_str().unwrap(),
        "--receipt",
        rel_pos_receipt.to_str().unwrap(),
        "--artifacts-dir",
        missing_file.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(4), "verify-release I/O -> 4");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    // --- 7. reconcile-release ---
    let rel_receipt_bytes = fs::read(&rel_pos_receipt).unwrap();
    let rel_receipt_digest = sha256_hex(&rel_receipt_bytes);
    let mut auth_doc = load_json("examples/release-acceptance/authorization.json");
    auth_doc["receipt_digest"] = json!(rel_receipt_digest);
    let auth_path = write_json(&tmp, "auth.json", &auth_doc);

    let out = run_axio(&[
        "reconcile-release",
        "--receipt",
        rel_pos_receipt.to_str().unwrap(),
        "--authorization",
        auth_path.to_str().unwrap(),
        "--publication",
        "examples/release-acceptance/publication-published.json",
    ]);
    assert_eq!(out.status.code(), Some(0), "reconcile-release clean -> 0");
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&[
        "reconcile-release",
        "--receipt",
        rel_pos_receipt.to_str().unwrap(),
        "--authorization",
        auth_path.to_str().unwrap(),
        "--publication",
        "examples/release-acceptance/publication-refused.json",
    ]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "reconcile-release discrepancy -> 1"
    );
    assert!(!out.stdout.is_empty() && out.stderr.is_empty());

    let out = run_axio(&["reconcile-release", "--receipt", bad_json.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2), "reconcile-release error -> 2");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&["reconcile-release"]);
    assert_eq!(out.status.code(), Some(3), "reconcile-release usage -> 3");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());

    let out = run_axio(&[
        "reconcile-release",
        "--receipt",
        missing_file.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(4), "reconcile-release I/O -> 4");
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());
}

#[test]
fn d1_2_adr_0001_decision_8_reconciled_with_cli_streams_and_exit_codes() {
    let md = fs::read_to_string(ADR_PATH).expect("read ADR 0001");
    assert!(
        md.contains("negative receipt") && md.contains("reconciliation discrepancy"),
        "ADR 0001 Decision 8 must reconcile exit 0 (including negative receipt verification) and exit 1 (negative evaluation, verification mismatch, reconciliation discrepancy)"
    );
    assert!(
        md.contains("emitted on `stderr`") || md.contains("on `stderr`"),
        "ADR 0001 Decision 8 must specify that exit 2 structured EvaluationError is emitted on stderr"
    );
    // Must no longer falsely claim EvaluationError goes to stdout
    assert!(
        !md.contains("| `2` | Evaluation, schema, or offline verification error (`result_kind: \"evaluation_error\"`) | Structured `EvaluationError` JSON line |"),
        "ADR 0001 Decision 8 must not leave the stale stdout-column claim for exit 2"
    );
}

// ---------------------------------------------------------------------------
// D1.3 — Field-level SDL <-> JSON Schema drift detection & ADR comparison
// ---------------------------------------------------------------------------

#[test]
fn d1_3_validate_independent_py_enforces_sdl_schema_field_drift_detection() {
    let script = fs::read_to_string(INDEPENDENT_VALIDATOR_PATH)
        .expect("read contracts/v1/validate_independent.py");
    assert!(
        script.contains("axio-v1.graphql"),
        "validate_independent.py must parse and cross-check contracts/v1/axio-v1.graphql against JSON Schemas"
    );
}

#[test]
fn d1_3_adr_0001_documents_schema_authoring_comparison_and_optional_field_audit() {
    let md = fs::read_to_string(ADR_PATH).expect("read ADR 0001");
    let readme = fs::read_to_string(CONTRACTS_README_PATH).expect("read contracts/v1/README.md");

    // Founding Design §20 schema-authoring comparison
    assert!(
        md.contains("Founding Design §20") && md.contains("Protobuf") || md.contains("CDDL"),
        "ADR 0001 Decision 2 must include the Founding Design §20 schema-authoring comparison against alternatives"
    );
    assert!(
        md.contains("field-level drift"),
        "ADR 0001 Decision 2 must document automated field-level SDL<->JSON Schema drift detection"
    );

    // Optional-field audit documented in ADR 0001 or contracts/v1/README.md
    let combined = format!("{md}\n{readme}");
    for field in [
        "occurrence_tick",
        "obligation_specs",
        "attestation_uri",
        "predicate_type",
        "grant",
        "exception",
    ] {
        assert!(
            combined.contains(field),
            "Optional-field audit in ADR 0001 / contracts/v1/README.md must cover {field:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// D1.4 — Pilot exception disablement & preserved pending sign-off status
// ---------------------------------------------------------------------------

#[test]
fn d1_4_adr_0001_documents_pilot_exception_disablement_and_preserves_pending_status() {
    let md = fs::read_to_string(ADR_PATH).expect("read ADR 0001");

    assert!(
        md.contains("proposed — awaiting owner sign-off"),
        "ADR 0001 must remain proposed — awaiting owner sign-off"
    );
    assert!(
        !md.contains("**Status:** `accepted`") && !md.contains("**Status:** `ratified`"),
        "ADR 0001 must not prematurely record owner sign-off"
    );

    for required_phrase in [
        "disabled during the initial live pilot",
        "authorized grant issuers",
        "grant authenticity",
        "revocation",
        "subject",
        "auditable issuance",
    ] {
        assert!(
            md.to_ascii_lowercase().contains(required_phrase),
            "ADR 0001 Decision 9 must document pre-enforcement requirement: {required_phrase:?}"
        );
    }
}

#[test]
fn d1_3_rust_sdl_field_level_drift_detector_matches_all_normative_schemas() {
    let sdl = fs::read_to_string(GRAPHQL_SDL_PATH).expect("read axio-v1.graphql");
    let merge_input = load_json("contracts/v1/merge-input.schema.json");
    let receipt = load_json("contracts/v1/receipt.schema.json");
    let eval_error = load_json("contracts/v1/evaluation-error.schema.json");

    // Parse GraphQL `input Name { ... }` and `type Name { ... }` blocks
    let mut sdl_types: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for raw_line in sdl.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("input ")
            .or_else(|| line.strip_prefix("type "))
            && let Some((name, _)) = rest.split_once('{')
        {
            let name = name.trim().to_owned();
            sdl_types.entry(name.clone()).or_default();
            current = Some(name);
            continue;
        }
        if line == "}" {
            current = None;
            continue;
        }
        if let Some(ref ty) = current
            && let Some((field, _)) = line.split_once(':')
        {
            sdl_types
                .get_mut(ty)
                .unwrap()
                .insert(field.trim().to_owned());
        }
    }

    let mappings: [(&str, &Value); 12] = [
        ("Subject", &merge_input["$defs"]["subject"]),
        (
            "EvaluationContext",
            &merge_input["$defs"]["evaluation_context"],
        ),
        ("ObligationSpec", &merge_input["$defs"]["obligation_spec"]),
        ("Policy", &merge_input["$defs"]["policy"]),
        ("Observation", &merge_input["$defs"]["observation"]),
        ("ExceptionGrant", &merge_input["$defs"]["exception_grant"]),
        ("MergeInput", &merge_input),
        ("ObligationOutcome", &receipt["$defs"]["obligation_outcome"]),
        ("ValidityInterval", &receipt["$defs"]["validity_interval"]),
        ("AppliedException", &receipt["$defs"]["applied_exception"]),
        ("MergeReceipt", &receipt),
        ("EvaluationError", &eval_error),
    ];

    assert_eq!(
        sdl_types.len(),
        mappings.len(),
        "every GraphQL input/type in axio-v1.graphql must be mapped to a JSON Schema"
    );

    for (ty, schema_node) in mappings {
        let sdl_fields = sdl_types.get(ty).expect("mapped SDL type");
        let schema_fields: BTreeSet<String> = schema_node["properties"]
            .as_object()
            .expect("schema properties object")
            .keys()
            .cloned()
            .collect();
        assert_eq!(
            sdl_fields, &schema_fields,
            "SDL type {ty} fields drifted from JSON Schema properties"
        );
    }
}
