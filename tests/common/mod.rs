//! Shared exact frontmatter and designated status-header parser for ADR 0001 tests.

/// Parse the exact YAML frontmatter `status:` value and the designated `**Status:**`
/// header line before the first `## ` section, returning an error if they are missing,
/// duplicated, or do not form one of the two valid ratification pairs.
pub(crate) fn validate_adr_ratification_status(
    markdown: &str,
) -> Result<(&'static str, &'static str), String> {
    let Some(after_open) = markdown.strip_prefix("---\n") else {
        return Err("ADR 0001 must start with YAML frontmatter delimiter '---'".to_owned());
    };
    let Some((frontmatter, after_frontmatter)) = after_open.split_once("\n---\n") else {
        return Err("ADR 0001 YAML frontmatter is missing closing '---'".to_owned());
    };

    let mut fm_status: Option<&str> = None;
    for raw_line in frontmatter.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("status:") {
            if fm_status.is_some() {
                return Err("duplicate 'status:' key in ADR 0001 frontmatter".to_owned());
            }
            fm_status = Some(rest.trim());
        }
    }
    let Some(fm_status) = fm_status else {
        return Err("missing 'status:' key in ADR 0001 frontmatter".to_owned());
    };

    let preamble = match after_frontmatter.split_once("\n## ") {
        Some((head, _)) => head,
        None => after_frontmatter,
    };
    let mut header_status: Option<&str> = None;
    for raw_line in preamble.lines() {
        let trimmed = raw_line.trim().trim_end_matches('\\').trim();
        if let Some(rest) = trimmed.strip_prefix("**Status:**") {
            if header_status.is_some() {
                return Err("duplicate '**Status:**' header line in ADR 0001 preamble".to_owned());
            }
            let val = rest.trim();
            let Some(unquoted) = val.strip_prefix('`').and_then(|s| s.strip_suffix('`')) else {
                return Err(format!(
                    "ADR 0001 '**Status:**' value must be backtick-delimited, got {val:?}"
                ));
            };
            header_status = Some(unquoted);
        }
    }
    let Some(header_status) = header_status else {
        return Err("missing designated '**Status:**' header line in ADR 0001 preamble".to_owned());
    };

    match (fm_status, header_status) {
        ("draft", "proposed — awaiting owner sign-off") => {
            Ok(("draft", "proposed — awaiting owner sign-off"))
        }
        ("accepted", "accepted") => Ok(("accepted", "accepted")),
        (fm, hdr) => Err(format!(
            "inconsistent or invalid ADR 0001 status pair: frontmatter={fm:?}, header={hdr:?}"
        )),
    }
}

/// Panic with a descriptive message if `markdown` does not have a valid, consistent ADR status pair.
pub(crate) fn assert_valid_adr_ratification_status(markdown: &str) {
    if let Err(reason) = validate_adr_ratification_status(markdown) {
        panic!("invalid ADR 0001 ratification status: {reason}");
    }
}
