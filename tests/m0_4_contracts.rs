//! Verification of the M0.3 contract ADR package and M0.4 v1 normative contracts.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{cmp::Ordering, fmt::Write as _, fs, path::Path, process::Command};

const ADR_PATH: &str = "docs/adr/0001-m0-3-minimum-contract.md";
const CONTRACTS_README_PATH: &str = "contracts/v1/README.md";
const GRAPHQL_SDL_PATH: &str = "contracts/v1/axio-v1.graphql";
const GOLDEN_VECTORS_PATH: &str = "contracts/v1/golden-vectors.json";
const INDEPENDENT_VALIDATOR_PATH: &str = "contracts/v1/validate_independent.py";

const SCHEMA_FILES: [&str; 4] = [
    "contracts/v1/merge-input.schema.json",
    "contracts/v1/receipt.schema.json",
    "contracts/v1/evaluation-error.schema.json",
    "contracts/v1/in-toto-decision.schema.json",
];

const JCS_MIN_SAFE_INT: i64 = -9_007_199_254_740_991;
const JCS_MAX_SAFE_INT: i64 = 9_007_199_254_740_991;

fn assert_no_machine_paths(path: &str, text: &str) {
    assert!(
        !text.contains("/Users/") && !text.contains("/home/"),
        "{path} must not contain machine-local paths"
    );
}

fn load_json(path: &str) -> Value {
    let raw = fs::read_to_string(path).expect("contract JSON file must be readable");
    assert_no_machine_paths(path, &raw);
    serde_json::from_str(&raw).expect("contract JSON file must be valid JSON")
}

fn cmp_utf16(left: &str, right: &str) -> Ordering {
    left.encode_utf16().cmp(right.encode_utf16())
}

fn write_escaped_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{0009}' => out.push_str("\\t"),
            '\u{000A}' => out.push_str("\\n"),
            '\u{000C}' => out.push_str("\\f"),
            '\u{000D}' => out.push_str("\\r"),
            other if u32::from(other) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(other));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

