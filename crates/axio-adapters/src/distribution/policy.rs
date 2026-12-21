//! Check the independent policy and matrix before considering any producer rows.

use super::documents::{FORMAT, Matrix, Snapshot, decode, invalid};
use super::{BindingError, DistributionFiles, TrustedCapture};
use axio_core::{RELEASE_EVALUATOR_SEMANTICS, cmp_utf16, is_valid_sha256_hex};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const COLUMNS: [&str; 9] = [
    "family",
    "control",
    "platform",
    "architecture",
    "scenario",
    "artifact",
    "archive",
    "contract",
    "participant",
];

// The file identities are assertions in the independently pinned snapshot.
// The adapter neither reads a checkout nor derives authority from those files.
pub(super) const CONTRACTS: [&str; 6] = [
    "contracts/v1/README.md",
    "contracts/v1/obligation-registry.json",
    "contracts/v1/release-input.schema.json",
    "contracts/v1/release-receipt.schema.json",
    "docs/rfc/portable-distribution/eligibility.md",
    "docs/rfc/portable-distribution/mapping.md",
];

pub(super) fn verify(
    files: &DistributionFiles<'_>,
    capture: &TrustedCapture<'_>,
) -> Result<(Snapshot, Matrix), BindingError> {
    let (policy, digest) = decode::<Snapshot>(files.snapshot)?;
    if format!("ax-policy/1:{digest}") != capture.policy_id {
        return Err(BindingError::PolicyMismatch);
    }
    let (matrix, keys_digest) = decode::<Matrix>(files.expected_keys)?;
    if keys_digest != capture.expected_keys_sha256 || keys_digest != policy.expected_keys_sha256 {
        return Err(BindingError::ExpectedKeysMismatch);
    }
    if matrix.subject_id != capture.subject_id || policy.subject_id != capture.subject_id {
        return Err(BindingError::SubjectMismatch);
    }
    if matrix.format != FORMAT
        || policy.format != FORMAT
        || policy.profile != "portable-distribution/1"
        || policy.semantics != RELEASE_EVALUATOR_SEMANTICS
        || policy.authority.basis != "synthetic-only"
    {
        return Err(BindingError::UnsupportedVersion);
    }
    verify_authority(&policy, capture)?;
    verify_scope(&policy, files)?;
    verify_matrix(&matrix, &policy)?;
    for (control, fields) in &policy.expected_evidence {
        if !valid_template(control, fields) {
            return Err(invalid("invalid expected evidence fields"));
        }
    }
    Ok((policy, matrix))
}

