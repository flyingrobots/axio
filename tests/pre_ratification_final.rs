//! Pre-ratification final regression tests for `flyingrobots/axio#63`:
//!
//! - Decision 5: Exact owner reproduction (`axio-newer-incomplete-attempt`) in both
//!   `axio-core` (Rust) and `contracts/v1/validate_independent.py` (Python), plus all
//!   7 matrix cases for both merge and release evaluators.
//! - Decision 3: Uniform strict JSON decoding (duplicate keys at top-level and nested
//!   maps, floats, and IEEE-754 unsafe integers) across all 7 v1 CLI entry points.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "regression test code fails loudly and exercises full conformance matrices"
)]

mod common;

use axio_core::{
    EvaluationOutcome, InputError, ObligationState, ReleaseEvaluationOutcome, evaluate,
    evaluate_release, parse_and_validate_input, parse_and_validate_release_input,
    parse_strict_json_value, sha256_hex,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tempfile::TempDir;

fn axio_bin() -> &'static str {
    env!("CARGO_BIN_EXE_axio")
}

fn run_axio(args: &[&str]) -> Output {
    Command::new(axio_bin())
        .args(args)
        .output()
        .expect("failed to invoke axio binary")
}

fn write_raw(dir: &TempDir, name: &str, content: &str) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, content.as_bytes()).expect("write raw fixture");
    path
}

fn write_json(dir: &TempDir, name: &str, value: &Value) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(
        &path,
        serde_json::to_vec_pretty(value).expect("serialize fixture"),
    )
    .expect("write json fixture");
    path
}

fn load_json(path: &str) -> Value {
    let raw = fs::read_to_string(path).expect("fixture JSON must be readable");
    serde_json::from_str(&raw).expect("fixture must be valid JSON")
}

/// Exact owner reproduction bundle (`axio-newer-incomplete-attempt`):
/// attempt 2 `pass` (`complete`, tick 95) + attempt 3 `failure` (`incomplete`, tick 99)
/// from same trusted producer, same subject, same freshness window.
fn owner_repro_merge_bundle() -> Value {
    json!({
        "schema": "axio.merge.input/1",
        "subject": {
            "id": "S-pos-1",
            "repository": "flyingrobots/taskalisk",
            "pull_request": 7,
            "target": "main",
            "base": "B2",
            "head": "H2",
            "integration": "I2"
        },
        "context": {
            "evaluation_tick": 100,
            "window_start_tick": 80,
            "window_end_tick": 100,
            "trusted_producers": {
                "ci": ["runner"],
                "review": ["reviewer"]
            },
            "trusted_grant_issuers": ["owner"]
        },
        "policy": {
            "id": "standard",
            "semantics": "axio.merge.eval/1",
            "required": ["ci", "review"],
            "dependencies": {},
            "exception_allowed": false,
            "nonwaivable": ["ci"]
        },
        "observations": [
            {
                "identity": "c2",
                "obligation": "ci",
                "producer": "runner",
                "repository": "flyingrobots/taskalisk",
                "pull_request": 7,
                "target": "main",
                "base": "B2",
                "head": "H2",
                "integration": "I2",
                "attempt": 2,
                "tick": 95,
                "collection": "complete",
                "outcome": "pass"
            },
            {
                "identity": "r2",
                "obligation": "review",
                "producer": "reviewer",
                "repository": "flyingrobots/taskalisk",
                "pull_request": 7,
                "target": "main",
                "base": "B2",
                "head": "H2",
                "integration": "I2",
                "attempt": 1,
                "tick": 98,
                "collection": "complete",
                "outcome": "approved"
            },
            {
                "identity": "c3",
                "obligation": "ci",
                "producer": "runner",
                "repository": "flyingrobots/taskalisk",
                "pull_request": 7,
                "target": "main",
                "base": "B2",
                "head": "H2",
                "integration": "I2",
                "attempt": 3,
                "tick": 99,
                "collection": "incomplete",
                "outcome": "failure"
            }
        ],
        "grant": null
    })
}

fn eval_merge_bundle(doc: &Value) -> axio_core::MergeReceipt {
    let bytes = serde_json::to_vec(doc).expect("serialize merge bundle");
    let input = parse_and_validate_input(&bytes).expect("parse merge bundle");
    match evaluate(&input) {
        EvaluationOutcome::Receipt(receipt) => receipt,
        EvaluationOutcome::Error(err) => {
            panic!(
                "expected MergeReceipt, got EvaluationError: {} ({})",
                err.error_category, err.reason
            )
        }
    }
}

fn eval_release_bundle(doc: &Value) -> axio_core::ReleaseReceipt {
    let bytes = serde_json::to_vec(doc).expect("serialize release bundle");
    let input = parse_and_validate_release_input(&bytes).expect("parse release bundle");
    match evaluate_release(&input) {
        ReleaseEvaluationOutcome::Receipt(receipt) => *receipt,
        ReleaseEvaluationOutcome::Error(err) => {
            panic!(
                "expected ReleaseReceipt, got EvaluationError: {} ({})",
                err.error_category, err.reason
            )
        }
    }
}

