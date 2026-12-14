//! Cross-architecture canonical conformance and M3 release rehearsal integration tests.
//!
//! Covers:
//! - Retained `arm64`/`x86_64` canonical receipt conformance report and live digest parity
//! - GitHub Actions cross-architecture workflow presence and matrix coverage
//! - End-to-end M3 release rehearsal script on a real compiled `axio` binary (no publication)
//! - 1-byte tampering refusal on the packaged real compiled binary artifact
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "test code fails loudly and runs multi-step integration flows"
)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

fn axio_clean(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_axio"));
    cmd.current_dir(dir).env_clear();
    cmd
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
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

fn run_rehearsal_script(out_dir: &Path) -> Output {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let script = repo_root.join("scripts/release-rehearsal.sh");
    assert!(
        script.is_file(),
        "rehearsal script must exist at {}",
        script.display()
    );
    Command::new("bash")
        .arg(&script)
        .arg("--bin")
        .arg(env!("CARGO_BIN_EXE_axio"))
        .arg("--out-dir")
        .arg(out_dir)
        .current_dir(&repo_root)
        .output()
        .expect("failed to execute scripts/release-rehearsal.sh")
}

fn assert_no_machine_paths(label: &str, text: &str) {
    assert!(
        !text.contains("/Users/") && !text.contains("/home/"),
        "{label} must not contain machine-local paths (/Users/ or /home/)"
    );
}

fn extract_merge_golden_valid_doc() -> Vec<u8> {
    let raw = fs::read("contracts/v1/golden-vectors.json").unwrap();
    let parsed: Value = serde_json::from_slice(&raw).unwrap();
    let vectors = parsed
        .get("vectors")
        .and_then(Value::as_array)
        .expect("golden-vectors.json must have vectors array");
    let valid = vectors
        .iter()
        .find(|v| v.get("id").and_then(Value::as_str) == Some("merge-input-valid"))
        .expect("merge-input-valid vector must exist");
    let doc = valid
        .get("document")
        .expect("merge-input-valid must have document");
    serde_json::to_vec(doc).unwrap()
}

fn evaluate_local_merge_digest(bundle_path: &Path) -> String {
    let tmp = TempDir::new().unwrap();
    let receipt_path = tmp.path().join("receipt.json");
    let out = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--out",
            receipt_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "axio evaluate failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = fs::read(&receipt_path).unwrap();
    sha256_hex(&bytes)
}

fn evaluate_local_release_digest(bundle_path: &Path) -> String {
    let tmp = TempDir::new().unwrap();
    let receipt_path = tmp.path().join("release-receipt.json");
    let out = axio_clean(tmp.path())
        .args([
            "evaluate-release",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--out",
            receipt_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "axio evaluate-release failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = fs::read(&receipt_path).unwrap();
    sha256_hex(&bytes)
}

#[test]
fn cross_arch_results_exist_have_zero_machine_paths_and_prove_digest_parity() {
    let results_path = Path::new("experiments/cross-arch/results.json");
    let readme_path = Path::new("experiments/cross-arch/README.md");

    let results_text = fs::read_to_string(results_path)
        .unwrap_or_else(|err| panic!("missing {}: {err}", results_path.display()));
    let readme_text = fs::read_to_string(readme_path)
        .unwrap_or_else(|err| panic!("missing {}: {err}", readme_path.display()));

    assert_no_machine_paths("experiments/cross-arch/results.json", &results_text);
    assert_no_machine_paths("experiments/cross-arch/README.md", &readme_text);

    let report: Value = serde_json::from_str(&results_text).unwrap();
    let archs = report
        .get("architectures")
        .and_then(Value::as_object)
        .expect("results.json must contain architectures object");

    let arm64 = archs
        .get("arm64")
        .and_then(Value::as_object)
        .expect("results.json must contain architectures.arm64");
    let x86_64 = archs
        .get("x86_64")
        .and_then(Value::as_object)
        .expect("results.json must contain architectures.x86_64");

    assert_eq!(
        arm64.get("network_mode").and_then(Value::as_str),
        Some("none"),
        "arm64 evaluation must run with network_mode=none"
    );
    assert_eq!(
        x86_64.get("network_mode").and_then(Value::as_str),
        Some("none"),
        "x86_64 evaluation must run with network_mode=none"
    );
    assert_eq!(
        arm64.get("uname_m").and_then(Value::as_str),
        Some("aarch64"),
        "arm64 container must report uname -m == aarch64"
    );
    assert_eq!(
        x86_64.get("uname_m").and_then(Value::as_str),
        Some("x86_64"),
        "x86_64 container must report uname -m == x86_64"
    );

    let arm64_inputs = arm64
        .get("inputs")
        .and_then(Value::as_object)
        .expect("arm64 must contain inputs map");
    let x86_inputs = x86_64
        .get("inputs")
        .and_then(Value::as_object)
        .expect("x86_64 must contain inputs map");

    // Verify exact parity across all three canonical inputs.
    let tmp = TempDir::new().unwrap();
    let golden_valid_path = tmp.path().join("merge-input-valid.json");
    fs::write(&golden_valid_path, extract_merge_golden_valid_doc()).unwrap();

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let expected_live: [(&str, String); 3] = [
        (
            "merge_ci_for_ci",
            evaluate_local_merge_digest(&repo_root.join("examples/ci-for-ci-policy/bundle.json")),
        ),
        (
            "merge_golden_valid",
            evaluate_local_merge_digest(&golden_valid_path),
        ),
        (
            "release_acceptance",
            evaluate_local_release_digest(
                &repo_root.join("examples/release-acceptance/release-input.json"),
            ),
        ),
    ];

    for (key, live_digest) in expected_live {
        let arm_digest = arm64_inputs
            .get(key)
            .and_then(|entry| entry.get("receipt_sha256"))
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("missing arm64 receipt_sha256 for {key}"));
        let x86_digest = x86_inputs
            .get(key)
            .and_then(|entry| entry.get("receipt_sha256"))
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("missing x86_64 receipt_sha256 for {key}"));

        assert_eq!(
            arm_digest.len(),
            64,
            "arm64 digest for {key} must be 64-char sha256 hex"
        );
        assert_eq!(
            arm_digest, x86_digest,
            "arm64 vs x86_64 canonical receipt digest mismatch for {key}"
        );
        assert_eq!(
            arm_digest, live_digest,
            "recorded cross-arch digest for {key} does not match live local evaluation"
        );
    }

    assert_eq!(
        report.get("parity_verified").and_then(Value::as_bool),
        Some(true),
        "results.json must record parity_verified=true"
    );
}

#[test]
fn cross_arch_workflow_covers_x86_64_and_arm64_parity_and_rehearsal() {
    let wf_path = Path::new(".github/workflows/cross-arch-conformance.yml");
    let wf_text = fs::read_to_string(wf_path)
        .unwrap_or_else(|err| panic!("missing {}: {err}", wf_path.display()));

    assert_no_machine_paths(".github/workflows/cross-arch-conformance.yml", &wf_text);
    assert!(
        wf_text.contains("ubuntu-latest"),
        "workflow must run on ubuntu-latest (x86_64)"
    );
    assert!(
        wf_text.contains("macos-latest"),
        "workflow must run on macos-latest (arm64)"
    );
    assert!(
        wf_text.contains("scripts/release-rehearsal.sh"),
        "workflow must exercise scripts/release-rehearsal.sh"
    );
    assert!(
        wf_text.contains("verify_release_independent.py"),
        "workflow must exercise independent Python verification"
    );
}

#[test]
fn release_rehearsal_script_succeeds_on_real_compiled_binary_and_never_publishes() {
    let tmp = TempDir::new().unwrap();
    let out_dir = tmp.path().join("rehearsal");
    let output = run_rehearsal_script(&out_dir);

    assert!(
        output.status.success(),
        "release-rehearsal.sh failed (exit {:?}):\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let artifacts_dir = out_dir.join("artifacts");
    assert!(artifacts_dir.is_dir(), "rehearsal artifacts dir must exist");
    assert!(
        artifacts_dir.join("sbom.cdx.json").is_file(),
        "rehearsal sbom.cdx.json must exist"
    );

    // Confirm a real compiled binary archive exists and has non-trivial size (> 100 KiB).
    let binary_archive = fs::read_dir(&artifacts_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("axio-") && name.ends_with(".tar.gz"))
        })
        .expect("rehearsal must package a real axio-*.tar.gz binary archive");
    let archive_meta = fs::metadata(&binary_archive).unwrap();
    assert!(
        archive_meta.len() > 100_000,
        "packaged binary archive must contain a real compiled binary (>100 KiB), got {} bytes",
        archive_meta.len()
    );

    // Validate generated release-input.json and release-receipt.json against v1 schemas.
    let input_val: Value =
        serde_json::from_slice(&fs::read(out_dir.join("release-input.json")).unwrap()).unwrap();
    validate_against_schema("contracts/v1/release-input.schema.json", &input_val);

    let receipt_bytes = fs::read(out_dir.join("release-receipt.json")).unwrap();
    let receipt_val: Value = serde_json::from_slice(&receipt_bytes).unwrap();
    validate_against_schema("contracts/v1/release-receipt.schema.json", &receipt_val);
    assert_eq!(
        receipt_val
            .get("effective_eligibility")
            .and_then(Value::as_bool),
        Some(true),
        "rehearsal receipt must be eligible"
    );

    // Validate in-toto Statement v1 envelope digest matches canonical receipt.
    let intoto_val: Value =
        serde_json::from_slice(&fs::read(out_dir.join("release-receipt.intoto.json")).unwrap())
            .unwrap();
    assert_eq!(
        intoto_val.get("_type").and_then(Value::as_str),
        Some("https://in-toto.io/Statement/v1")
    );
    assert_eq!(
        intoto_val
            .get("predicate")
            .and_then(|p| p.get("receipt_digest"))
            .and_then(|d| d.get("sha256"))
            .and_then(Value::as_str),
        Some(sha256_hex(&receipt_bytes).as_str()),
        "in-toto receipt_digest must match canonical receipt SHA-256"
    );

    // Validate rehearsal-only reconciliation outputs explicitly did NOT publish.
    let rec_unobserved: Value =
        serde_json::from_slice(&fs::read(out_dir.join("reconcile-unobserved.json")).unwrap())
            .unwrap();
    assert_eq!(
        rec_unobserved.get("eligible").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        rec_unobserved.get("authorized").and_then(Value::as_bool),
        Some(false)
    );
    assert_eq!(
        rec_unobserved.get("published").and_then(Value::as_bool),
        Some(false)
    );
    assert_eq!(
        rec_unobserved
            .get("observed_status")
            .and_then(Value::as_str),
        Some("unobserved")
    );

    let rec_pending: Value =
        serde_json::from_slice(&fs::read(out_dir.join("reconcile-pending.json")).unwrap()).unwrap();
    assert_eq!(
        rec_pending.get("eligible").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        rec_pending.get("authorized").and_then(Value::as_bool),
        Some(false)
    );
    assert_eq!(
        rec_pending.get("published").and_then(Value::as_bool),
        Some(false)
    );
    assert_eq!(
        rec_pending.get("observed_status").and_then(Value::as_str),
        Some("pending")
    );
}

