//! Documentation hygiene and standards conformance checks (`MARKDOWN.md` and `DOCUMENTATION_STANDARDS.md`).
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Pre-existing `847f254` historical/ratified charters and frozen M0 corpus left untouched
/// per `DOCUMENTATION_STANDARDS.md` ("Never restructure existing code or documentation solely
/// to comply with this standard; apply it to new and changed pages") and `AGENTS.md`.
const UNTOUCHED_FOUNDING_RECORDS: [&str; 5] = [
    "docs/m0/README.md",
    "docs/rfc/founding/Axio.md",
    "docs/rfc/founding/Ratified Ridition™.md",
    "docs/rfc/axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md",
    "docs/adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md",
];

const VALID_PAGE_TYPES: [&str; 6] = [
    "decision",
    "explanation",
    "how-to",
    "reference",
    "troubleshooting",
    "tutorial",
];

const VALID_DECISION_STATUSES: [&str; 3] = ["accepted", "draft", "superseded"];
const VALID_VISIBILITIES: [&str; 3] = ["internal", "private", "public"];

const PROPER_HEADING_TOKENS: [&str; 44] = [
    "ADR",
    "AMENDMENT-01",
    "API",
    "Axio",
    "Baton",
    "CDDL",
    "CEL",
    "CI",
    "CLI",
    "CodeRabbit",
    "CycloneDX",
    "D2",
    "D4",
    "D5",
    "DAG",
    "Docker",
    "Git",
    "GitHub",
    "GraphQL",
    "HEXAGON",
    "IEEE",
    "JCS",
    "JSON",
    "KEEP",
    "LOC",
    "Linux",
    "M0",
    "M0.1",
    "M0.2",
    "M0.3",
    "M0.4",
    "M1",
    "M2",
    "M2a",
    "M2b",
    "M3",
    "OPA",
    "P0",
    "P1",
    "P2",
    "PR",
    "PRs",
    "Parley",
    "Parley-vous",
];

const EXTRA_PROPER_HEADING_TOKENS: [&str; 18] = [
    "Protobuf",
    "Python",
    "README",
    "RFC",
    "Rego",
    "Regorus",
    "Rust",
    "SBOM",
    "SDL",
    "SHA",
    "SHA-256",
    "SLAPS",
    "SLSA",
    "Schema",
    "Statement",
    "TOCTOU",
    "Taskalisk",
    "UTF-8",
];

fn is_allowed_proper_token(word: &str) -> bool {
    if matches!(word, "Wesley" | "Unix" | "macOS" | "Lines") {
        return true;
    }
    PROPER_HEADING_TOKENS.contains(&word) || EXTRA_PROPER_HEADING_TOKENS.contains(&word)
}

fn read_doc(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|err| format!("failed to read {path}: {err}"))
}

fn collect_maintained_markdown_files() -> Result<Vec<String>, String> {
    let mut files = vec!["README.md".to_owned(), "ROADMAP.md".to_owned()];
    for root in ["contracts", "docs", "examples", "experiments"] {
        collect_dir_markdown(Path::new(root), &mut files)?;
    }
    files.sort();
    files.retain(|rel| !UNTOUCHED_FOUNDING_RECORDS.contains(&rel.as_str()));
    Ok(files)
}

fn collect_dir_markdown(dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|err| format!("failed to read directory {}: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("dir entry error in {}: {err}", dir.display()))?;
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "target" || name_str.starts_with('.') {
            continue;
        }
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|err| format!("metadata error on {}: {err}", path.display()))?;
        if meta.is_dir() {
            collect_dir_markdown(&path, out)?;
        } else if meta.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("md") {
            let rel = path.to_string_lossy().replace('\\', "/");
            out.push(rel);
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Heading(usize),
    Fence,
    MermaidFence,
    Table,
    Caption,
    Alert,
    List,
    Details,
    HtmlComment,
    Hr,
    Footnote,
    Paragraph,
}

#[derive(Debug)]
struct DocBlock {
    kind: BlockKind,
    line_no: usize,
    lines: Vec<String>,
}

fn parse_frontmatter(lines: &[&str]) -> Result<(BTreeMap<String, String>, usize), String> {
    if lines.first().copied().map(str::trim) != Some("---") {
        return Err("missing house-style YAML frontmatter (`---` at line 1)".to_owned());
    }
    let mut map = BTreeMap::new();
    for (idx, raw) in lines.iter().enumerate().skip(1) {
        if raw.trim() == "---" {
            return Ok((map, idx.saturating_add(1)));
        }
        let Some((key, val)) = raw.split_once(':') else {
            return Err(format!(
                "malformed frontmatter line {}: {}",
                idx.saturating_add(1),
                raw
            ));
        };
        map.insert(key.trim().to_owned(), val.trim().to_owned());
    }
    Err("unterminated YAML frontmatter (`---` closing marker missing)".to_owned())
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let is_leap =
                (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
            if is_leap { 29 } else { 28 }
        }
        _ => 0,
    }
}

fn is_iso8601_with_offset(value: &str) -> bool {
    let trimmed = value.trim_matches(|ch| ch == '"' || ch == '\'');
    let bytes = trimmed.as_bytes();
    if bytes.len() != 20 && bytes.len() != 25 {
        return false;
    }
    let digit_positions = [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18];
    for pos in digit_positions {
        if !bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            return false;
        }
    }
    let punctuation_ok = bytes.get(4) == Some(&b'-')
        && bytes.get(7) == Some(&b'-')
        && bytes.get(10) == Some(&b'T')
        && bytes.get(13) == Some(&b':')
        && bytes.get(16) == Some(&b':');
    if !punctuation_ok {
        return false;
    }
    let Some(year) = trimmed.get(0..4).and_then(|s| s.parse::<u32>().ok()) else {
        return false;
    };
    let Some(month) = trimmed.get(5..7).and_then(|s| s.parse::<u32>().ok()) else {
        return false;
    };
    let Some(day) = trimmed.get(8..10).and_then(|s| s.parse::<u32>().ok()) else {
        return false;
    };
    let Some(hour) = trimmed.get(11..13).and_then(|s| s.parse::<u32>().ok()) else {
        return false;
    };
    let Some(minute) = trimmed.get(14..16).and_then(|s| s.parse::<u32>().ok()) else {
        return false;
    };
    let Some(second) = trimmed.get(17..19).and_then(|s| s.parse::<u32>().ok()) else {
        return false;
    };
    let max_day = days_in_month(year, month);
    if !(1..=12).contains(&month)
        || day == 0
        || day > max_day
        || hour > 23
        || minute > 59
        || second > 60
    {
        return false;
    }
    if bytes.len() == 20 {
        return bytes.get(19) == Some(&b'Z');
    }
    let sign_ok = matches!(bytes.get(19), Some(b'+' | b'-'));
    let tz_digits = [20, 21, 23, 24]
        .into_iter()
        .all(|pos| bytes.get(pos).is_some_and(u8::is_ascii_digit));
    if !(sign_ok && bytes.get(22) == Some(&b':') && tz_digits) {
        return false;
    }
    let Some(tz_hour) = trimmed.get(20..22).and_then(|s| s.parse::<u32>().ok()) else {
        return false;
    };
    let Some(tz_min) = trimmed.get(23..25).and_then(|s| s.parse::<u32>().ok()) else {
        return false;
    };
    tz_hour <= 23 && tz_min <= 59
}

