//! Offline validation for the `CodeRabbit` counterfactual policy experiment protocol,
//! versioned P0/P1/P2 policy definitions, manifest digests, adjudication schema,
//! and synthetic counterfactual smoke cases.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly on unmet protocol invariants"
)]

use axio_core::{
    CollectionState, EVALUATOR_SEMANTICS, EvaluationContext, EvaluationOutcome, INPUT_SCHEMA,
    MAX_OBLIGATIONS, MergeInput, ObligationRegistry, ObligationState, Observation, Policy, Subject,
    encode_canonical_jcs, evaluate, sha256_hex,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const POLICY_FILES: [(&str, &str); 9] = [
    (
        "coderabbit-exp/p0-historical/v1",
        "experiments/coderabbit/policies/p0-historical.json",
    ),
    (
        "coderabbit-exp/p0-ruleset-historical/v1",
        "experiments/coderabbit/policies/p0-ruleset-historical.json",
    ),
    (
        "coderabbit-exp/p0-workflow-operational/v1",
        "experiments/coderabbit/policies/p0-workflow-operational.json",
    ),
    (
        "coderabbit-exp/p0-strict-completion/v1",
        "experiments/coderabbit/policies/p0-strict-completion.json",
    ),
    (
        "coderabbit-exp/p1-advisory/v1",
        "experiments/coderabbit/policies/p1-advisory.json",
    ),
    (
        "coderabbit-exp/p2-bounded-5m/v1",
        "experiments/coderabbit/policies/p2-bounded-5m.json",
    ),
    (
        "coderabbit-exp/p2-bounded-10m/v1",
        "experiments/coderabbit/policies/p2-bounded-10m.json",
    ),
    (
        "coderabbit-exp/p2-bounded-15m/v1",
        "experiments/coderabbit/policies/p2-bounded-15m.json",
    ),
    (
        "coderabbit-exp/p2-bounded-30m/v1",
        "experiments/coderabbit/policies/p2-bounded-30m.json",
    ),
];

const ADJUDICATION_CATEGORIES: [&str; 8] = [
    "genuine_defect",
    "correctness_or_reliability_risk",
    "maintainability_improvement",
    "documentation_improvement",
    "style_or_preference",
    "duplicate_finding",
    "incorrect_or_inapplicable",
    "indeterminate",
];

const EPISTEMIC_LABELS: [&str; 5] = [
    "observed_fact",
    "derived_measurement",
    "counterfactual_outcome",
    "assumption",
    "unresolved_uncertainty",
];

fn load_policy(path: &str) -> Policy {
    let raw = fs::read_to_string(path).unwrap_or_else(|err| panic!("failed to read {path}: {err}"));
    serde_json::from_str(&raw).unwrap_or_else(|err| panic!("failed to parse {path}: {err}"))
}

fn synthetic_subject() -> Subject {
    Subject {
        id: "sub:org/repo#101@head1@int1".to_owned(),
        repository: "org/repo".to_owned(),
        pull_request: 101,
        target: "main".to_owned(),
        base: "base000".to_owned(),
        head: "head111".to_owned(),
        integration: "int111".to_owned(),
    }
}

fn synthetic_context(evaluation_tick: i64) -> EvaluationContext {
    let mut trusted_producers = BTreeMap::new();
    for (obligation, producer) in [
        ("ci", "github-actions"),
        ("review", "github-reviews"),
        ("conversations_resolved", "github-threads"),
        ("coderabbit_review", "coderabbit-bot"),
        ("coderabbit_findings_clear", "axio-replay-adapter"),
        ("coderabbit_opportunity_5m", "axio-replay-adapter"),
        ("coderabbit_opportunity_10m", "axio-replay-adapter"),
        ("coderabbit_opportunity_15m", "axio-replay-adapter"),
        ("coderabbit_opportunity_30m", "axio-replay-adapter"),
    ] {
        trusted_producers.insert(obligation.to_owned(), vec![producer.to_owned()]);
    }

    EvaluationContext {
        evaluation_tick,
        window_start_tick: 0,
        window_end_tick: evaluation_tick,
        trusted_producers,
        trusted_grant_issuers: Vec::new(),
    }
}

fn obs(
    identity: &str,
    obligation: &str,
    producer: &str,
    attempt: i64,
    tick: i64,
    outcome: &str,
) -> Observation {
    Observation {
        identity: identity.to_owned(),
        obligation: obligation.to_owned(),
        producer: producer.to_owned(),
        repository: "org/repo".to_owned(),
        pull_request: 101,
        target: "main".to_owned(),
        base: "base000".to_owned(),
        head: "head111".to_owned(),
        integration: "int111".to_owned(),
        attempt,
        tick,
        occurrence_tick: axio_core::OptionalField::Value(tick),
        collection: CollectionState::Complete,
        outcome: outcome.to_owned(),
    }
}

fn base_ready_observations() -> Vec<Observation> {
    vec![
        obs("obs-ci-1", "ci", "github-actions", 1, 120, "success"),
        obs("obs-rev-1", "review", "github-reviews", 1, 180, "approved"),
        obs(
            "obs-conv-1",
            "conversations_resolved",
            "github-threads",
            1,
            190,
            "resolved",
        ),
    ]
}

fn evaluate_with_policy(
    policy: &Policy,
    evaluation_tick: i64,
    observations: Vec<Observation>,
) -> axio_core::MergeReceipt {
    let input = MergeInput {
        schema: INPUT_SCHEMA.to_owned(),
        subject: synthetic_subject(),
        context: synthetic_context(evaluation_tick),
        policy: policy.clone(),
        observations,
        grant: None,
    };
    match evaluate(&input) {
        EvaluationOutcome::Receipt(receipt) => receipt,
        EvaluationOutcome::Error(err) => {
            panic!(
                "policy {} produced evaluation error: {} ({})",
                policy.id, err.error_category, err.reason
            )
        }
    }
}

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
fn policies_parse_validate_and_match_manifest_jcs_digests() {
    let schema_raw = fs::read_to_string("contracts/v1/merge-input.schema.json")
        .expect("contracts/v1/merge-input.schema.json must exist");
    let schema_val: Value =
        serde_json::from_str(&schema_raw).expect("merge-input.schema.json must be valid JSON");
    let validator =
        jsonschema::validator_for(&schema_val).expect("merge-input schema must compile");

    let manifest_raw = fs::read_to_string("experiments/coderabbit/policies/manifest.json")
        .expect("experiments/coderabbit/policies/manifest.json must exist");
    let manifest: Value =
        serde_json::from_str(&manifest_raw).expect("manifest.json must be valid JSON");

    assert_eq!(
        manifest.get("encoding").and_then(Value::as_str),
        Some("rfc8785-jcs"),
        "manifest encoding must be rfc8785-jcs"
    );

    let manifest_entries = manifest
        .get("policies")
        .and_then(Value::as_array)
        .expect("manifest.policies must be an array");
    assert_eq!(
        manifest_entries.len(),
        POLICY_FILES.len(),
        "manifest must pin exactly {} policies",
        POLICY_FILES.len()
    );

    let mut manifest_by_id: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
    for entry in manifest_entries {
        let id = entry
            .get("id")
            .and_then(Value::as_str)
            .expect("manifest policy entry must have string id");
        let path = entry
            .get("path")
            .and_then(Value::as_str)
            .expect("manifest policy entry must have string path");
        let sha256 = entry
            .get("sha256")
            .and_then(Value::as_str)
            .expect("manifest policy entry must have string sha256");
        let prev = manifest_by_id.insert(id, (path, sha256));
        assert!(prev.is_none(), "duplicate policy id in manifest: {id}");
    }

    for (expected_id, rel_path) in POLICY_FILES {
        let policy = load_policy(rel_path);
        assert_eq!(policy.id, expected_id, "policy id mismatch in {rel_path}");
        assert_eq!(
            policy.semantics, EVALUATOR_SEMANTICS,
            "policy semantics must be v1 evaluator semantics"
        );
        assert!(
            policy.required.len() <= MAX_OBLIGATIONS,
            "policy {expected_id} exceeds MAX_OBLIGATIONS"
        );
        assert!(
            !policy.exception_allowed,
            "research-only policy {expected_id} must not enable exception grants"
        );

        let registry = ObligationRegistry::from_policy_specs(policy.obligation_specs.as_ref())
            .unwrap_or_else(|err| panic!("invalid obligation_specs in {rel_path}: {err}"));
        for req in &policy.required {
            assert!(
                registry.contains(req),
                "required obligation {req} missing from registry for {expected_id}"
            );
        }

        // Validate policy embedded in a full v1 MergeInput against JSON Schema.
        let bundle = MergeInput {
            schema: INPUT_SCHEMA.to_owned(),
            subject: synthetic_subject(),
            context: synthetic_context(600),
            policy: policy.clone(),
            observations: base_ready_observations(),
            grant: None,
        };
        let bundle_value = serde_json::to_value(&bundle).expect("serialize MergeInput");
        assert!(
            validator.is_valid(&bundle_value),
            "policy {expected_id} failed contracts/v1/merge-input.schema.json validation"
        );

        // Verify RFC 8785 JCS SHA-256 digest matches manifest.json.
        let jcs_bytes =
            encode_canonical_jcs(&policy).expect("canonical JCS encoding of policy must succeed");
        let actual_digest = sha256_hex(&jcs_bytes);
        let (manifest_path, manifest_digest) = manifest_by_id
            .get(expected_id)
            .copied()
            .unwrap_or_else(|| panic!("manifest missing policy {expected_id}"));
        assert_eq!(
            manifest_path, rel_path,
            "manifest path mismatch for {expected_id}"
        );
        assert_eq!(
            manifest_digest, actual_digest,
            "manifest JCS SHA-256 mismatch for {expected_id}"
        );
    }
}

#[test]
fn synthetic_counterfactual_smoke_cases_separate_p0_p1_and_p2_on_identical_evidence() {
    let p0 = load_policy("experiments/coderabbit/policies/p0-historical.json");
    let p1 = load_policy("experiments/coderabbit/policies/p1-advisory.json");
    let p2_five_min = load_policy("experiments/coderabbit/policies/p2-bounded-5m.json");
    let p2_ten_min = load_policy("experiments/coderabbit/policies/p2-bounded-10m.json");
    let p2_fifteen_min = load_policy("experiments/coderabbit/policies/p2-bounded-15m.json");
    let p2_thirty_min = load_policy("experiments/coderabbit/policies/p2-bounded-30m.json");

    // Case A: t = 420s (7 minutes after eligibility). All non-CodeRabbit obligations are Met,
    // no adverse CodeRabbit findings have been observed yet, CodeRabbit review has not completed,
    // and only the 5-minute opportunity window has elapsed.
    let mut pending_review_obs = base_ready_observations();
    pending_review_obs.push(obs(
        "obs-cr-findings-clear-1",
        "coderabbit_findings_clear",
        "axio-replay-adapter",
        1,
        420,
        "no_adverse_findings_observed",
    ));
    pending_review_obs.push(obs(
        "obs-cr-opp-5m-1",
        "coderabbit_opportunity_5m",
        "axio-replay-adapter",
        1,
        300,
        "opportunity_elapsed",
    ));

    let r_p0 = evaluate_with_policy(&p0, 420, pending_review_obs.clone());
    assert!(
        !r_p0.ordinary_eligibility,
        "P0 must block while CodeRabbit review is incomplete"
    );
    assert!(
        r_p0.obligations
            .iter()
            .any(|ob| ob.id == "coderabbit_review" && ob.state == ObligationState::Unknown),
        "P0 must report coderabbit_review as Unknown"
    );

    let r_p1 = evaluate_with_policy(&p1, 420, pending_review_obs.clone());
    assert!(
        r_p1.ordinary_eligibility,
        "P1 advisory must allow eligibility when only CodeRabbit completion is pending and no findings are adverse"
    );

    let r_p2_five = evaluate_with_policy(&p2_five_min, 420, pending_review_obs.clone());
    assert!(
        r_p2_five.ordinary_eligibility,
        "P2-5m must allow eligibility after 5m opportunity window has elapsed with no adverse findings"
    );

    for (name, policy) in [
        ("P2-10m", &p2_ten_min),
        ("P2-15m", &p2_fifteen_min),
        ("P2-30m", &p2_thirty_min),
    ] {
        let receipt = evaluate_with_policy(policy, 420, pending_review_obs.clone());
        assert!(
            !receipt.ordinary_eligibility,
            "{name} must still block at +7m before its opportunity window has elapsed"
        );
    }

    // Case B: Identical +7m frame, except an unresolved material finding was posted (attempt 2).
    // Every policy (P0, P1, and all P2 windows including elapsed P2-5m) MUST block.
    let mut adverse_finding_obs = pending_review_obs;
    adverse_finding_obs.push(obs(
        "obs-cr-finding-adverse-2",
        "coderabbit_findings_clear",
        "axio-replay-adapter",
        2,
        420,
        "unresolved_material_finding",
    ));

    for (name, policy) in [
        ("P0", &p0),
        ("P1", &p1),
        ("P2-5m", &p2_five_min),
        ("P2-10m", &p2_ten_min),
        ("P2-15m", &p2_fifteen_min),
        ("P2-30m", &p2_thirty_min),
    ] {
        let receipt = evaluate_with_policy(policy, 420, adverse_finding_obs.clone());
        assert!(
            !receipt.ordinary_eligibility,
            "{name} must block when an unresolved material CodeRabbit finding is observed"
        );
        assert!(
            receipt
                .obligations
                .iter()
                .any(|ob| ob.id == "coderabbit_findings_clear"
                    && ob.state == ObligationState::Failed),
            "{name} must report coderabbit_findings_clear as Failed"
        );
    }

    // Case C: CodeRabbit completes cleanly at +3m with no adverse findings.
    // Every policy (P0, P1, and all P2 windows) MUST allow eligibility.
}

#[test]
fn synthetic_smoke_clean_completion_allows_all_policies() {
    let policies: Vec<(&str, Policy)> = POLICY_FILES
        .iter()
        .map(|(id, path)| (*id, load_policy(path)))
        .collect();

    let mut clean_completion_obs = base_ready_observations();
    clean_completion_obs.push(obs(
        "obs-cr-done-1",
        "coderabbit_review",
        "coderabbit-bot",
        1,
        180,
        "completed",
    ));
    clean_completion_obs.push(obs(
        "obs-cr-findings-clean-1",
        "coderabbit_findings_clear",
        "axio-replay-adapter",
        1,
        180,
        "no_adverse_findings_observed",
    ));
    for (id, obligation) in [
        ("obs-cr-opp-5m-done", "coderabbit_opportunity_5m"),
        ("obs-cr-opp-10m-done", "coderabbit_opportunity_10m"),
        ("obs-cr-opp-15m-done", "coderabbit_opportunity_15m"),
        ("obs-cr-opp-30m-done", "coderabbit_opportunity_30m"),
    ] {
        clean_completion_obs.push(obs(
            id,
            obligation,
            "axio-replay-adapter",
            1,
            180,
            "completed",
        ));
    }
    for (name, policy) in &policies {
        let receipt = evaluate_with_policy(policy, 200, clean_completion_obs.clone());
        assert!(
            receipt.ordinary_eligibility,
            "{name} must allow eligibility when CodeRabbit completes cleanly with no adverse findings"
        );
    }
}

#[test]
fn adjudication_schema_validates_categories_and_rejects_unknown_category() {
    let schema_raw = fs::read_to_string("experiments/coderabbit/adjudication-schema.json")
        .expect("experiments/coderabbit/adjudication-schema.json must exist");
    let schema_val: Value =
        serde_json::from_str(&schema_raw).expect("adjudication-schema.json must be valid JSON");
    let validator =
        jsonschema::validator_for(&schema_val).expect("adjudication schema must compile");

    for category in ADJUDICATION_CATEGORIES {
        let sample = serde_json::json!({
            "schema": "axio.experiment.coderabbit.adjudication/1",
            "entries": [
                {
                    "finding_id": "cr-org-repo-101-1",
                    "repository": "org/repo",
                    "pull_request": 101,
                    "candidate_head": "head111",
                    "observed_at": "2026-01-01T00:05:00Z",
                    "category": category,
                    "severity": "medium",
                    "evidence": "src/lib.rs:42 missing bounds check",
                    "disposition": "fixed_before_merge",
                    "resulting_correction": "commit:abc1234",
                    "underlying_defect_id": "defect-org-repo-101-a",
                    "independent_detectors": ["baker_street"],
                    "blind_attribution_preserved": true,
                    "epistemic_label": "observed_fact"
                }
            ]
        });
        assert!(
            validator.is_valid(&sample),
            "adjudication schema must accept valid category {category}"
        );
    }

    let invalid = serde_json::json!({
        "schema": "axio.experiment.coderabbit.adjudication/1",
        "entries": [
            {
                "finding_id": "cr-org-repo-101-bad",
                "repository": "org/repo",
                "pull_request": 101,
                "candidate_head": "head111",
                "observed_at": "2026-01-01T00:05:00Z",
                "category": "not_a_real_category",
                "severity": "low",
                "evidence": "none",
                "disposition": "rejected_false_positive",
                "resulting_correction": "none",
                "underlying_defect_id": "defect-bad",
                "independent_detectors": [],
                "blind_attribution_preserved": true,
                "epistemic_label": "observed_fact"
            }
        ]
    });
    assert!(
        !validator.is_valid(&invalid),
        "adjudication schema must reject unknown category"
    );
}

#[test]
fn protocol_markdown_covers_required_sections_links_and_has_no_machine_paths() {
    let protocol_path = Path::new("experiments/coderabbit/PROTOCOL.md");
    let protocol =
        fs::read_to_string(protocol_path).expect("experiments/coderabbit/PROTOCOL.md must exist");

    for required in [
        "How frequently does waiting for CodeRabbit materially improve merge decisions, and what incremental delay does that requirement impose?",
        "P0",
        "P1",
        "P2",
        "5",
        "10",
        "15",
        "30",
        "Baker Street",
        "Blind Pass",
        "Codex",
        "Expressiveness",
        "opportunity_elapsed",
    ] {
        assert!(
            protocol.contains(required),
            "PROTOCOL.md must document {required:?}"
        );
    }

    for category in ADJUDICATION_CATEGORIES {
        assert!(
            protocol.contains(category),
            "PROTOCOL.md must document adjudication category {category}"
        );
    }

    for label in EPISTEMIC_LABELS {
        assert!(
            protocol.contains(label),
            "PROTOCOL.md must document epistemic label {label}"
        );
    }

    // Check relative Markdown links in PROTOCOL.md resolve to existing files.
    let protocol_dir = protocol_path
        .parent()
        .expect("PROTOCOL.md must have parent directory");
    let mut checked_links = BTreeSet::new();
    let mut rest = protocol.as_str();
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
        let resolved = protocol_dir.join(path_part);
        assert!(
            resolved.exists(),
            "broken local link in PROTOCOL.md: {target} (resolved to {})",
            resolved.display()
        );
        checked_links.insert(path_part.to_owned());
    }
    assert!(
        !checked_links.is_empty(),
        "PROTOCOL.md should link to its local policy and schema artifacts"
    );

    // Check every file under experiments/coderabbit/ for machine-local paths.
    let mut files = Vec::new();
    collect_files_recursively(Path::new("experiments/coderabbit"), &mut files);
    assert!(
        files.len() >= 9,
        "expected at least 9 files under experiments/coderabbit/, found {}",
        files.len()
    );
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
