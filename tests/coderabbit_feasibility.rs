//! Offline validation for the `CodeRabbit` counterfactual policy experiment
//! initial real-world sample, retained counterfactual receipts, finding
//! adjudication ledger, reproducible analysis script, and feasibility report.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly on unmet experiment verification invariants"
)]

use axio_core::{encode_canonical_jcs, sha256_hex, verify_receipt};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn collect_files_recursively(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("failed to read directory {}: {err}", dir.display()));
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_files_recursively(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn retained_sample_bundles_validate_against_v1_merge_input_schema() {
    let schema_raw = fs::read_to_string("contracts/v1/merge-input.schema.json")
        .expect("contracts/v1/merge-input.schema.json must exist");
    let schema_val: Value =
        serde_json::from_str(&schema_raw).expect("merge-input.schema.json must be valid JSON");
    let validator =
        jsonschema::validator_for(&schema_val).expect("merge-input schema must compile");

    let index_path = Path::new("experiments/coderabbit/sample/index.json");
    let index_raw = fs::read_to_string(index_path)
        .expect("experiments/coderabbit/sample/index.json must exist");
    let index: Value =
        serde_json::from_str(&index_raw).expect("sample/index.json must be valid JSON");

    let prs = index
        .get("pull_requests")
        .and_then(Value::as_array)
        .expect("sample/index.json must contain pull_requests array");
    assert!(
        prs.len() >= 10,
        "initial real-world sample must include at least 10 merged PRs, found {}",
        prs.len()
    );

    let bundles_dir = Path::new("experiments/coderabbit/sample/bundles");
    let mut bundle_files = Vec::new();
    collect_files_recursively(bundles_dir, &mut bundle_files);
    bundle_files.retain(|p| p.extension().and_then(|ext| ext.to_str()) == Some("json"));
    bundle_files.sort();
    assert!(
        !bundle_files.is_empty(),
        "experiments/coderabbit/sample/bundles must contain retained axio.merge.input/1 bundles"
    );

    for path in &bundle_files {
        let raw = fs::read_to_string(path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
        let val: Value = serde_json::from_str(&raw)
            .unwrap_or_else(|err| panic!("invalid JSON in {}: {err}", path.display()));
        assert!(
            validator.is_valid(&val),
            "bundle {} failed contracts/v1/merge-input.schema.json validation",
            path.display()
        );
    }
}

#[test]
fn retained_receipts_reproduce_byte_for_byte_offline() {
    let manifest_path = Path::new("experiments/coderabbit/receipts/manifest.json");
    let manifest_raw = fs::read_to_string(manifest_path)
        .expect("experiments/coderabbit/receipts/manifest.json must exist");
    let manifest: Value =
        serde_json::from_str(&manifest_raw).expect("receipts/manifest.json must be valid JSON");

    let entries = manifest
        .get("receipts")
        .and_then(Value::as_array)
        .expect("receipts/manifest.json must contain receipts array");
    assert!(
        !entries.is_empty(),
        "receipts/manifest.json must list retained receipts"
    );

    let mut seen_policies = BTreeSet::new();
    for entry in entries {
        let bundle_rel = entry
            .get("bundle_path")
            .and_then(Value::as_str)
            .expect("receipt entry must have bundle_path");
        let receipt_rel = entry
            .get("receipt_path")
            .and_then(Value::as_str)
            .expect("receipt entry must have receipt_path");
        let policy_key = entry
            .get("policy_key")
            .and_then(Value::as_str)
            .expect("receipt entry must have policy_key");
        let expected_sha = entry
            .get("receipt_sha256")
            .and_then(Value::as_str)
            .expect("receipt entry must have receipt_sha256");

        seen_policies.insert(policy_key.to_owned());

        let input_bytes = fs::read(bundle_rel)
            .unwrap_or_else(|err| panic!("failed to read bundle {bundle_rel}: {err}"));
        let receipt_bytes = fs::read(receipt_rel)
            .unwrap_or_else(|err| panic!("failed to read receipt {receipt_rel}: {err}"));

        let report = verify_receipt(&input_bytes, &receipt_bytes).unwrap_or_else(|err| {
            panic!("verify_receipt failed for {bundle_rel} -> {receipt_rel}: {err}")
        });
        assert!(
            report.verified,
            "receipt {receipt_rel} did not reproduce byte-for-byte from {bundle_rel}: {:?}",
            report.mismatch_reason
        );
        assert_eq!(
            report.actual_digest, expected_sha,
            "receipt sha256 mismatch in manifest for {receipt_rel}"
        );

        let parsed: Value = serde_json::from_slice(&receipt_bytes)
            .unwrap_or_else(|err| panic!("receipt {receipt_rel} is not valid JSON: {err}"));
        let canonical = encode_canonical_jcs(&parsed)
            .unwrap_or_else(|err| panic!("failed JCS encode for {receipt_rel}: {err}"));
        assert_eq!(
            sha256_hex(&canonical),
            expected_sha,
            "receipt {receipt_rel} is not canonical RFC 8785 JCS"
        );
    }

    for required_policy in ["p0", "p1", "p2_5m", "p2_10m", "p2_15m", "p2_30m"] {
        assert!(
            seen_policies.contains(required_policy),
            "retained receipts must cover policy {required_policy}"
        );
    }
}

#[test]
fn adjudication_ledger_validates_against_preregistered_schema() {
    let schema_raw = fs::read_to_string("experiments/coderabbit/adjudication-schema.json")
        .expect("experiments/coderabbit/adjudication-schema.json must exist");
    let schema_val: Value =
        serde_json::from_str(&schema_raw).expect("adjudication-schema.json must be valid JSON");
    let validator =
        jsonschema::validator_for(&schema_val).expect("adjudication schema must compile");

    let ledger_raw = fs::read_to_string("experiments/coderabbit/adjudication.json")
        .expect("experiments/coderabbit/adjudication.json must exist");
    let ledger: Value =
        serde_json::from_str(&ledger_raw).expect("adjudication.json must be valid JSON");

    assert!(
        validator.is_valid(&ledger),
        "experiments/coderabbit/adjudication.json failed schema validation"
    );

    let entries = ledger
        .get("entries")
        .and_then(Value::as_array)
        .expect("adjudication.json must contain entries array");
    assert!(
        !entries.is_empty(),
        "adjudication.json must contain adjudicated CodeRabbit findings from the sample"
    );
}

#[test]
fn analyze_script_reproduces_feasibility_metrics_deterministically() {
    let output = Command::new("python3")
        .args(["experiments/coderabbit/analyze.py", "--check"])
        .output()
        .expect("failed to execute python3 experiments/coderabbit/analyze.py --check");

    assert!(
        output.status.success(),
        "analyze.py --check failed (exit {:?}):\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let metrics_raw = fs::read_to_string("experiments/coderabbit/feasibility-metrics.json")
        .expect("experiments/coderabbit/feasibility-metrics.json must exist");
    let metrics: Value =
        serde_json::from_str(&metrics_raw).expect("feasibility-metrics.json must be valid JSON");

    for key in [
        "sample_summary",
        "metrics",
        "strata",
        "missing_and_censored",
        "epistemic_labels",
    ] {
        assert!(
            metrics.get(key).is_some(),
            "feasibility-metrics.json must contain top-level key {key:?}"
        );
    }
}

#[test]
fn feasibility_metrics_decompose_pre_and_post_termination_waiting() {
    let metrics_raw = fs::read_to_string("experiments/coderabbit/feasibility-metrics.json")
        .expect("experiments/coderabbit/feasibility-metrics.json must exist");
    let metrics: Value =
        serde_json::from_str(&metrics_raw).expect("feasibility-metrics.json must be valid JSON");

    let m02 = &metrics["metrics"]["m02_candidate_incremental_wall_clock_wait"];
    assert_eq!(
        m02["uncensored_completed_candidates"]["p0"]["sum_s"].as_i64(),
        Some(3329),
        "modeled strict-wait counterfactual total must remain 3,329 s"
    );
    assert_eq!(
        m02["p0_right_censored_lower_bounds"]["distribution"]["sum_s"].as_i64(),
        Some(1186),
        "right-censored lower bound must remain 1,186 s"
    );

    let pre = m02
        .get("observed_pre_termination_wait")
        .expect("m02 must report observed_pre_termination_wait");
    assert_eq!(
        pre["distribution"]["count"].as_i64(),
        Some(7),
        "observed_pre_termination_wait must cover n=7 uncensored candidates"
    );
    assert_eq!(
        pre["distribution"]["sum_s"].as_i64(),
        Some(2531),
        "observed_pre_termination_wait sum_s must equal 2,531 s"
    );

    let post = m02
        .get("hypothetical_post_termination_wait")
        .expect("m02 must report hypothetical_post_termination_wait");
    assert_eq!(
        post["distribution"]["sum_s"].as_i64(),
        Some(798),
        "hypothetical_post_termination_wait sum_s must equal 798 s"
    );
    let post_by_pr = post
        .get("nonzero_by_pull_request")
        .and_then(Value::as_object)
        .expect("hypothetical_post_termination_wait must include nonzero_by_pull_request");
    assert_eq!(
        post_by_pr
            .get("flyingrobots/axio#17")
            .and_then(Value::as_i64),
        Some(298),
        "axio#17 hypothetical post-termination wait must be 298 s"
    );
    assert_eq!(
        post_by_pr
            .get("flyingrobots/taskalisk#431")
            .and_then(Value::as_i64),
        Some(27),
        "taskalisk#431 hypothetical post-termination wait must be 27 s"
    );
    assert_eq!(
        post_by_pr
            .get("flyingrobots/taskalisk#525")
            .and_then(Value::as_i64),
        Some(473),
        "taskalisk#525 hypothetical post-termination wait must be 473 s"
    );
    assert_eq!(
        post_by_pr.len(),
        3,
        "only axio#17, taskalisk#431, and taskalisk#525 have nonzero post-termination wait"
    );

    let blocking = m02
        .get("actual_evidenced_blocking")
        .expect("m02 must report actual_evidenced_blocking");
    assert_eq!(
        blocking["github_ruleset_coderabbit_required_prs"].as_i64(),
        Some(0),
        "0/12 PRs required CodeRabbit in GitHub rulesets"
    );
    assert_eq!(
        blocking["ruleset_enforced_blocking_s"].as_i64(),
        Some(0),
        "actual GitHub ruleset-enforced blocking must be 0 s"
    );
    assert_eq!(
        blocking["operational_pre_termination_wait_s"].as_i64(),
        Some(2531),
        "operational pre-termination wait must equal 2,531 s"
    );

    let indeterminate = m02
        .get("indeterminate_intervals")
        .expect("m02 must report indeterminate_intervals");
    assert_eq!(
        indeterminate["unobserved_or_fully_censored_prs_count"].as_i64(),
        Some(5),
        "indeterminate intervals must report 5 unobserved/fully-censored PRs"
    );
}

fn assert_markdown_local_links_resolve(doc_path: &Path) -> BTreeSet<String> {
    let content = fs::read_to_string(doc_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", doc_path.display()));
    let doc_dir = doc_path
        .parent()
        .expect("markdown document must have parent directory");
    let mut checked_links = BTreeSet::new();
    let mut rest = content.as_str();
    while let Some((_, after_open)) = rest.split_once("](") {
        let Some((raw_target, after_close)) = after_open.split_once(')') else {
            break;
        };
        let target = raw_target.trim();
        rest = after_close;
        if target.is_empty()
            || target.starts_with('#')
            || target.starts_with("http://")
            || target.starts_with("https://")
            || target.starts_with("mailto:")
        {
            continue;
        }
        let path_part = target.split('#').next().unwrap_or(target);
        if path_part.is_empty() {
            continue;
        }
        let resolved = doc_dir.join(path_part);
        assert!(
            resolved.exists(),
            "broken local link in {}: {target} (resolved to {})",
            doc_path.display(),
            resolved.display()
        );
        checked_links.insert(path_part.to_owned());
    }
    checked_links
}

#[test]
fn feasibility_report_links_resolve_and_experiment_tree_has_no_machine_paths() {
    let report_path = Path::new("experiments/coderabbit/FEASIBILITY_REPORT.md");
    let report = fs::read_to_string(report_path)
        .expect("experiments/coderabbit/FEASIBILITY_REPORT.md must exist");

    for required in [
        "observed_fact",
        "derived_measurement",
        "counterfactual_outcome",
        "assumption",
        "unresolved_uncertainty",
        "feasibility-metrics.json",
        "adjudication.json",
        "prospective",
        "AMENDMENT-01.md",
        "2,531",
        "798",
        "p0-ruleset-historical",
        "p0-workflow-operational",
        "p0-strict-completion",
        "Footprint",
    ] {
        assert!(
            report.contains(required),
            "FEASIBILITY_REPORT.md must include {required:?}"
        );
    }

    let checked_links = assert_markdown_local_links_resolve(report_path);
    assert!(
        !checked_links.is_empty(),
        "FEASIBILITY_REPORT.md must link to local experiment artifacts"
    );

    let amendment_path = Path::new("experiments/coderabbit/AMENDMENT-01.md");
    let amendment = fs::read_to_string(amendment_path)
        .expect("experiments/coderabbit/AMENDMENT-01.md must exist");
    for required in [
        "p0-ruleset-historical",
        "p0-workflow-operational",
        "p0-strict-completion",
        "p1-advisory",
        "p2-bounded-5m",
        "p2-bounded-10m",
        "p2-bounded-15m",
        "p2-bounded-30m",
        "2,531",
        "798",
        "Footprint",
        "10-minute",
        "15-minute",
        "blinded",
    ] {
        assert!(
            amendment.contains(required),
            "AMENDMENT-01.md must include {required:?}"
        );
    }
    let amendment_links = assert_markdown_local_links_resolve(amendment_path);
    assert!(
        !amendment_links.is_empty(),
        "AMENDMENT-01.md must link to local experiment artifacts"
    );

    let protocol = fs::read_to_string("experiments/coderabbit/PROTOCOL.md")
        .expect("experiments/coderabbit/PROTOCOL.md must exist");
    assert!(
        protocol.contains("AMENDMENT-01.md"),
        "PROTOCOL.md must link to AMENDMENT-01.md while preserving the original preregistration"
    );

    let mut files = Vec::new();
    collect_files_recursively(Path::new("experiments/coderabbit"), &mut files);
    for file in files {
        let content = fs::read_to_string(&file)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", file.display()));
        for forbidden in ["/Users/", "/home/", "C:\\", "/opt/homebrew", "/var/folders"] {
            assert!(
                !content.contains(forbidden),
                "machine-local path {forbidden:?} found in {}",
                file.display()
            );
        }
    }
}
