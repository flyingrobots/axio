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
    reason = "test code fails loudly"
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