fn validate_frontmatter(doc: &str, fm: &BTreeMap<String, String>, errors: &mut Vec<String>) {
    for req in ["title", "summary", "type", "visibility", "created"] {
        if fm.get(req).is_none_or(String::is_empty) {
            errors.push(format!("{doc}: frontmatter missing required key `{req}`"));
        }
    }
    if let Some(page_type) = fm.get("type") {
        let clean = page_type.trim_matches(|ch| ch == '"' || ch == '\'');
        if !VALID_PAGE_TYPES.contains(&clean) {
            errors.push(format!(
                "{doc}: invalid frontmatter `type: {clean}` (expected one of {VALID_PAGE_TYPES:?})"
            ));
        }
        if let Some(status) = fm.get("status") {
            let st = status.trim_matches(|ch| ch == '"' || ch == '\'');
            if !VALID_DECISION_STATUSES.contains(&st) {
                errors.push(format!("{doc}: invalid frontmatter `status: {st}`"));
            }
            if clean != "decision" {
                errors.push(format!(
                    "{doc}: frontmatter `status` is permitted only on `type: decision` (found `type: {clean}`)"
                ));
            }
        }
    }
    if let Some(vis) = fm.get("visibility") {
        let clean = vis.trim_matches(|ch| ch == '"' || ch == '\'');
        if !VALID_VISIBILITIES.contains(&clean) {
            errors.push(format!("{doc}: invalid frontmatter `visibility: {clean}`"));
        }
    }
    for dt_key in ["created", "updated"] {
        if let Some(val) = fm.get(dt_key)
            && !is_iso8601_with_offset(val)
        {
            errors.push(format!(
                "{doc}: frontmatter `{dt_key}: {val}` must be ISO 8601 datetime with timezone offset"
            ));
        }
    }
}

fn is_fence_opener(trimmed: &str) -> Option<(&str, &str)> {
    let tick_count = trimmed.bytes().take_while(|&b| b == b'`').count();
    if tick_count >= 3 {
        let delim = trimmed.get(..tick_count)?;
        let rest = trimmed.get(tick_count..)?.trim();
        return Some((delim, rest));
    }
    let tilde_count = trimmed.bytes().take_while(|&b| b == b'~').count();
    if tilde_count >= 3 {
        let delim = trimmed.get(..tilde_count)?;
        let rest = trimmed.get(tilde_count..)?.trim();
        return Some((delim, rest));
    }
    None
}

fn heading_level_and_title(trimmed: &str) -> Option<(usize, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let after = trimmed.get(hashes..)?;
        if after.starts_with(' ') {
            return Some((hashes, after.trim()));
        }
    }
    None
}

fn is_list_item_start(trimmed: &str) -> bool {
    if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ") {
        return true;
    }
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && trimmed.get(digits..).is_some_and(|r| r.starts_with(". "))
}

fn is_table_separator(trimmed: &str) -> bool {
    trimmed.starts_with('|')
        && trimmed.ends_with('|')
        && trimmed.bytes().any(|b| b == b'-')
        && trimmed
            .bytes()
            .all(|b| matches!(b, b'|' | b'-' | b':' | b' '))
}

fn is_caption_line(trimmed: &str) -> bool {
    let inner = if let Some(s) = trimmed.strip_prefix('_').and_then(|s| s.strip_suffix('_')) {
        s
    } else if !trimmed.starts_with("**")
        && let Some(s) = trimmed.strip_prefix('*').and_then(|s| s.strip_suffix('*'))
    {
        s
    } else {
        return false;
    };
    ["Figure ", "Table ", "Listing "]
        .into_iter()
        .any(|prefix| inner.starts_with(prefix))
}

fn is_fence_closer(line: &str, open_delim: &str) -> bool {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return false;
    }
    let Some(&fence_byte) = open_delim.as_bytes().first() else {
        return false;
    };
    let count = trimmed.bytes().take_while(|&b| b == fence_byte).count();
    count >= open_delim.len()
        && trimmed
            .get(count..)
            .is_some_and(|rest| rest.trim_matches([' ', '\t']).is_empty())
}

fn try_consume_delimited_block(
    lines: &[&str],
    idx: usize,
    line_no: usize,
) -> Option<(DocBlock, usize)> {
    let raw = lines.get(idx).copied().unwrap_or("");
    let trimmed = raw.trim();
    if let Some((delim, lang)) = is_fence_opener(trimmed) {
        let mut buf = vec![raw.to_owned()];
        let mut cur_idx = idx.saturating_add(1);
        while cur_idx < lines.len() {
            let cur = lines.get(cur_idx).copied().unwrap_or("");
            buf.push(cur.to_owned());
            cur_idx = cur_idx.saturating_add(1);
            if is_fence_closer(cur, delim) {
                break;
            }
        }
        let kind = if lang == "mermaid" {
            BlockKind::MermaidFence
        } else {
            BlockKind::Fence
        };
        return Some((
            DocBlock {
                kind,
                line_no,
                lines: buf,
            },
            cur_idx,
        ));
    }
    if trimmed.starts_with("<!--") {
        let mut buf = vec![raw.to_owned()];
        let mut cur_idx = idx;
        while cur_idx < lines.len() && !lines.get(cur_idx).copied().unwrap_or("").contains("-->") {
            cur_idx = cur_idx.saturating_add(1);
            if let Some(&next) = lines.get(cur_idx) {
                buf.push(next.to_owned());
            }
        }
        return Some((
            DocBlock {
                kind: BlockKind::HtmlComment,
                line_no,
                lines: buf,
            },
            cur_idx.saturating_add(1),
        ));
    }
    if trimmed.starts_with("<details")
        || trimmed.starts_with("</details")
        || trimmed.starts_with("<summary")
        || trimmed.starts_with("</summary")
    {
        return Some((
            DocBlock {
                kind: BlockKind::Details,
                line_no,
                lines: vec![raw.to_owned()],
            },
            idx.saturating_add(1),
        ));
    }
    if let Some((lvl, _)) = heading_level_and_title(trimmed) {
        return Some((
            DocBlock {
                kind: BlockKind::Heading(lvl),
                line_no,
                lines: vec![raw.to_owned()],
            },
            idx.saturating_add(1),
        ));
    }
    if trimmed == "---" || trimmed == "***" || trimmed == "___" {
        return Some((
            DocBlock {
                kind: BlockKind::Hr,
                line_no,
                lines: vec![raw.to_owned()],
            },
            idx.saturating_add(1),
        ));
    }
    if trimmed.starts_with("[^") && trimmed.contains("]:") {
        return Some((
            DocBlock {
                kind: BlockKind::Footnote,
                line_no,
                lines: vec![raw.to_owned()],
            },
            idx.saturating_add(1),
        ));
    }
    None
}

