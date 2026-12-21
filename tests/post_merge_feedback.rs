//! Validation for the post-merge review finding feedback loop process,
//! remediation ledger schema (Draft 2020-12), and 1-to-1 reconciliation of
//! all material findings from the `CodeRabbit` feasibility experiment.
#![forbid(unsafe_code)]

use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const SCHEMA_PATH: &str = "experiments/coderabbit/remediation-ledger.schema.json";
const LEDGER_PATH: &str = "experiments/coderabbit/remediation-ledger.json";
const ADJUDICATION_PATH: &str = "experiments/coderabbit/adjudication.json";
const PROCESS_DOC_PATH: &str = "docs/workflow/post-merge-findings.md";
const DOCS_INDEX_PATH: &str = "docs/README.md";

fn read_text(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|err| format!("failed to read {path}: {err}"))
}

fn read_json(path: &str) -> Result<Value, String> {
    let raw = read_text(path)?;
    serde_json::from_str(&raw).map_err(|err| format!("invalid JSON in {path}: {err}"))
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
    let base_dir = doc_path.parent().unwrap_or_else(|| Path::new("."));
    Some(base_dir.join(without_anchor))
}

#[test]
fn remediation_ledger_validates_against_draft_2020_12_schema() -> Result<(), String> {
    let schema_val = read_json(SCHEMA_PATH)?;
    let declared_schema = schema_val
        .get("$schema")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{SCHEMA_PATH} must declare $schema"))?;
    if declared_schema != "https://json-schema.org/draft/2020-12/schema" {
        return Err(format!(
            "{SCHEMA_PATH} must use Draft 2020-12 meta-schema, found {declared_schema:?}"
        ));
    }

    let validator = jsonschema::draft202012::new(&schema_val)
        .map_err(|err| format!("failed to compile {SCHEMA_PATH} under Draft 2020-12: {err}"))?;

    let ledger_val = read_json(LEDGER_PATH)?;
    let errors: Vec<String> = validator
        .iter_errors(&ledger_val)
        .map(|err| format!("{err}"))
        .collect();
    if !errors.is_empty() {
        return Err(format!(
            "{LEDGER_PATH} failed schema validation:\n{}",
            errors.join("\n")
        ));
    }

    // Negative checks: schema must enforce closed disposition enum and 40-char SHA.
    let mut bad_disposition = ledger_val.clone();
    if let Some(first) = bad_disposition
        .get_mut("entries")
        .and_then(Value::as_array_mut)
        .and_then(|arr| arr.first_mut())
        .and_then(Value::as_object_mut)
    {
        first.insert(
            "disposition".to_owned(),
            Value::String("unrecognized_status".to_owned()),
        );
    }
    if validator.is_valid(&bad_disposition) {
        return Err(format!(
            "{SCHEMA_PATH} must reject unrecognized disposition values"
        ));
    }

    let mut bad_sha = ledger_val;
    if let Some(first) = bad_sha
        .get_mut("entries")
        .and_then(Value::as_array_mut)
        .and_then(|arr| arr.first_mut())
        .and_then(Value::as_object_mut)
    {
        first.insert(
            "reviewed_head".to_owned(),
            Value::String("not-a-40-char-sha".to_owned()),
        );
    }
    if validator.is_valid(&bad_sha) {
        return Err(format!(
            "{SCHEMA_PATH} must reject non-40-hex reviewed_head values"
        ));
    }

    Ok(())
}

fn verify_reconciled_entry(finding_id: &str, entry: &Value, adj: &Value) -> Result<(), String> {
    let adj_repo = adj
        .get("repository")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing repository for {finding_id}"))?;
    let adj_pr = adj
        .get("pull_request")
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing pull_request for {finding_id}"))?;
    let adj_head = adj
        .get("candidate_head")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing candidate_head for {finding_id}"))?;
    let adj_defect = adj
        .get("underlying_defect_id")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing underlying_defect_id for {finding_id}"))?;
    let adj_category = adj
        .get("category")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing category for {finding_id}"))?;
    let adj_severity = adj
        .get("severity")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing severity for {finding_id}"))?;

    let ledger_repo = entry
        .pointer("/original_pr/repository")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing original_pr.repository for {finding_id}"))?;
    let ledger_pr = entry
        .pointer("/original_pr/number")
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("missing original_pr.number for {finding_id}"))?;
    let ledger_head = entry
        .get("reviewed_head")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing reviewed_head for {finding_id}"))?;
    let ledger_defect = entry
        .get("underlying_defect_id")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing underlying_defect_id for {finding_id}"))?;
    let ledger_category = entry
        .get("category")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing category for {finding_id}"))?;
    let ledger_severity = entry
        .get("severity")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing severity for {finding_id}"))?;

    if ledger_repo != adj_repo || ledger_pr != adj_pr {
        return Err(format!(
            "original_pr mismatch for {finding_id}: expected {adj_repo}#{adj_pr}, got {ledger_repo}#{ledger_pr}"
        ));
    }
    if ledger_head != adj_head {
        return Err(format!(
            "reviewed_head mismatch for {finding_id}: expected {adj_head}, got {ledger_head}"
        ));
    }
    if ledger_defect != adj_defect {
        return Err(format!(
            "underlying_defect_id mismatch for {finding_id}: expected {adj_defect}, got {ledger_defect}"
        ));
    }
    if ledger_category != adj_category {
        return Err(format!(
            "category mismatch for {finding_id}: expected {adj_category}, got {ledger_category}"
        ));
    }
    if ledger_severity != adj_severity {
        return Err(format!(
            "severity mismatch for {finding_id}: expected {adj_severity}, got {ledger_severity}"
        ));
    }

    verify_detection_history_and_boundary(finding_id, entry, adj, ledger_repo)
}