fn base_release_bundle() -> Value {
    load_json("examples/release-acceptance/release-input.json")
}

// ---------------------------------------------------------------------------
// Decision 5 — Exact owner reproduction (Rust + Python)
// ---------------------------------------------------------------------------

#[test]
fn decision_5_owner_repro_newer_incomplete_attempt_rust_and_python() {
    let doc = owner_repro_merge_bundle();

    // 1. Rust axio-core evaluator
    let receipt = eval_merge_bundle(&doc);
    let ci = receipt
        .obligations
        .iter()
        .find(|ob| ob.id == "ci")
        .expect("ci obligation");
    let review = receipt
        .obligations
        .iter()
        .find(|ob| ob.id == "review")
        .expect("review obligation");
    assert_eq!(
        ci.state,
        ObligationState::Unknown,
        "newer incomplete attempt must yield ci=unknown, not resurrect older pass"
    );
    assert_eq!(ci.reason, "evidence.missing");
    assert!(
        ci.evidence.is_empty(),
        "incomplete latest attempt must emit empty evidence"
    );
    assert_eq!(review.state, ObligationState::Met);
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);

    // 2. Python independent evaluator (`contracts/v1/validate_independent.py`)
    let tmp = TempDir::new().expect("tempdir");
    let bundle_path = write_json(&tmp, "repro.json", &doc);
    let py_out = Command::new("python3")
        .args([
            "-c",
            "import json, sys; sys.path.insert(0, 'contracts/v1'); \
             import validate_independent as vi; \
             reg = json.load(open('contracts/v1/obligation-registry.json')); \
             builtins = reg['evaluator_semantics']['axio.merge.eval/1']['builtin_obligations']; \
             bundle = json.load(open(sys.argv[1])); \
             rec = vi._evaluate_merge_input_independent(bundle, builtins); \
             print(json.dumps(rec))",
            bundle_path.to_str().unwrap(),
        ])
        .output()
        .expect("run Python independent evaluator");
    assert!(
        py_out.status.success(),
        "Python evaluator failed: {}",
        String::from_utf8_lossy(&py_out.stderr)
    );
    let py_receipt: Value =
        serde_json::from_slice(&py_out.stdout).expect("parse Python receipt JSON");
    let py_ci = py_receipt["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|ob| ob["id"] == "ci")
        .expect("python ci obligation");
    assert_eq!(
        py_ci["state"].as_str(),
        Some("unknown"),
        "Python evaluator must yield ci=unknown for newer incomplete attempt"
    );
    assert_eq!(py_ci["reason"].as_str(), Some("evidence.missing"));
    assert_eq!(py_ci["evidence"].as_array().unwrap().len(), 0);
    assert_eq!(py_receipt["ordinary_eligibility"].as_bool(), Some(false));
    assert_eq!(py_receipt["effective_eligibility"].as_bool(), Some(false));
}

// ---------------------------------------------------------------------------
// Decision 5 — All 7 matrix cases for Merge evaluator
// ---------------------------------------------------------------------------