fn is_table_start(lines: &[&str], idx: usize) -> bool {
    let trimmed = lines.get(idx).copied().unwrap_or("").trim();
    trimmed.starts_with('|')
        && lines
            .get(idx.saturating_add(1))
            .is_some_and(|nxt| is_table_separator(nxt.trim()))
}

fn try_consume_compound_block(
    lines: &[&str],
    idx: usize,
    line_no: usize,
) -> Option<(DocBlock, usize)> {
    let trimmed = lines.get(idx).copied().unwrap_or("").trim();
    if is_table_start(lines, idx) {
        let mut buf = Vec::new();
        let mut cur_idx = idx;
        while let Some(&cur) = lines.get(cur_idx) {
            if !cur.trim().starts_with('|') {
                break;
            }
            buf.push(cur.to_owned());
            cur_idx = cur_idx.saturating_add(1);
        }
        return Some((
            DocBlock {
                kind: BlockKind::Table,
                line_no,
                lines: buf,
            },
            cur_idx,
        ));
    }
    if trimmed.starts_with('>') {
        let mut buf = Vec::new();
        let mut cur_idx = idx;
        while let Some(&cur) = lines.get(cur_idx) {
            if !cur.trim().starts_with('>') {
                break;
            }
            buf.push(cur.to_owned());
            cur_idx = cur_idx.saturating_add(1);
        }
        return Some((
            DocBlock {
                kind: BlockKind::Alert,
                line_no,
                lines: buf,
            },
            cur_idx,
        ));
    }
    if is_list_item_start(trimmed) {
        let mut buf = Vec::new();
        let mut cur_idx = idx;
        while let Some(&cur) = lines.get(cur_idx) {
            let ct = cur.trim();
            if is_list_item_start(ct) || (cur.starts_with("  ") && !ct.is_empty()) {
                buf.push(cur.to_owned());
                cur_idx = cur_idx.saturating_add(1);
            } else {
                break;
            }
        }
        return Some((
            DocBlock {
                kind: BlockKind::List,
                line_no,
                lines: buf,
            },
            cur_idx,
        ));
    }
    None
}

fn classify_body_blocks(lines: &[&str], body_offset: usize) -> Vec<DocBlock> {
    let mut blocks = Vec::new();
    let mut idx = 0;
    while idx < lines.len() {
        let raw = lines.get(idx).copied().unwrap_or("");
        if raw.trim().is_empty() {
            idx = idx.saturating_add(1);
            continue;
        }
        let line_no = body_offset.saturating_add(idx).saturating_add(1);
        if let Some((block, next_idx)) = try_consume_delimited_block(lines, idx, line_no) {
            blocks.push(block);
            idx = next_idx;
            continue;
        }
        if let Some((block, next_idx)) = try_consume_compound_block(lines, idx, line_no) {
            blocks.push(block);
            idx = next_idx;
            continue;
        }
        let mut buf = Vec::new();
        while let Some(&cur) = lines.get(idx) {
            let ct = cur.trim();
            if ct.is_empty()
                || (!buf.is_empty()
                    && (is_fence_opener(ct).is_some()
                        || heading_level_and_title(ct).is_some()
                        || is_table_start(lines, idx)
                        || ct.starts_with('>')
                        || is_list_item_start(ct)
                        || matches!(ct, "---" | "***" | "___")
                        || ct.starts_with("<!--")
                        || ct.starts_with("<details")
                        || ct.starts_with("</details")
                        || ct.starts_with("<summary")
                        || ct.starts_with("</summary")
                        || (ct.starts_with("[^") && ct.contains("]:"))))
            {
                break;
            }
            buf.push(cur.to_owned());
            idx = idx.saturating_add(1);
        }
        let kind =
            if buf.len() == 1 && is_caption_line(buf.first().map_or("", String::as_str).trim()) {
                BlockKind::Caption
            } else {
                BlockKind::Paragraph
            };
        blocks.push(DocBlock {
            kind,
            line_no,
            lines: buf,
        });
    }
    blocks
}

fn strip_inline_code(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::new();
    let mut idx = 0usize;
    while idx < bytes.len() {
        if bytes.get(idx) == Some(&b'`') {
            let run_len = bytes
                .get(idx..)
                .map_or(0, |s| s.iter().take_while(|&&b| b == b'`').count());
            let mut search = idx.saturating_add(run_len);
            let mut found_end: Option<usize> = None;
            while search < bytes.len() {
                if bytes.get(search) == Some(&b'`') {
                    let close_len = bytes
                        .get(search..)
                        .map_or(0, |s| s.iter().take_while(|&&b| b == b'`').count());
                    if close_len == run_len {
                        found_end = Some(search.saturating_add(close_len));
                        break;
                    }
                    search = search.saturating_add(close_len);
                } else {
                    let ch_len = input
                        .get(search..)
                        .and_then(|s| s.chars().next())
                        .map_or(1, char::len_utf8);
                    search = search.saturating_add(ch_len);
                }
            }
            if let Some(end_pos) = found_end {
                idx = end_pos;
            } else {
                if let Some(ticks) = input.get(idx..idx.saturating_add(run_len)) {
                    out.push_str(ticks);
                }
                idx = idx.saturating_add(run_len);
            }
        } else if let Some(ch) = input.get(idx..).and_then(|s| s.chars().next()) {
            out.push(ch);
            idx = idx.saturating_add(ch.len_utf8());
        } else {
            break;
        }
    }
    out
}

