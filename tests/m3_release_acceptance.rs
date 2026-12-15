//! M3 verifiable release acceptance integration tests.
//!
//! Covers normative release schemas, cycle-free release evaluation, exact-byte
//! verification, 1-byte tampering refusal, resource limits, independent Python 3
//! downstream verification, and three-fact publication reconciliation.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "test code fails loudly and runs multi-step integration flows"
)]

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

const RELEASE_SCHEMAS: [&str; 3] = [
    "contracts/v1/release-input.schema.json",
    "contracts/v1/release-receipt.schema.json",
    "contracts/v1/release-publication.schema.json",
];

fn axio_clean(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_axio"));
    cmd.current_dir(dir).env_clear();
    cmd
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn parse_stdout_json(output: &Output) -> Value {
    let text = std::str::from_utf8(&output.stdout).unwrap();
    serde_json::from_str(text.trim()).unwrap_or_else(|err| {
        panic!("expected valid JSON on stdout, got error {err}; stdout={text:?}")
    })
}

fn parse_stderr_json(output: &Output) -> Value {
    let text = std::str::from_utf8(&output.stderr).unwrap();
    serde_json::from_str(text.trim()).unwrap_or_else(|err| {
        panic!("expected valid JSON on stderr, got error {err}; stderr={text:?}")
    })
}

fn validate_against_schema(schema_path: &str, instance: &Value) {
    let schema_bytes =
        fs::read(schema_path).unwrap_or_else(|err| panic!("missing schema {schema_path}: {err}"));
    let schema: Value = serde_json::from_slice(&schema_bytes).unwrap();
    jsonschema::validator_for(&schema)
        .unwrap()
        .validate(instance)
        .unwrap_or_else(|err| panic!("schema {schema_path} validation failed: {err}"));
}

#[test]
fn m3_release_schemas_exist_and_compile_as_draft_2020_12() {
    for path in RELEASE_SCHEMAS {
        let raw = fs::read_to_string(path)
            .unwrap_or_else(|err| panic!("required M3 schema missing: {path} ({err})"));
        assert!(
            !raw.contains("/Users/") && !raw.contains("/home/"),
            "{path} must not contain machine-local paths"
        );
        let schema: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            schema.get("$schema").and_then(Value::as_str),
            Some("https://json-schema.org/draft/2020-12/schema"),
            "{path} must declare JSON Schema 2020-12"
        );
        assert_eq!(
            schema.get("additionalProperties").and_then(Value::as_bool),
            Some(false),
            "{path} root object must forbid additionalProperties"
        );
        jsonschema::validator_for(&schema)
            .unwrap_or_else(|err| panic!("{path} failed to compile as JSON Schema 2020-12: {err}"));
    }
}