fn canonicalize_jcs(value: &Value, out: &mut String) -> Result<(), String> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(num) => {
            if let Some(i) = num.as_i64() {
                if !(JCS_MIN_SAFE_INT..=JCS_MAX_SAFE_INT).contains(&i) {
                    return Err(format!("integer {i} outside IEEE-754 safe range"));
                }
                let _ = write!(out, "{i}");
            } else {
                return Err(format!(
                    "non-integer or out-of-range JSON number not supported in v1 JCS test: {num}"
                ));
            }
        }
        Value::String(text) => write_escaped_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                canonicalize_jcs(item, out)?;
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|left, right| cmp_utf16(left.0, right.0));
            out.push('{');
            for (idx, (key, val)) in entries.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_escaped_string(key, out);
                out.push(':');
                canonicalize_jcs(val, out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

#[test]
fn adr_records_all_eleven_m0_3_decisions_with_valid_ratification_status() {
    let md = fs::read_to_string(ADR_PATH).expect("ADR 0001 must exist");
    assert_no_machine_paths(ADR_PATH, &md);

    let is_proposed = md.contains("status: draft")
        && md.contains("**Status:** `proposed — awaiting owner sign-off`");
    let is_accepted = md.contains("status: accepted") && md.contains("**Status:** `accepted`");
    assert!(
        is_proposed ^ is_accepted,
        "{ADR_PATH} must have a consistent ratification status (either draft/proposed or accepted)"
    );

    let required_phrases = [
        "experiments/m0/REPORT.md",
        "experiments/m0/results/report.json",
        "axio-core",
        "GraphQL SDL",
        "JSON Schema 2020-12",
        "RFC 8785",
        "9_007_199_254_740_991",
        "in-toto Statement v1",
        "16 MiB",
        "--human",
        "nonwaivable",
        "GitHub",
        "flyingrobots/taskalisk",
    ];
    for phrase in required_phrases {
        assert!(md.contains(phrase), "{ADR_PATH} must reference {phrase:?}");
    }

    for n in 1..=11 {
        let heading_marker = format!("### Decision {n}:");
        assert!(
            md.contains(&heading_marker),
            "{ADR_PATH} must contain section {heading_marker:?}"
        );
    }
}

#[test]
fn contracts_readme_and_graphql_sdl_define_v1_surface() {
    let readme =
        fs::read_to_string(CONTRACTS_README_PATH).expect("contracts/v1/README.md must exist");
    assert_no_machine_paths(CONTRACTS_README_PATH, &readme);
    for phrase in [
        "axio.merge.input/1",
        "axio.merge.receipt/1",
        "axio.merge.error/1",
        "axio.merge.eval/1",
        "RFC 8785",
        "9_007_199_254_740_991",
        "16777216",
        "MAX_OBLIGATIONS",
        "MAX_OBSERVATIONS",
        "MAX_DEPENDENCY_DEPTH",
        "policy_digest",
        "evidence_manifest_digest",
    ] {
        assert!(
            readme.contains(phrase),
            "{CONTRACTS_README_PATH} must specify {phrase:?}"
        );
    }

    let sdl =
        fs::read_to_string(GRAPHQL_SDL_PATH).expect("contracts/v1/axio-v1.graphql must exist");
    assert_no_machine_paths(GRAPHQL_SDL_PATH, &sdl);
    for type_name in [
        "MergeInput",
        "Subject",
        "EvaluationContext",
        "TrustedProducerMap",
        "Policy",
        "ObligationSpec",
        "Observation",
        "ExceptionGrant",
        "MergeReceipt",
        "ObligationOutcome",
        "AppliedException",
        "EvaluationError",
    ] {
        assert!(
            sdl.contains(type_name),
            "{GRAPHQL_SDL_PATH} must declare {type_name:?}"
        );
    }
}

#[test]
fn all_v1_json_schemas_compile_under_2020_12() {
    for path in SCHEMA_FILES {
        let schema = load_json(path);
        assert_eq!(
            schema.get("$schema").and_then(Value::as_str),
            Some("https://json-schema.org/draft/2020-12/schema"),
            "{path} must declare JSON Schema 2020-12"
        );
        jsonschema::validator_for(&schema).unwrap_or_else(|err| {
            panic!("{path} failed to compile as a JSON Schema: {err}");
        });
    }
}

#[test]
fn golden_vectors_match_schemas_and_rfc8785_sha256_digests() {
    let payload = load_json(GOLDEN_VECTORS_PATH);
    let vectors = payload
        .get("vectors")
        .and_then(Value::as_array)
        .expect("golden-vectors.json must contain a vectors array");
    assert!(
        vectors.len() >= 5,
        "golden-vectors.json must contain at least 5 vectors"
    );

    let mut ids = Vec::new();
    for vector in vectors {
        let id = vector
            .get("id")
            .and_then(Value::as_str)
            .expect("each vector must have string id");
        ids.push(id.to_owned());

        let doc = vector
            .get("document")
            .expect("each vector must have document");
        let expected_canonical = vector
            .get("canonical_json")
            .and_then(Value::as_str)
            .expect("each vector must have canonical_json");
        let expected_sha256 = vector
            .get("sha256")
            .and_then(Value::as_str)
            .expect("each vector must have sha256");

        let mut actual_canonical = String::new();
        canonicalize_jcs(doc, &mut actual_canonical).unwrap_or_else(|err| {
            panic!("vector {id} failed JCS canonicalization: {err}");
        });
        assert_eq!(
            actual_canonical, expected_canonical,
            "vector {id} canonical_json mismatch"
        );

        let actual_sha256 = hex::encode(Sha256::digest(actual_canonical.as_bytes()));
        assert_eq!(
            actual_sha256, expected_sha256,
            "vector {id} sha256 mismatch"
        );

        if let Some(schema_name) = vector.get("schema_file").and_then(Value::as_str) {
            let schema_path = format!("contracts/v1/{schema_name}");
            let schema = load_json(&schema_path);
            let validator = jsonschema::validator_for(&schema).unwrap_or_else(|err| {
                panic!("failed to compile {schema_path}: {err}");
            });
            assert!(
                validator.is_valid(doc),
                "vector {id} failed validation against {schema_path}"
            );
        }
    }

    for required_id in [
        "merge-input-valid",
        "evidence-manifest",
        "positive-merge-receipt",
        "negative-merge-receipt",
        "exception-adjusted-receipt",
        "evaluation-error",
        "evaluation-error-pre-decode",
        "utf16-key-ordering",
        "in-toto-merge-decision",
        "merge-input-newer-incomplete-attempt",
        "evidence-manifest-newer-incomplete-attempt",
        "newer-incomplete-attempt-receipt",
    ] {
        assert!(
            ids.iter().any(|item| item == required_id),
            "golden-vectors.json must include vector {required_id:?}"
        );
    }

    let manifest_sha = vectors
        .iter()
        .find(|v| v.get("id").and_then(Value::as_str) == Some("evidence-manifest"))
        .and_then(|v| v.get("sha256"))
        .and_then(Value::as_str)
        .expect("evidence-manifest sha256");
    let pos_manifest_digest = vectors
        .iter()
        .find(|v| v.get("id").and_then(Value::as_str) == Some("positive-merge-receipt"))
        .and_then(|v| v.get("document"))
        .and_then(|d| d.get("evidence_manifest_digest"))
        .and_then(Value::as_str)
        .expect("positive-merge-receipt evidence_manifest_digest");
    assert_eq!(
        pos_manifest_digest, manifest_sha,
        "positive-merge-receipt evidence_manifest_digest must equal evidence-manifest sha256"
    );
}

#[test]
fn merge_input_schema_rejects_missing_fields_unsafe_ints_and_flat_producers() {
    let input_validator =
        jsonschema::validator_for(&load_json("contracts/v1/merge-input.schema.json"))
            .expect("compile merge-input schema");

    let missing_required = json!({
        "schema": "axio.merge.input/1",
        "subject": {
            "id": "S1"
        }
    });
    assert!(
        !input_validator.is_valid(&missing_required),
        "merge-input schema must reject missing required fields"
    );

    let unsafe_int_input = json!({
        "schema": "axio.merge.input/1",
        "subject": {
            "id": "S1",
            "repository": "flyingrobots/axio",
            "pull_request": 25,
            "target": "main",
            "base": "B1",
            "head": "H1",
            "integration": "I1"
        },
        "context": {
            "evaluation_tick": 9_007_199_254_740_992_i64,
            "window_start_tick": 80,
            "window_end_tick": 100,
            "trusted_producers": { "ci": ["runner"] },
            "trusted_grant_issuers": ["owner"]
        },
        "policy": {
            "id": "standard",
            "semantics": "axio.merge.eval/1",
            "required": ["ci"],
            "dependencies": {},
            "exception_allowed": false,
            "nonwaivable": ["ci"]
        },
        "observations": [],
        "grant": null
    });
    assert!(
        !input_validator.is_valid(&unsafe_int_input),
        "merge-input schema must reject integers outside ±(2^53 - 1)"
    );

    let flat_producers_input = json!({
        "schema": "axio.merge.input/1",
        "subject": {
            "id": "S1",
            "repository": "flyingrobots/axio",
            "pull_request": 25,
            "target": "main",
            "base": "B1",
            "head": "H1",
            "integration": "I1"
        },
        "context": {
            "evaluation_tick": 100,
            "window_start_tick": 80,
            "window_end_tick": 100,
            "trusted_producers": ["runner"],
            "trusted_grant_issuers": ["owner"]
        },
        "policy": {
            "id": "standard",
            "semantics": "axio.merge.eval/1",
            "required": ["ci"],
            "dependencies": {},
            "exception_allowed": false,
            "nonwaivable": ["ci"]
        },
        "observations": [],
        "grant": null
    });
    assert!(
        !input_validator.is_valid(&flat_producers_input),
        "merge-input schema must reject flat-array trusted_producers"
    );
}

#[test]
fn output_schemas_reject_extra_properties_and_wrong_discriminators() {
    let receipt_validator =
        jsonschema::validator_for(&load_json("contracts/v1/receipt.schema.json"))
            .expect("compile receipt schema");
    let error_validator =
        jsonschema::validator_for(&load_json("contracts/v1/evaluation-error.schema.json"))
            .expect("compile evaluation-error schema");
    let in_toto_validator =
        jsonschema::validator_for(&load_json("contracts/v1/in-toto-decision.schema.json"))
            .expect("compile in-toto-decision schema");

    // Unknown additional property in receipt
    let receipt_with_extra = json!({
        "schema": "axio.merge.receipt/1",
        "profile": "merge/1",
        "evaluator_semantics": "axio.merge.eval/1",
        "result_kind": "receipt",
        "subject_id": "S1",
        "policy_id": "standard",
        "policy_digest": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "evidence_manifest_digest": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "ordinary_eligibility": true,
        "effective_eligibility": true,
        "obligations": [],
        "exception": null,
        "unexpected_extra": true
    });
    assert!(
        !receipt_validator.is_valid(&receipt_with_extra),
        "receipt schema must reject unknown additional properties"
    );

    // 4. Wrong result_kind in evaluation error
    let wrong_error_kind = json!({
        "schema": "axio.merge.error/1",
        "evaluator_semantics": "axio.merge.eval/1",
        "result_kind": "receipt",
        "subject_id": "S1",
        "policy_id": "standard",
        "error_category": "policy.malformed",
        "reason": "policy.cycle"
    });
    assert!(
        !error_validator.is_valid(&wrong_error_kind),
        "evaluation-error schema must reject receipt result_kind"
    );

    // 5. Wrong predicateType in in-toto statement
    let wrong_in_toto = json!({
        "_type": "https://in-toto.io/Statement/v1",
        "subject": [{
            "name": "axio:subject:S1",
            "digest": { "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" }
        }],
        "predicateType": "https://example.invalid/wrong/v1",
        "predicate": {}
    });
    assert!(
        !in_toto_validator.is_valid(&wrong_in_toto),
        "in-toto-decision schema must reject wrong predicateType"
    );
}

#[test]
fn independent_python_validator_succeeds_offline_with_stdlib_only() {
    assert!(
        Path::new(INDEPENDENT_VALIDATOR_PATH).is_file(),
        "{INDEPENDENT_VALIDATOR_PATH} must exist"
    );
    let script = fs::read_to_string(INDEPENDENT_VALIDATOR_PATH)
        .expect("read contracts/v1/validate_independent.py");
    assert_no_machine_paths(INDEPENDENT_VALIDATOR_PATH, &script);
    assert!(
        !script.contains("experiments"),
        "independent validator must not import or reference experiments/"
    );

    let output = Command::new("python3")
        .arg(INDEPENDENT_VALIDATOR_PATH)
        .output()
        .expect("python3 must be available to run independent validator");
    assert!(
        output.status.success(),
        "validate_independent.py failed (status {:?}): stdout={} stderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
