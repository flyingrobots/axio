//! Offline verification of M0.2 operational, resource, footprint, maintenance, and Docker metrics.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

const RESULTS_PATH: &str = "experiments/m0/results/operational.json";

const REQUIRED_FIXTURES: [&str; 5] = [
    "docs/m0/cases.csv",
    "docs/m0/evidence.csv",
    "docs/m0/grants.csv",
    "docs/m0/policies.csv",
    "docs/m0/provider.json",
];

const FROZEN_M0_LOCKFILES: [&str; 3] = [
    "experiments/m0/harness/Cargo.lock",
    "experiments/m0/candidates/regorus-rego/Cargo.lock",
    "experiments/m0/candidates/rust-dedicated/Cargo.lock",
];

const REQUIRED_LOCKFILES: [&str; 4] = [
    "Cargo.lock",
    "experiments/m0/harness/Cargo.lock",
    "experiments/m0/candidates/regorus-rego/Cargo.lock",
    "experiments/m0/candidates/rust-dedicated/Cargo.lock",
];

const REQUIRED_CANDIDATES: [&str; 3] = ["python-baseline", "regorus-rego", "rust-dedicated"];

fn load_operational_json() -> (String, Value) {
    let raw = fs::read_to_string(RESULTS_PATH).unwrap_or_else(|err| {
        panic!("expected {RESULTS_PATH} to exist and be readable UTF-8: {err}")
    });
    let parsed: Value = serde_json::from_str(&raw)
        .unwrap_or_else(|err| panic!("expected {RESULTS_PATH} to contain valid JSON: {err}"));
    (raw, parsed)
}

fn require_non_empty_str<'a>(obj: &'a Value, field: &str, context: &str) -> &'a str {
    let value = obj
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{context}.{field} must be a string"));
    assert!(
        !value.trim().is_empty(),
        "{context}.{field} must not be empty"
    );
    value
}

fn require_positive_f64(obj: &Value, field: &str, context: &str) -> f64 {
    let value = obj
        .get(field)
        .and_then(Value::as_f64)
        .unwrap_or_else(|| panic!("{context}.{field} must be a finite number"));
    assert!(
        value.is_finite() && value > 0.0,
        "{context}.{field} must be > 0.0, got {value}"
    );
    value
}

fn require_positive_u64(obj: &Value, field: &str, context: &str) -> u64 {
    let value = obj
        .get(field)
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("{context}.{field} must be a non-negative integer"));
    assert!(value > 0, "{context}.{field} must be > 0, got {value}");
    value
}

fn verify_sha256_map(root: &Path, map_val: &Value, required_paths: &[&str], label: &str) {
    let map = map_val
        .as_object()
        .unwrap_or_else(|| panic!("{label} must be a JSON object"));
    assert_eq!(
        map.len(),
        required_paths.len(),
        "{label} must contain exactly {} entries, found {}",
        required_paths.len(),
        map.len()
    );
    for rel in required_paths {
        let recorded = map
            .get(*rel)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{label} missing digest for {rel}"));
        let bytes = fs::read(root.join(rel))
            .unwrap_or_else(|err| panic!("failed to read {rel} for {label}: {err}"));
        let actual = hex::encode(Sha256::digest(&bytes));
        assert_eq!(
            recorded, actual,
            "{label} digest mismatch for {rel}: recorded {recorded}, actual {actual}"
        );
    }
}

