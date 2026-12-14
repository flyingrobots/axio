//! Offline verification of retained M0.2 semantic, determinism, replay, and counterfactual results.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const REQUIRED_FIXTURES: [&str; 5] = [
    "docs/m0/cases.csv",
    "docs/m0/evidence.csv",
    "docs/m0/grants.csv",
    "docs/m0/policies.csv",
    "docs/m0/provider.json",
];

const CANDIDATES: [&str; 3] = ["python-baseline", "regorus-rego", "rust-dedicated"];

const FROZEN_CASES: [&str; 18] = [
    "success",
    "ci-failure",
    "missing-ci",
    "minimal",
    "missing-review",
    "wrong-head",
    "wrong-integration",
    "incomplete",
    "contradiction",
    "untrusted",
    "stale",
    "superseded",
    "change-request",
    "exception",
    "refusal",
    "unsupported",
    "duplicate",
    "malformed",
];

const REQUIRED_DIAGNOSTICS: [&str; 9] = [
    "rename-fixture-identifiers",
    "reorder-observations",
    "freshness-lower-boundary",
    "freshness-upper-boundary",
    "same-attempt-contradiction",
    "grant-subject-mismatch",
    "grant-issuer-unauthorized",
    "integration-candidate-change",
    "repeated-canonical-bytes",
];

const REPLAY_CASES: [&str; 4] = ["success", "ci-failure", "missing-review", "exception"];

fn read_json(path: &str) -> Value {
    let bytes = fs::read(path).unwrap_or_else(|err| panic!("failed to read {path}: {err}"));
    serde_json::from_slice(&bytes).unwrap_or_else(|err| panic!("invalid JSON in {path}: {err}"))
}

