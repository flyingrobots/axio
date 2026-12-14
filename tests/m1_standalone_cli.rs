//! Standalone M1 CLI subcommand tests and clean-environment quickstart verification.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use axio_core::{ERROR_SCHEMA, INPUT_SCHEMA, MAX_INPUT_BYTES, RECEIPT_SCHEMA};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn axio_clean(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_axio"));
    cmd.current_dir(dir).env_clear();
    cmd
}

fn validate_against_schema(schema_path: &str, instance: &Value) {
    let schema_bytes = fs::read(schema_path).unwrap();
    let schema: Value = serde_json::from_slice(&schema_bytes).unwrap();
    jsonschema::validator_for(&schema)
        .unwrap()
        .validate(instance)
        .unwrap();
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

fn sample_eligible_bundle() -> Value {
    json!({
        "schema": INPUT_SCHEMA,
        "subject": {
            "id": "S-cli-pos-1",
            "repository": "acme/widget",
            "pull_request": 42,
            "target": "main",
            "base": "B1",
            "head": "H1",
            "integration": "I1"
        },
        "context": {
            "evaluation_tick": 100,
            "window_start_tick": 80,
            "window_end_tick": 100,
            "trusted_producers": {
                "ci": ["github-actions"],
                "review": ["code-reviewer"]
            },
            "trusted_grant_issuers": ["release-owner"]
        },
        "policy": {
            "id": "ci-only",
            "semantics": "axio.merge.eval/1",
            "required": ["ci"],
            "dependencies": {},
            "exception_allowed": false,
            "nonwaivable": ["ci"]
        },
        "observations": [
            {
                "identity": "ci-run-1",
                "obligation": "ci",
                "producer": "github-actions",
                "repository": "acme/widget",
                "pull_request": 42,
                "target": "main",
                "base": "B1",
                "head": "H1",
                "integration": "I1",
                "attempt": 1,
                "tick": 95,
                "collection": "complete",
                "outcome": "success"
            }
        ],
        "grant": null
    })
}

fn sample_ineligible_bundle() -> Value {
    let mut bundle = sample_eligible_bundle();
    bundle["subject"]["id"] = json!("S-cli-neg-1");
    bundle["policy"] = json!({
        "id": "standard",
        "semantics": "axio.merge.eval/1",
        "required": ["ci", "review"],
        "dependencies": {},
        "exception_allowed": false,
        "nonwaivable": ["ci"]
    });
    bundle
}

fn sample_standard_policy() -> Value {
    json!({
        "id": "standard",
        "semantics": "axio.merge.eval/1",
        "required": ["ci", "review"],
        "dependencies": {},
        "exception_allowed": false,
        "nonwaivable": ["ci"]
    })
}

#[test]
fn evaluate_eligible_bundle_exits_0_and_writes_receipt_and_in_toto() {
    let tmp = TempDir::new().unwrap();
    let bundle_path = tmp.path().join("bundle.json");
    let receipt_path = tmp.path().join("receipt.json");
    let in_toto_path = tmp.path().join("statement.intoto.json");
    fs::write(
        &bundle_path,
        serde_json::to_vec_pretty(&sample_eligible_bundle()).unwrap(),
    )
    .unwrap();

    let output = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--out",
            receipt_path.to_str().unwrap(),
            "--in-toto",
            in_toto_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let receipt = parse_stdout_json(&output);
    assert_eq!(receipt["schema"], RECEIPT_SCHEMA);
    assert_eq!(receipt["ordinary_eligibility"], true);
    assert_eq!(receipt["effective_eligibility"], true);
    validate_against_schema("contracts/v1/receipt.schema.json", &receipt);

    let written_receipt: Value = serde_json::from_slice(&fs::read(&receipt_path).unwrap()).unwrap();
    assert_eq!(written_receipt, receipt);

    let stmt: Value = serde_json::from_slice(&fs::read(&in_toto_path).unwrap()).unwrap();
    validate_against_schema("contracts/v1/in-toto-decision.schema.json", &stmt);
    assert_eq!(stmt["predicate"]["decision"]["receipt"], receipt);

    let human = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--human",
        ])
        .output()
        .unwrap();
    assert_eq!(human.status.code(), Some(0), "{human:?}");
    let human_text = std::str::from_utf8(&human.stdout).unwrap();
    assert!(human_text.contains("S-cli-pos-1"), "{human_text}");
    assert!(human_text.contains("eligible"), "{human_text}");
}