#[test]
fn decision_5_merge_matrix_all_seven_cases() {
    let base = owner_repro_merge_bundle();

    // Case 1a: Newer incomplete attempt (failure) -> unknown, ineligible
    {
        let receipt = eval_merge_bundle(&base);
        let ci = receipt.obligations.iter().find(|o| o.id == "ci").unwrap();
        assert_eq!(ci.state, ObligationState::Unknown);
        assert_eq!(ci.reason, "evidence.missing");
        assert_eq!(ci.evidence, Vec::<String>::new());
        assert!(!receipt.ordinary_eligibility);
        assert!(!receipt.effective_eligibility);
    }

    // Case 1b: Newer incomplete attempt (pass) -> unknown, ineligible
    {
        let mut doc = base.clone();
        doc["observations"][2]["outcome"] = json!("pass");
        let receipt = eval_merge_bundle(&doc);
        let ci = receipt.obligations.iter().find(|o| o.id == "ci").unwrap();
        assert_eq!(ci.state, ObligationState::Unknown);
        assert_eq!(ci.reason, "evidence.missing");
        assert_eq!(ci.evidence, Vec::<String>::new());
        assert!(!receipt.ordinary_eligibility);
        assert!(!receipt.effective_eligibility);
    }

    // Case 2: Older incomplete attempt (attempt 1 incomplete + attempt 2 complete pass) -> met, eligible
    {
        let mut doc = base.clone();
        doc["observations"][2]["identity"] = json!("c1");
        doc["observations"][2]["attempt"] = json!(1);
        doc["observations"][2]["tick"] = json!(90);
        let receipt = eval_merge_bundle(&doc);
        let ci = receipt.obligations.iter().find(|o| o.id == "ci").unwrap();
        assert_eq!(ci.state, ObligationState::Met);
        assert_eq!(ci.reason, "evidence.satisfied");
        assert_eq!(ci.evidence, vec!["c2"]);
        assert!(receipt.ordinary_eligibility);
        assert!(receipt.effective_eligibility);
    }

    // Case 3: Equal-attempt partial collection (attempt 2 complete pass + attempt 2 incomplete) -> unknown, ineligible
    {
        let mut doc = base.clone();
        doc["observations"][2]["attempt"] = json!(2);
        let receipt = eval_merge_bundle(&doc);
        let ci = receipt.obligations.iter().find(|o| o.id == "ci").unwrap();
        assert_eq!(ci.state, ObligationState::Unknown);
        assert_eq!(ci.reason, "evidence.missing");
        assert_eq!(ci.evidence, Vec::<String>::new());
        assert!(!receipt.ordinary_eligibility);
        assert!(!receipt.effective_eligibility);
    }

    // Case 4: Newer unrecognized outcome (attempt 2 complete pass + attempt 3 complete "weird") -> unknown, ineligible
    {
        let mut doc = base.clone();
        doc["observations"][2]["collection"] = json!("complete");
        doc["observations"][2]["outcome"] = json!("weird");
        let receipt = eval_merge_bundle(&doc);
        let ci = receipt.obligations.iter().find(|o| o.id == "ci").unwrap();
        assert_eq!(ci.state, ObligationState::Unknown);
        assert_eq!(ci.reason, "evidence.missing");
        assert_eq!(ci.evidence, Vec::<String>::new());
        assert!(!receipt.ordinary_eligibility);
        assert!(!receipt.effective_eligibility);
    }

    // Case 5a: Delayed observation inside window [80, 100] supersedes (tick=80) -> unknown, ineligible
    {
        let mut doc = base.clone();
        doc["observations"][2]["tick"] = json!(80);
        let receipt = eval_merge_bundle(&doc);
        let ci = receipt.obligations.iter().find(|o| o.id == "ci").unwrap();
        assert_eq!(ci.state, ObligationState::Unknown);
        assert!(!receipt.effective_eligibility);
    }

    // Case 5b: Delayed observation outside window (tick=79 or tick=101) does NOT supersede -> met, eligible
    for stale_tick in [79_i64, 101_i64] {
        let mut doc = base.clone();
        doc["observations"][2]["tick"] = json!(stale_tick);
        let receipt = eval_merge_bundle(&doc);
        let ci = receipt.obligations.iter().find(|o| o.id == "ci").unwrap();
        assert_eq!(
            ci.state,
            ObligationState::Met,
            "out-of-window incomplete observation at tick {stale_tick} must not supersede"
        );
        assert!(receipt.effective_eligibility);
    }

    // Case 5c: Out-of-window complete pass does NOT satisfy
    {
        let mut doc = base.clone();
        doc["observations"].as_array_mut().unwrap().pop();
        doc["observations"][0]["tick"] = json!(79);
        let receipt = eval_merge_bundle(&doc);
        let ci = receipt.obligations.iter().find(|o| o.id == "ci").unwrap();
        assert_eq!(ci.state, ObligationState::Unknown);
        assert!(!receipt.effective_eligibility);
    }

    // Case 6: Mismatched subject (wrong head, integration, or base) does NOT supersede -> met, eligible
    for (field, wrong_val) in [
        ("head", "H-other"),
        ("integration", "I-other"),
        ("base", "B-other"),
    ] {
        let mut doc = base.clone();
        doc["observations"][2][field] = json!(wrong_val);
        let receipt = eval_merge_bundle(&doc);
        let ci = receipt.obligations.iter().find(|o| o.id == "ci").unwrap();
        assert_eq!(
            ci.state,
            ObligationState::Met,
            "mismatched subject field {field} must not supersede valid attempt 2"
        );
        assert!(receipt.effective_eligibility);
    }

    // Case 7: Untrusted producer does NOT supersede -> met, eligible
    {
        let mut doc = base;
        doc["observations"][2]["producer"] = json!("untrusted-ci-bot");
        let receipt = eval_merge_bundle(&doc);
        let ci = receipt.obligations.iter().find(|o| o.id == "ci").unwrap();
        assert_eq!(ci.state, ObligationState::Met);
        assert_eq!(ci.evidence, vec!["c2"]);
        assert!(receipt.effective_eligibility);
    }
}

// ---------------------------------------------------------------------------
// Decision 5 — All 7 matrix cases for Release evaluator
// ---------------------------------------------------------------------------