fn slugify_github(heading: &str) -> String {
    let mut clean = String::new();
    let mut chars = heading.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '`' {
            continue;
        }
        if ch == '[' {
            let mut label = String::new();
            for next in chars.by_ref() {
                if next == ']' {
                    break;
                }
                label.push(next);
            }
            if chars.peek() == Some(&'(') {
                for next in chars.by_ref() {
                    if next == ')' {
                        break;
                    }
                }
            }
            clean.push_str(&label);
            continue;
        }
        clean.push(ch);
    }
    let mut slug = String::new();
    for ch in clean.trim().to_lowercase().chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            slug.push(ch);
        } else if ch == ' ' {
            slug.push('-');
        }
    }
    slug
}

fn parse_numbered_h2(title: &str) -> Option<usize> {
    let rest = title.strip_prefix('§').unwrap_or(title);
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let num_str = rest.get(..digits)?;
    let after = rest.get(digits..)?;
    if after.starts_with(". ") {
        num_str.parse::<usize>().ok()
    } else {
        None
    }
}

fn check_sentence_case_heading(
    doc: &str,
    line_no: usize,
    level: usize,
    title: &str,
    errors: &mut Vec<String>,
) {
    if level == 1 {
        return;
    }
    let stripped = strip_inline_code(title);
    let mut clause_start = true;
    for raw_token in stripped.split_whitespace() {
        if raw_token == "—" || raw_token == "–" || raw_token == "/" {
            clause_start = true;
            continue;
        }
        let clean = raw_token.trim_matches(|ch: char| {
            matches!(ch, '(' | ')' | '[' | ']' | ',' | ';' | '"' | '\'' | '?')
        });
        let ends_colon = clean.ends_with(':');
        let word = clean.trim_end_matches(':').trim_end_matches('.');
        if word.is_empty() || word.chars().all(|ch| ch.is_ascii_digit() || ch == '.') {
            if ends_colon {
                clause_start = true;
            }
            continue;
        }
        if !clause_start {
            for part in word.split(['/', '–', '—']) {
                let first_upper = part.chars().next().is_some_and(char::is_uppercase);
                if first_upper && !is_allowed_proper_token(part) {
                    errors.push(format!(
                        "{doc}:{line_no}: heading `{title}` uses Title Case token `{part}` (use sentence case per DOCUMENTATION_STANDARDS.md)"
                    ));
                }
            }
        }
        clause_start = ends_colon;
    }
}

