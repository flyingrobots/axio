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
