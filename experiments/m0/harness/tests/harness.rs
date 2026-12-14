//! Contract tests for the isolated M0.2 comparison harness.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use axio_m0_harness::{
    assemble_corpus, build_diagnostics, compare_cross_implementation, grade_case,
    load_provider_boundary_demo, project_consumer_view, run_candidate_isolated, verify_manifest,
};
use serde_json::json;
use std::{collections::BTreeMap, path::PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn manifest_verification_pins_all_five_fixture_files() {
    let digests = verify_manifest(&repo_root()).expect("all five fixtures must verify");
    assert_eq!(digests.len(), 5);
    assert_eq!(
        digests.get("docs/m0/provider.json").map(String::as_str),
        Some("fe1a2ca88da5bba9061fc59d71362c137ca2ac3206b61701f8381436bc510b46")
    );
}

fn collect_strings(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(s) => out.push(s.clone()),
        serde_json::Value::Array(items) => {
            for item in items {
                collect_strings(item, out);
            }
        }
        serde_json::Value::Object(map) => {
            for v in map.values() {
                collect_strings(v, out);
            }
        }
        _ => {}
    }
}

#[test]
fn assembled_inputs_strip_all_fixture_names_row_keys_and_oracle_columns() {
    let cases = assemble_corpus(&repo_root()).expect("assemble 18 frozen cases");
    assert_eq!(cases.len(), 18);

    let forbidden_values = [
        "ci-failure",
        "missing-ci",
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
        "refused",
        "duplicate",
        "malformed",
        "pass",
        "fail",
        "ready",
        "previous",
        "other",
        "partial",
        "conflicting",
        "outsider",
        "expired",
        "first",
        "changes",
        "grant",
    ];

    for assembled in &cases {
        let value = serde_json::to_value(&assembled.input).unwrap();
        let mut strings = Vec::new();
        collect_strings(&value, &mut strings);
        assert!(
            !strings.is_empty(),
            "must harvest non-zero string witnesses"
        );
        for s in &strings {
            for token in forbidden_values {
                assert_ne!(
                    s.as_str(),
                    token,
                    "case {} leaked fixture/oracle value {token:?} into candidate input",
                    assembled.oracle.case_id
                );
            }
        }
        assert!(value.get("rationale").is_none());
        assert!(value.get("ordinary").is_none());
        assert!(value.get("effective").is_none());
    }

    // Duplicate case must preserve both colliding `c2` identities with distinct outcomes.
    let dup = cases
        .iter()
        .find(|c| c.oracle.case_id == "duplicate")
        .expect("duplicate case");
    let c2_outcomes: Vec<&str> = dup
        .input
        .observations
        .iter()
        .filter(|obs| obs.identity == "c2")
        .map(|obs| obs.outcome.as_str())
        .collect();
    assert_eq!(c2_outcomes, vec!["success", "failure"]);
}

#[test]
fn isolated_runner_hides_docs_m0_and_preserves_raw_bytes() {
    let cases = assemble_corpus(&repo_root()).expect("assemble corpus");
    let success = cases
        .iter()
        .find(|c| c.oracle.case_id == "success")
        .expect("success case");

    // Run a tiny inline python script that proves docs/m0 is absent from cwd and emits exact bytes.
    let script = r#"import os, sys
assert not os.path.exists("docs/m0"), "docs/m0 must not be visible in candidate cwd"
assert os.path.exists(sys.argv[2]), "input file must exist"
sys.stdout.write('{"effective_eligibility":true,"evaluator_semantics":"axio.m0.2.eval/1","exception":null,"obligations":[{"evidence":["c2"],"id":"ci","reason":"evidence.satisfied","state":"met"},{"evidence":["r2"],"id":"review","reason":"evidence.satisfied","state":"met"}],"ordinary_eligibility":true,"policy_id":"standard","result_kind":"receipt","schema":"axio.m0.2.receipt/1","subject_id":"S"}')
"#;
    let args = vec!["-c".to_owned(), script.to_owned()];
    let run1 = run_candidate_isolated("python3", &args, &success.input).expect("run 1");
    let run2 = run_candidate_isolated("python3", &args, &success.input).expect("run 2");
    assert_eq!(run1.exit_code, Some(0));
    assert_eq!(run1.raw_stdout, run2.raw_stdout);

    let grade = grade_case("stub-py", &success.oracle, &run1, &run2);
    assert!(grade.semantic_match);
    assert!(!grade.false_positive);
    assert!(grade.repeatable_bytes);
    assert_eq!(grade.provenance.decision_digest, run1.raw_stdout_sha256);

    // Cross-implementation comparison distinguishes semantic agreement from differing raw bytes.
    let mut different_bytes = run2;
    different_bytes.raw_stdout.push(b'\n');
    different_bytes.raw_stdout_sha256 = "different".to_owned();
    let mut map = BTreeMap::new();
    map.insert("cand-a".to_owned(), (true, run1));
    map.insert("cand-b".to_owned(), (true, different_bytes));
    let cross = compare_cross_implementation("success", &map);
    assert!(cross.semantic_agreement);
    assert!(!cross.byte_identical);
}

