//! D2 Stage A — Standalone real-world demonstration on `flyingrobots/taskalisk` PRs.
#![forbid(unsafe_code)]

use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

const DEMO_DIR: &str = "examples/taskalisk-standalone-demo";
const PR_CASES: [(&str, u64); 2] = [("pr-538", 538), ("pr-539", 539)];

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|err| format!("failed to read {}: {err}", path.display()))
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|err| format!("failed to read {}: {err}", path.display()))
}

fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = read_bytes(path)?;
    serde_json::from_slice(&bytes)
        .map_err(|err| format!("failed to parse JSON {}: {err}", path.display()))
}

fn validate_schema(schema_path: &str, instance: &Value, label: &str) -> Result<(), String> {
    let schema = read_json(Path::new(schema_path))?;
    let validator = jsonschema::validator_for(&schema)
        .map_err(|err| format!("failed to compile schema {schema_path}: {err}"))?;
    validator
        .validate(instance)
        .map_err(|err| format!("{label} failed {schema_path} validation: {err}"))
}

fn is_hex_sha40(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn axio_clean(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_axio"));
    cmd.current_dir(dir).env_clear();
    cmd
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|err| format!("failed to read dir {}: {err}", dir.display()))?;
    for entry_res in entries {
        let entry = entry_res.map_err(|err| format!("failed to read dir entry: {err}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

fn extract_markdown_targets(content: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let mut rest = content;
    while let Some(open_bracket) = rest.find("](") {
        let after_marker = rest.get(open_bracket.saturating_add(2)..).unwrap_or("");
        let (target, advance) = if let Some(inner) = after_marker.strip_prefix('<') {
            if let Some(close_angle) = inner.find(">)") {
                let link = inner.get(..close_angle).unwrap_or("").trim();
                (Some(link.to_owned()), close_angle.saturating_add(3))
            } else {
                (None, 1)
            }
        } else if let Some(close_paren) = after_marker.find(')') {
            let raw = after_marker.get(..close_paren).unwrap_or("").trim();
            let link = raw.split_whitespace().next().unwrap_or("");
            (Some(link.to_owned()), close_paren.saturating_add(1))
        } else {
            (None, 1)
        };

        if let Some(link) = target
            && !link.is_empty()
        {
            targets.push(link);
        }

        let next_offset = open_bracket.saturating_add(2).saturating_add(advance);
        rest = rest.get(next_offset..).unwrap_or("");
    }
    targets
}

fn resolve_local_link(doc_path: &Path, target: &str) -> Option<PathBuf> {
    if target.starts_with("http://")
        || target.starts_with("https://")
        || target.starts_with("mailto:")
        || target.starts_with('#')
    {
        return None;
    }
    let without_anchor = target.split('#').next().unwrap_or("");
    if without_anchor.is_empty() {
        return None;
    }
    let decoded = without_anchor.replace("%20", " ");
    let base_dir = doc_path.parent().unwrap_or_else(|| Path::new("."));
    Some(base_dir.join(decoded))
}

#[test]
fn retained_real_pr_bundles_validate_against_v1_schema_and_pilot_policy() -> Result<(), String> {
    let demo_root = Path::new(DEMO_DIR);
    let baseline_policy = read_json(&demo_root.join("policy-baseline.json"))?;
    let counterfactual_policy = read_json(&demo_root.join("policy-counterfactual.json"))?;

    if baseline_policy == counterfactual_policy {
        return Err(
            "policy-baseline.json and policy-counterfactual.json must differ by an obligation"
                .to_owned(),
        );
    }

    for (case_dir, pr_number) in PR_CASES {
        let dir = demo_root.join(case_dir);
        let bundle = read_json(&dir.join("bundle.json"))?;
        let counterfactual_bundle = read_json(&dir.join("bundle-counterfactual.json"))?;
        let evidence = read_json(&dir.join("evidence.json"))?;

        validate_schema(
            "contracts/v1/merge-input.schema.json",
            &bundle,
            &format!("{case_dir}/bundle.json"),
        )?;
        validate_schema(
            "contracts/v1/merge-input.schema.json",
            &counterfactual_bundle,
            &format!("{case_dir}/bundle-counterfactual.json"),
        )?;

        let subject = bundle
            .get("subject")
            .ok_or_else(|| format!("{case_dir}/bundle.json missing subject"))?;
        if subject.get("repository").and_then(Value::as_str) != Some("flyingrobots/taskalisk") {
            return Err(format!(
                "{case_dir}/bundle.json must target flyingrobots/taskalisk"
            ));
        }
        if subject.get("pull_request").and_then(Value::as_u64) != Some(pr_number) {
            return Err(format!(
                "{case_dir}/bundle.json pull_request must be {pr_number}"
            ));
        }
        if subject.get("target").and_then(Value::as_str) != Some("main") {
            return Err(format!("{case_dir}/bundle.json target must be main"));
        }

        for sha_field in ["base", "head", "integration"] {
            let sha = subject
                .get(sha_field)
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{case_dir}/bundle.json missing subject.{sha_field}"))?;
            if !is_hex_sha40(sha) {
                return Err(format!(
                    "{case_dir}/bundle.json subject.{sha_field} must be a 40-char hex SHA, got {sha}"
                ));
            }
            if evidence.get(sha_field).and_then(Value::as_str) != Some(sha) {
                return Err(format!(
                    "{case_dir}/evidence.json {sha_field} does not match bundle.json"
                ));
            }
        }

        if bundle.pointer("/policy/exception_allowed") != Some(&Value::Bool(false)) {
            return Err(format!(
                "{case_dir}/bundle.json must keep exception_allowed: false per D1.4 pilot policy"
            ));
        }
        if bundle
            .pointer("/context/trusted_grant_issuers")
            .and_then(Value::as_array)
            .is_none_or(|arr| !arr.is_empty())
        {
            return Err(format!(
                "{case_dir}/bundle.json must keep trusted_grant_issuers: [] per D1.4 pilot policy"
            ));
        }

        if bundle.get("policy") != Some(&baseline_policy) {
            return Err(format!(
                "{case_dir}/bundle.json policy must match policy-baseline.json"
            ));
        }
        if counterfactual_bundle.get("policy") != Some(&counterfactual_policy) {
            return Err(format!(
                "{case_dir}/bundle-counterfactual.json policy must match policy-counterfactual.json"
            ));
        }
        for unchanged in ["schema", "subject", "context", "observations", "grant"] {
            if bundle.get(unchanged) != counterfactual_bundle.get(unchanged) {
                return Err(format!(
                    "{case_dir}/bundle-counterfactual.json drifted in non-policy field {unchanged}"
                ));
            }
        }
    }

    Ok(())
}

#[test]
fn standalone_replay_reproduces_receipts_and_diff_byte_for_byte_offline() -> Result<(), String> {
    let repo_root =
        std::env::current_dir().map_err(|err| format!("failed to get current_dir: {err}"))?;
    let demo_root = repo_root.join(DEMO_DIR);
    let counterfactual_policy_path = demo_root.join("policy-counterfactual.json");
    let temp = TempDir::new().map_err(|err| format!("failed to create tempdir: {err}"))?;

    for (case_dir, _pr_number) in PR_CASES {
        let case_path = demo_root.join(case_dir);
        let bundle_path = case_path.join("bundle.json");
        let counterfactual_bundle_path = case_path.join("bundle-counterfactual.json");
        let expected_baseline_receipt = read_bytes(&case_path.join("receipt-baseline.json"))?;
        let expected_counterfactual_receipt =
            read_bytes(&case_path.join("receipt-counterfactual.json"))?;
        let expected_diff_report = read_bytes(&case_path.join("diff-report.json"))?;

        // Step 3: Evaluate baseline bundle in a clean offline environment.
        let out_baseline = temp
            .path()
            .join(format!("{case_dir}-receipt-baseline.json"));
        let eval_out = axio_clean(temp.path())
            .arg("evaluate")
            .arg("--bundle")
            .arg(&bundle_path)
            .arg("--out")
            .arg(&out_baseline)
            .output()
            .map_err(|err| format!("failed to execute axio evaluate for {case_dir}: {err}"))?;
        if eval_out.status.code() != Some(0) {
            return Err(format!(
                "{case_dir}: expected exit 0 for baseline evaluate, got {:?}; stderr={}",
                eval_out.status.code(),
                String::from_utf8_lossy(&eval_out.stderr)
            ));
        }
        if !eval_out.stderr.is_empty() {
            return Err(format!(
                "{case_dir}: expected empty stderr on baseline evaluate"
            ));
        }
        let actual_baseline_receipt = read_bytes(&out_baseline)?;
        if actual_baseline_receipt != expected_baseline_receipt {
            return Err(format!(
                "{case_dir}: receipt-baseline.json did not reproduce byte-for-byte"
            ));
        }
        let baseline_receipt_json: Value = serde_json::from_slice(&actual_baseline_receipt)
            .map_err(|err| format!("{case_dir}: invalid baseline receipt JSON: {err}"))?;
        validate_schema(
            "contracts/v1/receipt.schema.json",
            &baseline_receipt_json,
            &format!("{case_dir}/receipt-baseline.json"),
        )?;
        if baseline_receipt_json.get("effective_eligibility") != Some(&Value::Bool(true)) {
            return Err(format!(
                "{case_dir}: expected baseline effective_eligibility=true"
            ));
        }

        // Step 4: Verify canonical baseline receipt offline.
        let verify_out = axio_clean(temp.path())
            .arg("verify")
            .arg("--bundle")
            .arg(&bundle_path)
            .arg("--receipt")
            .arg(&out_baseline)
            .output()
            .map_err(|err| format!("failed to execute axio verify for {case_dir}: {err}"))?;
        if verify_out.status.code() != Some(0) || !verify_out.stderr.is_empty() {
            return Err(format!(
                "{case_dir}: expected clean exit 0 for baseline verify, got {:?}",
                verify_out.status.code()
            ));
        }
        let verify_json: Value = serde_json::from_slice(&verify_out.stdout)
            .map_err(|err| format!("{case_dir}: invalid verify JSON: {err}"))?;
        if verify_json.get("verified") != Some(&Value::Bool(true)) {
            return Err(format!("{case_dir}: expected verify.verified=true"));
        }

        // Step 5: Explain baseline receipt (machine JSON and --human).
        let explain_out = axio_clean(temp.path())
            .arg("explain")
            .arg("--receipt")
            .arg(&out_baseline)
            .output()
            .map_err(|err| format!("failed to execute axio explain for {case_dir}: {err}"))?;
        if explain_out.status.code() != Some(0) || !explain_out.stderr.is_empty() {
            return Err(format!(
                "{case_dir}: expected clean exit 0 for explain, got {:?}",
                explain_out.status.code()
            ));
        }
        let explain_json: Value = serde_json::from_slice(&explain_out.stdout)
            .map_err(|err| format!("{case_dir}: invalid explain JSON: {err}"))?;
        if explain_json.get("effective_eligibility") != Some(&Value::Bool(true)) {
            return Err(format!(
                "{case_dir}: expected explain.effective_eligibility=true"
            ));
        }

        let explain_human = axio_clean(temp.path())
            .arg("explain")
            .arg("--receipt")
            .arg(&out_baseline)
            .arg("--human")
            .output()
            .map_err(|err| format!("failed to execute axio explain --human: {err}"))?;
        if explain_human.status.code() != Some(0) || !explain_human.stderr.is_empty() {
            return Err(format!(
                "{case_dir}: expected clean exit 0 for explain --human"
            ));
        }

        // Step 6 & 8: Evaluate and verify counterfactual receipt offline.
        let out_counterfactual = temp
            .path()
            .join(format!("{case_dir}-receipt-counterfactual.json"));
        let cf_eval_out = axio_clean(temp.path())
            .arg("evaluate")
            .arg("--bundle")
            .arg(&counterfactual_bundle_path)
            .arg("--out")
            .arg(&out_counterfactual)
            .output()
            .map_err(|err| format!("failed to execute counterfactual evaluate: {err}"))?;
        if cf_eval_out.status.code() != Some(1) || !cf_eval_out.stderr.is_empty() {
            return Err(format!(
                "{case_dir}: expected exit 1 (valid negative receipt) for counterfactual evaluate, got {:?}",
                cf_eval_out.status.code()
            ));
        }
        let actual_counterfactual_receipt = read_bytes(&out_counterfactual)?;
        if actual_counterfactual_receipt != expected_counterfactual_receipt {
            return Err(format!(
                "{case_dir}: receipt-counterfactual.json did not reproduce byte-for-byte"
            ));
        }
        let cf_receipt_json: Value = serde_json::from_slice(&actual_counterfactual_receipt)
            .map_err(|err| format!("{case_dir}: invalid counterfactual receipt JSON: {err}"))?;
        validate_schema(
            "contracts/v1/receipt.schema.json",
            &cf_receipt_json,
            &format!("{case_dir}/receipt-counterfactual.json"),
        )?;
        if cf_receipt_json.get("effective_eligibility") != Some(&Value::Bool(false)) {
            return Err(format!(
                "{case_dir}: expected counterfactual effective_eligibility=false"
            ));
        }

        let cf_verify_out = axio_clean(temp.path())
            .arg("verify")
            .arg("--bundle")
            .arg(&counterfactual_bundle_path)
            .arg("--receipt")
            .arg(&out_counterfactual)
            .output()
            .map_err(|err| format!("failed to execute counterfactual verify: {err}"))?;
        if cf_verify_out.status.code() != Some(0) || !cf_verify_out.stderr.is_empty() {
            return Err(format!(
                "{case_dir}: expected exit 0 verifying negative counterfactual receipt"
            ));
        }

        // Step 7: Counterfactual policy diff without rerunning CI or reviews.
        let diff_out = axio_clean(temp.path())
            .arg("diff-policy")
            .arg("--bundle")
            .arg(&bundle_path)
            .arg("--to-policy")
            .arg(&counterfactual_policy_path)
            .output()
            .map_err(|err| format!("failed to execute axio diff-policy for {case_dir}: {err}"))?;
        if diff_out.status.code() != Some(0) || !diff_out.stderr.is_empty() {
            return Err(format!(
                "{case_dir}: expected clean exit 0 for diff-policy, got {:?}",
                diff_out.status.code()
            ));
        }
        if diff_out.stdout != expected_diff_report {
            return Err(format!(
                "{case_dir}: diff-report.json did not reproduce byte-for-byte"
            ));
        }
        let diff_json: Value = serde_json::from_slice(&diff_out.stdout)
            .map_err(|err| format!("{case_dir}: invalid diff-policy JSON: {err}"))?;
        if diff_json.get("effective_eligibility_changed") != Some(&Value::Bool(true)) {
            return Err(format!(
                "{case_dir}: expected diff-policy effective_eligibility_changed=true"
            ));
        }
    }

    Ok(())
}

#[test]
fn walkthrough_and_artifacts_are_sanitized_with_valid_local_links() -> Result<(), String> {
    let demo_root = Path::new(DEMO_DIR);
    let readme_path = demo_root.join("README.md");
    let readme = read_text(&readme_path)?;

    for required in [
        "flyingrobots/taskalisk",
        "pr-538",
        "pr-539",
        "policy-baseline.json",
        "policy-counterfactual.json",
        "axio evaluate",
        "axio verify",
        "axio explain",
        "axio diff-policy",
        "Step 1",
        "Step 2",
        "Step 3",
        "Step 4",
        "Step 5",
        "Step 6",
        "Step 7",
        "Step 8",
    ] {
        if !readme.contains(required) {
            return Err(format!(
                "examples/taskalisk-standalone-demo/README.md missing required content: {required}"
            ));
        }
    }

    for target in extract_markdown_targets(&readme) {
        if let Some(resolved) = resolve_local_link(&readme_path, &target)
            && !resolved.exists()
        {
            return Err(format!(
                "broken local link {target} in {} (resolved to {})",
                readme_path.display(),
                resolved.display()
            ));
        }
    }

    let mut files = Vec::new();
    collect_files(demo_root, &mut files)?;
    if files.is_empty() {
        return Err("examples/taskalisk-standalone-demo/ has no files".to_owned());
    }
    for file in files {
        let content = read_text(&file)?;
        for forbidden in ["/Users/", "/home/", "C:\\Users\\"] {
            if content.contains(forbidden) {
                return Err(format!(
                    "{} contains machine-local path {forbidden}",
                    file.display()
                ));
            }
        }
    }

    Ok(())
}
