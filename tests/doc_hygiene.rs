//! Documentation hygiene checks for D4 (Wesley CLI upstream handoff) and D5 (honest status separation).
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

fn read_doc(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|err| format!("failed to read {path}: {err}"))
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
    let decoded = without_anchor.replace("%20", " ").replace("%E2%84%A2", "™");
    let base_dir = doc_path.parent().unwrap_or_else(|| Path::new("."));
    Some(base_dir.join(decoded))
}

#[test]
fn wesley_cli_handoff_covers_all_six_parity_items_and_retention_boundary() -> Result<(), String> {
    let handoff = read_doc("docs/integration/wesley-cli-handoff.md")?;

    let required_anchors = [
        "schemas/axio.graphql",
        "src/generated.rs",
        "src/cli.rs",
        "--bundle",
        "--policy",
        "--out",
        "--in-toto",
        "--artifacts-dir",
        "Positional arguments",
        "ToolDeclaration",
        "diff-policy",
        "evaluate-release",
        "verify-release",
        "reconcile-release",
        "stdout",
        "stderr",
        "Parley-vous",
        "semantically independent",
        "second durable CLI framework",
    ];

    for anchor in required_anchors {
        if !handoff.contains(anchor) {
            return Err(format!(
                "docs/integration/wesley-cli-handoff.md is missing required content: {anchor}"
            ));
        }
    }

    for code in ["`0`", "`1`", "`2`", "`3`", "`4`"] {
        if !handoff.contains(code) {
            return Err(format!(
                "docs/integration/wesley-cli-handoff.md is missing exit code {code}"
            ));
        }
    }

    Ok(())
}

#[test]
fn status_docs_distinguish_four_states_and_authorization_limits() -> Result<(), String> {
    let readme = read_doc("README.md")?;
    let roadmap = read_doc("ROADMAP.md")?;
    let docs_index = read_doc("docs/README.md")?;

    let four_states = [
        "Implemented capabilities",
        "Demonstrated guarantees",
        "Outstanding evidence",
        "Authorized deployment",
    ];

    for (name, content) in [
        ("README.md", &readme),
        ("ROADMAP.md", &roadmap),
        ("docs/README.md", &docs_index),
    ] {
        for heading in four_states {
            if !content.contains(heading) {
                return Err(format!("{name} is missing status column/state: {heading}"));
            }
        }
        let lower = content.to_ascii_lowercase();
        if !lower.contains("no production enforcement") {
            return Err(format!(
                "{name} must explicitly state no production enforcement is authorized"
            ));
        }
        if !lower.contains("no live publication") {
            return Err(format!(
                "{name} must explicitly state no live publication is authorized"
            ));
        }
    }

    if !docs_index.contains("integration/wesley-cli-handoff.md") {
        return Err("docs/README.md must link to integration/wesley-cli-handoff.md".to_owned());
    }

    for evidence_item in [
        "ADR 0001",
        "30-day",
        "x86_64",
        "arm64",
        "release rehearsal",
        "CodeRabbit",
    ] {
        if !roadmap.contains(evidence_item) {
            return Err(format!(
                "ROADMAP.md is missing outstanding evidence item: {evidence_item}"
            ));
        }
    }

    Ok(())
}

#[test]
fn local_markdown_links_resolve_and_no_machine_paths_exist() -> Result<(), String> {
    let docs = [
        "README.md",
        "ROADMAP.md",
        "docs/README.md",
        "docs/integration/wesley-cli-handoff.md",
    ];

    for doc in docs {
        let content = read_doc(doc)?;
        for forbidden in ["/Users/", "/home/", "C:\\Users\\"] {
            if content.contains(forbidden) {
                return Err(format!("{doc} contains machine-local path {forbidden}"));
            }
        }

        let doc_path = Path::new(doc);
        for target in extract_markdown_targets(&content) {
            if let Some(resolved) = resolve_local_link(doc_path, &target)
                && !resolved.exists()
            {
                return Err(format!(
                    "{doc} has broken local link '{target}' (resolved to {})",
                    resolved.display()
                ));
            }
        }
    }

    Ok(())
}