#[test]
fn decision_5_release_matrix_all_seven_cases() {
    let base = base_release_bundle();
    // Baseline release bundle is eligible; find the `security_scan` observation to clone for attempt tests.
    let baseline_receipt = eval_release_bundle(&base);
    assert!(baseline_receipt.effective_eligibility);

    let sec_obs = base["observations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["obligation"] == "security_scan")
        .expect("security_scan observation")
        .clone();
    let base_attempt = sec_obs["attempt"].as_i64().unwrap();
    let win_start = base["context"]["window_start_tick"].as_i64().unwrap();
    let win_end = base["context"]["window_end_tick"].as_i64().unwrap();

    let with_extra_obs = |extra: Value| -> Value {
        let mut doc = base.clone();
        doc["observations"].as_array_mut().unwrap().push(extra);
        doc
    };

    // Case 1a: Newer incomplete attempt (adverse outcome) -> unknown, ineligible
    {
        let mut extra = sec_obs.clone();
        extra["identity"] = json!("sec-newer-incomplete-fail");
        extra["attempt"] = json!(base_attempt + 1);
        extra["collection"] = json!("incomplete");
        extra["outcome"] = json!("failed");
        let receipt = eval_release_bundle(&with_extra_obs(extra));
        let sec = receipt
            .obligations
            .iter()
            .find(|o| o.id == "security_scan")
            .unwrap();
        assert_eq!(sec.state, ObligationState::Unknown);
        assert_eq!(sec.reason, "evidence.missing");
        assert_eq!(sec.evidence, Vec::<String>::new());
        assert!(!receipt.ordinary_eligibility);
        assert!(!receipt.effective_eligibility);
    }

    // Case 1b: Newer incomplete attempt (positive outcome) -> unknown, ineligible
    {
        let mut extra = sec_obs.clone();
        extra["identity"] = json!("sec-newer-incomplete-pass");
        extra["attempt"] = json!(base_attempt + 1);
        extra["collection"] = json!("incomplete");
        extra["outcome"] = json!("clean");
        let receipt = eval_release_bundle(&with_extra_obs(extra));
        let sec = receipt
            .obligations
            .iter()
            .find(|o| o.id == "security_scan")
            .unwrap();
        assert_eq!(sec.state, ObligationState::Unknown);
        assert_eq!(sec.reason, "evidence.missing");
        assert_eq!(sec.evidence, Vec::<String>::new());
        assert!(!receipt.effective_eligibility);
    }

    // Case 2: Older incomplete attempt -> met, eligible
    {
        let mut doc = base.clone();
        for o in doc["observations"].as_array_mut().unwrap().iter_mut() {
            if o["obligation"] == "security_scan" {
                o["attempt"] = json!(base_attempt + 1);
            }
        }
        let mut older = sec_obs.clone();
        older["identity"] = json!("sec-older-incomplete");
        older["attempt"] = json!(base_attempt);
        older["collection"] = json!("incomplete");
        older["outcome"] = json!("failed");
        doc["observations"].as_array_mut().unwrap().push(older);
        let receipt = eval_release_bundle(&doc);
        let sec = receipt
            .obligations
            .iter()
            .find(|o| o.id == "security_scan")
            .unwrap();
        assert_eq!(sec.state, ObligationState::Met);
        assert!(receipt.effective_eligibility);
    }

    // Case 3: Equal-attempt partial collection -> unknown, ineligible
    {
        let mut extra = sec_obs.clone();
        extra["identity"] = json!("sec-same-attempt-incomplete");
        extra["attempt"] = json!(base_attempt);
        extra["collection"] = json!("incomplete");
        extra["outcome"] = json!("clean");
        let receipt = eval_release_bundle(&with_extra_obs(extra));
        let sec = receipt
            .obligations
            .iter()
            .find(|o| o.id == "security_scan")
            .unwrap();
        assert_eq!(sec.state, ObligationState::Unknown);
        assert_eq!(sec.reason, "evidence.missing");
        assert_eq!(sec.evidence, Vec::<String>::new());
        assert!(!receipt.effective_eligibility);
    }

    // Case 4: Newer unrecognized outcome -> unknown, ineligible
    {
        let mut extra = sec_obs.clone();
        extra["identity"] = json!("sec-newer-unrecognized");
        extra["attempt"] = json!(base_attempt + 1);
        extra["collection"] = json!("complete");
        extra["outcome"] = json!("weird");
        let receipt = eval_release_bundle(&with_extra_obs(extra));
        let sec = receipt
            .obligations
            .iter()
            .find(|o| o.id == "security_scan")
            .unwrap();
        assert_eq!(sec.state, ObligationState::Unknown);
        assert_eq!(sec.reason, "evidence.missing");
        assert_eq!(sec.evidence, Vec::<String>::new());
        assert!(!receipt.effective_eligibility);
    }

    // Case 5: Delayed observation inside window supersedes; outside window does not supersede
    {
        let mut inside = sec_obs.clone();
        inside["identity"] = json!("sec-inside-window");
        inside["attempt"] = json!(base_attempt + 1);
        inside["tick"] = json!(win_start);
        inside["collection"] = json!("incomplete");
        inside["outcome"] = json!("failed");
        let receipt = eval_release_bundle(&with_extra_obs(inside));
        assert!(!receipt.effective_eligibility);

        for stale_tick in [win_start - 1, win_end + 1] {
            let mut outside = sec_obs.clone();
            outside["identity"] = json!("sec-outside-window");
            outside["attempt"] = json!(base_attempt + 1);
            outside["tick"] = json!(stale_tick);
            outside["collection"] = json!("incomplete");
            outside["outcome"] = json!("failed");
            let receipt = eval_release_bundle(&with_extra_obs(outside));
            let sec = receipt
                .obligations
                .iter()
                .find(|o| o.id == "security_scan")
                .unwrap();
            assert_eq!(sec.state, ObligationState::Met);
            assert!(receipt.effective_eligibility);
        }
    }

    // Case 6: Mismatched subject does NOT supersede
    for (field, wrong_val) in [
        ("source_commit", "0000000000000000000000000000000000000000"),
        ("version", "9.9.9-wrong"),
        (
            "artifact_manifest_digest",
            "0000000000000000000000000000000000000000000000000000000000000000",
        ),
    ] {
        let mut extra = sec_obs.clone();
        extra["identity"] = json!("sec-mismatched-subject");
        extra["attempt"] = json!(base_attempt + 1);
        extra["collection"] = json!("incomplete");
        extra["outcome"] = json!("failed");
        extra[field] = json!(wrong_val);
        let receipt = eval_release_bundle(&with_extra_obs(extra));
        let sec = receipt
            .obligations
            .iter()
            .find(|o| o.id == "security_scan")
            .unwrap();
        assert_eq!(
            sec.state,
            ObligationState::Met,
            "mismatched release subject field {field} must not supersede"
        );
        assert!(receipt.effective_eligibility);
    }

    // Case 7: Untrusted producer does NOT supersede
    {
        let mut extra = sec_obs;
        extra["identity"] = json!("sec-untrusted-producer");
        extra["attempt"] = json!(base_attempt + 1);
        extra["collection"] = json!("incomplete");
        extra["outcome"] = json!("failed");
        extra["producer"] = json!("untrusted-scanner");
        let receipt = eval_release_bundle(&with_extra_obs(extra));
        let sec = receipt
            .obligations
            .iter()
            .find(|o| o.id == "security_scan")
            .unwrap();
        assert_eq!(sec.state, ObligationState::Met);
        assert!(receipt.effective_eligibility);
    }
}

// ---------------------------------------------------------------------------
// Decision 3 — Uniform strict JSON decoding across ALL 7 CLI entry points
// ---------------------------------------------------------------------------

fn assert_eval_error_exit_2(args: &[&str], expected_reason: &str, label: &str) {
    let out = run_axio(args);
    assert_eq!(
        out.status.code(),
        Some(2),
        "{label}: expected exit 2, got {:?}\nstdout={}\nstderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stdout.is_empty(),
        "{label}: stdout must be empty on exit 2"
    );
    let err_json: Value = serde_json::from_slice(&out.stderr).unwrap_or_else(|e| {
        panic!(
            "{label}: stderr must be valid EvaluationError JSON ({e}): {}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    assert_eq!(
        err_json["result_kind"].as_str(),
        Some("evaluation_error"),
        "{label}: expected result_kind=evaluation_error"
    );
    assert_eq!(
        err_json["reason"].as_str(),
        Some(expected_reason),
        "{label}: expected reason={expected_reason:?}, got {:?}",
        err_json["reason"]
    );
}

#[test]
fn decision_3_strict_json_decoding_enforced_across_all_seven_cli_entrypoints() {
    let tmp = TempDir::new().expect("tempdir");

    // Prepare valid baseline merge bundle + receipt
    let golden = load_json("contracts/v1/golden-vectors.json");
    let valid_merge_doc = golden["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == "merge-input-valid")
        .unwrap()["document"]
        .clone();
    let valid_merge_path = write_json(&tmp, "valid-merge.json", &valid_merge_doc);
    let valid_merge_receipt_path = tmp.path().join("valid-merge-receipt.json");
    let out = run_axio(&[
        "evaluate",
        "--bundle",
        valid_merge_path.to_str().unwrap(),
        "--out",
        valid_merge_receipt_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0));
    let valid_merge_receipt_str = fs::read_to_string(&valid_merge_receipt_path).unwrap();

    // Prepare valid baseline release bundle + receipt + auth + pub
    let valid_rel_path = "examples/release-acceptance/release-input.json";
    let valid_rel_str = fs::read_to_string(valid_rel_path).unwrap();
    let valid_rel_receipt_path = tmp.path().join("valid-rel-receipt.json");
    let out = run_axio(&[
        "evaluate-release",
        "--bundle",
        valid_rel_path,
        "--out",
        valid_rel_receipt_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0));
    let valid_rel_receipt_str = fs::read_to_string(&valid_rel_receipt_path).unwrap();
    let rel_digest = sha256_hex(valid_rel_receipt_str.as_bytes());
    let mut auth_doc = load_json("examples/release-acceptance/authorization.json");
    auth_doc["receipt_digest"] = json!(rel_digest);
    let valid_auth_str = serde_json::to_string(&auth_doc).unwrap();
    let valid_pub_str =
        fs::read_to_string("examples/release-acceptance/publication-published.json").unwrap();

    // 1. evaluate: duplicate top-level key, duplicate nested policy map key, float, unsafe int
    let valid_merge_str = serde_json::to_string(&valid_merge_doc).unwrap();
    let dup_top_merge = valid_merge_str.replacen(
        "\"schema\":\"axio.merge.input/1\"",
        "\"schema\":\"axio.merge.input/1\",\"schema\":\"axio.merge.input/1\"",
        1,
    );
    let dup_nested_merge = valid_merge_str.replacen(
        "\"dependencies\":{}",
        "\"dependencies\":{\"review\":[\"ci\"],\"review\":[\"ci\"]}",
        1,
    );
    let float_merge =
        valid_merge_str.replacen("\"evaluation_tick\":100", "\"evaluation_tick\":100.5", 1);
    let unsafe_int_merge = valid_merge_str.replacen(
        "\"evaluation_tick\":100",
        "\"evaluation_tick\":9007199254740992",
        1,
    );
    for (name, payload, expected_reason) in [
        ("eval-dup-top.json", &dup_top_merge, "input.duplicate_key"),
        (
            "eval-dup-nested.json",
            &dup_nested_merge,
            "input.duplicate_key",
        ),
        ("eval-float.json", &float_merge, "input.non_integer_float"),
        (
            "eval-unsafe-int.json",
            &unsafe_int_merge,
            "input.unsafe_integer",
        ),
    ] {
        let p = write_raw(&tmp, name, payload);
        assert_eval_error_exit_2(
            &["evaluate", "--bundle", p.to_str().unwrap()],
            expected_reason,
            name,
        );
    }

    // 2. verify: duplicate key on receipt + duplicate key on bundle
    let dup_receipt = valid_merge_receipt_str.replacen(
        "\"policy_id\":\"standard\"",
        "\"policy_id\":\"standard\",\"policy_id\":\"standard\"",
        1,
    );
    assert!(matches!(
        parse_strict_json_value(dup_receipt.as_bytes()),
        Err(InputError::DuplicateKey { ref key }) if key == "policy_id"
    ));
    let dup_receipt_path = write_raw(&tmp, "verify-dup-receipt.json", &dup_receipt);
    let dup_bundle_path = write_raw(&tmp, "verify-dup-bundle.json", &dup_top_merge);
    assert_eval_error_exit_2(
        &[
            "verify",
            "--bundle",
            valid_merge_path.to_str().unwrap(),
            "--receipt",
            dup_receipt_path.to_str().unwrap(),
        ],
        "receipt.invalid",
        "verify-dup-receipt",
    );
    assert_eval_error_exit_2(
        &[
            "verify",
            "--bundle",
            dup_bundle_path.to_str().unwrap(),
            "--receipt",
            valid_merge_receipt_path.to_str().unwrap(),
        ],
        "input.duplicate_key",
        "verify-dup-bundle",
    );

    // 3. explain: duplicate key, float (in exception validity_interval), unsafe int
    let exc_receipt_doc = golden["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == "exception-adjusted-receipt")
        .unwrap()["document"]
        .clone();
    let exc_receipt_str = serde_json::to_string(&exc_receipt_doc).unwrap();
    let explain_dup = valid_merge_receipt_str.replacen(
        "\"subject_id\":\"S-pos-1\"",
        "\"subject_id\":\"S-pos-1\",\"subject_id\":\"S-pos-1\"",
        1,
    );
    let explain_float = exc_receipt_str.replacen("\"first_tick\":90", "\"first_tick\":90.5", 1);
    let explain_unsafe =
        exc_receipt_str.replacen("\"first_tick\":90", "\"first_tick\":9007199254740992", 1);
    assert!(matches!(
        parse_strict_json_value(explain_dup.as_bytes()),
        Err(InputError::DuplicateKey { ref key }) if key == "subject_id"
    ));
    assert!(matches!(
        parse_strict_json_value(explain_float.as_bytes()),
        Err(InputError::NonIntegerFloat)
    ));
    assert!(matches!(
        parse_strict_json_value(explain_unsafe.as_bytes()),
        Err(InputError::UnsafeInteger { .. })
    ));
    for (name, payload) in [
        ("explain-dup.json", &explain_dup),
        ("explain-float.json", &explain_float),
        ("explain-unsafe.json", &explain_unsafe),
    ] {
        let p = write_raw(&tmp, name, payload);
        assert_eval_error_exit_2(
            &["explain", "--receipt", p.to_str().unwrap()],
            "receipt.invalid",
            name,
        );
    }

    // 4. diff-policy: duplicate top-level key, duplicate nested dependencies key, duplicate nested obligation_specs key, float, unsafe int
    let policy_dup_top = r#"{"id":"p1","id":"p1","semantics":"axio.merge.eval/1","required":["ci"],"dependencies":{},"exception_allowed":false,"nonwaivable":["ci"]}"#;
    let policy_dup_deps = r#"{"id":"p1","semantics":"axio.merge.eval/1","required":["ci","review"],"dependencies":{"review":["ci"],"review":["ci"]},"exception_allowed":false,"nonwaivable":["ci"]}"#;
    let policy_dup_specs = r#"{"id":"p1","semantics":"axio.merge.eval/1","required":["ci"],"dependencies":{},"exception_allowed":false,"nonwaivable":["ci"],"obligation_specs":{"custom":{"positive_outcomes":["ok"],"adverse_outcomes":["bad"]},"custom":{"positive_outcomes":["ok"],"adverse_outcomes":["bad"]}}}"#;
    let policy_float = r#"{"id":"p1","semantics":"axio.merge.eval/1","required":["ci"],"dependencies":{},"exception_allowed":1.5,"nonwaivable":["ci"]}"#;
    let policy_unsafe_int = r#"{"id":"p1","semantics":"axio.merge.eval/1","required":["ci"],"dependencies":{},"exception_allowed":9007199254740992,"nonwaivable":["ci"]}"#;
    for (name, payload, expected_reason) in [
        (
            "diff-policy-dup-top.json",
            policy_dup_top,
            "policy.duplicate_key",
        ),
        (
            "diff-policy-dup-deps.json",
            policy_dup_deps,
            "policy.duplicate_key",
        ),
        (
            "diff-policy-dup-specs.json",
            policy_dup_specs,
            "policy.duplicate_key",
        ),
        (
            "diff-policy-float.json",
            policy_float,
            "policy.non_integer_float",
        ),
        (
            "diff-policy-unsafe-int.json",
            policy_unsafe_int,
            "policy.unsafe_integer",
        ),
    ] {
        let p = write_raw(&tmp, name, payload);
        assert_eval_error_exit_2(
            &[
                "diff-policy",
                "--bundle",
                valid_merge_path.to_str().unwrap(),
                "--to-policy",
                p.to_str().unwrap(),
            ],
            expected_reason,
            name,
        );
    }

    // 5. evaluate-release: duplicate key, float, unsafe int
    let rel_dup = valid_rel_str.replacen(
        "\"schema\": \"axio.release.input/1\"",
        "\"schema\": \"axio.release.input/1\", \"schema\": \"axio.release.input/1\"",
        1,
    );
    let rel_float = valid_rel_str.replacen(
        "\"evaluation_tick\": 1000",
        "\"evaluation_tick\": 1000.5",
        1,
    );
    let rel_unsafe = valid_rel_str.replacen(
        "\"evaluation_tick\": 1000",
        "\"evaluation_tick\": 9007199254740992",
        1,
    );
    assert_ne!(rel_dup, valid_rel_str);
    assert_ne!(rel_float, valid_rel_str);
    assert_ne!(rel_unsafe, valid_rel_str);
    for (name, payload, expected_reason) in [
        ("eval-rel-dup.json", &rel_dup, "input.duplicate_key"),
        ("eval-rel-float.json", &rel_float, "input.non_integer_float"),
        ("eval-rel-unsafe.json", &rel_unsafe, "input.unsafe_integer"),
    ] {
        let p = write_raw(&tmp, name, payload);
        assert_eval_error_exit_2(
            &["evaluate-release", "--bundle", p.to_str().unwrap()],
            expected_reason,
            name,
        );
    }

    // 6. verify-release: duplicate key on release receipt & unsafe int (size_bytes) on release receipt
    let rel_rec_dup =
        valid_rel_receipt_str.replacen("\"policy_id\":", "\"policy_id\":\"dup\",\"policy_id\":", 1);
    assert_ne!(rel_rec_dup, valid_rel_receipt_str);
    let rel_rec_dup_path = write_raw(&tmp, "ver-rel-dup-rec.json", &rel_rec_dup);
    assert_eval_error_exit_2(
        &[
            "verify-release",
            "--bundle",
            valid_rel_path,
            "--receipt",
            rel_rec_dup_path.to_str().unwrap(),
            "--artifacts-dir",
            "examples/release-acceptance/artifacts",
        ],
        "input.duplicate_key",
        "verify-release-dup-receipt",
    );

    let size_marker = "\"size_bytes\":";
    let (before_size, after_size) = valid_rel_receipt_str
        .split_once(size_marker)
        .expect("release receipt must contain size_bytes");
    let rest_after_digits = after_size.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ');
    let rel_rec_unsafe_size =
        format!("{before_size}{size_marker}9007199254740992{rest_after_digits}");
    assert_ne!(rel_rec_unsafe_size, valid_rel_receipt_str);
    let rel_rec_unsafe_path = write_raw(&tmp, "ver-rel-unsafe-size.json", &rel_rec_unsafe_size);
    assert_eval_error_exit_2(
        &[
            "verify-release",
            "--bundle",
            valid_rel_path,
            "--receipt",
            rel_rec_unsafe_path.to_str().unwrap(),
            "--artifacts-dir",
            "examples/release-acceptance/artifacts",
        ],
        "input.unsafe_integer",
        "verify-release-unsafe-size-bytes",
    );

    // 7. reconcile-release: duplicate key on authorization & unsafe int on publication
    let auth_dup = valid_auth_str.replacen(
        "\"authorizer\":",
        "\"authorizer\":\"dup\",\"authorizer\":",
        1,
    );
    assert_ne!(auth_dup, valid_auth_str);
    let auth_dup_path = write_raw(&tmp, "rec-auth-dup.json", &auth_dup);
    assert_eval_error_exit_2(
        &[
            "reconcile-release",
            "--receipt",
            valid_rel_receipt_path.to_str().unwrap(),
            "--authorization",
            auth_dup_path.to_str().unwrap(),
        ],
        "input.duplicate_key",
        "reconcile-release-dup-auth",
    );

    let pub_unsafe = valid_pub_str.replacen(
        "\"observed_tick\": 1020",
        "\"observed_tick\": 9007199254740992",
        1,
    );
    assert_ne!(pub_unsafe, valid_pub_str);
    let pub_unsafe_path = write_raw(&tmp, "rec-pub-unsafe.json", &pub_unsafe);
    assert_eval_error_exit_2(
        &[
            "reconcile-release",
            "--receipt",
            valid_rel_receipt_path.to_str().unwrap(),
            "--publication",
            pub_unsafe_path.to_str().unwrap(),
        ],
        "input.unsafe_integer",
        "reconcile-release-unsafe-pub",
    );

    // 8. serde_json arbitrary_precision pseudo-map spoofing rejected (literal and \u-escaped)
    assert!(matches!(
        parse_strict_json_value(br#"{"$serde_json::private::Number":"100"}"#),
        Err(InputError::Validation { .. })
    ));
    assert!(matches!(
        parse_strict_json_value(br#"{"\u0024serde_json::private::Number":"100"}"#),
        Err(InputError::Validation { .. })
    ));
    let spoof_merge = valid_merge_str.replacen(
        "\"evaluation_tick\":100",
        "\"evaluation_tick\":{\"$serde_json::private::Number\":\"100\"}",
        1,
    );
    let spoof_path = write_raw(&tmp, "eval-spoof-serde-num.json", &spoof_merge);
    assert_eval_error_exit_2(
        &["evaluate", "--bundle", spoof_path.to_str().unwrap()],
        "input.validation_failed",
        "eval-spoof-serde-num",
    );
}

#[test]
fn adr_0001_decisions_3_5_7_9_amendments_present_and_consistent_status() {
    let adr = fs::read_to_string("docs/adr/0001-m0-3-minimum-contract.md")
        .expect("read docs/adr/0001-m0-3-minimum-contract.md");
    common::assert_valid_adr_ratification_status(&adr);
    for required in [
        "strict decoder responsibilities",
        "JSON Schema 2020-12 responsibilities",
        "parse_strict_json_value",
        "Supersession before completeness",
        "Semantic compatibility assessment",
        "MAX_ARTIFACTS",
        "8 KiB",
        "Offline identifier matching vs. authenticated production authorization",
        "intrinsically nonwaivable",
    ] {
        assert!(
            adr.contains(required),
            "ADR 0001 must contain amended clause {required:?}"
        );
    }
}

#[test]
fn adr_status_parser_accepts_both_valid_pairs_and_rejects_quoted_body_mismatches() {
    let valid_proposed = "---\ntitle: ADR 0001\nstatus: draft\n---\n\n# ADR 0001\n\n**Status:** `proposed — awaiting owner sign-off`\\\n**Date:** 2026-12-14\n\n## 1. Body\nPreviously `status: accepted` or **Status:** `accepted` was discussed.\n";
    assert_eq!(
        common::validate_adr_ratification_status(valid_proposed).unwrap(),
        ("draft", "proposed — awaiting owner sign-off")
    );

    let valid_accepted = "---\ntitle: ADR 0001\nstatus: accepted\n---\n\n# ADR 0001\n\n**Status:** `accepted`\\\n**Date:** 2026-12-14\n\n## 1. Body\nTransitioned from `status: draft` and **Status:** `proposed — awaiting owner sign-off`.\n";
    assert_eq!(
        common::validate_adr_ratification_status(valid_accepted).unwrap(),
        ("accepted", "accepted")
    );

    // Mismatch where frontmatter stays draft, header changes to accepted, and body quotes the old proposed string:
    let sneaky_mismatch = "---\ntitle: ADR 0001\nstatus: draft\n---\n\n# ADR 0001\n\n**Status:** `accepted`\\\n**Date:** 2026-12-14\n\n## 1. Body\nTransition note: formerly **Status:** `proposed — awaiting owner sign-off`.\n";
    assert!(common::validate_adr_ratification_status(sneaky_mismatch).is_err());

    let reverse_mismatch = "---\ntitle: ADR 0001\nstatus: accepted\n---\n\n# ADR 0001\n\n**Status:** `proposed — awaiting owner sign-off`\n\n## 1. Body\nNote: **Status:** `accepted`.\n";
    assert!(common::validate_adr_ratification_status(reverse_mismatch).is_err());
}