fn sha256_file(path: &Path) -> String {
    let bytes =
        fs::read(path).unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
    hex::encode(Sha256::digest(&bytes))
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("failed to read dir {}: {err}", dir.display()));
    for entry in entries {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.is_dir() {
            collect_files_recursive(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn semantic_results_match_all_five_frozen_fixture_digests() {
    let semantic = read_json("experiments/m0/results/semantic.json");
    assert_eq!(
        semantic["schema"].as_str(),
        Some("axio.m0.2.semantic_comparison/1"),
        "unexpected semantic.json schema"
    );

    let digests = semantic["fixture_digests"]
        .as_object()
        .expect("fixture_digests must be an object");
    assert_eq!(
        digests.len(),
        REQUIRED_FIXTURES.len(),
        "fixture_digests must pin all 5 docs/m0 fixtures"
    );
    for rel in REQUIRED_FIXTURES {
        let recorded = digests
            .get(rel)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("missing fixture digest for {rel}"));
        let actual = sha256_file(Path::new(rel));
        assert_eq!(recorded, actual, "fixture digest mismatch for {rel}");
    }
}

#[test]
fn semantic_results_grade_all_three_candidates_across_all_eighteen_cases() {
    let semantic = read_json("experiments/m0/results/semantic.json");
    let grades_by_candidate = semantic["grades_by_candidate"]
        .as_object()
        .expect("grades_by_candidate must be an object");

    let expected_cases: BTreeSet<&str> = FROZEN_CASES.into_iter().collect();

    for candidate in CANDIDATES {
        let grades = grades_by_candidate
            .get(candidate)
            .and_then(Value::as_array)
            .unwrap_or_else(|| panic!("missing grades array for candidate {candidate}"));
        assert_eq!(
            grades.len(),
            FROZEN_CASES.len(),
            "candidate {candidate} must have 18 graded cases"
        );

        let mut seen = BTreeSet::new();
        for grade in grades {
            let case_id = grade["case_id"].as_str().expect("case_id must be a string");
            assert!(
                seen.insert(case_id),
                "duplicate case_id {case_id} for {candidate}"
            );
            assert_eq!(
                grade["semantic_match"].as_bool(),
                Some(true),
                "candidate {candidate} failed semantic_match on {case_id}: {:?}",
                grade["mismatches"]
            );
            assert_eq!(
                grade["false_positive"].as_bool(),
                Some(false),
                "candidate {candidate} produced false_positive on {case_id}"
            );
            assert_eq!(
                grade["repeatable_bytes"].as_bool(),
                Some(true),
                "candidate {candidate} was not byte-repeatable on {case_id}"
            );
        }
        assert_eq!(seen, expected_cases, "case set mismatch for {candidate}");
    }
}

#[test]
fn raw_outputs_exist_and_match_recorded_sha256_digests_and_cross_impl() {
    let semantic = read_json("experiments/m0/results/semantic.json");
    let grades_by_candidate = semantic["grades_by_candidate"]
        .as_object()
        .expect("grades_by_candidate must be an object");

    let mut recorded_digests: BTreeMap<(&str, &str), String> = BTreeMap::new();
    for candidate in CANDIDATES {
        let grades = grades_by_candidate
            .get(candidate)
            .and_then(Value::as_array)
            .expect("candidate grades");
        for grade in grades {
            let case_id = grade["case_id"].as_str().expect("case_id");
            let recorded = grade["provenance"]["decision_digest"]
                .as_str()
                .expect("provenance.decision_digest");
            let raw_path = PathBuf::from(format!(
                "experiments/m0/results/raw/{candidate}/{case_id}.run1.raw"
            ));
            let run2_path = PathBuf::from(format!(
                "experiments/m0/results/raw/{candidate}/{case_id}.run2.raw"
            ));
            let run1_bytes = fs::read(&raw_path)
                .unwrap_or_else(|err| panic!("failed to read {}: {err}", raw_path.display()));
            let run2_bytes = fs::read(&run2_path)
                .unwrap_or_else(|err| panic!("failed to read {}: {err}", run2_path.display()));
            assert_eq!(
                run1_bytes,
                run2_bytes,
                "repeated run bytes differ between {} and {}",
                raw_path.display(),
                run2_path.display()
            );
            let actual = hex::encode(Sha256::digest(&run1_bytes));
            assert_eq!(
                recorded,
                actual,
                "raw file digest mismatch for {}",
                raw_path.display()
            );
            recorded_digests.insert((candidate, case_id), actual);
        }
    }

    let cross = semantic["cross_implementation"]
        .as_array()
        .expect("cross_implementation must be an array");
    assert_eq!(
        cross.len(),
        FROZEN_CASES.len(),
        "cross_implementation must cover all 18 cases"
    );

    let mut seen_cross = BTreeSet::new();
    for entry in cross {
        let case_id = entry["case_id"].as_str().expect("cross case_id");
        assert!(
            seen_cross.insert(case_id),
            "duplicate cross_implementation case {case_id}"
        );
        assert_eq!(
            entry["semantic_agreement"].as_bool(),
            Some(true),
            "semantic_agreement must be true for {case_id}"
        );
        let digests = entry["digests_by_candidate"]
            .as_object()
            .expect("digests_by_candidate must be an object");
        assert_eq!(
            digests.len(),
            CANDIDATES.len(),
            "digests_by_candidate must include all 3 candidates for {case_id}"
        );
        let mut unique = BTreeSet::new();
        for candidate in CANDIDATES {
            let digest = digests
                .get(candidate)
                .and_then(Value::as_str)
                .unwrap_or_else(|| panic!("missing digest for {candidate} on {case_id}"));
            let expected = recorded_digests
                .get(&(candidate, case_id))
                .expect("recorded raw digest");
            assert_eq!(
                digest, expected,
                "cross_implementation digest disagrees with raw file for {candidate}/{case_id}"
            );
            unique.insert(digest);
        }
        let actual_byte_identical = unique.len() == 1;
        assert_eq!(
            entry["byte_identical"].as_bool(),
            Some(actual_byte_identical),
            "byte_identical flag disagrees with digests on {case_id}"
        );
    }
}

#[test]
fn semantic_results_retain_unscored_diagnostics_provider_demo_and_consumer_view() {
    let semantic = read_json("experiments/m0/results/semantic.json");

    let diagnostics = semantic["unscored_diagnostics"]
        .as_object()
        .expect("unscored_diagnostics must be an object");
    let expected_diags: BTreeSet<&str> = REQUIRED_DIAGNOSTICS.into_iter().collect();
    for candidate in CANDIDATES {
        let entries = diagnostics
            .get(candidate)
            .and_then(Value::as_array)
            .unwrap_or_else(|| panic!("missing unscored_diagnostics for {candidate}"));
        assert_eq!(
            entries.len(),
            REQUIRED_DIAGNOSTICS.len(),
            "candidate {candidate} must retain all 9 unscored diagnostics"
        );
        let seen: BTreeSet<&str> = entries
            .iter()
            .filter_map(|entry| entry["id"].as_str())
            .collect();
        assert_eq!(
            seen, expected_diags,
            "diagnostic IDs mismatch for {candidate}"
        );
    }

    let provider = &semantic["unscored_provider_boundary_demo"];
    assert_eq!(
        provider["scoring_disposition"].as_str(),
        Some("excluded"),
        "provider demo must be excluded from scoring"
    );
    assert_eq!(
        provider["merged"].as_bool(),
        Some(false),
        "provider demo must record merged == false"
    );

    let consumer = &semantic["illustrative_baton_slaps_consumer"];
    assert_eq!(
        consumer["authorizes_merge"].as_bool(),
        Some(false),
        "Baton/SLAPS consumer projection must never authorize merge"
    );
}

#[test]
fn replay_results_verify_exact_receipts_and_refuse_mutated_receipts() {
    let report = read_json("experiments/m0/results/replay_counterfactual.json");
    assert_eq!(
        report["schema"].as_str(),
        Some("axio.m0.2.replay_counterfactual/1"),
        "unexpected replay_counterfactual.json schema"
    );

    let replay = report["offline_replay"]
        .as_object()
        .expect("offline_replay must be an object");
    let expected_cases: BTreeSet<&str> = REPLAY_CASES.into_iter().collect();

    for candidate in CANDIDATES {
        let cases = replay
            .get(candidate)
            .and_then(|entry| entry["cases"].as_array())
            .unwrap_or_else(|| panic!("missing offline_replay cases for {candidate}"));
        assert_eq!(
            cases.len(),
            REPLAY_CASES.len(),
            "candidate {candidate} must record all 4 replay cases"
        );

        let mut seen = BTreeSet::new();
        for case in cases {
            let case_id = case["case_id"].as_str().expect("replay case_id");
            assert!(
                seen.insert(case_id),
                "duplicate replay case {case_id} for {candidate}"
            );
            let raw_path = PathBuf::from(format!(
                "experiments/m0/results/raw/{candidate}/{case_id}.run1.raw"
            ));
            assert_eq!(
                case["expected_receipt_sha256"].as_str(),
                Some(sha256_file(&raw_path).as_str()),
                "replay digest must match retained raw receipt for {candidate}/{case_id}"
            );
            assert_eq!(
                case["exact_verify_exit_code"].as_i64(),
                Some(0),
                "exact verify must exit 0 for {candidate}/{case_id}"
            );
            assert_eq!(
                case["exact_verify_passed"].as_bool(),
                Some(true),
                "exact verify must pass for {candidate}/{case_id}"
            );
            assert_ne!(
                case["mutated_verify_exit_code"].as_i64(),
                Some(0),
                "mutated verify must exit non-zero for {candidate}/{case_id}"
            );
            assert_eq!(
                case["mutated_verify_refused"].as_bool(),
                Some(true),
                "mutated verify must refuse for {candidate}/{case_id}"
            );
        }
        assert_eq!(
            seen, expected_cases,
            "replay case set mismatch for {candidate}"
        );
    }
}

#[test]
fn counterfactual_diff_policy_preserves_minimal_receipt_and_explains_review_obligation() {
    let report = read_json("experiments/m0/results/replay_counterfactual.json");
    let diff = &report["counterfactual_diff_policy"];

    assert_eq!(diff["from_case"].as_str(), Some("minimal"));
    assert_eq!(diff["from_policy"].as_str(), Some("ci-only"));
    assert_eq!(diff["to_case"].as_str(), Some("missing-review"));
    assert_eq!(diff["to_policy"].as_str(), Some("standard"));
    assert_eq!(diff["identical_evidence_verified"].as_bool(), Some(true));

    let by_candidate = diff["by_candidate"]
        .as_object()
        .expect("counterfactual_diff_policy.by_candidate must be an object");

    for candidate in CANDIDATES {
        let entry = by_candidate
            .get(candidate)
            .unwrap_or_else(|| panic!("missing diff-policy entry for {candidate}"));
        let minimal_raw = PathBuf::from(format!(
            "experiments/m0/results/raw/{candidate}/minimal.run1.raw"
        ));
        let minimal_sha = sha256_file(&minimal_raw);

        assert_eq!(
            entry["exit_code"].as_i64(),
            Some(0),
            "diff-policy must exit 0 for {candidate}"
        );
        assert_eq!(
            entry["original_receipt_sha256_before"].as_str(),
            Some(minimal_sha.as_str()),
            "original_receipt_sha256_before mismatch for {candidate}"
        );
        assert_eq!(
            entry["original_receipt_sha256_after"].as_str(),
            Some(minimal_sha.as_str()),
            "original_receipt_sha256_after mismatch for {candidate}"
        );
        assert_eq!(
            entry["original_receipt_preserved"].as_bool(),
            Some(true),
            "original minimal receipt must be preserved for {candidate}"
        );

        let added: Vec<&str> = entry["added_obligations"]
            .as_array()
            .expect("added_obligations must be an array")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(
            added,
            vec!["review"],
            "added_obligations must report review for {candidate}"
        );

        let missing: Vec<&str> = entry["missing_evidence_obligations"]
            .as_array()
            .expect("missing_evidence_obligations must be an array")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(
            missing,
            vec!["review"],
            "missing_evidence_obligations must report review for {candidate}"
        );
    }
}

#[test]
fn retained_results_contain_no_machine_local_paths() {
    let results_root = Path::new("experiments/m0/results");
    assert!(
        results_root.is_dir(),
        "experiments/m0/results directory must exist"
    );

    let mut files = Vec::new();
    collect_files_recursive(results_root, &mut files);
    assert!(
        !files.is_empty(),
        "expected retained result files under experiments/m0/results"
    );

    for file in &files {
        let bytes =
            fs::read(file).unwrap_or_else(|err| panic!("failed to read {}: {err}", file.display()));
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            !text.contains("/Users/"),
            "machine-local path found in {}",
            file.display()
        );
    }
}