fn harvest_strings(value: &Value, path: &str, forbidden: &[&str], witnesses: &mut usize) {
    match value {
        Value::String(text) => {
            *witnesses = witnesses.saturating_add(1);
            for marker in forbidden {
                assert!(
                    !text.contains(marker),
                    "forbidden machine-local path marker {marker:?} leaked at {path}: {text:?}"
                );
            }
        }
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                harvest_strings(item, &format!("{path}[{idx}]"), forbidden, witnesses);
            }
        }
        Value::Object(entries) => {
            for (key, item) in entries {
                harvest_strings(item, &format!("{path}.{key}"), forbidden, witnesses);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn verify_candidate_entry(cand_id: &str, entry: &Value) {
    let ctx = format!("candidates.{cand_id}");
    let phases = entry
        .get("phases")
        .unwrap_or_else(|| panic!("{ctx}.phases must be present"));
    let iterations = require_positive_u64(phases, "bench_iterations", &format!("{ctx}.phases"));
    assert!(
        iterations >= 10,
        "{ctx}.phases.bench_iterations must be >= 10, got {iterations}"
    );
    for phase_field in [
        "cold_eval_micros",
        "warm_eval_micros",
        "policy_load_micros",
        "receipt_encode_micros",
        "verify_micros",
    ] {
        require_positive_f64(phases, phase_field, &format!("{ctx}.phases"));
    }

    let boundedness = entry
        .get("boundedness")
        .unwrap_or_else(|| panic!("{ctx}.boundedness must be present"));
    require_positive_u64(boundedness, "peak_rss_kib", &format!("{ctx}.boundedness"));
    require_non_empty_str(
        boundedness,
        "rss_measurement_tool",
        &format!("{ctx}.boundedness"),
    );
    let refusal = boundedness
        .get("refusal_probe")
        .unwrap_or_else(|| panic!("{ctx}.boundedness.refusal_probe must be present"));
    require_non_empty_str(
        refusal,
        "workload",
        &format!("{ctx}.boundedness.refusal_probe"),
    );
    assert_eq!(
        refusal.get("refused").and_then(Value::as_bool),
        Some(true),
        "{ctx}.boundedness.refusal_probe.refused must be true"
    );
    let exit_code = refusal
        .get("exit_code")
        .and_then(Value::as_i64)
        .unwrap_or_else(|| panic!("{ctx}.boundedness.refusal_probe.exit_code must be an integer"));
    assert_ne!(
        exit_code, 0,
        "{ctx}.boundedness.refusal_probe.exit_code must be non-zero"
    );
    require_non_empty_str(
        refusal,
        "error_reason",
        &format!("{ctx}.boundedness.refusal_probe"),
    );
    require_positive_f64(
        refusal,
        "duration_micros",
        &format!("{ctx}.boundedness.refusal_probe"),
    );
    let unexercised = boundedness
        .get("unexercised_limits")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("{ctx}.boundedness.unexercised_limits must be an array"));
    assert!(
        !unexercised.is_empty(),
        "{ctx}.boundedness.unexercised_limits must explicitly list unexercised bounds"
    );

    verify_candidate_footprint(cand_id, entry);
    verify_candidate_maintenance(cand_id, entry);
}

fn verify_candidate_footprint(cand_id: &str, entry: &Value) {
    let ctx = format!("candidates.{cand_id}.footprint");
    let footprint = entry
        .get("footprint")
        .unwrap_or_else(|| panic!("{ctx} must be present"));
    let lines = footprint
        .get("source_lines")
        .unwrap_or_else(|| panic!("{ctx}.source_lines must be present"));
    let code = require_positive_u64(lines, "code", &format!("{ctx}.source_lines"));
    let tests = lines
        .get("tests")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("{ctx}.source_lines.tests must be an integer"));
    let docs = lines
        .get("docs")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("{ctx}.source_lines.docs must be an integer"));
    let total = require_positive_u64(lines, "total", &format!("{ctx}.source_lines"));
    assert_eq!(
        total,
        code.saturating_add(tests).saturating_add(docs),
        "{ctx}.source_lines.total must equal code + tests + docs"
    );

    require_positive_u64(footprint, "installed_bytes", &ctx);
    let direct = footprint
        .get("direct_dependencies")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("{ctx}.direct_dependencies must be an integer"));
    let transitive = footprint
        .get("transitive_dependencies")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("{ctx}.transitive_dependencies must be an integer"));
    if cand_id == "python-baseline" {
        assert_eq!(direct, 0, "python-baseline must have 0 direct dependencies");
        assert_eq!(
            transitive, 0,
            "python-baseline must have 0 transitive dependencies"
        );
    } else {
        assert!(
            direct > 0 && transitive >= direct,
            "{ctx} Rust candidate must report positive direct ({direct}) and transitive ({transitive}) dependency counts"
        );
    }
    require_non_empty_str(footprint, "wrapper_and_canonicalizer_notes", &ctx);
}