fn verify_detection_history_and_boundary(
    finding_id: &str,
    entry: &Value,
    adj: &Value,
    ledger_repo: &str,
) -> Result<(), String> {
    let history = entry
        .get("independent_detection_history")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("missing independent_detection_history for {finding_id}"))?;
    let recorded_detectors: BTreeSet<&str> = history
        .iter()
        .filter_map(|item| item.get("detector").and_then(Value::as_str))
        .collect();
    if !recorded_detectors.contains("coderabbit") {
        return Err(format!(
            "{finding_id} independent_detection_history must include coderabbit"
        ));
    }
    if let Some(adj_detectors) = adj.get("independent_detectors").and_then(Value::as_array) {
        for det in adj_detectors.iter().filter_map(Value::as_str) {
            if !recorded_detectors.contains(det) {
                return Err(format!(
                    "{finding_id} independent_detection_history is missing independent detector {det:?}"
                ));
            }
        }
    }

    let disposition = entry
        .get("disposition")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing disposition for {finding_id}"))?;
    let corrective = entry.get("corrective_task_or_pr");
    if ledger_repo == "flyingrobots/axio" {
        if !matches!(disposition, "tracked_in_repo" | "remediated_in_pr") {
            return Err(format!(
                "expected in-repo disposition for {finding_id}, got {disposition:?}"
            ));
        }
        if corrective.and_then(Value::as_str).is_none() {
            return Err(format!(
                "in-repo finding {finding_id} must specify corrective_task_or_pr"
            ));
        }
    } else if ledger_repo == "flyingrobots/taskalisk" {
        if disposition != "awaiting_cross_repo_authorization" {
            return Err(format!(
                "cross-repo finding {finding_id} must have disposition awaiting_cross_repo_authorization, got {disposition:?}"
            ));
        }
        if !matches!(corrective, Some(Value::Null)) {
            return Err(format!(
                "cross-repo finding {finding_id} awaiting authorization must have corrective_task_or_pr = null"
            ));
        }
    }

    Ok(())
}

#[test]
fn remediation_ledger_reconciles_all_material_adjudication_findings() -> Result<(), String> {
    let adjudication = read_json(ADJUDICATION_PATH)?;
    let adj_entries = adjudication
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{ADJUDICATION_PATH} must contain an entries array"))?;

    let mut material_by_id: BTreeMap<String, &Value> = BTreeMap::new();
    for entry in adj_entries {
        let category = entry
            .get("category")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{ADJUDICATION_PATH} entry missing category"))?;
        if matches!(
            category,
            "genuine_defect" | "correctness_or_reliability_risk"
        ) {
            let finding_id = entry
                .get("finding_id")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{ADJUDICATION_PATH} entry missing finding_id"))?;
            material_by_id.insert(finding_id.to_owned(), entry);
        }
    }

    if material_by_id.len() != 13 {
        return Err(format!(
            "expected 13 material findings in {ADJUDICATION_PATH}, found {}",
            material_by_id.len()
        ));
    }

    let ledger = read_json(LEDGER_PATH)?;
    let ledger_entries = ledger
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{LEDGER_PATH} must contain an entries array"))?;

    let mut seen_ids = BTreeSet::new();
    for entry in ledger_entries {
        let finding_id = entry
            .get("finding_id")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{LEDGER_PATH} entry missing finding_id"))?;
        if !seen_ids.insert(finding_id.to_owned()) {
            return Err(format!(
                "duplicate finding_id {finding_id:?} in {LEDGER_PATH}"
            ));
        }

        let adj = material_by_id.get(finding_id).ok_or_else(|| {
            format!(
                "finding_id {finding_id:?} in {LEDGER_PATH} is not a material finding in {ADJUDICATION_PATH}"
            )
        })?;

        verify_reconciled_entry(finding_id, entry, adj)?;
    }

    let missing: Vec<&String> = material_by_id
        .keys()
        .filter(|id| !seen_ids.contains(*id))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "{LEDGER_PATH} is missing {} material findings from {ADJUDICATION_PATH}: {:?}",
            missing.len(),
            missing
        ));
    }

    let prospective = ledger
        .get("prospective_entries")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{LEDGER_PATH} must record prospective_entries array"))?;
    let expected_pr64 = [
        "cr-axio-64-4921077111",
        "cr-axio-64-4921077123",
        "cr-axio-64-4921077133",
    ];
    let mut seen_prospective = BTreeSet::new();
    for entry in prospective {
        let finding_id = entry
            .get("finding_id")
            .and_then(Value::as_str)
            .ok_or_else(|| "prospective_entries item missing finding_id".to_owned())?;
        if seen_ids.contains(finding_id) || !seen_prospective.insert(finding_id.to_owned()) {
            return Err(format!(
                "duplicate finding_id {finding_id:?} across entries and prospective_entries"
            ));
        }
    }
    for req_id in expected_pr64 {
        if !seen_prospective.contains(req_id) {
            return Err(format!(
                "{LEDGER_PATH} prospective_entries is missing PR #64 post-merge finding {req_id:?}"
            ));
        }
    }
    verify_pr64_prospective_remediated(prospective, &expected_pr64)?;

    Ok(())
}

