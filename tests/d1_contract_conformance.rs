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
    clippy::too_many_lines,
    reason = "test code fails loudly and runs multi-step conformance checks"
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

    // 1. Absent occurrence_tick — full 64-char SHA-256 and canonical preimage against golden vector
    let golden = load_json(GOLDEN_VECTORS_PATH);
    let vectors = golden["vectors"].as_array().expect("vectors array");
    let vector_by_id = |id: &str| -> &Value {
        vectors
            .iter()
            .find(|v| v["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("missing golden vector {id:?}"))
    };

    let absent_vec = vector_by_id("evidence-manifest");
    let absent_bytes = serde_json::to_vec(&base).expect("serialize absent");
    let absent_input = parse_and_validate_input(&absent_bytes).expect("parse absent");
    let EvaluationOutcome::Receipt(absent_receipt) = evaluate(&absent_input) else {
        panic!("expected receipt for absent occurrence_tick");
    };
    assert_eq!(
        absent_receipt.evidence_manifest_digest,
        absent_vec["sha256"].as_str().expect("absent sha256"),
        "absent occurrence_tick digest must match full 64-char golden SHA-256"
    );

    // 2. Explicit null occurrence_tick — full 64-char SHA-256 and canonical preimage
    let null_vec = vector_by_id("evidence-manifest-occurrence-tick-null");
    let mut with_null = base.clone();
    with_null["observations"][0]["occurrence_tick"] = Value::Null;
    let null_bytes = serde_json::to_vec(&with_null).expect("serialize null");
    let null_input = parse_and_validate_input(&null_bytes).expect("parse explicit null");
    let EvaluationOutcome::Receipt(null_receipt) = evaluate(&null_input) else {
        panic!("expected receipt for explicit null occurrence_tick");
    };
    assert_eq!(
        null_receipt.evidence_manifest_digest,
        null_vec["sha256"].as_str().expect("null sha256"),
        "explicit null occurrence_tick digest must match full 64-char golden SHA-256"
    );

    // 3. Integer 95 occurrence_tick — full 64-char SHA-256 and canonical preimage
    let int_vec = vector_by_id("evidence-manifest-occurrence-tick-int");
    let mut with_int = base;
    with_int["observations"][0]["occurrence_tick"] = json!(95);
    let int_bytes = serde_json::to_vec(&with_int).expect("serialize int 95");
    let int_input = parse_and_validate_input(&int_bytes).expect("parse int 95");
    let EvaluationOutcome::Receipt(int_receipt) = evaluate(&int_input) else {
        panic!("expected receipt for integer 95 occurrence_tick");
    };
    assert_eq!(
        int_receipt.evidence_manifest_digest,
        int_vec["sha256"].as_str().expect("int sha256"),
        "integer 95 occurrence_tick digest must match full 64-char golden SHA-256"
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

    // Round-trip JCS of MergeInput must match exact canonical preimages in golden-vectors.json
    let absent_jcs = String::from_utf8(encode_canonical_jcs(&absent_input).unwrap()).unwrap();
    let null_jcs = String::from_utf8(encode_canonical_jcs(&null_input).unwrap()).unwrap();
    let int_jcs = String::from_utf8(encode_canonical_jcs(&int_input).unwrap()).unwrap();
    assert_eq!(
        absent_jcs,
        vector_by_id("merge-input-valid")["canonical_json"]
            .as_str()
            .unwrap()
    );
    assert_eq!(
        null_jcs,
        vector_by_id("merge-input-occurrence-tick-null")["canonical_json"]
            .as_str()
            .unwrap()
    );
    assert_eq!(
        int_jcs,
        vector_by_id("merge-input-occurrence-tick-int")["canonical_json"]
            .as_str()
            .unwrap()
    );
    assert!(!absent_jcs.contains("\"occurrence_tick\""));
    assert!(null_jcs.contains("\"occurrence_tick\":null"));
    assert!(int_jcs.contains("\"occurrence_tick\":95"));
}

#[test]
fn d1_1_golden_vectors_include_all_three_occurrence_tick_representations() {
    let payload = load_json(GOLDEN_VECTORS_PATH);
    let vectors = payload["vectors"].as_array().expect("vectors array");

    let find_vec = |id: &str| -> &Value {
        vectors
            .iter()
            .find(|v| v["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("missing golden vector {id:?}"))
    };

    for (id, expected_sha, expected_substring) in [
        (
            "evidence-manifest",
            "ea6612386599916cdefd6fb4fb862cd50d63e84053200edc93ba9c84be9c6655",
            None,
        ),
        (
            "evidence-manifest-occurrence-tick-null",
            "e0f92dc936ac623513ea38cd37a9f391a77631e69589a9ec2ae40dd34d7fda02",
            Some("\"occurrence_tick\":null"),
        ),
        (
            "evidence-manifest-occurrence-tick-int",
            "fbbecac0c3b28084640210f57d20a23545602f6658008daf1b363a49a4d8200a",
            Some("\"occurrence_tick\":95"),
        ),
    ] {
        let vec = find_vec(id);
        let canonical = vec["canonical_json"].as_str().expect("canonical_json");
        let sha = vec["sha256"].as_str().expect("sha256");
        assert_eq!(sha.len(), 64, "{id} sha256 must be full 64 hex chars");
        assert_eq!(sha, expected_sha, "{id} full 64-char sha256 mismatch");
        assert_eq!(
            sha256_hex(canonical.as_bytes()),
            expected_sha,
            "{id} canonical preimage SHA-256 mismatch"
        );
        match expected_substring {
            Some(sub) => assert!(canonical.contains(sub), "{id} preimage missing {sub}"),
            None => assert!(
                !canonical.contains("\"occurrence_tick\""),
                "{id} preimage must omit occurrence_tick"
            ),
        }
    }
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

fn assert_exit_stdout(args: &[&str], code: i32, label: &str) {
    let out = run_axio(args);
    assert_eq!(out.status.code(), Some(code), "{label} -> exit {code}");
    assert!(
        !out.stdout.is_empty() && out.stderr.is_empty(),
        "{label} must write to stdout with empty stderr"
    );
}

fn assert_exit_stderr(args: &[&str], code: i32, label: &str) -> Output {
    let out = run_axio(args);
    assert_eq!(out.status.code(), Some(code), "{label} -> exit {code}");
    assert!(
        out.stdout.is_empty() && !out.stderr.is_empty(),
        "{label} must write to stderr with empty stdout"
    );
    out
}

#[test]
fn d1_2_merge_cli_commands_exit_codes_and_streams_conform() {
    let tmp = TempDir::new().expect("tempdir");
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

    let (pos_b, neg_b, bad_j, miss_f, pos_r, neg_r) = (
        pos_bundle.to_str().unwrap(),
        neg_bundle.to_str().unwrap(),
        bad_json.to_str().unwrap(),
        missing_file.to_str().unwrap(),
        pos_receipt.to_str().unwrap(),
        neg_receipt.to_str().unwrap(),
    );

    // 1. evaluate
    assert_exit_stdout(&["evaluate", "--bundle", pos_b, "--out", pos_r], 0, "eval+");
    assert_exit_stdout(&["evaluate", "--bundle", neg_b, "--out", neg_r], 1, "eval-");
    let err_out = assert_exit_stderr(&["evaluate", "--bundle", bad_j], 2, "eval err");
    let err_json: Value = serde_json::from_slice(&err_out.stderr).expect("eval error JSON");
    assert_eq!(err_json["result_kind"], "evaluation_error");
    assert_exit_stderr(&["evaluate"], 3, "eval usage");
    assert_exit_stderr(&["evaluate", "--bundle", miss_f], 4, "eval io");

    // 2. verify (including successful verification of negative receipt -> 0)
    assert_exit_stdout(
        &["verify", "--bundle", pos_b, "--receipt", pos_r],
        0,
        "ver+",
    );
    assert_exit_stdout(
        &["verify", "--bundle", neg_b, "--receipt", neg_r],
        0,
        "ver-",
    );
    assert_exit_stdout(
        &["verify", "--bundle", pos_b, "--receipt", neg_r],
        1,
        "ver!=",
    );
    assert_exit_stderr(
        &["verify", "--bundle", pos_b, "--receipt", bad_j],
        2,
        "ver err",
    );
    assert_exit_stderr(&["verify"], 3, "ver usage");
    assert_exit_stderr(
        &["verify", "--bundle", miss_f, "--receipt", pos_r],
        4,
        "ver io",
    );

    // 3. explain
    assert_exit_stdout(&["explain", "--receipt", pos_r], 0, "explain ok");
    assert_exit_stderr(&["explain", "--receipt", bad_j], 2, "explain err");
    assert_exit_stderr(&["explain"], 3, "explain usage");
    assert_exit_stderr(&["explain", "--receipt", miss_f], 4, "explain io");

    // 4. diff-policy
    let policy_path = write_json(&tmp, "to-policy.json", &pos_bundle_doc["policy"]);
    let pol = policy_path.to_str().unwrap();
    assert_exit_stdout(
        &["diff-policy", "--bundle", pos_b, "--to-policy", pol],
        0,
        "diff ok",
    );
    assert_exit_stderr(
        &["diff-policy", "--bundle", pos_b, "--to-policy", bad_j],
        2,
        "diff err",
    );
    assert_exit_stderr(&["diff-policy"], 3, "diff usage");
    assert_exit_stderr(
        &["diff-policy", "--bundle", miss_f, "--to-policy", pol],
        4,
        "diff io",
    );
}

#[test]
fn d1_2_release_cli_commands_exit_codes_and_streams_conform() {
    let tmp = TempDir::new().expect("tempdir");
    let bad_json = tmp.path().join("bad.json");
    fs::write(&bad_json, b"{not valid json").unwrap();
    let missing_file = tmp.path().join("does-not-exist.json");
    let (bad_j, miss_f) = (bad_json.to_str().unwrap(), missing_file.to_str().unwrap());

    // 5. evaluate-release
    let rel_pos = "examples/release-acceptance/release-input.json";
    let rel_pos_receipt = tmp.path().join("rel-pos-receipt.json");
    let rel_pos_r = rel_pos_receipt.to_str().unwrap();
    assert_exit_stdout(
        &["evaluate-release", "--bundle", rel_pos, "--out", rel_pos_r],
        0,
        "eval-rel+",
    );

    let mut rel_neg_doc = load_json(rel_pos);
    rel_neg_doc["observations"].as_array_mut().unwrap().clear();
    let rel_neg_path = write_json(&tmp, "rel-neg-input.json", &rel_neg_doc);
    let rel_neg_receipt = tmp.path().join("rel-neg-receipt.json");
    assert_exit_stdout(
        &[
            "evaluate-release",
            "--bundle",
            rel_neg_path.to_str().unwrap(),
            "--out",
            rel_neg_receipt.to_str().unwrap(),
        ],
        1,
        "eval-rel-",
    );
    assert_exit_stderr(&["evaluate-release", "--bundle", bad_j], 2, "eval-rel err");
    assert_exit_stderr(&["evaluate-release"], 3, "eval-rel usage");
    assert_exit_stderr(&["evaluate-release", "--bundle", miss_f], 4, "eval-rel io");

    // 6. verify-release
    let art_dir = "examples/release-acceptance/artifacts";
    assert_exit_stdout(
        &[
            "verify-release",
            "--bundle",
            rel_pos,
            "--receipt",
            rel_pos_r,
            "--artifacts-dir",
            art_dir,
        ],
        0,
        "ver-rel ok",
    );
    let empty_art = tmp.path().join("empty-artifacts");
    fs::create_dir(&empty_art).unwrap();
    assert_exit_stdout(
        &[
            "verify-release",
            "--bundle",
            rel_pos,
            "--receipt",
            rel_pos_r,
            "--artifacts-dir",
            empty_art.to_str().unwrap(),
        ],
        1,
        "ver-rel mismatch",
    );
    assert_exit_stderr(
        &[
            "verify-release",
            "--bundle",
            rel_pos,
            "--receipt",
            bad_j,
            "--artifacts-dir",
            art_dir,
        ],
        2,
        "ver-rel err",
    );
    assert_exit_stderr(&["verify-release"], 3, "ver-rel usage");
    assert_exit_stderr(
        &[
            "verify-release",
            "--bundle",
            rel_pos,
            "--receipt",
            rel_pos_r,
            "--artifacts-dir",
            miss_f,
        ],
        4,
        "ver-rel io",
    );
}

#[test]
fn d1_2_reconcile_release_cli_exit_codes_and_streams_conform() {
    let tmp = TempDir::new().expect("tempdir");
    let bad_json = tmp.path().join("bad.json");
    fs::write(&bad_json, b"{not valid json").unwrap();
    let missing_file = tmp.path().join("does-not-exist.json");
    let (bad_j, miss_f) = (bad_json.to_str().unwrap(), missing_file.to_str().unwrap());

    let rel_pos_receipt = tmp.path().join("rel-pos-receipt.json");
    let rel_pos_r = rel_pos_receipt.to_str().unwrap();
    assert_exit_stdout(
        &[
            "evaluate-release",
            "--bundle",
            "examples/release-acceptance/release-input.json",
            "--out",
            rel_pos_r,
        ],
        0,
        "eval-rel+ setup",
    );

    // 7. reconcile-release
    let rel_digest = sha256_hex(&fs::read(&rel_pos_receipt).unwrap());
    let mut auth_doc = load_json("examples/release-acceptance/authorization.json");
    auth_doc["receipt_digest"] = json!(rel_digest);
    let auth_path = write_json(&tmp, "auth.json", &auth_doc);
    let auth_p = auth_path.to_str().unwrap();

    assert_exit_stdout(
        &[
            "reconcile-release",
            "--receipt",
            rel_pos_r,
            "--authorization",
            auth_p,
            "--publication",
            "examples/release-acceptance/publication-published.json",
        ],
        0,
        "reconcile clean",
    );
    assert_exit_stdout(
        &[
            "reconcile-release",
            "--receipt",
            rel_pos_r,
            "--authorization",
            auth_p,
            "--publication",
            "examples/release-acceptance/publication-refused.json",
        ],
        1,
        "reconcile discrepancy",
    );
    assert_exit_stderr(
        &["reconcile-release", "--receipt", bad_j],
        2,
        "reconcile err",
    );
    assert_exit_stderr(&["reconcile-release"], 3, "reconcile usage");
    assert_exit_stderr(
        &["reconcile-release", "--receipt", miss_f],
        4,
        "reconcile io",
    );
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
fn d1_4_adr_0001_documents_pilot_exception_disablement_and_valid_ratification_status() {
    let md = fs::read_to_string(ADR_PATH).expect("read ADR 0001");

    let is_proposed = md.contains("status: draft")
        && md.contains("**Status:** `proposed — awaiting owner sign-off`");
    let is_accepted = md.contains("status: accepted") && md.contains("**Status:** `accepted`");
    assert!(
        is_proposed ^ is_accepted,
        "ADR 0001 must be either proposed (draft) or accepted with consistent frontmatter and header"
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
    let in_toto = load_json("contracts/v1/in-toto-decision.schema.json");
    let release_input = load_json("contracts/v1/release-input.schema.json");
    let release_receipt = load_json("contracts/v1/release-receipt.schema.json");

    // Parse GraphQL `input Name { ... }`, `type Name { ... }`, and `enum Name { ... }` blocks
    let mut sdl_types: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
    let mut sdl_enums: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current_obj: Option<String> = None;
    let mut current_enum: Option<String> = None;
    let mut in_doc = false;
    for raw_line in sdl.lines() {
        let line = raw_line.trim();
        if line.starts_with("\"\"\"") {
            if line == "\"\"\"" || line.matches("\"\"\"").count() == 1 {
                in_doc = !in_doc;
            }
            continue;
        }
        if in_doc || line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("input ")
            .or_else(|| line.strip_prefix("type "))
            && let Some((name, _)) = rest.split_once('{')
        {
            let name = name.trim().to_owned();
            sdl_types.entry(name.clone()).or_default();
            current_obj = Some(name);
            current_enum = None;
            continue;
        }
        if let Some(rest) = line.strip_prefix("enum ")
            && let Some((name, _)) = rest.split_once('{')
        {
            let name = name.trim().to_owned();
            sdl_enums.entry(name.clone()).or_default();
            current_enum = Some(name);
            current_obj = None;
            continue;
        }
        if line == "}" {
            current_obj = None;
            current_enum = None;
            continue;
        }
        if let Some(ref ty) = current_obj
            && let Some((field, ty_expr)) = line.split_once(':')
        {
            sdl_types
                .get_mut(ty)
                .unwrap()
                .insert(field.trim().to_owned(), ty_expr.trim().ends_with('!'));
        } else if let Some(ref en) = current_enum {
            sdl_enums.get_mut(en).unwrap().push(line.to_owned());
        }
    }

    let schema_allows_null = |prop: &Value| -> bool {
        if prop.get("type").and_then(Value::as_str) == Some("null") {
            return true;
        }
        prop.get("oneOf")
            .and_then(Value::as_array)
            .is_some_and(|arr| {
                arr.iter()
                    .any(|b| b.get("type").and_then(Value::as_str) == Some("null"))
            })
    };

    // Explicit wire-presence and nullability contract for non-`!` SDL fields:
    // (type_name, field_name) -> (expected_required, expected_allows_null)
    let optional_contract: BTreeMap<(&str, &str), (bool, bool)> = BTreeMap::from([
        (("Observation", "occurrence_tick"), (false, true)),
        (("MergeInput", "grant"), (true, true)),
        (("MergeReceipt", "exception"), (true, true)),
        (("EvaluationError", "subject_id"), (true, true)),
        (("EvaluationError", "policy_id"), (true, true)),
        (("Policy", "obligation_specs"), (false, false)),
    ]);

    let mappings: [(&str, Vec<(&str, &Value)>); 12] = [
        (
            "Subject",
            vec![("merge-input", &merge_input["$defs"]["subject"])],
        ),
        (
            "EvaluationContext",
            vec![
                ("merge-input", &merge_input["$defs"]["evaluation_context"]),
                (
                    "release-input",
                    &release_input["$defs"]["evaluation_context"],
                ),
            ],
        ),
        (
            "ObligationSpec",
            vec![
                ("merge-input", &merge_input["$defs"]["obligation_spec"]),
                ("release-input", &release_input["$defs"]["obligation_spec"]),
            ],
        ),
        (
            "Policy",
            vec![
                ("merge-input", &merge_input["$defs"]["policy"]),
                ("release-input", &release_input["$defs"]["policy"]),
            ],
        ),
        (
            "Observation",
            vec![("merge-input", &merge_input["$defs"]["observation"])],
        ),
        (
            "ExceptionGrant",
            vec![
                ("merge-input", &merge_input["$defs"]["exception_grant"]),
                ("release-input", &release_input["$defs"]["exception_grant"]),
            ],
        ),
        ("MergeInput", vec![("merge-input", &merge_input)]),
        (
            "ObligationOutcome",
            vec![
                ("receipt", &receipt["$defs"]["obligation_outcome"]),
                ("in-toto", &in_toto["$defs"]["obligation_outcome"]),
                (
                    "release-receipt",
                    &release_receipt["$defs"]["obligation_outcome"],
                ),
            ],
        ),
        (
            "ValidityInterval",
            vec![
                ("receipt", &receipt["$defs"]["validity_interval"]),
                ("in-toto", &in_toto["$defs"]["validity_interval"]),
                (
                    "release-receipt",
                    &release_receipt["$defs"]["validity_interval"],
                ),
            ],
        ),
        (
            "AppliedException",
            vec![
                ("receipt", &receipt["$defs"]["applied_exception"]),
                ("in-toto", &in_toto["$defs"]["applied_exception"]),
                (
                    "release-receipt",
                    &release_receipt["$defs"]["applied_exception"],
                ),
            ],
        ),
        (
            "MergeReceipt",
            vec![
                ("receipt", &receipt),
                ("in-toto", &in_toto["$defs"]["merge_receipt"]),
            ],
        ),
        ("EvaluationError", vec![("evaluation-error", &eval_error)]),
    ];

    assert_eq!(
        sdl_types.len(),
        mappings.len(),
        "every GraphQL input/type in axio-v1.graphql must be mapped to a JSON Schema"
    );

    for (ty, targets) in mappings {
        let sdl_fields = sdl_types.get(ty).expect("mapped SDL type");
        let sdl_names: BTreeSet<String> = sdl_fields.keys().cloned().collect();
        for (label, schema_node) in targets {
            let props = schema_node["properties"]
                .as_object()
                .expect("schema properties object");
            let schema_names: BTreeSet<String> = props.keys().cloned().collect();
            assert_eq!(
                sdl_names, schema_names,
                "SDL type {ty} ({label}) fields drifted from JSON Schema properties"
            );
            let req_set: BTreeSet<&str> = schema_node
                .get("required")
                .and_then(Value::as_array)
                .map_or_default(|arr| arr.iter().filter_map(Value::as_str).collect());
            for (field, &is_non_null) in sdl_fields {
                let is_req = req_set.contains(field.as_str());
                let allows_null = schema_allows_null(&props[field]);
                if is_non_null {
                    assert!(
                        !optional_contract.contains_key(&(ty, field.as_str())),
                        "non-null SDL field {ty}.{field} must not be in optional_contract"
                    );
                    assert!(
                        is_req && !allows_null,
                        "SDL non-null field {ty}.{field} ({label}) drifted: required={is_req}, allows_null={allows_null}"
                    );
                } else {
                    let &(exp_req, exp_null) = optional_contract
                        .get(&(ty, field.as_str()))
                        .unwrap_or_else(|| {
                            panic!("missing optional_contract entry for {ty}.{field}")
                        });
                    assert_eq!(
                        (is_req, allows_null),
                        (exp_req, exp_null),
                        "SDL optional/nullable field {ty}.{field} ({label}) drifted"
                    );
                }
            }
        }
    }

    // Verify all GraphQL enums match normative JSON Schema enums
    assert_eq!(sdl_enums.len(), 3, "expected 3 SDL enums");
    for (enum_name, targets) in [
        (
            "ObligationState",
            vec![
                &receipt["$defs"]["obligation_state"]["enum"],
                &in_toto["$defs"]["obligation_state"]["enum"],
                &release_receipt["$defs"]["obligation_state"]["enum"],
            ],
        ),
        (
            "AdverseObligationState",
            vec![
                &receipt["$defs"]["adverse_obligation_state"]["enum"],
                &in_toto["$defs"]["adverse_obligation_state"]["enum"],
                &release_receipt["$defs"]["adverse_obligation_state"]["enum"],
            ],
        ),
        (
            "CollectionState",
            vec![&merge_input["$defs"]["observation"]["properties"]["collection"]["enum"]],
        ),
    ] {
        let sdl_vals = sdl_enums.get(enum_name).expect("mapped SDL enum");
        for schema_enum in targets {
            let schema_vals: Vec<String> = schema_enum
                .as_array()
                .expect("schema enum array")
                .iter()
                .map(|v| v.as_str().expect("enum str").to_owned())
                .collect();
            assert_eq!(
                sdl_vals, &schema_vals,
                "SDL enum {enum_name} drifted from JSON Schema"
            );
        }
    }
}

#[test]
fn d1_3_sdl_drift_detector_fails_on_extra_or_missing_field() {
    let tmp = TempDir::new().expect("tempdir");
    let copy_contracts = |dir: &Path| {
        for entry in fs::read_dir("contracts/v1").expect("read contracts/v1") {
            let entry = entry.expect("dir entry");
            let path = entry.path();
            if path.is_file() {
                fs::copy(&path, dir.join(entry.file_name())).expect("copy contract file");
            }
        }
    };

    // Case 1: Extra field in SDL Subject must fail validate_independent.py
    let extra_dir = tmp.path().join("extra");
    fs::create_dir(&extra_dir).unwrap();
    copy_contracts(&extra_dir);
    let sdl_extra_path = extra_dir.join("axio-v1.graphql");
    let sdl_extra = fs::read_to_string(&sdl_extra_path).unwrap().replace(
        "  integration: String!\n}",
        "  integration: String!\n  drifted_extra: String!\n}",
    );
    fs::write(&sdl_extra_path, sdl_extra).unwrap();
    let out = Command::new("python3")
        .arg(extra_dir.join("validate_independent.py"))
        .output()
        .expect("run validate_independent.py");
    assert!(
        !out.status.success(),
        "validate_independent.py must fail when SDL adds an extra field"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("field drift") && stderr.contains("drifted_extra"),
        "expected field drift diagnostic for drifted_extra, got: {stderr}"
    );

    // Case 2: Missing field in SDL Subject must fail validate_independent.py
    let missing_dir = tmp.path().join("missing");
    fs::create_dir(&missing_dir).unwrap();
    copy_contracts(&missing_dir);
    let sdl_missing_path = missing_dir.join("axio-v1.graphql");
    let sdl_missing = fs::read_to_string(&sdl_missing_path)
        .unwrap()
        .replace("  integration: String!\n}", "}");
    fs::write(&sdl_missing_path, sdl_missing).unwrap();
    let out = Command::new("python3")
        .arg(missing_dir.join("validate_independent.py"))
        .output()
        .expect("run validate_independent.py");
    assert!(
        !out.status.success(),
        "validate_independent.py must fail when SDL omits a schema field"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("field drift") && stderr.contains("integration"),
        "expected field drift diagnostic for missing integration, got: {stderr}"
    );
}

// ---------------------------------------------------------------------------
// Pre-ratification pass (#57): 1.1–1.4, 2, 3, 4
// ---------------------------------------------------------------------------

#[test]
fn pre_ratification_1_1_reconstructs_all_merge_receipt_golden_vectors_end_to_end() {
    let payload = load_json(GOLDEN_VECTORS_PATH);
    let vectors = payload["vectors"].as_array().expect("vectors array");
    let find_vec = |id: &str| -> &Value {
        vectors
            .iter()
            .find(|v| v["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("missing required golden vector {id:?}"))
    };

    for (input_id, manifest_id, receipt_id) in [
        (
            "merge-input-valid",
            "evidence-manifest",
            "positive-merge-receipt",
        ),
        (
            "merge-input-negative",
            "evidence-manifest-negative",
            "negative-merge-receipt",
        ),
        (
            "merge-input-exception",
            "evidence-manifest-exception",
            "exception-adjusted-receipt",
        ),
        (
            "merge-input-newer-incomplete-attempt",
            "evidence-manifest-newer-incomplete-attempt",
            "newer-incomplete-attempt-receipt",
        ),
    ] {
        let input_vec = find_vec(input_id);
        let manifest_vec = find_vec(manifest_id);
        let receipt_vec = find_vec(receipt_id);

        let input_bytes = serde_json::to_vec(&input_vec["document"]).unwrap();
        let parsed = parse_and_validate_input(&input_bytes)
            .unwrap_or_else(|err| panic!("{input_id} failed parse: {err}"));

        let policy_bytes = encode_canonical_jcs(&parsed.policy).unwrap();
        let expected_policy_digest = sha256_hex(&policy_bytes);

        let EvaluationOutcome::Receipt(receipt) = evaluate(&parsed) else {
            panic!("{input_id} must evaluate to a MergeReceipt");
        };

        assert_eq!(
            receipt.policy_digest, expected_policy_digest,
            "{receipt_id}: policy_digest mismatch"
        );
        assert_eq!(
            receipt.evidence_manifest_digest,
            manifest_vec["sha256"].as_str().unwrap(),
            "{receipt_id}: evidence_manifest_digest must match {manifest_id}"
        );

        let canonical_receipt_bytes = encode_canonical_jcs(&receipt).unwrap();
        let canonical_receipt_str = String::from_utf8(canonical_receipt_bytes.clone()).unwrap();
        assert_eq!(
            canonical_receipt_str,
            receipt_vec["canonical_json"].as_str().unwrap(),
            "{receipt_id}: reconstructed canonical receipt bytes differ from golden vector"
        );
        assert_eq!(
            sha256_hex(&canonical_receipt_bytes),
            receipt_vec["sha256"].as_str().unwrap(),
            "{receipt_id}: reconstructed receipt SHA-256 differs from golden vector"
        );

        let report = verify_receipt(&input_bytes, &canonical_receipt_bytes)
            .unwrap_or_else(|err| panic!("{receipt_id} verify_receipt failed: {err}"));
        assert!(
            report.verified,
            "{receipt_id} verify_receipt must verify byte-for-byte"
        );
    }
}

#[test]
fn pre_ratification_1_2_restricts_applied_exception_original_state_across_schemas_rust_and_python()
{
    let payload = load_json(GOLDEN_VECTORS_PATH);
    let exc_receipt = payload["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"].as_str() == Some("exception-adjusted-receipt"))
        .expect("exception-adjusted-receipt")
        .get("document")
        .unwrap()
        .clone();

    let receipt_validator =
        jsonschema::validator_for(&load_json("contracts/v1/receipt.schema.json")).unwrap();
    let in_toto_validator =
        jsonschema::validator_for(&load_json("contracts/v1/in-toto-decision.schema.json")).unwrap();
    let release_receipt_validator =
        jsonschema::validator_for(&load_json("contracts/v1/release-receipt.schema.json")).unwrap();

    // JSON Schemas must reject "met" and "na" for AppliedException.original_state
    for forbidden in ["met", "na"] {
        let mut bad_merge = exc_receipt.clone();
        bad_merge["exception"]["original_state"] = json!(forbidden);
        assert!(
            !receipt_validator.is_valid(&bad_merge),
            "receipt.schema.json must reject original_state={forbidden:?}"
        );

        let mut bad_in_toto = payload["vectors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"].as_str() == Some("in-toto-merge-decision"))
            .unwrap()["document"]
            .clone();
        bad_in_toto["predicate"]["decision"]["receipt"] = bad_merge.clone();
        assert!(
            !in_toto_validator.is_valid(&bad_in_toto),
            "in-toto-decision.schema.json must reject original_state={forbidden:?}"
        );

        let rel_input_doc = load_json("examples/release-acceptance/release-input.json");
        let rel_input =
            parse_and_validate_release_input(&serde_json::to_vec(&rel_input_doc).unwrap()).unwrap();
        let axio_core::ReleaseEvaluationOutcome::Receipt(rel_receipt) =
            axio_core::evaluate_release(&rel_input)
        else {
            panic!("expected release receipt");
        };
        let mut bad_rel = serde_json::to_value(&rel_receipt).unwrap();
        bad_rel["exception"] = json!({
            "grant_issuer": "owner",
            "obligation": "security_scan",
            "original_state": forbidden,
            "reason": "test",
            "remediation": "fix",
            "validity_interval": { "first_tick": 1, "last_tick": 100 }
        });
        assert!(
            !release_receipt_validator.is_valid(&bad_rel),
            "release-receipt.schema.json must reject original_state={forbidden:?}"
        );
        assert!(
            parse_release_receipt(&serde_json::to_vec(&bad_rel).unwrap()).is_err(),
            "axio_core::parse_release_receipt must reject original_state={forbidden:?}"
        );

        // verify_release_independent.py must also reject met/na
        let tmp = TempDir::new().unwrap();
        let bad_rel_path = write_json(&tmp, "bad-rel.json", &bad_rel);
        let py_out = Command::new("python3")
            .args([
                "contracts/v1/verify_release_independent.py",
                "--receipt",
                bad_rel_path.to_str().unwrap(),
                "--artifacts-dir",
                "examples/release-acceptance/artifacts",
            ])
            .output()
            .expect("run verify_release_independent.py");
        assert!(
            !py_out.status.success(),
            "verify_release_independent.py must reject original_state={forbidden:?}"
        );
    }

    // axio_core::verify_receipt must reject original_state=met/na AND mismatched original_state
    let merge_input_bytes = serde_json::to_vec(&merge_input_valid_doc()).unwrap();
    for bad_state in ["met", "na", "unknown"] {
        // In exc_receipt, review obligation state is "failed", so "unknown" is a state mismatch
        let mut bad_merge = exc_receipt.clone();
        bad_merge["exception"]["original_state"] = json!(bad_state);
        assert!(
            verify_receipt(&merge_input_bytes, &serde_json::to_vec(&bad_merge).unwrap()).is_err(),
            "verify_receipt must reject original_state={bad_state:?} when preserved state is failed"
        );
    }

    // GraphQL SDL must define AdverseObligationState and use it on AppliedException.original_state
    let sdl = fs::read_to_string(GRAPHQL_SDL_PATH).unwrap();
    assert!(
        sdl.contains("enum AdverseObligationState")
            && sdl.contains("original_state: AdverseObligationState!"),
        "axio-v1.graphql must restrict AppliedException.original_state to AdverseObligationState!"
    );
}

#[test]
fn pre_ratification_1_3_rejects_trailing_newline_in_sha256_across_schemas_rust_and_python() {
    let trailing_nl = format!("{}\n", "a".repeat(64));

    // All 5 JSON Schemas with sha256_hex must enforce minLength=64 and maxLength=64
    for schema_path in [
        "contracts/v1/receipt.schema.json",
        "contracts/v1/in-toto-decision.schema.json",
        "contracts/v1/release-input.schema.json",
        "contracts/v1/release-receipt.schema.json",
        "contracts/v1/release-publication.schema.json",
    ] {
        let schema = load_json(schema_path);
        let sha_def = &schema["$defs"]["sha256_hex"];
        assert_eq!(
            sha_def["minLength"].as_u64(),
            Some(64),
            "{schema_path} sha256_hex must set minLength: 64"
        );
        assert_eq!(
            sha_def["maxLength"].as_u64(),
            Some(64),
            "{schema_path} sha256_hex must set maxLength: 64"
        );
    }

    // Rust validator + axio-core must reject 64 hex + '\n'
    assert!(
        !axio_core::is_valid_sha256_hex(&trailing_nl),
        "axio_core::is_valid_sha256_hex must reject trailing newline"
    );

    let payload = load_json(GOLDEN_VECTORS_PATH);
    let mut bad_receipt = payload["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"].as_str() == Some("positive-merge-receipt"))
        .unwrap()["document"]
        .clone();
    bad_receipt["policy_digest"] = json!(trailing_nl);

    let receipt_validator =
        jsonschema::validator_for(&load_json("contracts/v1/receipt.schema.json")).unwrap();
    assert!(
        !receipt_validator.is_valid(&bad_receipt),
        "receipt.schema.json must reject 64 hex + trailing newline"
    );

    let input_bytes = serde_json::to_vec(&merge_input_valid_doc()).unwrap();
    assert!(
        verify_receipt(&input_bytes, &serde_json::to_vec(&bad_receipt).unwrap()).is_err(),
        "verify_receipt must reject policy_digest with trailing newline"
    );

    // Python validate_independent.py schema validator must reject 64 hex + '\n'
    let tmp = TempDir::new().unwrap();
    let bad_receipt_path = write_json(&tmp, "bad-nl-receipt.json", &bad_receipt);
    let py_check = Command::new("python3")
        .args([
            "-c",
            "import json, sys; sys.path.insert(0, 'contracts/v1'); \
             import validate_independent as vi; \
             schema = json.load(open('contracts/v1/receipt.schema.json')); \
             doc = json.load(open(sys.argv[1])); \
             vi._validate_against_schema(doc, schema, schema, 'bad')",
            bad_receipt_path.to_str().unwrap(),
        ])
        .output()
        .expect("run python schema check");
    assert!(
        !py_check.status.success(),
        "validate_independent.py must reject 64 hex + trailing newline"
    );

    // Python verify_release_independent.py must reject 64 hex + '\n'
    let rel_input_doc = load_json("examples/release-acceptance/release-input.json");
    let rel_input =
        parse_and_validate_release_input(&serde_json::to_vec(&rel_input_doc).unwrap()).unwrap();
    let axio_core::ReleaseEvaluationOutcome::Receipt(rel_receipt) =
        axio_core::evaluate_release(&rel_input)
    else {
        panic!("expected release receipt");
    };
    let mut bad_rel = serde_json::to_value(&rel_receipt).unwrap();
    bad_rel["policy_digest"] = json!(trailing_nl);
    assert!(
        parse_release_receipt(&serde_json::to_vec(&bad_rel).unwrap()).is_err(),
        "parse_release_receipt must reject policy_digest with trailing newline"
    );
    let bad_rel_path = write_json(&tmp, "bad-nl-rel.json", &bad_rel);
    let py_rel = Command::new("python3")
        .args([
            "contracts/v1/verify_release_independent.py",
            "--receipt",
            bad_rel_path.to_str().unwrap(),
            "--artifacts-dir",
            "examples/release-acceptance/artifacts",
        ])
        .output()
        .expect("run verify_release_independent.py");
    assert!(
        !py_rel.status.success(),
        "verify_release_independent.py must reject 64 hex + trailing newline"
    );
}

#[test]
fn pre_ratification_1_4_normative_obligation_registry_matches_axio_core_and_docs() {
    let reg_path = Path::new("contracts/v1/obligation-registry.json");
    assert!(
        reg_path.is_file(),
        "contracts/v1/obligation-registry.json must exist"
    );
    let reg = load_json("contracts/v1/obligation-registry.json");
    assert_eq!(reg["schema"].as_str(), Some("axio.obligation_registry/1"));

    let semantics = reg["evaluator_semantics"]
        .as_object()
        .expect("evaluator_semantics object");
    let merge_builtins = semantics["axio.merge.eval/1"]["builtin_obligations"]
        .as_object()
        .expect("merge builtin_obligations");
    let release_builtins = semantics["axio.release.eval/1"]["builtin_obligations"]
        .as_object()
        .expect("release builtin_obligations");

    // Verify 1-to-1 match with axio-core ObligationRegistry (merge)
    let core_merge_specs = axio_core::ObligationRegistry::builtin_specs();
    assert_eq!(
        merge_builtins.len(),
        core_merge_specs.len(),
        "merge built-in obligations count must match axio-core 1-to-1"
    );
    for (expected_id, core_spec) in &core_merge_specs {
        let entry = merge_builtins.get(expected_id).unwrap_or_else(|| {
            panic!("obligation-registry.json missing merge built-in {expected_id:?}")
        });
        let reg_pos: Vec<String> = entry["positive_outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        let reg_adv: Vec<String> = entry["adverse_outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            reg_pos, core_spec.positive_outcomes,
            "merge built-in {expected_id} positive_outcomes must match axio-core 1-to-1"
        );
        assert_eq!(
            reg_adv, core_spec.adverse_outcomes,
            "merge built-in {expected_id} adverse_outcomes must match axio-core 1-to-1"
        );
    }

    // Verify 1-to-1 match with axio-core release built-ins
    let core_release_specs = axio_core::builtin_release_obligation_specs();
    assert_eq!(
        release_builtins.len(),
        core_release_specs.len(),
        "release built-in obligations count must match axio-core 1-to-1"
    );
    for (expected_id, core_spec) in &core_release_specs {
        let entry = release_builtins.get(expected_id).unwrap_or_else(|| {
            panic!("obligation-registry.json missing release built-in {expected_id:?}")
        });
        let reg_pos: Vec<String> = entry["positive_outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        let reg_adv: Vec<String> = entry["adverse_outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            reg_pos, core_spec.positive_outcomes,
            "release built-in {expected_id} positive_outcomes must match axio-core 1-to-1"
        );
        assert_eq!(
            reg_adv, core_spec.adverse_outcomes,
            "release built-in {expected_id} adverse_outcomes must match axio-core 1-to-1"
        );
    }

    // Verify normative docs reference obligation-registry.json
    let readme = fs::read_to_string(CONTRACTS_README_PATH).unwrap();
    let adr = fs::read_to_string(ADR_PATH).unwrap();
    assert!(
        readme.contains("obligation-registry.json"),
        "contracts/v1/README.md must document obligation-registry.json"
    );
    assert!(
        adr.contains("obligation-registry.json"),
        "ADR 0001 must reference obligation-registry.json"
    );
}

#[test]
fn pre_ratification_2_sdl_drift_detector_catches_all_three_schema_mutations() {
    let tmp = TempDir::new().expect("tempdir");
    let copy_contracts = |dir: &Path| {
        for entry in fs::read_dir("contracts/v1").expect("read contracts/v1") {
            let entry = entry.expect("dir entry");
            let path = entry.path();
            if path.is_file() {
                fs::copy(&path, dir.join(entry.file_name())).expect("copy contract file");
            }
        }
    };

    // Mutation 1: Removing nullability from Observation.occurrence_tick
    {
        let dir = tmp.path().join("mut1-occurrence-tick");
        fs::create_dir(&dir).unwrap();
        copy_contracts(&dir);
        let schema_path = dir.join("merge-input.schema.json");
        let mut schema: Value =
            serde_json::from_str(&fs::read_to_string(&schema_path).unwrap()).unwrap();
        schema["$defs"]["observation"]["properties"]["occurrence_tick"] =
            json!({"$ref": "#/$defs/safe_int"});
        fs::write(&schema_path, serde_json::to_vec_pretty(&schema).unwrap()).unwrap();
        let out = Command::new("python3")
            .arg(dir.join("validate_independent.py"))
            .output()
            .expect("run validate_independent.py");
        assert!(
            !out.status.success(),
            "validate_independent.py must fail when occurrence_tick nullability is removed"
        );
    }

    // Mutation 2: Removing `grant` from `required` in merge-input.schema.json
    {
        let dir = tmp.path().join("mut2-grant-required");
        fs::create_dir(&dir).unwrap();
        copy_contracts(&dir);
        let schema_path = dir.join("merge-input.schema.json");
        let mut schema: Value =
            serde_json::from_str(&fs::read_to_string(&schema_path).unwrap()).unwrap();
        schema["required"]
            .as_array_mut()
            .unwrap()
            .retain(|v| v.as_str() != Some("grant"));
        fs::write(&schema_path, serde_json::to_vec_pretty(&schema).unwrap()).unwrap();
        let out = Command::new("python3")
            .arg(dir.join("validate_independent.py"))
            .output()
            .expect("run validate_independent.py");
        assert!(
            !out.status.success(),
            "validate_independent.py must fail when grant is removed from required"
        );
    }

    // Mutation 3: Allowing explicit `null` for Policy.obligation_specs
    {
        let dir = tmp.path().join("mut3-obligation-specs-null");
        fs::create_dir(&dir).unwrap();
        copy_contracts(&dir);
        let schema_path = dir.join("merge-input.schema.json");
        let mut schema: Value =
            serde_json::from_str(&fs::read_to_string(&schema_path).unwrap()).unwrap();
        let orig = schema["$defs"]["policy"]["properties"]["obligation_specs"].clone();
        schema["$defs"]["policy"]["properties"]["obligation_specs"] = json!({
            "oneOf": [
                {"type": "null"},
                orig
            ]
        });
        fs::write(&schema_path, serde_json::to_vec_pretty(&schema).unwrap()).unwrap();
        let out = Command::new("python3")
            .arg(dir.join("validate_independent.py"))
            .output()
            .expect("run validate_independent.py");
        assert!(
            !out.status.success(),
            "validate_independent.py must fail when obligation_specs allows explicit null"
        );
    }
}

#[test]
fn pre_ratification_4_adr_0001_and_roadmap_status_reconciled() {
    let adr = fs::read_to_string(ADR_PATH).expect("read ADR 0001");
    let roadmap = fs::read_to_string("ROADMAP.md").expect("read ROADMAP.md");

    // ADR 0001 must have a consistent ratification status: either proposed (draft) or accepted
    let is_proposed = adr.contains("status: draft")
        && adr.contains("**Status:** `proposed — awaiting owner sign-off`");
    let is_accepted = adr.contains("status: accepted") && adr.contains("**Status:** `accepted`");
    assert!(
        is_proposed ^ is_accepted,
        "ADR 0001 must have consistent frontmatter and header ratification status"
    );

    // Decision 11: flyingrobots/taskalisk selected (not merely recommended)
    assert!(
        adr.contains("selected") && !adr.contains("subject to owner confirmation"),
        "ADR 0001 Decision 11 must record flyingrobots/taskalisk as selected"
    );

    // No stale future-tense text for already-completed engineering
    for stale in [
        "before M1 implementation",
        "demonstration deferred to M2b",
        "has not yet been measured on dual hardware",
    ] {
        assert!(
            !adr.contains(stale),
            "ADR 0001 must not retain stale future-tense phrase: {stale:?}"
        );
    }

    // Cross-arch and rehearsal caveats must reflect #44 evidence honestly
    for required in [
        "linux/arm64",
        "linux/amd64",
        "ubuntu-latest",
        "macos-latest",
    ] {
        assert!(
            adr.contains(required),
            "ADR 0001 must record #44 cross-arch evidence detail: {required:?}"
        );
    }

    // ROADMAP.md must reflect settled pilot selection
    assert!(
        !roadmap.contains("Taskalisk recommended, not selected"),
        "ROADMAP.md must not say Taskalisk is not selected"
    );
}