fn verify_candidate_maintenance(cand_id: &str, entry: &Value) {
    let ctx = format!("candidates.{cand_id}.maintenance_trial");
    let trial = entry
        .get("maintenance_trial")
        .unwrap_or_else(|| panic!("{ctx} must be present"));
    require_non_empty_str(trial, "task_description", &ctx);
    assert_eq!(
        trial.get("measurement_kind").and_then(Value::as_str),
        Some("automated_patch_and_test_turnaround"),
        "{ctx}.measurement_kind must label automated patch/test turnaround explicitly"
    );
    assert_eq!(
        trial.get("human_authoring_time").and_then(Value::as_str),
        Some("unavailable"),
        "{ctx}.human_authoring_time must explicitly mark human authoring time as unavailable"
    );
    require_positive_f64(trial, "elapsed_seconds", &ctx);
    let changed = trial
        .get("changed_files")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("{ctx}.changed_files must be an array"));
    assert!(
        !changed.is_empty(),
        "{ctx}.changed_files must record at least one modified file"
    );
    for (idx, item) in changed.iter().enumerate() {
        let rel = item
            .as_str()
            .unwrap_or_else(|| panic!("{ctx}.changed_files[{idx}] must be a string"));
        assert!(
            !rel.starts_with('/'),
            "{ctx}.changed_files[{idx}] must be relative, got {rel}"
        );
    }
    assert_eq!(
        trial.get("tests_passed").and_then(Value::as_bool),
        Some(true),
        "{ctx}.tests_passed must be true"
    );
    assert_eq!(
        trial.get("isolated_copy_only").and_then(Value::as_bool),
        Some(true),
        "{ctx}.isolated_copy_only must be true"
    );
}

#[test]
fn operational_results_match_all_five_fixture_digests_and_host_environment() {
    let (_raw, doc) = load_operational_json();

    assert_eq!(
        doc.get("schema").and_then(Value::as_str),
        Some("axio.m0.2.operational_results/1"),
        "operational.json schema must be axio.m0.2.operational_results/1"
    );

    let root = Path::new(".");
    verify_sha256_map(
        root,
        doc.get("fixture_digests")
            .expect("fixture_digests must be present"),
        &REQUIRED_FIXTURES,
        "fixture_digests",
    );

    let host = doc
        .get("environments")
        .and_then(|env| env.get("host"))
        .expect("environments.host must be present");
    for field in [
        "os",
        "arch",
        "rustc_version",
        "cargo_version",
        "python_version",
        "network_during_eval",
    ] {
        require_non_empty_str(host, field, "environments.host");
    }
    let lockfiles = host
        .get("lockfile_digests")
        .and_then(Value::as_object)
        .expect("environments.host.lockfile_digests must be a JSON object");
    assert_eq!(
        lockfiles.len(),
        REQUIRED_LOCKFILES.len(),
        "environments.host.lockfile_digests must contain {} entries",
        REQUIRED_LOCKFILES.len()
    );
    for rel in REQUIRED_LOCKFILES {
        let recorded = lockfiles
            .get(rel)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("environments.host.lockfile_digests missing {rel}"));
        assert!(
            recorded.len() == 64 && recorded.bytes().all(|b| b.is_ascii_hexdigit()),
            "environments.host.lockfile_digests[{rel}] must be a 64-hex SHA-256 digest"
        );
    }
    // Frozen M0.2 candidate/harness lockfiles must remain byte-identical on disk.
    // Root Cargo.lock is the live workspace lockfile and evolves in M1+ milestones.
    for rel in FROZEN_M0_LOCKFILES {
        let recorded = lockfiles
            .get(rel)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("environments.host.lockfile_digests missing {rel}"));
        let bytes =
            fs::read(root.join(rel)).unwrap_or_else(|err| panic!("failed to read {rel}: {err}"));
        let actual = hex::encode(Sha256::digest(&bytes));
        assert_eq!(
            recorded, actual,
            "environments.host.lockfile_digests digest mismatch for frozen {rel}"
        );
    }
}