fn verify_pr64_prospective_remediated(
    prospective: &[Value],
    expected_pr64: &[&str],
) -> Result<(), String> {
    for entry in prospective {
        let Some(fid) = entry.get("finding_id").and_then(Value::as_str) else {
            continue;
        };
        if expected_pr64.contains(&fid) {
            let disp = entry.get("disposition").and_then(Value::as_str);
            if disp != Some("remediated_in_pr") {
                return Err(format!(
                    "{fid} must transition to remediated_in_pr after PR #66 merged, found {disp:?}"
                ));
            }
            let refs = entry
                .get("verification_evidence")
                .and_then(|v| v.get("references"))
                .and_then(Value::as_array);
            let has_merge_commit = refs.is_some_and(|arr| {
                arr.iter().any(|item| {
                    item.as_str()
                        == Some("commit:flyingrobots/axio@4545313ea71ec8d5b424e60d5bd64bbe1ce96734")
                })
            });
            if !has_merge_commit {
                return Err(format!(
                    "{fid} verification_evidence.references must cite merged commit 4545313ea71ec8d5b424e60d5bd64bbe1ce96734"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn post_merge_findings_process_doc_is_linked_valid_and_clean() -> Result<(), String> {
    let process_doc = read_text(PROCESS_DOC_PATH)?;
    let docs_index = read_text(DOCS_INDEX_PATH)?;

    if !docs_index.contains("workflow/post-merge-findings.md") {
        return Err(format!(
            "{DOCS_INDEX_PATH} must link to workflow/post-merge-findings.md"
        ));
    }

    for required in [
        "original_pr",
        "reviewed_head",
        "finding_id",
        "underlying_defect_id",
        "independent_detection_history",
        "disposition",
        "corrective_task_or_pr",
        "verification_evidence",
        "crates/axio-core/",
        "awaiting_cross_repo_authorization",
        "tracked_in_repo",
        "remediated_in_pr",
        "superseded",
        "wont_fix_with_rationale",
    ] {
        if !process_doc.contains(required) {
            return Err(format!(
                "{PROCESS_DOC_PATH} is missing required term {required:?}"
            ));
        }
    }

    // Check local markdown links in both the process doc and docs/README.md.
    for doc in [PROCESS_DOC_PATH, DOCS_INDEX_PATH] {
        let content = read_text(doc)?;
        let doc_path = Path::new(doc);
        let mut local_link_count: usize = 0;
        for target in extract_markdown_targets(&content) {
            if let Some(resolved) = resolve_local_link(doc_path, &target) {
                if !resolved.exists() {
                    return Err(format!(
                        "{doc} has broken local link {target:?} (resolved to {})",
                        resolved.display()
                    ));
                }
                local_link_count = local_link_count.saturating_add(1);
            }
        }
        if local_link_count == 0 {
            return Err(format!("{doc} must contain at least one local link"));
        }
    }

    // Verify zero machine-local paths across all new artifacts.
    for path in [PROCESS_DOC_PATH, SCHEMA_PATH, LEDGER_PATH] {
        let content = read_text(path)?;
        for forbidden in ["/Users/", "/home/", "C:\\", "/opt/homebrew", "/var/folders"] {
            if content.contains(forbidden) {
                return Err(format!(
                    "{path} contains forbidden machine-local path {forbidden:?}"
                ));
            }
        }
    }

    Ok(())
}