fn validate_headings_and_wrapping(
    doc: &str,
    blocks: &[DocBlock],
    errors: &mut Vec<String>,
) -> (BTreeSet<String>, bool) {
    let mut h1_count = 0usize;
    let mut prev_level = 0usize;
    let mut anchors = BTreeSet::new();
    let mut anchor_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut has_numbered_h2 = false;

    for block in blocks {
        match block.kind {
            BlockKind::Heading(level) => {
                let raw = block.lines.first().map_or("", String::as_str).trim();
                let (_, title) = heading_level_and_title(raw).unwrap_or((level, ""));
                let base = slugify_github(title);
                let count = anchor_counts.get(&base).copied().unwrap_or(0);
                anchor_counts.insert(base.clone(), count.saturating_add(1));
                if count == 0 {
                    anchors.insert(base);
                } else {
                    anchors.insert(format!("{base}-{count}"));
                }
                if level == 1 {
                    h1_count = h1_count.saturating_add(1);
                }
                if level >= 5 {
                    errors.push(format!(
                        "{doc}:{}: heading level {level} forbidden",
                        block.line_no
                    ));
                }
                if prev_level > 0 && level > prev_level.saturating_add(1) {
                    errors.push(format!(
                        "{doc}:{}: skipped heading level H{prev_level} -> H{level} (`{title}`)",
                        block.line_no
                    ));
                }
                prev_level = level;
                if level == 2 && parse_numbered_h2(title).is_some() {
                    has_numbered_h2 = true;
                }
                check_sentence_case_heading(doc, block.line_no, level, title, errors);
            }
            BlockKind::Paragraph => {
                if block.lines.len() > 1 {
                    errors.push(format!(
                        "{doc}:{}: wrapped multi-line paragraph ({} lines; MARKDOWN.md requires one unwrapped line per paragraph)",
                        block.line_no,
                        block.lines.len()
                    ));
                }
            }
            BlockKind::List => {
                for (offset, l) in block.lines.iter().enumerate() {
                    if !is_list_item_start(l.trim()) {
                        errors.push(format!(
                            "{doc}:{}: wrapped multi-line list item (MARKDOWN.md requires one unwrapped line per list item)",
                            block.line_no.saturating_add(offset)
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    if h1_count != 1 {
        errors.push(format!(
            "{doc}: expected exactly 1 `#` title, found {h1_count}"
        ));
    }
    (anchors, has_numbered_h2)
}

fn strip_unexpanded_shell_segments(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars();
    let mut in_single = false;
    let mut in_double = false;
    let mut word_start = true;
    while let Some(ch) = chars.next() {
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        if ch == '#' && !in_double && word_start {
            break;
        }
        // An escaped space and a quoted word do not start a shell comment.
        word_start =
            !in_double && matches!(ch, ' ' | '\t' | ';' | '&' | '|' | '(' | ')' | '<' | '>');
        if ch == '\\' {
            let _ = chars.next();
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = true;
            continue;
        }
        if ch == '"' {
            in_double = !in_double;
            out.push(ch);
            continue;
        }
        out.push(ch);
    }
    out
}
fn validate_shell_fence(doc: &str, line_no: usize, lines: &[String], errors: &mut Vec<String>) {
    let mut defined_vars = BTreeSet::new();
    let body_end = lines.len().saturating_sub(1);
    for (idx, line) in lines.iter().enumerate().take(body_end).skip(1) {
        let cur_line = line_no.saturating_add(idx);
        let trimmed = line.trim_start();
        if trimmed.starts_with("$ ") || trimmed.starts_with("> ") {
            errors.push(format!(
                "{doc}:{cur_line}: copyable shell block contains `$ ` or `> ` prompt"
            ));
        }
        for token in trimmed.split_whitespace() {
            if let Some((lhs, rhs)) = token.split_once('=')
                && !lhs.is_empty()
                && !rhs.is_empty()
                && lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                defined_vars.insert(lhs.to_owned());
            }
        }
        if !trimmed.contains("<<")
            && let Some((_, after_lt)) = trimmed.split_once('<')
            && let Some((inside, _)) = after_lt.split_once('>')
            && !inside.is_empty()
            && inside
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
            && inside
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            errors.push(format!(
                "{doc}:{cur_line}: copyable shell block contains `<{inside}>` redirection hazard"
            ));
        }
        let scannable = strip_unexpanded_shell_segments(trimmed);
        let mut rest = scannable.as_str();
        while let Some(dollar_idx) = rest.find('$') {
            let after_dollar = rest.get(dollar_idx.saturating_add(1)..).unwrap_or("");
            if let Some(brace_body) = after_dollar.strip_prefix('{') {
                if let Some((expr, tail)) = brace_body.split_once('}') {
                    let var_name = expr.split(':').next().unwrap_or("");
                    if !var_name.is_empty()
                        && var_name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_')
                        && !defined_vars.contains(var_name)
                        && !expr.contains(":?")
                    {
                        errors.push(format!(
                            "{doc}:{cur_line}: unguarded `${{{expr}}}` in shell block"
                        ));
                    }
                    rest = tail;
                    continue;
                }
            } else {
                let name_len = after_dollar
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                if name_len > 0 {
                    let var_name = after_dollar.get(..name_len).unwrap_or("");
                    let first_digit = var_name.bytes().next().is_some_and(|b| b.is_ascii_digit());
                    if !first_digit && !defined_vars.contains(var_name) {
                        errors.push(format!(
                            "{doc}:{cur_line}: unguarded `${var_name}` in shell block"
                        ));
                    }
                    rest = after_dollar.get(name_len..).unwrap_or("");
                    continue;
                }
            }
            rest = after_dollar;
        }
    }
}

fn validate_captions_and_fences(
    doc: &str,
    blocks: &[DocBlock],
    is_numbered_doc: bool,
    errors: &mut Vec<String>,
) {
    let mut cur_sec: Option<usize> = Some(0);
    let mut global_counts =
        BTreeMap::from([("Figure", 0usize), ("Table", 0usize), ("Listing", 0usize)]);
    let mut sec_counts =
        BTreeMap::from([("Figure", 0usize), ("Table", 0usize), ("Listing", 0usize)]);
    let mut prev_was_alert = false;

    for (idx, block) in blocks.iter().enumerate() {
        if block.kind == BlockKind::Alert {
            if prev_was_alert {
                errors.push(format!(
                    "{doc}:{}: consecutive alert/blockquote blocks",
                    block.line_no
                ));
            }
            prev_was_alert = true;
        } else {
            prev_was_alert = false;
        }

        if block.kind == BlockKind::Heading(2) {
            let raw = block.lines.first().map_or("", String::as_str).trim();
            let (_, title) = heading_level_and_title(raw).unwrap_or((2, ""));
            if let Some(sec_n) = parse_numbered_h2(title) {
                cur_sec = Some(sec_n);
                sec_counts.insert("Figure", 0);
                sec_counts.insert("Table", 0);
                sec_counts.insert("Listing", 0);
            } else if is_numbered_doc {
                cur_sec = None;
            }
        }

        let cap_kind = match block.kind {
            BlockKind::MermaidFence => Some("Figure"),
            BlockKind::Fence => {
                let first = block.lines.first().map_or("", String::as_str).trim();
                let (_, lang) = is_fence_opener(first).unwrap_or(("```", ""));
                if lang.is_empty() {
                    errors.push(format!(
                        "{doc}:{}: fenced code block missing language tag",
                        block.line_no
                    ));
                } else if lang == "bash" || lang == "sh" {
                    validate_shell_fence(doc, block.line_no, &block.lines, errors);
                }
                Some("Listing")
            }
            BlockKind::Table => Some("Table"),
            _ => None,
        };

        let Some(expected_kind) = cap_kind else {
            continue;
        };
        let g = global_counts
            .get(expected_kind)
            .copied()
            .unwrap_or(0)
            .saturating_add(1);
        global_counts.insert(expected_kind, g);
        let expected_num = if is_numbered_doc && let Some(sec_n) = cur_sec {
            let s = sec_counts
                .get(expected_kind)
                .copied()
                .unwrap_or(0)
                .saturating_add(1);
            sec_counts.insert(expected_kind, s);
            format!("{sec_n}.{s}")
        } else {
            g.to_string()
        };

        let Some(next_block) = blocks.get(idx.saturating_add(1)) else {
            errors.push(format!(
                "{doc}:{}: {expected_kind} missing `_{expected_kind} {expected_num}. ..._` caption",
                block.line_no
            ));
            continue;
        };
        if next_block.kind != BlockKind::Caption {
            errors.push(format!(
                "{doc}:{}: {expected_kind} not followed by `_{expected_kind} {expected_num}. ..._` caption",
                block.line_no
            ));
            continue;
        }
        let cap_raw = next_block.lines.first().map_or("", String::as_str).trim();
        let cap_inner = cap_raw.trim_matches(|c| c == '_' || c == '*');
        let expected_prefix = format!("{expected_kind} {expected_num}. ");
        if !cap_inner.starts_with(&expected_prefix) {
            errors.push(format!(
                "{doc}:{}: caption `{cap_raw}` must start with `_{expected_prefix}..._`",
                next_block.line_no
            ));
        }
    }
}

fn validate_section_bookends(doc: &str, blocks: &[DocBlock], errors: &mut Vec<String>) {
    let meaningful: Vec<&DocBlock> = blocks
        .iter()
        .filter(|b| !matches!(b.kind, BlockKind::HtmlComment | BlockKind::Hr))
        .collect();
    let heading_positions: Vec<usize> = meaningful
        .iter()
        .enumerate()
        .filter_map(|(i, b)| matches!(b.kind, BlockKind::Heading(_)).then_some(i))
        .collect();

    for (pos, &h_idx) in heading_positions.iter().enumerate() {
        let Some(&h_block) = meaningful.get(h_idx) else {
            continue;
        };
        let BlockKind::Heading(cur_lvl) = h_block.kind else {
            continue;
        };
        let h_title = h_block.lines.first().map_or("", String::as_str).trim();
        let end_idx = heading_positions
            .get(pos.saturating_add(1))
            .copied()
            .unwrap_or(meaningful.len());
        let sec_slice = meaningful
            .get(h_idx.saturating_add(1)..end_idx)
            .unwrap_or(&[]);
        if sec_slice.is_empty() {
            errors.push(format!(
                "{doc}:{}: section `{h_title}` lacks an opening summary paragraph",
                h_block.line_no
            ));
            continue;
        }
        if let Some(first) = sec_slice.first()
            && matches!(
                first.kind,
                BlockKind::Table
                    | BlockKind::Fence
                    | BlockKind::MermaidFence
                    | BlockKind::Caption
                    | BlockKind::List
            )
        {
            errors.push(format!(
                "{doc}:{}: section `{h_title}` starts directly with {:?} instead of an opening paragraph",
                h_block.line_no, first.kind
            ));
        }
        let next_is_child = heading_positions
            .get(pos.saturating_add(1))
            .and_then(|&nxt_i| meaningful.get(nxt_i))
            .is_some_and(
                |nxt_b| matches!(nxt_b.kind, BlockKind::Heading(nxt_lvl) if nxt_lvl > cur_lvl),
            );
        if !next_is_child {
            let non_fn: Vec<&&DocBlock> = sec_slice
                .iter()
                .filter(|b| b.kind != BlockKind::Footnote)
                .collect();
            if let Some(last) = non_fn.last()
                && matches!(
                    last.kind,
                    BlockKind::Table
                        | BlockKind::Fence
                        | BlockKind::MermaidFence
                        | BlockKind::Caption
                        | BlockKind::List
                )
            {
                errors.push(format!(
                    "{doc}:{}: section `{h_title}` ends with {:?} instead of a closing statement",
                    last.line_no, last.kind
                ));
            }
        }
    }
}

fn extract_markdown_links(line: &str) -> Vec<(bool, String, String)> {
    let mut links = Vec::new();
    let scrubbed = strip_inline_code(line);
    let mut rest = scrubbed.as_str();
    while let Some(open_sq) = rest.find('[') {
        let is_img = open_sq > 0 && rest.as_bytes().get(open_sq.saturating_sub(1)) == Some(&b'!');
        let after_sq = rest.get(open_sq.saturating_add(1)..).unwrap_or("");
        let Some((label, after_close_sq)) = after_sq.split_once(']') else {
            break;
        };
        if let Some(after_paren) = after_close_sq.strip_prefix('(') {
            if let Some(angle_body) = after_paren.strip_prefix('<') {
                if let Some((target, tail)) = angle_body.split_once(">)") {
                    links.push((is_img, label.trim().to_owned(), target.trim().to_owned()));
                    rest = tail;
                    continue;
                }
            } else if let Some((raw_target, tail)) = after_paren.split_once(')') {
                let target = raw_target.split_whitespace().next().unwrap_or("").trim();
                links.push((is_img, label.trim().to_owned(), target.to_owned()));
                rest = tail;
                continue;
            }
        }
        rest = after_close_sq;
    }
    links
}

fn is_bare_filename_label(label: &str) -> bool {
    if label.contains(' ') || label.contains('/') {
        return false;
    }
    [
        ".md", ".rs", ".py", ".json", ".graphql", ".sh", ".csv", ".toml",
    ]
    .into_iter()
    .any(|ext| label.ends_with(ext))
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

fn validate_links_dates_and_paths(
    doc: &str,
    lines: &[&str],
    body_offset: usize,
    anchors: &BTreeSet<String>,
    errors: &mut Vec<String>,
) {
    let doc_path = Path::new(doc);
    let mut active_fence: Option<String> = None;
    for (idx, &line) in lines.iter().enumerate() {
        let line_no = idx.saturating_add(1);
        for forbidden in ["/Users/", "/home/", "C:\\Users\\"] {
            if line.contains(forbidden) {
                errors.push(format!(
                    "{doc}:{line_no}: contains machine-local path `{forbidden}`"
                ));
            }
        }
        let trimmed = line.trim();
        if let Some(open_delim) = active_fence.as_deref() {
            if is_fence_closer(line, open_delim) {
                active_fence = None;
            }
            continue;
        }
        if let Some((delim, _)) = is_fence_opener(trimmed) {
            active_fence = Some(delim.to_owned());
            continue;
        }
        if idx < body_offset {
            continue;
        }
        let scrubbed = strip_inline_code(line);
        let scrubbed_lower = scrubbed.to_ascii_lowercase();
        for rel_word in [
            " yesterday",
            " tomorrow",
            " recently",
            " last week",
            " next week",
        ] {
            if scrubbed_lower.contains(rel_word) {
                errors.push(format!(
                    "{doc}:{line_no}: contains relative date phrase `{rel_word}`"
                ));
            }
        }
        let is_table_row = trimmed.starts_with('|');
        for (is_img, label, target) in extract_markdown_links(&scrubbed) {
            if target.is_empty() {
                continue;
            }
            if !is_img {
                let lower_label = label.to_ascii_lowercase();
                if matches!(lower_label.as_str(), "here" | "link" | "this") {
                    errors.push(format!("{doc}:{line_no}: vague link text `[{label}]`"));
                }
                if !is_table_row && is_bare_filename_label(&label) {
                    errors.push(format!(
                        "{doc}:{line_no}: bare filename used as prose link text `[{label}]({target})`"
                    ));
                }
            }
            if target.contains("github.com/flyingrobots/axio/blob/")
                || target.contains("github.com/flyingrobots/axio/tree/")
            {
                errors.push(format!(
                    "{doc}:{line_no}: same-repository URL `{target}` must be a relative link"
                ));
            }
            if let Some(frag) = target.strip_prefix('#')
                && !anchors.contains(frag)
            {
                errors.push(format!("{doc}:{line_no}: broken internal anchor `#{frag}`"));
            }
            if let Some(resolved) = resolve_local_link(doc_path, &target)
                && !resolved.exists()
            {
                errors.push(format!(
                    "{doc}:{line_no}: broken relative link `{target}` (resolved to {})",
                    resolved.display()
                ));
            }
        }
    }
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

// Oracle: ~/.agents/MARKDOWN.md §§1–2, Tables 1.2, 1.3, 7–9 and
// ~/.agents/DOCUMENTATION_STANDARDS.md §§Where documentation lives, Examples, Writing style.
#[test]
fn maintained_markdown_conforms_to_markdown_and_documentation_standards() -> Result<(), String> {
    let docs = collect_maintained_markdown_files()?;
    if docs.len() < 24 {
        return Err(format!(
            "expected at least 24 maintained Markdown files, harvested {}",
            docs.len()
        ));
    }

    let mut errors = Vec::new();
    for doc in &docs {
        let content = read_doc(doc)?;
        let lines: Vec<&str> = content.lines().collect();
        let body_offset = match parse_frontmatter(&lines) {
            Ok((fm, offset)) => {
                validate_frontmatter(doc, &fm, &mut errors);
                validate_agent_credit(doc, &fm, &content, &mut errors);
                offset
            }
            Err(err) => {
                errors.push(format!("{doc}: {err}"));
                0
            }
        };
        let body_slice = lines.get(body_offset..).unwrap_or(&[]);
        let blocks = classify_body_blocks(body_slice, body_offset);
        let (anchors, is_numbered_doc) = validate_headings_and_wrapping(doc, &blocks, &mut errors);
        validate_captions_and_fences(doc, &blocks, is_numbered_doc, &mut errors);
        validate_section_bookends(doc, &blocks, &mut errors);
        validate_links_dates_and_paths(doc, &lines, body_offset, &anchors, &mut errors);
    }

    let docs_spine = read_doc("docs/README.md")?;
    let spine_targets = collect_prose_link_targets(&docs_spine);
    for required_route in [
        "m0/README.md",
        "quickstart.md",
        "../contracts/v1/README.md",
        "adr/README.md",
        "adr/0001-m0-3-minimum-contract.md",
        "rfc/README.md",
        "profiles/github-merge-v1.md",
        "integration/taskalisk-shadow.md",
        "integration/wesley-cli-handoff.md",
        "workflow/post-merge-findings.md",
        "../examples/taskalisk-standalone-demo/README.md",
        "../examples/release-acceptance/README.md",
        "../experiments/m0/README.md",
        "../experiments/m0/REPORT.md",
        "../experiments/cross-arch/README.md",
        "../experiments/coderabbit/PROTOCOL.md",
        "../experiments/coderabbit/FEASIBILITY_REPORT.md",
        "../ROADMAP.md",
    ] {
        if !spine_targets.contains(required_route) {
            errors.push(format!(
                "docs/README.md spine is missing exact link target `{required_route}`"
            ));
        }
    }

    if !errors.is_empty() {
        return Err(format!(
            "Markdown & documentation standards violations ({} total across {} files):\n  - {}",
            errors.len(),
            docs.len(),
            errors.join("\n  - ")
        ));
    }

    Ok(())
}

#[test]
fn classify_body_blocks_advances_on_non_table_pipe_and_malformed_table_lines() {
    let single_pipe = ["| ordinary pipe-prefixed paragraph"];
    let blocks = classify_body_blocks(&single_pipe, 0);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks.first().map(|b| b.kind), Some(BlockKind::Paragraph));
    assert_eq!(
        blocks.first().map(|b| b.lines.as_slice()),
        Some(["| ordinary pipe-prefixed paragraph".to_owned()].as_slice())
    );

    let malformed_table = ["| col1 | col2 |", "| not-a-separator |", "", "Next line."];
    let malformed_blocks = classify_body_blocks(&malformed_table, 0);
    assert_eq!(malformed_blocks.len(), 2);
    assert_eq!(
        malformed_blocks.first().map(|b| (b.kind, b.lines.len())),
        Some((BlockKind::Paragraph, 2))
    );
}

#[test]
fn frontmatter_datetime_validator_rejects_out_of_range_calendar_clock_and_offsets() {
    assert!(is_iso8601_with_offset("2026-12-15T10:30:00Z"));
    assert!(is_iso8601_with_offset("2026-12-15T10:30:00-08:00"));
    assert!(is_iso8601_with_offset("2024-02-29T23:59:59+05:30"));

    assert!(!is_iso8601_with_offset("2026-99-99T99:99:99Z"));
    assert!(!is_iso8601_with_offset("2026-00-15T10:30:00Z"));
    assert!(!is_iso8601_with_offset("2026-13-15T10:30:00Z"));
    assert!(!is_iso8601_with_offset("2026-02-29T10:30:00Z"));
    assert!(!is_iso8601_with_offset("2026-04-31T10:30:00Z"));
    assert!(!is_iso8601_with_offset("2026-12-15T24:00:00Z"));
    assert!(!is_iso8601_with_offset("2026-12-15T10:60:00Z"));
    assert!(!is_iso8601_with_offset("2026-12-15T10:30:61Z"));
    assert!(!is_iso8601_with_offset("2026-12-15T10:30:00+99:99"));
    assert!(!is_iso8601_with_offset("2026-12-15T10:30:00-24:00"));
    assert!(!is_iso8601_with_offset("2026-12-15T10:30:00+05:60"));
}

#[test]
fn fence_and_inline_code_scanners_follow_commonmark_delimiter_rules() {
    assert_eq!(
        strip_inline_code("Use ``[example](missing-example.md)`` inline."),
        "Use  inline."
    );
    assert_eq!(strip_inline_code("Use `single` span."), "Use  span.");

    let longer_closer = [
        "```json",
        "{\"ok\": true}",
        "````",
        "",
        "_Listing 1. Closed by a four-backtick fence._",
    ];
    let blocks = classify_body_blocks(&longer_closer, 0);
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks.first().map(|b| b.kind), Some(BlockKind::Fence));
    assert_eq!(blocks.get(1).map(|b| b.kind), Some(BlockKind::Caption));

    let mixed_fence = [
        "---",
        "title: t",
        "---",
        "```markdown",
        "~~~",
        "[example](does-not-exist.md)",
        "```",
    ];
    let mut link_errors = Vec::new();
    validate_links_dates_and_paths(
        "docs/README.md",
        &mixed_fence,
        3,
        &BTreeSet::new(),
        &mut link_errors,
    );
    assert!(
        link_errors.is_empty(),
        "tilde line inside backtick fence must not close fence: {link_errors:?}"
    );

    let quoted_shell = vec![
        "```bash".to_owned(),
        "printf '%s\\n' '$SCHEMA'".to_owned(),
        "printf \"%s\\n\" \"\\$SCHEMA\"".to_owned(),
        "```".to_owned(),
    ];
    let mut shell_errors = Vec::new();
    validate_shell_fence("docs/quickstart.md", 1, &quoted_shell, &mut shell_errors);
    assert!(
        shell_errors.is_empty(),
        "single-quoted and escaped literal dollars must not report unguarded variables: {shell_errors:?}"
    );

    let unguarded_shell = vec![
        "```bash".to_owned(),
        "printf \"%s\\n\" \"$SCHEMA\"".to_owned(),
        "```".to_owned(),
    ];
    validate_shell_fence("docs/quickstart.md", 1, &unguarded_shell, &mut shell_errors);
    assert_eq!(shell_errors.len(), 1);
}

#[test]
fn contracts_v1_readme_documents_same_attempt_contradiction_rule() -> Result<(), String> {
    let contracts_readme = read_doc("contracts/v1/README.md")?;
    if !contracts_readme.contains("evidence.contradiction") {
        return Err(
            "contracts/v1/README.md Table 2.3 must document same-attempt opposing outcomes (`evidence.contradiction`)"
                .to_owned(),
        );
    }
    let sample_spine = "| [Experiment](../experiments/m0/README.md) | Job |\n";
    let parsed_targets = collect_prose_link_targets(sample_spine);
    assert!(parsed_targets.contains("../experiments/m0/README.md"));
    assert!(
        !parsed_targets.contains("m0/README.md"),
        "substring link target must not satisfy distinct route `m0/README.md`"
    );
    Ok(())
}

fn collect_prose_link_targets(markdown: &str) -> BTreeSet<String> {
    let mut targets = BTreeSet::new();
    let mut active_fence: Option<String> = None;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if let Some(open_delim) = active_fence.as_deref() {
            if is_fence_closer(line, open_delim) {
                active_fence = None;
            }
            continue;
        }
        if let Some((delim, _)) = is_fence_opener(trimmed) {
            active_fence = Some(delim.to_owned());
            continue;
        }
        let scrubbed = strip_inline_code(line);
        for (_, _, target) in extract_markdown_links(&scrubbed) {
            let without_frag = target.split('#').next().unwrap_or("").trim();
            if !without_frag.is_empty() {
                targets.insert(normalize_spine_route(without_frag));
            }
        }
    }
    targets
}

fn normalize_spine_route(route: &str) -> String {
    if route.starts_with('/') || route.contains("://") {
        return route.to_owned();
    }
    let mut parts = Vec::new();
    for part in route.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|prev| *prev != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

// Keep the original agent-written set independent of mutable frontmatter.
const AGENT_PAGES: &[&str] = &[
    "README.md",
    "ROADMAP.md",
    "contracts/v1/README.md",
    "docs/README.md",
    "docs/adr/0001-m0-3-minimum-contract.md",
    "docs/integration/taskalisk-shadow.md",
    "docs/integration/wesley-cli-handoff.md",
    "docs/profiles/github-merge-v1.md",
    "docs/quickstart.md",
    "docs/workflow/post-merge-findings.md",
    "examples/release-acceptance/README.md",
    "examples/taskalisk-standalone-demo/README.md",
    "experiments/coderabbit/AMENDMENT-01.md",
    "experiments/coderabbit/FEASIBILITY_REPORT.md",
    "experiments/coderabbit/PROTOCOL.md",
    "experiments/cross-arch/README.md",
    "experiments/m0/README.md",
    "experiments/m0/REPORT.md",
    "experiments/m0/candidates/python-baseline/README.md",
    "experiments/m0/candidates/regorus-rego/README.md",
    "experiments/m0/candidates/regorus-rego/in-toto-assessment.md",
    "experiments/m0/candidates/rust-dedicated/README.md",
];

fn validate_agent_credit(
    doc: &str,
    fm: &BTreeMap<String, String>,
    content: &str,
    errors: &mut Vec<String>,
) {
    let known = AGENT_PAGES.contains(&doc);
    let authors = fm
        .get("authors")
        .map_or(String::new(), |s| s.to_ascii_lowercase());
    let credited = ["gemini", "antigravity", "codex", "chatgpt", "claude"]
        .iter()
        .any(|name| authors.contains(name));
    if known && !credited {
        errors.push(format!("{doc}: authors must retain agent attribution"));
    }
    if known || credited {
        let lower = content.to_ascii_lowercase();
        if ![
            "ready for human review",
            "ready for human editorial review",
            "not yet human-reviewed",
        ]
        .iter()
        .any(|phrase| lower.contains(phrase))
        {
            errors.push(format!(
                "{doc}: agent-authored page must disclose pending human review"
            ));
        }
    }
}

#[test]
fn shell_hash_inside_a_word_keeps_the_expansion_visible() {
    let mut errors = Vec::new();
    let lines = ["```bash", "printf '%s' prefix#$SCHEMA # $COMMENT", "```"].map(str::to_owned);
    validate_shell_fence("docs/quickstart.md", 1, &lines, &mut errors);
    assert_eq!(errors.len(), 1);
    assert!(errors.iter().any(|e| e.contains("$SCHEMA")));
}

#[test]
fn spine_normalizes_relative_components_without_matching_sibling_routes() {
    let sibling = collect_prose_link_targets("[other](../experiments/m0/README.md)");
    assert!(!sibling.contains("m0/README.md"));
    for route in ["./m0/README.md#intro", "profiles/../m0/README.md"] {
        assert!(
            collect_prose_link_targets(&format!("[charter]({route})")).contains("m0/README.md"),
            "{route}"
        );
    }
}

#[test]
fn agent_credit_cannot_disappear_with_the_authors_field() {
    let mut errors = Vec::new();
    validate_agent_credit(
        "docs/quickstart.md",
        &BTreeMap::new(),
        "No credit.",
        &mut errors,
    );
    assert!(errors.iter().any(|e| e.contains("authors")));
}

#[test]
fn agent_disclosure_applies_to_codex() {
    let authors = BTreeMap::from([("authors".to_owned(), "[Codex]".to_owned())]);
    let mut errors = Vec::new();
    validate_agent_credit("guide.md", &authors, "No disclosure.", &mut errors);
    assert!(errors.iter().any(|e| e.contains("pending human review")));
}

// CommonMark §4.5 limits closing fence indentation to three spaces.
#[test]
fn indented_delimiter_inside_a_fence_stays_code_for_all_markdown_checks() {
    for marker in ["```", "~~~"] {
        let code = format!("    {marker}{marker}");
        let close = format!("   {marker} \t");
        let lines = [
            marker,
            &code,
            "[hidden](missing.md)",
            &close,
            "[visible](README.md)",
        ];
        let mut errors = Vec::new();
        validate_links_dates_and_paths("docs/README.md", &lines, 0, &BTreeSet::new(), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(
            collect_prose_link_targets(&lines.join("\n")),
            BTreeSet::from(["README.md".to_owned()])
        );
        assert_eq!(
            try_consume_delimited_block(&lines, 0, 1).map(|(_, next)| next),
            Some(4)
        );
    }
}