#[test]
fn operational_results_record_linux_docker_portability_and_caveats() {
    let (_raw, doc) = load_operational_json();
    let docker = doc
        .get("environments")
        .and_then(|env| env.get("linux_docker"))
        .expect("environments.linux_docker must be present");

    assert_eq!(
        docker.get("network_during_eval").and_then(Value::as_str),
        Some("none"),
        "environments.linux_docker.network_during_eval must be \"none\""
    );

    let caveat = require_non_empty_str(
        docker,
        "cross_architecture_caveat",
        "environments.linux_docker",
    )
    .to_ascii_lowercase();
    assert!(
        caveat.contains("cross-environment") && caveat.contains("cross-architecture"),
        "cross_architecture_caveat must distinguish cross-environment from cross-architecture portability"
    );

    let status = require_non_empty_str(docker, "status", "environments.linux_docker");
    match status {
        "passed" => {
            for field in [
                "guest_os",
                "guest_arch",
                "image_ref",
                "rustc_version",
                "cargo_version",
                "python_version",
            ] {
                require_non_empty_str(docker, field, "environments.linux_docker");
            }
            let digest = require_non_empty_str(docker, "image_digest", "environments.linux_docker");
            assert!(
                digest.starts_with("sha256:") && digest.len() == 71,
                "environments.linux_docker.image_digest must be a pinned sha256 digest, got {digest}"
            );
            assert_eq!(
                docker
                    .get("cross_env_digest_parity")
                    .and_then(Value::as_bool),
                Some(true),
                "environments.linux_docker.cross_env_digest_parity must be true when status is passed"
            );
            let digests = docker
                .get("candidate_digests")
                .and_then(Value::as_object)
                .expect("environments.linux_docker.candidate_digests must be an object");
            for cand in REQUIRED_CANDIDATES {
                let entry = digests
                    .get(cand)
                    .unwrap_or_else(|| panic!("candidate_digests missing {cand}"));
                let host_sha = require_non_empty_str(
                    entry,
                    "host_sha256",
                    &format!("candidate_digests.{cand}"),
                );
                let linux_sha = require_non_empty_str(
                    entry,
                    "linux_sha256",
                    &format!("candidate_digests.{cand}"),
                );
                assert_eq!(
                    host_sha, linux_sha,
                    "host and Linux Docker canonical digests must match for {cand}"
                );
            }
        }
        "unavailable" => {
            require_non_empty_str(docker, "unavailable_reason", "environments.linux_docker");
        }
        other => panic!(
            "environments.linux_docker.status must be \"passed\" or \"unavailable\", got {other:?}"
        ),
    }
}

#[test]
fn operational_results_cover_all_three_candidates_phases_bounds_footprint_and_maintenance() {
    let (_raw, doc) = load_operational_json();
    let candidates = doc
        .get("candidates")
        .and_then(Value::as_object)
        .expect("candidates must be a JSON object");
    assert_eq!(
        candidates.len(),
        REQUIRED_CANDIDATES.len(),
        "candidates must contain exactly the three M0.2 candidates"
    );
    for cand in REQUIRED_CANDIDATES {
        let entry = candidates
            .get(cand)
            .unwrap_or_else(|| panic!("missing candidate entry {cand}"));
        verify_candidate_entry(cand, entry);
    }
}

#[test]
fn operational_results_contain_no_machine_local_absolute_paths() {
    let (raw, doc) = load_operational_json();
    let forbidden = ["/Users/", "/home/", "/var/folders/", "C:\\Users\\"];
    for marker in forbidden {
        assert!(
            !raw.contains(marker),
            "raw {RESULTS_PATH} must not contain machine-local path marker {marker:?}"
        );
    }
    let mut witnesses = 0usize;
    harvest_strings(&doc, "$", &forbidden, &mut witnesses);
    assert!(
        witnesses > 0,
        "string path harvest must inspect at least one string witness"
    );
}