#[test]
fn m3_golden_example_evaluate_verify_reconcile_and_independent_python() {
    let example_dir = Path::new("examples/release-acceptance");
    assert!(
        example_dir.join("release-input.json").is_file(),
        "examples/release-acceptance/release-input.json must exist"
    );
    assert!(
        example_dir.join("authorization.json").is_file(),
        "examples/release-acceptance/authorization.json must exist"
    );
    assert!(
        example_dir.join("publication-published.json").is_file(),
        "examples/release-acceptance/publication-published.json must exist"
    );
    assert!(
        example_dir.join("publication-refused.json").is_file(),
        "examples/release-acceptance/publication-refused.json must exist"
    );
    assert!(
        example_dir.join("README.md").is_file(),
        "examples/release-acceptance/README.md must exist"
    );

    let input_val: Value =
        serde_json::from_slice(&fs::read(example_dir.join("release-input.json")).unwrap()).unwrap();
    validate_against_schema("contracts/v1/release-input.schema.json", &input_val);

    let pub_ok_val: Value =
        serde_json::from_slice(&fs::read(example_dir.join("publication-published.json")).unwrap())
            .unwrap();
    validate_against_schema("contracts/v1/release-publication.schema.json", &pub_ok_val);

    let pub_refused_val: Value =
        serde_json::from_slice(&fs::read(example_dir.join("publication-refused.json")).unwrap())
            .unwrap();
    validate_against_schema(
        "contracts/v1/release-publication.schema.json",
        &pub_refused_val,
    );

    let tmp = TempDir::new().unwrap();
    let receipt_path = tmp.path().join("release-receipt.json");
    let in_toto_path = tmp.path().join("release-receipt.intoto.json");

    let eval_out = axio_clean(Path::new("."))
        .args([
            "evaluate-release",
            "--bundle",
            "examples/release-acceptance/release-input.json",
            "--out",
        ])
        .arg(&receipt_path)
        .arg("--in-toto")
        .arg(&in_toto_path)
        .output()
        .unwrap();
    assert_eq!(
        eval_out.status.code(),
        Some(0),
        "evaluate-release must exit 0 for eligible example; stderr={}",
        String::from_utf8_lossy(&eval_out.stderr)
    );
    let receipt = parse_stdout_json(&eval_out);
    validate_against_schema("contracts/v1/release-receipt.schema.json", &receipt);
    assert_eq!(receipt["schema"], "axio.release.receipt/1");
    assert_eq!(receipt["effective_eligibility"], true);

    let in_toto_val: Value = serde_json::from_slice(&fs::read(&in_toto_path).unwrap()).unwrap();
    assert_eq!(in_toto_val["_type"], "https://in-toto.io/Statement/v1");
    assert_eq!(
        in_toto_val["predicateType"],
        "https://axio.dev/release-receipt/v1"
    );

    // Verify exact bytes with axio verify-release
    let verify_out = axio_clean(Path::new("."))
        .args([
            "verify-release",
            "--bundle",
            "examples/release-acceptance/release-input.json",
            "--receipt",
        ])
        .arg(&receipt_path)
        .args(["--artifacts-dir", "examples/release-acceptance/artifacts"])
        .output()
        .unwrap();
    assert_eq!(
        verify_out.status.code(),
        Some(0),
        "verify-release must exit 0 for exact example artifacts; stderr={}",
        String::from_utf8_lossy(&verify_out.stderr)
    );
    let verify_report = parse_stdout_json(&verify_out);
    assert_eq!(verify_report["verified"], true);

    // Independent Python 3 downstream verifier on both raw receipt and in-toto envelope
    let py_receipt = Command::new("python3")
        .args(["contracts/v1/verify_release_independent.py", "--receipt"])
        .arg(&receipt_path)
        .args(["--artifacts-dir", "examples/release-acceptance/artifacts"])
        .output()
        .unwrap();
    assert_eq!(
        py_receipt.status.code(),
        Some(0),
        "verify_release_independent.py must accept raw receipt; stderr={}",
        String::from_utf8_lossy(&py_receipt.stderr)
    );

    let py_intoto = Command::new("python3")
        .args(["contracts/v1/verify_release_independent.py", "--receipt"])
        .arg(&in_toto_path)
        .args(["--artifacts-dir", "examples/release-acceptance/artifacts"])
        .output()
        .unwrap();
    assert_eq!(
        py_intoto.status.code(),
        Some(0),
        "verify_release_independent.py must accept in-toto Statement v1; stderr={}",
        String::from_utf8_lossy(&py_intoto.stderr)
    );

    // Reconcile published outcome
    let rec_pub = axio_clean(Path::new("."))
        .args(["reconcile-release", "--receipt"])
        .arg(&receipt_path)
        .args([
            "--authorization",
            "examples/release-acceptance/authorization.json",
            "--publication",
            "examples/release-acceptance/publication-published.json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        rec_pub.status.code(),
        Some(0),
        "reconcile-release must exit 0 for eligible+authorized+published; stderr={}",
        String::from_utf8_lossy(&rec_pub.stderr)
    );
    let rec_pub_json = parse_stdout_json(&rec_pub);
    assert_eq!(rec_pub_json["eligible"], true);
    assert_eq!(rec_pub_json["authorized"], true);
    assert_eq!(rec_pub_json["published"], true);

    // Reconcile refused outcome: eligible + authorized + target refused -> published: false
    let rec_refused = axio_clean(Path::new("."))
        .args(["reconcile-release", "--receipt"])
        .arg(&receipt_path)
        .args([
            "--authorization",
            "examples/release-acceptance/authorization.json",
            "--publication",
            "examples/release-acceptance/publication-refused.json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        rec_refused.status.code(),
        Some(1),
        "reconcile-release must exit 1 when target refused publication"
    );
    let rec_refused_json = parse_stdout_json(&rec_refused);
    assert_eq!(rec_refused_json["eligible"], true);
    assert_eq!(rec_refused_json["authorized"], true);
    assert_eq!(rec_refused_json["published"], false);

    // Reconcile eligible + unauthorized -> published: false
    let rec_unauth = axio_clean(Path::new("."))
        .args(["reconcile-release", "--receipt"])
        .arg(&receipt_path)
        .output()
        .unwrap();
    assert_eq!(
        rec_unauth.status.code(),
        Some(1),
        "reconcile-release must exit 1 when unauthorized and unobserved"
    );
    let rec_unauth_json = parse_stdout_json(&rec_unauth);
    assert_eq!(rec_unauth_json["eligible"], true);
    assert_eq!(rec_unauth_json["authorized"], false);
    assert_eq!(rec_unauth_json["published"], false);
}

#[test]
fn m3_one_byte_artifact_tampering_refused_by_cli_and_python_verifier() {
    let tmp = TempDir::new().unwrap();
    let artifacts_dir = tmp.path().join("artifacts");
    fs::create_dir_all(&artifacts_dir).unwrap();

    // Copy example artifacts into temp dir and tamper 1 byte
    let src_dir = Path::new("examples/release-acceptance/artifacts");
    assert!(
        src_dir.is_dir(),
        "examples/release-acceptance/artifacts must exist"
    );
    let mut tampered = false;
    for entry in fs::read_dir(src_dir).unwrap() {
        let entry = entry.unwrap();
        let dest = artifacts_dir.join(entry.file_name());
        let mut bytes = fs::read(entry.path()).unwrap();
        if !tampered && !bytes.is_empty() {
            if let Some(first) = bytes.first_mut() {
                *first ^= 0x01;
            }
            tampered = true;
        }
        fs::write(&dest, &bytes).unwrap();
    }
    assert!(tampered, "expected at least one non-empty example artifact");

    let receipt_path = tmp.path().join("release-receipt.json");
    let eval_out = axio_clean(Path::new("."))
        .args([
            "evaluate-release",
            "--bundle",
            "examples/release-acceptance/release-input.json",
            "--out",
        ])
        .arg(&receipt_path)
        .output()
        .unwrap();
    assert_eq!(eval_out.status.code(), Some(0));

    let verify_out = axio_clean(Path::new("."))
        .args([
            "verify-release",
            "--bundle",
            "examples/release-acceptance/release-input.json",
            "--receipt",
        ])
        .arg(&receipt_path)
        .arg("--artifacts-dir")
        .arg(&artifacts_dir)
        .output()
        .unwrap();
    assert_eq!(
        verify_out.status.code(),
        Some(1),
        "verify-release must refuse 1-byte tampered artifact"
    );
    let report = parse_stdout_json(&verify_out);
    assert_eq!(report["verified"], false);
    assert_eq!(report["artifacts_verified"], false);

    let py_out = Command::new("python3")
        .args(["contracts/v1/verify_release_independent.py", "--receipt"])
        .arg(&receipt_path)
        .arg("--artifacts-dir")
        .arg(&artifacts_dir)
        .output()
        .unwrap();
    assert_ne!(
        py_out.status.code(),
        Some(0),
        "verify_release_independent.py must refuse 1-byte tampered artifact"
    );
}

#[test]
fn m3_digest_cycle_and_path_traversal_and_resource_limit_refused() {
    let tmp = TempDir::new().unwrap();
    let dummy_sha = sha256_hex(b"hello");

    let make_bundle = |artifacts: Value| -> Value {
        json!({
            "schema": "axio.release.input/1",
            "subject": {
                "id": "rel:acme/widget:v1.0.0",
                "repository": "acme/widget",
                "version": "1.0.0",
                "source_commit": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "target_registry": "github-releases",
                "artifacts": artifacts
            },
            "context": {
                "evaluation_tick": 100,
                "window_start_tick": 80,
                "window_end_tick": 100,
                "trusted_producers": {
                    "slsa_provenance": ["slsa-builder"]
                },
                "trusted_grant_issuers": []
            },
            "policy": {
                "id": "release-min",
                "semantics": "axio.release.eval/1",
                "required": ["slsa_provenance"],
                "dependencies": {},
                "exception_allowed": false,
                "nonwaivable": ["slsa_provenance"]
            },
            "observations": [],
            "grant": null
        })
    };

    // 1. Digest cycle: listing the receipt itself as an artifact
    let cycle_path = tmp.path().join("cycle.json");
    fs::write(
        &cycle_path,
        serde_json::to_vec(&make_bundle(json!([
            { "name": "acceptance.axio.json", "sha256": dummy_sha, "size_bytes": 5 }
        ])))
        .unwrap(),
    )
    .unwrap();
    let cycle_out = axio_clean(Path::new("."))
        .arg("evaluate-release")
        .arg("--bundle")
        .arg(&cycle_path)
        .output()
        .unwrap();
    assert_eq!(
        cycle_out.status.code(),
        Some(2),
        "digest-cycle artifact must fail closed with exit 2"
    );
    let cycle_err = parse_stderr_json(&cycle_out);
    assert_eq!(cycle_err["result_kind"], "evaluation_error");

    // 2. Path traversal in artifact filename
    let traversal_path = tmp.path().join("traversal.json");
    fs::write(
        &traversal_path,
        serde_json::to_vec(&make_bundle(json!([
            { "name": "../escape.tar.gz", "sha256": dummy_sha, "size_bytes": 5 }
        ])))
        .unwrap(),
    )
    .unwrap();
    let traversal_out = axio_clean(Path::new("."))
        .arg("evaluate-release")
        .arg("--bundle")
        .arg(&traversal_path)
        .output()
        .unwrap();
    assert_eq!(
        traversal_out.status.code(),
        Some(2),
        "path traversal artifact name must fail closed with exit 2"
    );

    // 3. Exceeding MAX_ARTIFACTS (> 256) returns resource-limit-exceeded
    let too_many: Vec<Value> = (0..257)
        .map(|i| {
            json!({
                "name": format!("artifact-{i:03}.bin"),
                "sha256": dummy_sha,
                "size_bytes": 5
            })
        })
        .collect();
    let limit_path = tmp.path().join("limit.json");
    fs::write(
        &limit_path,
        serde_json::to_vec(&make_bundle(Value::Array(too_many))).unwrap(),
    )
    .unwrap();
    let limit_out = axio_clean(Path::new("."))
        .arg("evaluate-release")
        .arg("--bundle")
        .arg(&limit_path)
        .output()
        .unwrap();
    assert_eq!(
        limit_out.status.code(),
        Some(2),
        "exceeding MAX_ARTIFACTS must fail closed with exit 2"
    );
    let limit_err = parse_stderr_json(&limit_out);
    assert_eq!(limit_err["error_category"], "resource-limit-exceeded");
}

#[test]
fn m3_docs_reference_release_contracts_and_cli() {
    let contracts_readme = fs::read_to_string("contracts/v1/README.md").unwrap();
    assert!(
        contracts_readme.contains("release-input.schema.json")
            && contracts_readme.contains("release-receipt.schema.json")
            && contracts_readme.contains("release-publication.schema.json")
            && contracts_readme.contains("verify_release_independent.py"),
        "contracts/v1/README.md must document M3 release contracts and verifier"
    );

    let quickstart = fs::read_to_string("docs/quickstart.md").unwrap();
    assert!(
        quickstart.contains("evaluate-release")
            && quickstart.contains("verify-release")
            && quickstart.contains("reconcile-release"),
        "docs/quickstart.md must document M3 release CLI subcommands"
    );
}

#[test]
fn m3_core_reconcile_publication_preserves_three_distinct_facts_across_all_statuses() {
    use axio_core::{
        ObservedPublication, ObservedPublicationStatus, PublicationAuthorization,
        RELEASE_AUTHORIZATION_SCHEMA, RELEASE_PUBLICATION_SCHEMA, ReleaseEvaluationOutcome,
        encode_canonical_jcs, evaluate_release, parse_and_validate_release_input,
        reconcile_publication, sha256_hex as core_sha256_hex,
    };

    let input_bytes = fs::read("examples/release-acceptance/release-input.json").unwrap();
    let input = parse_and_validate_release_input(&input_bytes).unwrap();
    let ReleaseEvaluationOutcome::Receipt(receipt) = evaluate_release(&input) else {
        panic!("expected eligible release receipt");
    };
    let receipt_digest = core_sha256_hex(&encode_canonical_jcs(&receipt).unwrap());

    let valid_auth = PublicationAuthorization {
        schema: RELEASE_AUTHORIZATION_SCHEMA.to_owned(),
        subject_id: receipt.subject_id.clone(),
        receipt_digest: receipt_digest.clone(),
        target_registry: receipt.target_registry.clone(),
        authorized: true,
        authorizer: "release-captain".to_owned(),
        tick: 1010,
        reason: None,
    };

    // Partial publication -> published: false
    let partial_pub = ObservedPublication {
        schema: RELEASE_PUBLICATION_SCHEMA.to_owned(),
        subject_id: receipt.subject_id.clone(),
        target_registry: receipt.target_registry.clone(),
        version: receipt.version.clone(),
        status: ObservedPublicationStatus::Partial,
        observed_artifacts: receipt.artifacts.iter().take(1).cloned().collect(),
        observer: "auditor".to_owned(),
        observed_tick: 1020,
        detail: None,
    };
    let rec_partial =
        reconcile_publication(&receipt, Some(&valid_auth), Some(&partial_pub)).unwrap();
    assert!(rec_partial.eligible);
    assert!(rec_partial.authorized);
    assert!(!rec_partial.published);
    assert_eq!(rec_partial.observed_status, "partial");
    assert!(
        rec_partial
            .discrepancies
            .contains(&"publication.partial".to_owned())
    );

    // Withdrawn publication -> published: false
    let withdrawn_pub = ObservedPublication {
        status: ObservedPublicationStatus::Withdrawn,
        observed_artifacts: Vec::new(),
        ..partial_pub.clone()
    };
    let rec_withdrawn =
        reconcile_publication(&receipt, Some(&valid_auth), Some(&withdrawn_pub)).unwrap();
    assert!(rec_withdrawn.eligible);
    assert!(rec_withdrawn.authorized);
    assert!(!rec_withdrawn.published);
    assert_eq!(rec_withdrawn.observed_status, "withdrawn");
    assert!(
        rec_withdrawn
            .discrepancies
            .contains(&"publication.withdrawn".to_owned())
    );

    // Pending publication -> published: false
    let pending_pub = ObservedPublication {
        status: ObservedPublicationStatus::Pending,
        observed_artifacts: Vec::new(),
        ..partial_pub.clone()
    };
    let rec_pending =
        reconcile_publication(&receipt, Some(&valid_auth), Some(&pending_pub)).unwrap();
    assert!(rec_pending.eligible);
    assert!(rec_pending.authorized);
    assert!(!rec_pending.published);
    assert_eq!(rec_pending.observed_status, "pending");

    // Published status with tampered artifact digest on target -> published: false, artifact_match: false
    let mut tampered_arts = receipt.artifacts.clone();
    if let Some(first) = tampered_arts.first_mut() {
        first.sha256 = "0".repeat(64);
    }
    let tampered_pub = ObservedPublication {
        status: ObservedPublicationStatus::Published,
        observed_artifacts: tampered_arts,
        ..partial_pub
    };
    let rec_tampered =
        reconcile_publication(&receipt, Some(&valid_auth), Some(&tampered_pub)).unwrap();
    assert!(rec_tampered.eligible);
    assert!(rec_tampered.authorized);
    assert!(!rec_tampered.published);
    assert!(!rec_tampered.artifact_match);
    assert!(
        rec_tampered
            .discrepancies
            .contains(&"publication.artifact_mismatch".to_owned())
    );

    // Denied authorization -> authorized: false
    let denied_auth = PublicationAuthorization {
        authorized: false,
        ..valid_auth
    };
    let rec_denied = reconcile_publication(&receipt, Some(&denied_auth), None).unwrap();
    assert!(rec_denied.eligible);
    assert!(!rec_denied.authorized);
    assert!(!rec_denied.published);
    assert!(
        rec_denied
            .discrepancies
            .contains(&"authorization.denied".to_owned())
    );
}

#[test]
fn m3_core_input_validation_and_verify_release_bytes_edge_cases() {
    use axio_core::{
        InputError, MAX_ARTIFACTS, ReleaseEvaluationOutcome, encode_canonical_jcs,
        evaluate_release, parse_and_validate_release_input, validate_artifact_name,
        verify_release_bytes,
    };
    use std::collections::BTreeMap;

    // Path safety & receipt cycle checks
    assert!(validate_artifact_name("bin/app.tar.gz").is_ok());
    assert!(validate_artifact_name("../secret").is_err());
    assert!(validate_artifact_name("/etc/passwd").is_err());
    assert!(validate_artifact_name("dir\\file.bin").is_err());
    assert!(validate_artifact_name("acceptance.axio.json").is_err());
    assert!(validate_artifact_name("release-receipt.json").is_err());
    assert!(validate_artifact_name("sub/bundle.intoto.json").is_err());

    // Exact MAX_ARTIFACTS + 1 returns typed InputError::ResourceLimitExceeded
    let dummy_sha = sha256_hex(b"x");
    let over_limit_artifacts: Vec<Value> = (0..=MAX_ARTIFACTS)
        .map(|i| json!({"name": format!("f-{i:03}.bin"), "sha256": dummy_sha, "size_bytes": 1}))
        .collect();
    let over_limit_payload = json!({
        "schema": "axio.release.input/1",
        "subject": {
            "id": "rel:test:v1",
            "repository": "acme/test",
            "version": "1.0.0",
            "source_commit": "deadbeef",
            "target_registry": "crates.io",
            "artifacts": over_limit_artifacts
        },
        "context": {
            "evaluation_tick": 10,
            "window_start_tick": 0,
            "window_end_tick": 10,
            "trusted_producers": {},
            "trusted_grant_issuers": []
        },
        "policy": {
            "id": "p1",
            "semantics": "axio.release.eval/1",
            "required": ["slsa_provenance"],
            "dependencies": {},
            "exception_allowed": false,
            "nonwaivable": []
        },
        "observations": [],
        "grant": null
    });
    let err = parse_and_validate_release_input(&serde_json::to_vec(&over_limit_payload).unwrap())
        .unwrap_err();
    assert!(matches!(
        err,
        InputError::ResourceLimitExceeded {
            resource: "artifacts",
            ..
        }
    ));

    // verify_release_bytes refuses missing and extra unexpected artifacts
    let bundle_bytes = fs::read("examples/release-acceptance/release-input.json").unwrap();
    let input = parse_and_validate_release_input(&bundle_bytes).unwrap();
    let ReleaseEvaluationOutcome::Receipt(receipt) = evaluate_release(&input) else {
        panic!("expected receipt");
    };
    let receipt_bytes = encode_canonical_jcs(&receipt).unwrap();

    // Missing all artifacts
    let empty_map = BTreeMap::new();
    let missing_report = verify_release_bytes(&bundle_bytes, &receipt_bytes, &empty_map).unwrap();
    assert!(!missing_report.verified);
    assert!(missing_report.receipt_verified);
    assert!(!missing_report.artifacts_verified);
    assert_eq!(missing_report.mismatched_artifacts.len(), 3);

    // Exact artifacts + 1 extra unexpected artifact
    let mut with_extra = BTreeMap::new();
    for art in &receipt.artifacts {
        let bytes =
            fs::read(Path::new("examples/release-acceptance/artifacts").join(&art.name)).unwrap();
        with_extra.insert(art.name.clone(), bytes);
    }
    with_extra.insert("extra-unlisted.bin".to_owned(), b"sneaky".to_vec());
    let extra_report = verify_release_bytes(&bundle_bytes, &receipt_bytes, &with_extra).unwrap();
    assert!(!extra_report.verified);
    assert!(!extra_report.artifacts_verified);
    assert!(
        extra_report
            .mismatched_artifacts
            .iter()
            .any(|m| m.name == "extra-unlisted.bin" && m.reason == "artifact.unexpected")
    );
}

#[test]
fn parse_release_receipt_and_reconcile_reject_mismatched_artifact_manifest_digest() {
    use axio_core::{
        ReleaseEvaluationOutcome, encode_canonical_jcs, evaluate_release,
        parse_and_validate_release_input, parse_release_receipt,
    };

    let dir = TempDir::new().unwrap();
    let receipt_path = dir.path().join("tampered-receipt.json");

    let bundle_bytes = fs::read("examples/release-acceptance/release-input.json").unwrap();
    let input = parse_and_validate_release_input(&bundle_bytes).unwrap();
    let ReleaseEvaluationOutcome::Receipt(mut receipt) = evaluate_release(&input) else {
        panic!("expected receipt");
    };
    receipt.artifact_manifest_digest = "0".repeat(64);
    let tampered_bytes = encode_canonical_jcs(&receipt).unwrap();
    fs::write(&receipt_path, &tampered_bytes).unwrap();

    assert!(parse_release_receipt(&tampered_bytes).is_err());

    let output = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "reconcile-release",
            "--receipt",
            receipt_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn verify_release_cli_and_python_refuse_symlink_escape_outside_artifacts_dir() {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new().unwrap();
    let outside_dir = dir.path().join("outside");
    let artifacts_dir = dir.path().join("artifacts");
    fs::create_dir_all(&outside_dir).unwrap();
    fs::create_dir_all(&artifacts_dir).unwrap();

    let receipt_path = dir.path().join("receipt.json");
    let eval_out = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "evaluate-release",
            "--bundle",
            "examples/release-acceptance/release-input.json",
            "--out",
            receipt_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval_out.status.code(), Some(0));

    for name in [
        "axio-1.0.0-darwin-aarch64.tar.gz",
        "axio-1.0.0-linux-x86_64.tar.gz",
    ] {
        fs::copy(
            Path::new("examples/release-acceptance/artifacts").join(name),
            artifacts_dir.join(name),
        )
        .unwrap();
    }
    let outside_sbom = outside_dir.join("sbom.cdx.json");
    fs::copy(
        "examples/release-acceptance/artifacts/sbom.cdx.json",
        &outside_sbom,
    )
    .unwrap();
    symlink(&outside_sbom, artifacts_dir.join("sbom.cdx.json")).unwrap();

    let cli_out = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "verify-release",
            "--bundle",
            "examples/release-acceptance/release-input.json",
            "--receipt",
            receipt_path.to_str().unwrap(),
            "--artifacts-dir",
            artifacts_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        cli_out.status.code(),
        Some(2),
        "expected exit 2 on symlink escape, got stdout={} stderr={}",
        String::from_utf8_lossy(&cli_out.stdout),
        String::from_utf8_lossy(&cli_out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&cli_out.stderr).contains("artifact.path_escape"),
        "expected artifact.path_escape in stderr"
    );

    let py_out = Command::new("python3")
        .args([
            "contracts/v1/verify_release_independent.py",
            "--receipt",
            receipt_path.to_str().unwrap(),
            "--artifacts-dir",
            artifacts_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_ne!(py_out.status.code(), Some(0));
}

#[test]
#[cfg(unix)]
fn verify_release_cli_refuses_intra_dir_symlink_alias_dangling_symlink_and_symlink_cycle() {
    use std::os::unix::fs::symlink;

    let tmp = TempDir::new().unwrap();
    let receipt_path = tmp.path().join("receipt.json");
    let eval_out = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "evaluate-release",
            "--bundle",
            "examples/release-acceptance/release-input.json",
            "--out",
            receipt_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval_out.status.code(), Some(0));

    let populate_clean_dir = |dir: &std::path::Path| {
        fs::create_dir_all(dir).unwrap();
        for entry in fs::read_dir("examples/release-acceptance/artifacts").unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), dir.join(entry.file_name())).unwrap();
        }
    };

    // (a) Undeclared intra-directory symlink pointing to a declared artifact
    let alias_dir = tmp.path().join("arts-alias");
    populate_clean_dir(&alias_dir);
    symlink(
        alias_dir.join("sbom.cdx.json"),
        alias_dir.join("undeclared-alias.bin"),
    )
    .unwrap();

    // (b) Subdirectory symlink cycle (sub/loop -> .)
    let cycle_dir = tmp.path().join("arts-cycle");
    populate_clean_dir(&cycle_dir);
    fs::create_dir_all(cycle_dir.join("sub")).unwrap();
    symlink(Path::new("."), cycle_dir.join("sub").join("loop")).unwrap();

    // (c) Broken intra-directory symlink
    let dangling_dir = tmp.path().join("arts-dangling");
    populate_clean_dir(&dangling_dir);
    symlink(
        Path::new("missing-target"),
        dangling_dir.join("dangling.bin"),
    )
    .unwrap();

    for (label, dir) in [
        ("intra-dir-alias", &alias_dir),
        ("subdir-cycle", &cycle_dir),
        ("dangling-symlink", &dangling_dir),
    ] {
        let cli_out = Command::new(env!("CARGO_BIN_EXE_axio"))
            .args([
                "verify-release",
                "--bundle",
                "examples/release-acceptance/release-input.json",
                "--receipt",
                receipt_path.to_str().unwrap(),
                "--artifacts-dir",
                dir.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert_eq!(
            cli_out.status.code(),
            Some(2),
            "{label}: expected exit 2 (artifact.path_escape), got code={:?} stderr={}",
            cli_out.status.code(),
            String::from_utf8_lossy(&cli_out.stderr)
        );
        assert!(
            String::from_utf8_lossy(&cli_out.stderr).contains("artifact.path_escape"),
            "{label}: expected artifact.path_escape in stderr"
        );
    }
}

#[test]
fn source_commit_change_invalidates_observations_and_cli_catches_undeclared_artifacts_and_partial_receipts()
 {
    use axio_core::{ReleaseEvaluationOutcome, evaluate_release, parse_and_validate_release_input};

    // 1. Changing subject.source_commit invalidates all prior observations (Codex P1)
    let bundle_bytes = fs::read("examples/release-acceptance/release-input.json").unwrap();
    let mut input = parse_and_validate_release_input(&bundle_bytes).unwrap();
    input.subject.source_commit = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned();
    let ReleaseEvaluationOutcome::Receipt(receipt) = evaluate_release(&input) else {
        panic!("expected negative receipt");
    };
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);

    // 2. Undeclared extra file in --artifacts-dir causes axio verify-release to exit 1 (Codex P2)
    let dir = TempDir::new().unwrap();
    let artifacts_dir = dir.path().join("artifacts");
    fs::create_dir_all(&artifacts_dir).unwrap();
    let receipt_path = dir.path().join("receipt.json");
    let eval_out = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "evaluate-release",
            "--bundle",
            "examples/release-acceptance/release-input.json",
            "--out",
            receipt_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval_out.status.code(), Some(0));

    for name in [
        "axio-1.0.0-darwin-aarch64.tar.gz",
        "axio-1.0.0-linux-x86_64.tar.gz",
        "sbom.cdx.json",
    ] {
        fs::copy(
            Path::new("examples/release-acceptance/artifacts").join(name),
            artifacts_dir.join(name),
        )
        .unwrap();
    }
    fs::write(artifacts_dir.join("extra-unlisted.bin"), b"surprise").unwrap();

    let verify_out = Command::new(env!("CARGO_BIN_EXE_axio"))
        .args([
            "verify-release",
            "--bundle",
            "examples/release-acceptance/release-input.json",
            "--receipt",
            receipt_path.to_str().unwrap(),
            "--artifacts-dir",
            artifacts_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(verify_out.status.code(), Some(1));
    let report = parse_stdout_json(&verify_out);
    assert_eq!(report["verified"], Value::Bool(false));
    assert!(
        report["mismatched_artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["name"] == "extra-unlisted.bin" && m["reason"] == "artifact.unexpected")
    );

    // 3. Partial receipt missing required fields is rejected by verify_release_independent.py (Codex P2)
    let full_receipt: Value = serde_json::from_slice(&fs::read(&receipt_path).unwrap()).unwrap();
    let partial_receipt = json!({
        "schema": full_receipt["schema"],
        "profile": full_receipt["profile"],
        "evaluator_semantics": full_receipt["evaluator_semantics"],
        "result_kind": full_receipt["result_kind"],
        "artifacts": full_receipt["artifacts"],
        "artifact_manifest_digest": full_receipt["artifact_manifest_digest"],
        "effective_eligibility": true
    });
    let partial_path = dir.path().join("partial-receipt.json");
    fs::write(&partial_path, serde_json::to_vec(&partial_receipt).unwrap()).unwrap();
    let py_out = Command::new("python3")
        .args([
            "contracts/v1/verify_release_independent.py",
            "--receipt",
            partial_path.to_str().unwrap(),
            "--artifacts-dir",
            "examples/release-acceptance/artifacts",
        ])
        .output()
        .unwrap();
    assert_ne!(py_out.status.code(), Some(0));
}