#[test]
fn release_rehearsal_refuses_one_byte_tampering_on_real_binary_artifact() {
    let tmp = TempDir::new().unwrap();
    let out_dir = tmp.path().join("rehearsal-tamper");
    let output = run_rehearsal_script(&out_dir);
    assert!(
        output.status.success(),
        "release-rehearsal.sh setup failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let artifacts_dir = out_dir.join("artifacts");
    let binary_archive = fs::read_dir(&artifacts_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("axio-") && name.ends_with(".tar.gz"))
        })
        .expect("rehearsal must package a real axio-*.tar.gz binary archive");

    // Flip 1 byte in the real compiled binary archive.
    let mut bytes = fs::read(&binary_archive).unwrap();
    assert_ne!(bytes.len(), 0, "binary archive must be non-empty");
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0x01;
    fs::write(&binary_archive, &bytes).unwrap();

    // 1. axio verify-release must refuse with exit code 1.
    let verify_out = axio_clean(tmp.path())
        .args([
            "verify-release",
            "--bundle",
            out_dir.join("release-input.json").to_str().unwrap(),
            "--receipt",
            out_dir.join("release-receipt.json").to_str().unwrap(),
            "--artifacts-dir",
            artifacts_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        verify_out.status.code(),
        Some(1),
        "axio verify-release must refuse 1-byte tampered binary archive"
    );

    // 2. Independent Python 3 verifier must refuse BOTH raw receipt and in-toto envelope.
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let verifier = repo_root.join("contracts/v1/verify_release_independent.py");
    for receipt_name in ["release-receipt.json", "release-receipt.intoto.json"] {
        let py_out = Command::new("python3")
            .arg(&verifier)
            .arg("--receipt")
            .arg(out_dir.join(receipt_name))
            .arg("--artifacts-dir")
            .arg(&artifacts_dir)
            .output()
            .expect("python3 must run verify_release_independent.py");
        assert_eq!(
            py_out.status.code(),
            Some(1),
            "verify_release_independent.py must refuse 1-byte tampered binary archive ({receipt_name})"
        );
        let stderr = String::from_utf8_lossy(&py_out.stderr);
        assert!(
            stderr.contains("sha256 mismatch"),
            "expected sha256 mismatch in stderr for {receipt_name}, got: {stderr}"
        );
    }
}