#[test]
fn evaluate_ineligible_bundle_exits_1_and_emits_negative_receipt() {
    let tmp = TempDir::new().unwrap();
    let bundle_path = tmp.path().join("neg.json");
    let receipt_path = tmp.path().join("neg-receipt.json");
    fs::write(
        &bundle_path,
        serde_json::to_vec_pretty(&sample_ineligible_bundle()).unwrap(),
    )
    .unwrap();

    let output = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--out",
            receipt_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let receipt = parse_stdout_json(&output);
    assert_eq!(receipt["schema"], RECEIPT_SCHEMA);
    assert_eq!(receipt["ordinary_eligibility"], false);
    assert_eq!(receipt["effective_eligibility"], false);
    validate_against_schema("contracts/v1/receipt.schema.json", &receipt);
    assert!(receipt_path.exists());

    let human = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--human",
        ])
        .output()
        .unwrap();
    assert_eq!(human.status.code(), Some(1), "{human:?}");
    let human_text = std::str::from_utf8(&human.stdout).unwrap();
    assert!(human_text.contains("ineligible"), "{human_text}");
}

#[test]
fn evaluate_malformed_or_unsupported_bundle_exits_2() {
    let tmp = TempDir::new().unwrap();

    let bad_json = tmp.path().join("bad.json");
    fs::write(&bad_json, b"{not json").unwrap();
    let out = axio_clean(tmp.path())
        .args(["evaluate", "--bundle", bad_json.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = parse_stderr_json(&out);
    assert_eq!(err["schema"], ERROR_SCHEMA);
    validate_against_schema("contracts/v1/evaluation-error.schema.json", &err);

    let mut unsupported = sample_eligible_bundle();
    unsupported["schema"] = json!("axio.merge.input/99");
    let unsupported_path = tmp.path().join("unsupported.json");
    fs::write(&unsupported_path, serde_json::to_vec(&unsupported).unwrap()).unwrap();
    let out = axio_clean(tmp.path())
        .args(["evaluate", "--bundle", unsupported_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = parse_stderr_json(&out);
    assert_eq!(err["error_category"], "unsupported-schema");
    validate_against_schema("contracts/v1/evaluation-error.schema.json", &err);

    let mut cycle = sample_eligible_bundle();
    cycle["policy"]["dependencies"] = json!({"ci": ["review"], "review": ["ci"]});
    let cycle_path = tmp.path().join("cycle.json");
    fs::write(&cycle_path, serde_json::to_vec(&cycle).unwrap()).unwrap();
    let out = axio_clean(tmp.path())
        .args(["evaluate", "--bundle", cycle_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = parse_stderr_json(&out);
    assert_eq!(err["error_category"], "invalid-policy");
    validate_against_schema("contracts/v1/evaluation-error.schema.json", &err);
}

#[test]
fn evaluate_oversized_bundle_fails_closed_with_exit_2() {
    let tmp = TempDir::new().unwrap();
    let big_path = tmp.path().join("oversized.json");
    let payload = vec![b' '; MAX_INPUT_BYTES + 1];
    fs::write(&big_path, payload).unwrap();

    let out = axio_clean(tmp.path())
        .args(["evaluate", "--bundle", big_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = parse_stderr_json(&out);
    assert_eq!(err["error_category"], "resource-limit-exceeded");
    assert_eq!(err["reason"], "input.too_large");
    validate_against_schema("contracts/v1/evaluation-error.schema.json", &err);
}

#[test]
fn evaluate_invalid_usage_exits_3_and_io_failure_exits_4() {
    let tmp = TempDir::new().unwrap();

    let usage = axio_clean(tmp.path())
        .args(["evaluate", "--unknown-flag"])
        .output()
        .unwrap();
    assert_eq!(usage.status.code(), Some(3), "{usage:?}");
    let _ = parse_stderr_json(&usage);

    let missing = axio_clean(tmp.path())
        .args(["evaluate", "--bundle", "does-not-exist.json"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(4), "{missing:?}");
    let _ = parse_stderr_json(&missing);

    let bundle_path = tmp.path().join("bundle.json");
    fs::write(
        &bundle_path,
        serde_json::to_vec(&sample_eligible_bundle()).unwrap(),
    )
    .unwrap();
    let bad_out = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--out",
            tmp.path()
                .join("no-such-dir/receipt.json")
                .to_str()
                .unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(bad_out.status.code(), Some(4), "{bad_out:?}");
    let _ = parse_stderr_json(&bad_out);
}

#[test]
fn verify_reproduces_positive_and_negative_receipts_with_exit_0() {
    let tmp = TempDir::new().unwrap();
    let pos_bundle = tmp.path().join("pos.json");
    let pos_receipt = tmp.path().join("pos-receipt.json");
    let neg_bundle = tmp.path().join("neg.json");
    let neg_receipt = tmp.path().join("neg-receipt.json");
    fs::write(
        &pos_bundle,
        serde_json::to_vec(&sample_eligible_bundle()).unwrap(),
    )
    .unwrap();
    fs::write(
        &neg_bundle,
        serde_json::to_vec(&sample_ineligible_bundle()).unwrap(),
    )
    .unwrap();

    let eval_pos = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            pos_bundle.to_str().unwrap(),
            "--out",
            pos_receipt.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval_pos.status.code(), Some(0), "{eval_pos:?}");

    let eval_neg = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            neg_bundle.to_str().unwrap(),
            "--out",
            neg_receipt.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval_neg.status.code(), Some(1), "{eval_neg:?}");

    let verify_pos = axio_clean(tmp.path())
        .args([
            "verify",
            "--bundle",
            pos_bundle.to_str().unwrap(),
            "--receipt",
            pos_receipt.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(verify_pos.status.code(), Some(0), "{verify_pos:?}");
    assert_eq!(parse_stdout_json(&verify_pos)["verified"], true);

    let verify_neg = axio_clean(tmp.path())
        .args([
            "verify",
            "--bundle",
            neg_bundle.to_str().unwrap(),
            "--receipt",
            neg_receipt.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(verify_neg.status.code(), Some(0), "{verify_neg:?}");
    assert_eq!(parse_stdout_json(&verify_neg)["verified"], true);

    let verify_human = axio_clean(tmp.path())
        .args([
            "verify",
            "--bundle",
            neg_bundle.to_str().unwrap(),
            "--receipt",
            neg_receipt.to_str().unwrap(),
            "--human",
        ])
        .output()
        .unwrap();
    assert_eq!(verify_human.status.code(), Some(0), "{verify_human:?}");
    assert!(
        std::str::from_utf8(&verify_human.stdout)
            .unwrap()
            .contains("verified")
    );
}

#[test]
fn verify_refuses_mutated_receipt_and_redacted_or_incomplete_bundle_with_exit_1() {
    let tmp = TempDir::new().unwrap();
    let neg_bundle = tmp.path().join("neg.json");
    let neg_receipt = tmp.path().join("neg-receipt.json");
    fs::write(
        &neg_bundle,
        serde_json::to_vec(&sample_ineligible_bundle()).unwrap(),
    )
    .unwrap();

    let eval_neg = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            neg_bundle.to_str().unwrap(),
            "--out",
            neg_receipt.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval_neg.status.code(), Some(1), "{eval_neg:?}");

    // Mutate effective_eligibility in receipt from false to true.
    let raw_receipt = fs::read_to_string(&neg_receipt).unwrap();
    let tampered_path = tmp.path().join("tampered-receipt.json");
    fs::write(
        &tampered_path,
        raw_receipt.replace(
            "\"effective_eligibility\":false",
            "\"effective_eligibility\":true",
        ),
    )
    .unwrap();
    let verify_tampered = axio_clean(tmp.path())
        .args([
            "verify",
            "--bundle",
            neg_bundle.to_str().unwrap(),
            "--receipt",
            tampered_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        verify_tampered.status.code(),
        Some(1),
        "{verify_tampered:?}"
    );
    assert_eq!(parse_stdout_json(&verify_tampered)["verified"], false);

    // Redacted bundle refuses complete replay with exit 1.
    let mut redacted = sample_ineligible_bundle();
    redacted["redacted"] = json!(true);
    let redacted_path = tmp.path().join("redacted.json");
    fs::write(&redacted_path, serde_json::to_vec(&redacted).unwrap()).unwrap();
    let verify_redacted = axio_clean(tmp.path())
        .args([
            "verify",
            "--bundle",
            redacted_path.to_str().unwrap(),
            "--receipt",
            neg_receipt.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        verify_redacted.status.code(),
        Some(1),
        "{verify_redacted:?}"
    );
    assert_eq!(parse_stdout_json(&verify_redacted)["verified"], false);

    // Incomplete bundle (missing observations) refuses complete replay with exit 1.
    let mut incomplete = sample_ineligible_bundle();
    incomplete.as_object_mut().unwrap().remove("observations");
    let incomplete_path = tmp.path().join("incomplete.json");
    fs::write(&incomplete_path, serde_json::to_vec(&incomplete).unwrap()).unwrap();
    let verify_incomplete = axio_clean(tmp.path())
        .args([
            "verify",
            "--bundle",
            incomplete_path.to_str().unwrap(),
            "--receipt",
            neg_receipt.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        verify_incomplete.status.code(),
        Some(1),
        "{verify_incomplete:?}"
    );
    assert_eq!(parse_stdout_json(&verify_incomplete)["verified"], false);
}

#[test]
fn verify_error_usage_and_io_exit_codes() {
    let tmp = TempDir::new().unwrap();
    let bundle_path = tmp.path().join("bundle.json");
    let bad_receipt = tmp.path().join("bad-receipt.json");
    fs::write(
        &bundle_path,
        serde_json::to_vec(&sample_eligible_bundle()).unwrap(),
    )
    .unwrap();
    fs::write(&bad_receipt, b"{invalid").unwrap();

    let bad = axio_clean(tmp.path())
        .args([
            "verify",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--receipt",
            bad_receipt.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2), "{bad:?}");
    let _ = parse_stderr_json(&bad);

    let usage = axio_clean(tmp.path())
        .args(["verify", "--bundle", bundle_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(usage.status.code(), Some(3), "{usage:?}");
    let _ = parse_stderr_json(&usage);

    let missing = axio_clean(tmp.path())
        .args([
            "verify",
            "--bundle",
            "missing.json",
            "--receipt",
            bad_receipt.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(4), "{missing:?}");
    let _ = parse_stderr_json(&missing);
}

#[test]
fn explain_emits_structured_obligation_explanation_and_handles_errors() {
    let tmp = TempDir::new().unwrap();
    let bundle_path = tmp.path().join("bundle.json");
    let receipt_path = tmp.path().join("receipt.json");
    fs::write(
        &bundle_path,
        serde_json::to_vec(&sample_eligible_bundle()).unwrap(),
    )
    .unwrap();
    let eval = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--out",
            receipt_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval.status.code(), Some(0), "{eval:?}");

    let explain_json = axio_clean(tmp.path())
        .args(["explain", "--receipt", receipt_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(explain_json.status.code(), Some(0), "{explain_json:?}");
    let parsed = parse_stdout_json(&explain_json);
    assert_eq!(parsed["subject_id"], "S-cli-pos-1");
    assert_eq!(parsed["obligations"][0]["id"], "ci");
    assert_eq!(parsed["obligations"][0]["evidence"][0], "ci-run-1");

    let explain_human = axio_clean(tmp.path())
        .args([
            "explain",
            "--receipt",
            receipt_path.to_str().unwrap(),
            "--human",
        ])
        .output()
        .unwrap();
    assert_eq!(explain_human.status.code(), Some(0), "{explain_human:?}");
    let prose = std::str::from_utf8(&explain_human.stdout).unwrap();
    assert!(prose.contains("ci-run-1"), "{prose}");

    let bad_path = tmp.path().join("malformed.json");
    fs::write(&bad_path, b"{\"not\":\"a receipt\"}").unwrap();
    let bad = axio_clean(tmp.path())
        .args(["explain", "--receipt", bad_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2), "{bad:?}");
    let _ = parse_stderr_json(&bad);

    let usage = axio_clean(tmp.path()).args(["explain"]).output().unwrap();
    assert_eq!(usage.status.code(), Some(3), "{usage:?}");
    let _ = parse_stderr_json(&usage);

    let missing = axio_clean(tmp.path())
        .args(["explain", "--receipt", "missing-receipt.json"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(4), "{missing:?}");
    let _ = parse_stderr_json(&missing);
}

#[test]
fn diff_policy_single_bundle_and_batch_dir_preserve_original_receipt() {
    let tmp = TempDir::new().unwrap();
    let bundle_path = tmp.path().join("bundle.json");
    let receipt_path = tmp.path().join("receipt.json");
    let policy_path = tmp.path().join("policy-standard.json");
    fs::write(
        &bundle_path,
        serde_json::to_vec(&sample_eligible_bundle()).unwrap(),
    )
    .unwrap();
    fs::write(
        &policy_path,
        serde_json::to_vec(&sample_standard_policy()).unwrap(),
    )
    .unwrap();

    let eval = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--out",
            receipt_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(eval.status.code(), Some(0), "{eval:?}");
    let original_receipt_bytes = fs::read(&receipt_path).unwrap();

    let single = axio_clean(tmp.path())
        .args([
            "diff-policy",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--to-policy",
            policy_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(single.status.code(), Some(0), "{single:?}");
    let report = parse_stdout_json(&single);
    assert_eq!(report["from_policy_id"], "ci-only");
    assert_eq!(report["to_policy_id"], "standard");
    assert_eq!(report["effective_eligibility_changed"], true);
    assert_eq!(report["unestablished_obligations"], json!(["review"]));
    assert_eq!(fs::read(&receipt_path).unwrap(), original_receipt_bytes);

    let batch_dir = tmp.path().join("bundles");
    fs::create_dir_all(&batch_dir).unwrap();
    fs::write(
        batch_dir.join("01-pos.json"),
        serde_json::to_vec(&sample_eligible_bundle()).unwrap(),
    )
    .unwrap();
    fs::write(
        batch_dir.join("02-neg.json"),
        serde_json::to_vec(&sample_ineligible_bundle()).unwrap(),
    )
    .unwrap();

    let batch = axio_clean(tmp.path())
        .args([
            "diff-policy",
            "--batch",
            batch_dir.to_str().unwrap(),
            "--to-policy",
            policy_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(batch.status.code(), Some(0), "{batch:?}");
    let batch_report = parse_stdout_json(&batch);
    assert_eq!(batch_report["total_bundles"], 2);
    assert_eq!(batch_report["effective_changed_count"], 1);

    let batch_human = axio_clean(tmp.path())
        .args([
            "diff-policy",
            "--batch",
            batch_dir.to_str().unwrap(),
            "--to-policy",
            policy_path.to_str().unwrap(),
            "--human",
        ])
        .output()
        .unwrap();
    assert_eq!(batch_human.status.code(), Some(0), "{batch_human:?}");
    assert!(
        std::str::from_utf8(&batch_human.stdout)
            .unwrap()
            .contains("standard")
    );
}

#[test]
fn diff_policy_error_usage_and_io_exit_codes() {
    let tmp = TempDir::new().unwrap();
    let bundle_path = tmp.path().join("bundle.json");
    let policy_path = tmp.path().join("policy-standard.json");
    let batch_dir = tmp.path().join("bundles");
    fs::create_dir_all(&batch_dir).unwrap();
    fs::write(
        &bundle_path,
        serde_json::to_vec(&sample_eligible_bundle()).unwrap(),
    )
    .unwrap();
    fs::write(
        &policy_path,
        serde_json::to_vec(&sample_standard_policy()).unwrap(),
    )
    .unwrap();

    // Invalid policy exits 2.
    let bad_policy = tmp.path().join("bad-policy.json");
    fs::write(
        &bad_policy,
        serde_json::to_vec(&json!({
            "id": "bad",
            "semantics": "axio.merge.eval/99",
            "required": ["ci"],
            "dependencies": {},
            "exception_allowed": false,
            "nonwaivable": []
        }))
        .unwrap(),
    )
    .unwrap();
    let invalid = axio_clean(tmp.path())
        .args([
            "diff-policy",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--to-policy",
            bad_policy.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2), "{invalid:?}");
    let _ = parse_stderr_json(&invalid);

    // Usage conflict (both --bundle and --batch) exits 3.
    let usage = axio_clean(tmp.path())
        .args([
            "diff-policy",
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--batch",
            batch_dir.to_str().unwrap(),
            "--to-policy",
            policy_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(usage.status.code(), Some(3), "{usage:?}");
    let _ = parse_stderr_json(&usage);

    // Missing file exits 4.
    let missing = axio_clean(tmp.path())
        .args([
            "diff-policy",
            "--bundle",
            "no-bundle.json",
            "--to-policy",
            policy_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(4), "{missing:?}");
    let _ = parse_stderr_json(&missing);
}

#[test]
fn diff_policy_batch_exits_2_on_errored_baseline_bundle() {
    let tmp = TempDir::new().unwrap();
    let batch_dir = tmp.path().join("bundles");
    fs::create_dir_all(&batch_dir).unwrap();
    let policy_path = tmp.path().join("policy-standard.json");
    fs::write(
        &policy_path,
        serde_json::to_vec(&sample_standard_policy()).unwrap(),
    )
    .unwrap();

    fs::write(
        batch_dir.join("01-valid.json"),
        serde_json::to_vec(&sample_eligible_bundle()).unwrap(),
    )
    .unwrap();

    // Baseline bundle with a cyclic policy dependency produces EvaluationOutcome::Error
    // on `from_outcome` even though `to_outcome` under `policy-standard.json` is valid.
    let mut cyclic = sample_eligible_bundle();
    cyclic["policy"]["dependencies"] = json!({"ci": ["review"], "review": ["ci"]});
    fs::write(
        batch_dir.join("02-cyclic.json"),
        serde_json::to_vec(&cyclic).unwrap(),
    )
    .unwrap();

    let out = axio_clean(tmp.path())
        .args([
            "diff-policy",
            "--batch",
            batch_dir.to_str().unwrap(),
            "--to-policy",
            policy_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = parse_stderr_json(&out);
    assert_eq!(err["schema"], ERROR_SCHEMA);
    assert_eq!(err["error_category"], "invalid-policy");
    assert_eq!(err["reason"], "policy.dependency_cycle");
    validate_against_schema("contracts/v1/evaluation-error.schema.json", &err);
}

#[test]
fn clean_environment_quickstart_demo_runs_offline() {
    let example_dir = Path::new("examples/ci-for-ci-policy");
    assert!(
        example_dir.join("bundle.json").exists(),
        "examples/ci-for-ci-policy/bundle.json must exist"
    );
    assert!(
        example_dir.join("policy-standard.json").exists(),
        "examples/ci-for-ci-policy/policy-standard.json must exist"
    );
    let quickstart =
        fs::read_to_string("docs/quickstart.md").expect("docs/quickstart.md must exist");
    assert!(!quickstart.contains("/Users/"));
    assert!(!quickstart.contains("/home/"));

    let tmp = TempDir::new().unwrap();
    fs::copy(
        example_dir.join("bundle.json"),
        tmp.path().join("bundle.json"),
    )
    .unwrap();
    fs::copy(
        example_dir.join("policy-standard.json"),
        tmp.path().join("policy-standard.json"),
    )
    .unwrap();

    // 1. Evaluate retained bundle under ci-only policy.
    let eval = axio_clean(tmp.path())
        .args([
            "evaluate",
            "--bundle",
            "bundle.json",
            "--out",
            "receipt.json",
            "--in-toto",
            "decision.intoto.json",
        ])
        .output()
        .unwrap();
    assert_eq!(eval.status.code(), Some(0), "{eval:?}");
    let receipt = parse_stdout_json(&eval);
    assert_eq!(receipt["policy_id"], "ci-only");
    assert_eq!(receipt["effective_eligibility"], true);
    let receipt_bytes_before = fs::read(tmp.path().join("receipt.json")).unwrap();

    // 2. Verify receipt offline byte-for-byte.
    let verify = axio_clean(tmp.path())
        .args([
            "verify",
            "--bundle",
            "bundle.json",
            "--receipt",
            "receipt.json",
        ])
        .output()
        .unwrap();
    assert_eq!(verify.status.code(), Some(0), "{verify:?}");
    assert_eq!(parse_stdout_json(&verify)["verified"], true);

    // 3. Explain receipt in human-readable mode.
    let explain = axio_clean(tmp.path())
        .args(["explain", "--receipt", "receipt.json", "--human"])
        .output()
        .unwrap();
    assert_eq!(explain.status.code(), Some(0), "{explain:?}");
    assert!(
        std::str::from_utf8(&explain.stdout)
            .unwrap()
            .contains("ci-only")
    );

    // 4. Counterfactual policy diff without mutating original receipt.
    let diff = axio_clean(tmp.path())
        .args([
            "diff-policy",
            "--bundle",
            "bundle.json",
            "--to-policy",
            "policy-standard.json",
        ])
        .output()
        .unwrap();
    assert_eq!(diff.status.code(), Some(0), "{diff:?}");
    let diff_report = parse_stdout_json(&diff);
    assert_eq!(diff_report["from_policy_id"], "ci-only");
    assert_eq!(diff_report["to_policy_id"], "standard");
    assert_eq!(diff_report["effective_eligibility_changed"], true);
    assert_eq!(diff_report["unestablished_obligations"], json!(["review"]));
    assert_eq!(
        fs::read(tmp.path().join("receipt.json")).unwrap(),
        receipt_bytes_before
    );
}