// Require the AX01 fields even for a control that nobody reported. The
// policy supplies their expected values, which are not assessed here.
fn valid_template(control: &str, fields: &BTreeMap<String, Value>) -> bool {
    type Field = (&'static str, fn(&Value) -> bool);
    let required: &[Field] = match control {
        "regenerate" => &[
            ("clean_runs", Value::is_i64),
            ("matching_runs", Value::is_i64),
            ("checkout_changed", Value::is_boolean),
        ],
        "license" => &[("unresolved", Value::is_i64), ("violations", Value::is_i64)],
        "sources" => &[
            ("unclassified", Value::is_i64),
            ("unapproved", Value::is_i64),
        ],
        "vendor-coverage" => &[("unlisted", Value::is_i64), ("vendors", Value::is_i64)],
        "install" => &[
            ("exit", Value::is_i64),
            ("outside_workspace", Value::is_boolean),
            ("package", Value::is_string),
        ],
        "isolate" => &[
            ("forbidden_tool_visible", Value::is_boolean),
            ("injection_detected", Value::is_boolean),
        ],
        "capability" | "tool" | "transition" => &[
            ("diagnostic", Value::is_string),
            ("before", Value::is_string),
            ("after", Value::is_string),
        ],
        "mutate" | "read" => &[
            ("exit", Value::is_i64),
            ("before", Value::is_string),
            ("after", Value::is_string),
        ],
        "source" => &[
            ("exit", Value::is_i64),
            ("before", Value::is_string),
            ("after", Value::is_string),
            ("from_package", Value::is_boolean),
        ],
        _ => return false,
    };
    fields.len() == required.len()
        && required
            .iter()
            .all(|(name, check)| fields.get(*name).is_some_and(check))
}

fn verify_authority(policy: &Snapshot, capture: &TrustedCapture<'_>) -> Result<(), BindingError> {
    let [start, end] = policy.window;
    if policy.cut != capture.cut || start > end || end > policy.cut {
        return Err(BindingError::CutMismatch);
    }
    let authority = &policy.authority;
    let [exclusion] = &policy.exclusions;
    if authority.issuer.trim().is_empty()
        || authority.issuer != capture.issuer
        || exclusion.issuer != capture.issuer
    {
        return Err(BindingError::IssuerMismatch);
    }
    let [first, last] = authority.valid_ticks;
    if !(first..=last).contains(&policy.cut) {
        return Err(BindingError::ExpiredAuthority);
    }
    if policy.collector != capture.collector || !policy.producers.contains(&policy.collector) {
        return Err(BindingError::CollectorMismatch);
    }
    if policy.producers.iter().any(|id| id.trim().is_empty())
        || !policy
            .producers
            .iter()
            .is_sorted_by(|a, b| cmp_utf16(a, b).is_lt())
    {
        return Err(invalid("invalid producer roster"));
    }
    for id in policy.producers.iter().chain([&authority.issuer]) {
        if capture.withdrawn.contains(&id.as_str()) || authority.revocations.contains(id) {
            return Err(BindingError::Withdrawn);
        }
    }
    Ok(())
}

fn verify_scope(policy: &Snapshot, files: &DistributionFiles<'_>) -> Result<(), BindingError> {
    if !policy.contract_files_sha256.keys().eq(CONTRACTS)
        || !policy
            .contract_files_sha256
            .values()
            .all(|pin| is_valid_sha256_hex(pin))
        || policy.nonwaivable != ["inventory"]
        || policy.exception_allowed
    {
        return Err(invalid("unsupported distribution policy scope"));
    }
    let mut required = BTreeSet::from(["archive", "contract", policy.source.as_str()]);
    if !policy
        .platforms
        .iter()
        .is_sorted_by(|[a, ..], [b, ..]| cmp_utf16(a, b).is_lt())
    {
        return Err(invalid("expected unique, ordered platforms"));
    }
    for [platform, architecture, executable] in &policy.platforms {
        if platform.trim().is_empty() || architecture.trim().is_empty() {
            return Err(invalid("missing platform or architecture"));
        }
        required.insert(executable);
    }
    if !required.iter().eq(files.artifacts.keys()) {
        return Err(BindingError::PayloadMismatch);
    }
    let package = policy
        .expected_evidence
        .get("install")
        .and_then(|fields| fields.get("package"))
        .and_then(serde_json::Value::as_str);
    if package != Some(policy.source.as_str()) {
        return Err(invalid("unresolved installation source"));
    }
    Ok(())
}

// AX01 defines six global controls and eight controls for each of three
// platform triples. Check that shape without relying on count or report order.
fn verify_matrix(matrix: &Matrix, policy: &Snapshot) -> Result<(), BindingError> {
    let [exclusion] = &policy.exclusions;
    if matrix.columns != COLUMNS
        || exclusion.key.1 != "vendor-approval"
        || !matrix.rows.contains(&exclusion.key)
        || exclusion.reason.trim().is_empty()
    {
        return Err(BindingError::ExpectedKeysMismatch);
    }
    let global = |artifact| [None, None, None, artifact, None, None];
    let package = global(Some(policy.source.as_str()));
    let mut targets = BTreeSet::from([
        ("generation", "regenerate", global(Some("contract"))),
        ("governance", "license", package),
        ("governance", "sources", package),
        ("governance", "vendor-approval", package),
        ("governance", "vendor-coverage", package),
        ("inventory", "exact-inventory", global(None)),
    ]);
    for [platform, architecture, executable] in &policy.platforms {
        for (family, control, scenario) in SCENARIOS {
            let skill = matches!(family, "runtime" | "refusal");
            let dimensions = [
                Some(platform.as_str()),
                Some(architecture.as_str()),
                Some(scenario),
                Some(executable.as_str()),
                skill.then_some("archive"),
                skill.then_some("contract"),
            ];
            targets.insert((family, control, dimensions));
        }
    }
    let mut active = BTreeSet::new();
    for key in &matrix.rows {
        let (_, control, _) = key.target();
        if !targets.remove(&key.target()) || !policy.producers.contains(&key.8) {
            return Err(BindingError::ExpectedKeysMismatch);
        }
        if control == "exact-inventory" && key.participant() != policy.collector {
            return Err(BindingError::CollectorMismatch);
        }
        if control != "exact-inventory" && key != &exclusion.key {
            active.insert(control);
        }
    }
    if !targets.is_empty()
        || !active
            .into_iter()
            .eq(policy.expected_evidence.keys().map(String::as_str))
    {
        return Err(BindingError::ExpectedKeysMismatch);
    }
    Ok(())
}

const SCENARIOS: [(&str, &str, &str); 8] = [
    ("installation", "install", "outside-workspace"),
    ("isolation", "isolate", "forbidden-tool"),
    ("refusal", "capability", "mismatch"),
    ("refusal", "tool", "unavailable"),
    ("refusal", "transition", "invalid"),
    ("runtime", "mutate", "create"),
    ("runtime", "read", "preview"),
    ("runtime", "source", "installed-create"),
];