#[test]
fn diagnostics_builder_produces_all_nine_unscored_scenarios() {
    let cases = assemble_corpus(&repo_root()).expect("assemble corpus");
    let diags = build_diagnostics(&cases).expect("build diagnostics");
    assert_eq!(diags.len(), 9);

    let lower = diags
        .iter()
        .find(|d| d.id == "freshness-lower-boundary")
        .expect("lower boundary");
    assert!(lower.input.observations.iter().any(|o| o.tick == 79));

    let upper = diags
        .iter()
        .find(|d| d.id == "freshness-upper-boundary")
        .expect("upper boundary");
    assert!(upper.input.observations.iter().any(|o| o.tick == 101));
}

#[test]
fn provider_boundary_demo_and_baton_consumer_projection_preserve_authority_boundary() {
    let demo = load_provider_boundary_demo(&repo_root()).expect("load provider demo");
    assert!(demo.eligibility_established);
    assert!(demo.authorization_granted);
    assert_eq!(demo.execution_outcome, "refused");
    assert_eq!(demo.execution_reason, "prior-head-change-request");
    assert!(!demo.merged);
    assert_eq!(demo.scoring_disposition, "excluded");

    let sample_receipt = serde_json::to_vec(&json!({
        "schema": "axio.m0.2.receipt/1",
        "result_kind": "receipt",
        "evaluator_semantics": "axio.m0.2.eval/1",
        "subject_id": "S",
        "policy_id": "standard",
        "ordinary_eligibility": false,
        "effective_eligibility": false,
        "obligations": [
            {"id": "ci", "state": "met", "evidence": ["c2"], "reason": "evidence.satisfied"},
            {"id": "review", "state": "unknown", "evidence": [], "reason": "evidence.missing"}
        ],
        "exception": null
    }))
    .unwrap();
    let view = project_consumer_view(&sample_receipt).expect("project consumer view");
    assert_eq!(view.evaluation, "completed");
    assert!(!view.ordinary_eligibility);
    assert!(!view.effective_eligibility);
    assert!(!view.authorizes_merge);
    assert_eq!(view.obligations.len(), 2);
}

#[test]
fn single_finisher_never_reports_cross_implementation_agreement() {
    let run = axio_m0_harness::RawCandidateRun {
        exit_code: Some(0),
        raw_stdout: b"{}".to_vec(),
        raw_stdout_sha256: "abc".to_owned(),
        raw_stderr: Vec::new(),
        duration_micros: 10,
    };
    let mut one = BTreeMap::new();
    one.insert("only-one".to_owned(), (true, run));
    let single = compare_cross_implementation("success", &one);
    assert!(
        !single.semantic_agreement,
        "a single finisher has not been compared against another implementation"
    );
    assert!(
        !single.byte_identical,
        "a single finisher cannot establish cross-implementation byte identity"
    );
    assert_eq!(single.compared_count, 1);

    // Two finishers can agree pairwise while explicitly naming the missing third candidate.
    let run_a = axio_m0_harness::RawCandidateRun {
        exit_code: Some(0),
        raw_stdout: b"{}".to_vec(),
        raw_stdout_sha256: "abc".to_owned(),
        raw_stderr: Vec::new(),
        duration_micros: 10,
    };
    let mut pair = BTreeMap::new();
    pair.insert("cand-a".to_owned(), (true, run_a.clone()));
    pair.insert("cand-b".to_owned(), (true, run_a));
    let expected = vec![
        "cand-a".to_owned(),
        "cand-b".to_owned(),
        "cand-c".to_owned(),
    ];
    let pairwise =
        axio_m0_harness::compare_cross_implementation_with_expected("success", &pair, &expected);
    assert!(pairwise.semantic_agreement);
    assert!(pairwise.byte_identical);
    assert_eq!(pairwise.compared_count, 2);
    assert_eq!(pairwise.missing_candidates, vec!["cand-c"]);
}

#[test]
fn duplicate_candidate_ids_are_rejected_before_writing_artifacts() {
    let out_dir = tempfile::tempdir().unwrap();
    let target = out_dir.path().join("results");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_axio-m0-harness"))
        .args([
            "grade",
            "--repo",
            repo_root().to_str().unwrap(),
            "--out",
            target.to_str().unwrap(),
            "--candidate",
            "dup=python3 -c pass",
            "--candidate",
            "dup=python3 -c pass",
        ])
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "duplicate candidate IDs must fail closed"
    );
    assert!(
        !target.exists(),
        "duplicate candidate IDs must fail before creating output directory"
    );
}
