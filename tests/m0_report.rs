//! Verification of the M0.2 machine-readable comparison report and human-readable analysis.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;

const REQUIRED_FIXTURES: [&str; 5] = [
    "docs/m0/cases.csv",
    "docs/m0/evidence.csv",
    "docs/m0/grants.csv",
    "docs/m0/policies.csv",
    "docs/m0/provider.json",
];

const RUBRIC_CRITERIA: [&str; 10] = [
    "correctness",
    "determinism",
    "explainability",
    "replay",
    "counterfactuals",
    "boundedness",
    "portability",
    "maintenance",
    "integration",
    "footprint",
];

#[test]
fn report_json_covers_all_ten_unweighted_criteria_and_pinned_digests() {
    let raw = fs::read_to_string("experiments/m0/results/report.json")
        .expect("experiments/m0/results/report.json must exist");
    assert!(
        !raw.contains("/Users/") && !raw.contains("/home/"),
        "report.json must not contain machine-local paths"
    );
    let report: Value = serde_json::from_str(&raw).expect("report.json must be valid JSON");
    assert_eq!(report["schema"].as_str(), Some("axio.m0.2.report/1"));
    assert_eq!(report["rubric"]["weights_used"].as_bool(), Some(false));
    assert!(report["rubric"]["composite_score"].is_null());

    for rel in REQUIRED_FIXTURES {
        let expected = report["fixture_digests"][rel]
            .as_str()
            .unwrap_or_else(|| panic!("missing fixture digest for {rel}"));
        let actual = hex::encode(Sha256::digest(fs::read(rel).expect("read fixture")));
        assert_eq!(expected, actual, "fixture digest mismatch for {rel}");
    }

    let criteria = report["rubric"]["criteria"]
        .as_object()
        .expect("rubric.criteria must be an object");
    for criterion in RUBRIC_CRITERIA {
        assert!(
            criteria.contains_key(criterion),
            "missing rubric criterion {criterion}"
        );
    }

    assert_eq!(
        report["unscored_provider_boundary_demo"]["scoring_disposition"].as_str(),
        Some("excluded")
    );
    assert_eq!(
        report["unscored_provider_boundary_demo"]["merged"].as_bool(),
        Some(false)
    );
    assert_eq!(
        report["illustrative_baton_slaps_consumer"]["authorizes_merge"].as_bool(),
        Some(false)
    );
    assert_eq!(
        report["recommendation"]["ratification_status"].as_str(),
        Some("pending-owner-m0.3")
    );
    let against = report["recommendation"]["evidence_against_preferred"]
        .as_array()
        .expect("evidence_against_preferred must be an array");
    assert!(
        !against.is_empty(),
        "recommendation must include explicit evidence against the preferred candidate"
    );
}

#[test]
fn report_markdown_is_present_grounded_and_free_of_machine_paths() {
    let md = fs::read_to_string("experiments/m0/REPORT.md")
        .expect("experiments/m0/REPORT.md must exist");
    assert!(
        !md.contains("/Users/") && !md.contains("/home/"),
        "REPORT.md must not contain machine-local paths"
    );
    for phrase in [
        "Regorus executing Rego",
        "in-toto",
        "provider.json",
        "authorizes_merge",
        "Evidence against",
        "M0.3",
        "RFC 8785",
        "cross-environment",
    ] {
        assert!(
            md.contains(phrase),
            "experiments/m0/REPORT.md must cover {phrase:?}"
        );
    }
}
