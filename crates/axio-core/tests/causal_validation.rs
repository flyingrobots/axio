//! Conformance, boundary, Stage 1/2/3/5 validation, and stress tests for
//! `axio.evidence.causal/1` (`flyingrobots/axio#135`).
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use axio_core::{
    causal::{
        CAUSAL_ERROR_SCHEMA, CAUSAL_EVALUATOR_SEMANTICS, CAUSAL_INPUT_DIGEST_DOMAIN,
        CAUSAL_INPUT_SCHEMA, CAUSAL_LIMITS_V1, CAUSAL_POLICY_DIGEST_DOMAIN,
        CAUSAL_PROJECTION_DIGEST_DOMAIN, CAUSAL_RECEIPT_DIGEST_DOMAIN, CAUSAL_RESULT_KIND_ERROR,
        CAUSAL_SNAPSHOT_DIGEST_DOMAIN, CausalDiagnostic, CausalValidationError, DiagnosticCode,
        MAX_CAUSAL_EDGES, MAX_CAUSAL_EVENTS, MAX_CAUSAL_GRAPHS, MAX_CAUSAL_INPUT_BYTES,
        MAX_CAUSAL_JSON_NESTING, MAX_CAUSAL_OUTPUT_BYTES, RecipientAnchors, TypedGraphKey,
        ValidationStage, cmp_utf8_bytes, compute_domain_digest, encode_bounded_canonical_jcs,
        parse_strict_causal_json, validate_causal_input_bytes,
        validate_causal_input_bytes_with_limits,
    },
    jcs::{encode_value_jcs, sha256_hex},
};
use serde_json::{Value, json};
use std::{
    cmp::Ordering,
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn load_contract_json(filename: &str) -> Value {
    let path = repo_root().join("contracts/v1").join(filename);
    let raw = fs::read_to_string(&path).expect("contract file must exist");
    serde_json::from_str(&raw).expect("contract file must be valid JSON")
}

fn error_schema_validator() -> jsonschema::Validator {
    let schema = load_contract_json("causal-validation-error.schema.json");
    jsonschema::validator_for(&schema).expect("compile error schema")
}

fn input_schema_validator() -> jsonschema::Validator {
    let schema = load_contract_json("causal-input.schema.json");
    jsonschema::validator_for(&schema).expect("compile input schema")
}

fn str_set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn default_anchors() -> RecipientAnchors {
    RecipientAnchors {
        trusted_policy_id: "policy/patch/1".to_owned(),
        evaluation_instant: 1_700_000_000,
        trusted_adapters: str_set(&["desk-adapter/1"]),
        expected_subject_ref: "patch/42".to_owned(),
        expected_frontier_ref: "frontier/f1".to_owned(),
        expected_selected_tips: str_set(&["tip-laptop-1", "tip-laptop-2"]),
        required_scopes: str_set(&["review", "challenge"]),
    }
}

/// Independent test-side projection digest helper (mirrors the normative
/// `axio.evidence.causal.projection/1` preimage without sharing production normalizers).
fn compute_test_projection_digest(graphs: &[Value]) -> String {
    let mut norm_graphs: Vec<Value> = graphs
        .iter()
        .map(|g| {
            let mut records: Vec<Value> = g["records"]
                .as_array()
                .expect("records array")
                .iter()
                .map(|r| {
                    let mut parents: Vec<String> = r["parents"]
                        .as_array()
                        .expect("parents array")
                        .iter()
                        .map(|p| p.as_str().expect("parent str").to_owned())
                        .collect();
                    parents.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
                    json!({
                        "event_id": r["event_id"],
                        "producer": r["producer"],
                        "reviewed_basis": r["reviewed_basis"],
                        "kind": r["kind"],
                        "payload_ref": r["payload_ref"],
                        "evidence_ref": r["evidence_ref"],
                        "parents": parents,
                    })
                })
                .collect();
            records.sort_by(|a, b| {
                a["event_id"]
                    .as_str()
                    .unwrap()
                    .as_bytes()
                    .cmp(b["event_id"].as_str().unwrap().as_bytes())
                    .then_with(|| {
                        a["producer"]
                            .as_str()
                            .unwrap()
                            .as_bytes()
                            .cmp(b["producer"].as_str().unwrap().as_bytes())
                    })
            });
            json!({
                "graph_key": g["graph_key"],
                "subject_ref": g["subject_ref"],
                "frontier_ref": g["frontier_ref"],
                "admission_ref": g["admission_ref"],
                "records": records,
            })
        })
        .collect();
    norm_graphs.sort_by(|a, b| {
        let a_key = a.get("graph_key").unwrap();
        let b_key = b.get("graph_key").unwrap();
        a_key
            .get("kind")
            .and_then(Value::as_str)
            .unwrap()
            .as_bytes()
            .cmp(
                b_key
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap()
                    .as_bytes(),
            )
            .then_with(|| {
                a_key
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap()
                    .as_bytes()
                    .cmp(b_key.get("id").and_then(Value::as_str).unwrap().as_bytes())
            })
    });
    let preimage = json!({
        "domain": CAUSAL_PROJECTION_DIGEST_DOMAIN,
        "schema": CAUSAL_INPUT_SCHEMA,
        "graphs": norm_graphs,
    });
    let canonical = encode_value_jcs(&preimage).expect("jcs preimage");
    sha256_hex(canonical.as_bytes())
}

fn make_record(id: &str, parents: &[&str]) -> Value {
    json!({
        "event_id": id,
        "producer": "alice",
        "reviewed_basis": "commit/aaa",
        "kind": "approval",
        "payload_ref": format!("blob/{id}"),
        "evidence_ref": format!("ev/{id}"),
        "parents": parents,
    })
}

fn make_graph(kind: &str, id: &str, records: Vec<Value>) -> Value {
    json!({
        "graph_key": { "kind": kind, "id": id },
        "subject_ref": "patch/42",
        "frontier_ref": "frontier/f1",
        "admission_ref": "adm/1",
        "records": Value::Array(records),
    })
}

fn build_valid_input(graphs: Vec<Value>) -> Value {
    let digest = compute_test_projection_digest(&graphs);
    json!({
        "schema": CAUSAL_INPUT_SCHEMA,
        "admission": {
            "admission_ref": "adm/1",
            "source_law": "git.dag/1",
            "source_schema": "desk.patch.history/1",
            "subject_ref": "patch/42",
            "frontier_ref": "frontier/f1",
            "selected_tips": ["tip-laptop-1", "tip-laptop-2"],
            "scope_inventory": ["review", "challenge"],
            "coverage": "complete",
            "projection_digest": digest,
            "adapter_id": "desk-adapter/1",
        },
        "graphs": Value::Array(graphs),
    })
}

fn assert_valid_error_envelope(err: &CausalValidationError) {
    let bytes = err
        .encode_canonical_bytes(MAX_CAUSAL_OUTPUT_BYTES)
        .expect("error must encode within output cap");
    let text = std::str::from_utf8(&bytes).expect("utf8 error");
    let val: Value = serde_json::from_str(text).expect("valid error json");
    let validator = error_schema_validator();
    assert!(
        validator.is_valid(&val),
        "error failed causal-validation-error.schema.json: {text}"
    );
    assert_eq!(err.schema, CAUSAL_ERROR_SCHEMA);
    assert_eq!(err.evaluator_semantics, CAUSAL_EVALUATOR_SEMANTICS);
    assert_eq!(err.result_kind, CAUSAL_RESULT_KIND_ERROR);
    // Stage 5: zero parser offsets, line/column numbers, or array positions.
    for forbidden in ["line ", "column ", "offset", "byte ", "graphs[", "records["] {
        assert!(
            !text.contains(forbidden),
            "canonical diagnostic must not expose {forbidden:?}: {text}"
        );
    }
}

#[test]
fn closed_causal_schemas_compile_and_reject_unknown_fields_and_bad_discriminators() {
    // Oracle: contracts/v1/causal-input.schema.json & causal-validation-error.schema.json.
    let input_val = input_schema_validator();
    let error_val = error_schema_validator();

    let mut valid_input = build_valid_input(vec![make_graph("review", "alice", vec![])]);
    assert!(input_val.is_valid(&valid_input));

    valid_input
        .as_object_mut()
        .unwrap()
        .insert("extra".to_owned(), json!(true));
    assert!(
        !input_val.is_valid(&valid_input),
        "closed causal-input schema must reject unknown root properties"
    );

    let wrong_err = json!({
        "schema": CAUSAL_ERROR_SCHEMA,
        "evaluator_semantics": CAUSAL_EVALUATOR_SEMANTICS,
        "result_kind": "receipt",
        "diagnostics": [{
            "stage": 1,
            "code": "input.invalid_json",
            "graph_key": null,
            "id": null,
            "related_id": null
        }]
    });
    assert!(
        !error_val.is_valid(&wrong_err),
        "causal-validation-error schema must reject receipt result_kind"
    );
}

#[test]
fn golden_vectors_match_independent_canonical_jcs_and_versioned_digests() {
    // Oracle: independent Python 3 stdlib corpus in contracts/v1/causal-golden-vectors.json.
    let corpus = load_contract_json("causal-golden-vectors.json");
    let input_validator = input_schema_validator();
    let error_validator = error_schema_validator();

    let input_vectors = corpus["input_vectors"].as_array().expect("input_vectors");
    assert!(input_vectors.len() >= 2);

    for vec_entry in input_vectors {
        let id = vec_entry["id"].as_str().unwrap();
        let doc = &vec_entry["input_document"];
        assert!(
            input_validator.is_valid(doc),
            "golden input vector {id} must satisfy causal-input.schema.json"
        );
        let adm = &doc["admission"];
        let anchors = RecipientAnchors {
            trusted_policy_id: "policy/golden/1".to_owned(),
            evaluation_instant: 100,
            trusted_adapters: str_set(&[adm["adapter_id"].as_str().unwrap()]),
            expected_subject_ref: adm["subject_ref"].as_str().unwrap().to_owned(),
            expected_frontier_ref: adm["frontier_ref"].as_str().unwrap().to_owned(),
            expected_selected_tips: adm["selected_tips"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_owned())
                .collect(),
            required_scopes: adm["scope_inventory"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_owned())
                .collect(),
        };
        let raw_bytes = serde_json::to_vec(doc).unwrap();
        let validated = validate_causal_input_bytes(&raw_bytes, &anchors)
            .unwrap_or_else(|err| panic!("golden vector {id} failed validation: {err:?}"));

        let expected_jcs = vec_entry["canonical_json"].as_str().unwrap();
        let expected_proj = vec_entry["projection_digest"].as_str().unwrap();
        let expected_input = vec_entry["input_digest"].as_str().unwrap();
        assert_eq!(
            std::str::from_utf8(validated.canonical_bytes()).unwrap(),
            expected_jcs,
            "vector {id} canonical JCS mismatch"
        );
        assert_eq!(
            validated.projection_digest(),
            expected_proj,
            "vector {id} projection_digest mismatch"
        );
        assert_eq!(
            validated.input_digest(),
            expected_input,
            "vector {id} input_digest mismatch"
        );
    }

    let error_vectors = corpus["error_vectors"].as_array().expect("error_vectors");
    assert_ne!(error_vectors.len(), 0);
    for err_entry in error_vectors {
        let id = err_entry["id"].as_str().unwrap();
        let doc = &err_entry["document"];
        assert!(
            error_validator.is_valid(doc),
            "golden error vector {id} must satisfy causal-validation-error.schema.json"
        );
        let parsed: CausalValidationError = serde_json::from_value(doc.clone()).unwrap();
        let canonical = parsed
            .encode_canonical_bytes(MAX_CAUSAL_OUTPUT_BYTES)
            .unwrap();
        let expected_jcs = err_entry["canonical_json"].as_str().unwrap();
        let expected_sha = err_entry["sha256"].as_str().unwrap();
        assert_eq!(std::str::from_utf8(&canonical).unwrap(), expected_jcs);
        assert_eq!(sha256_hex(&canonical), expected_sha);
    }
}

#[test]
fn shuffled_valid_graphs_produce_identical_normalized_bytes_and_utf8_order() {
    // Oracle: docs/rfc/causal-evidence/README.md ("Determinism and verification"):
    // U+E000 (0xEE 0x80 0x80) < U+10000 (0xF0 0x90 0x80 0x80) in unsigned UTF-8 byte order.
    let bmp = "\u{E000}";
    let sup = "\u{10000}";
    assert_eq!(cmp_utf8_bytes(bmp, sup), Ordering::Less);

    let g_bmp = make_graph(
        "review",
        &format!("k-{bmp}"),
        vec![
            make_record(&format!("e-{bmp}"), &[]),
            make_record(&format!("e-{sup}"), &[]),
            make_record("join", &[&format!("e-{bmp}"), &format!("e-{sup}")]),
        ],
    );
    let g_sup = make_graph(
        "review",
        &format!("k-{sup}"),
        vec![make_record("solo", &[])],
    );

    let doc_a = build_valid_input(vec![g_bmp, g_sup]);
    let g_bmp_rev = make_graph(
        "review",
        &format!("k-{bmp}"),
        vec![
            make_record("join", &[&format!("e-{sup}"), &format!("e-{bmp}")]),
            make_record(&format!("e-{sup}"), &[]),
            make_record(&format!("e-{bmp}"), &[]),
        ],
    );
    let g_sup_rev = make_graph(
        "review",
        &format!("k-{sup}"),
        vec![make_record("solo", &[])],
    );
    let mut doc_b = build_valid_input(vec![g_sup_rev, g_bmp_rev]);
    doc_b["admission"]["selected_tips"] = json!(["tip-laptop-2", "tip-laptop-1"]);
    doc_b["admission"]["scope_inventory"] = json!(["challenge", "review"]);

    let anchors = default_anchors();
    let res_a =
        validate_causal_input_bytes(&serde_json::to_vec(&doc_a).unwrap(), &anchors).unwrap();
    let res_b =
        validate_causal_input_bytes(&serde_json::to_vec(&doc_b).unwrap(), &anchors).unwrap();

    assert_eq!(res_a.canonical_bytes(), res_b.canonical_bytes());
    assert_eq!(res_a.projection_digest(), res_b.projection_digest());
    assert_eq!(res_a.input_digest(), res_b.input_digest());

    // Verify unsigned UTF-8 byte order (U+E000 before U+10000) in normalized graphs, records, and parents.
    let norm = res_a.normalized();
    assert_eq!(norm.graphs[0].graph_key.id, format!("k-{bmp}"));
    assert_eq!(norm.graphs[1].graph_key.id, format!("k-{sup}"));
    assert_eq!(norm.graphs[0].records[0].event_id, format!("e-{bmp}"));
    assert_eq!(norm.graphs[0].records[1].event_id, format!("e-{sup}"));
    assert_eq!(
        norm.graphs[0].records[2].parents,
        vec![format!("e-{bmp}"), format!("e-{sup}")]
    );
}

#[test]
fn versioned_digest_domains_are_distinct_and_non_colliding() {
    // Oracle: docs/rfc/causal-evidence/README.md ("Determinism and verification").
    let payload = json!({"subject": "patch/42", "version": 1});
    let domains = [
        CAUSAL_INPUT_DIGEST_DOMAIN,
        CAUSAL_PROJECTION_DIGEST_DOMAIN,
        CAUSAL_POLICY_DIGEST_DOMAIN,
        CAUSAL_SNAPSHOT_DIGEST_DOMAIN,
        CAUSAL_RECEIPT_DIGEST_DOMAIN,
    ];
    let mut digests = BTreeSet::new();
    for domain in domains {
        let digest = compute_domain_digest(domain, &payload, MAX_CAUSAL_OUTPUT_BYTES).unwrap();
        assert_eq!(digest.len(), 64);
        assert!(
            digest
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        );
        assert!(
            digests.insert(digest),
            "domain {domain} collided with another domain digest"
        );
    }
    assert_eq!(digests.len(), 5);
}

#[test]
fn stage1_rejects_wire_hazards_canonically_without_exposing_offsets() {
    let anchors = default_anchors();

    // Invalid UTF-8
    let err_utf8 = validate_causal_input_bytes(&[0xFF, 0xFE], &anchors).unwrap_err();
    assert_valid_error_envelope(&err_utf8);
    assert_eq!(err_utf8.codes(), vec![DiagnosticCode::InputInvalidUtf8]);

    // Invalid JSON syntax
    let err_json = validate_causal_input_bytes(b"{not-json", &anchors).unwrap_err();
    assert_valid_error_envelope(&err_json);
    assert_eq!(err_json.codes(), vec![DiagnosticCode::InputInvalidJson]);

    // Duplicate object members (permutation-invariant order)
    let dup_a = br#"{"z":1,"z":2,"a":1,"a":2}"#;
    let dup_b = br#"{"a":2,"a":1,"z":2,"z":1}"#;
    let err_dup_a = validate_causal_input_bytes(dup_a, &anchors).unwrap_err();
    let err_dup_b = validate_causal_input_bytes(dup_b, &anchors).unwrap_err();
    assert_valid_error_envelope(&err_dup_a);
    assert_eq!(err_dup_a, err_dup_b);
    assert_eq!(
        err_dup_a.codes(),
        vec![
            DiagnosticCode::InputDuplicateKey,
            DiagnosticCode::InputDuplicateKey
        ]
    );
    assert_eq!(err_dup_a.diagnostics()[0].id.as_deref(), Some("a"));
    assert_eq!(err_dup_a.diagnostics()[1].id.as_deref(), Some("z"));

    // Unsupported version
    let mut wrong_ver = build_valid_input(vec![]);
    wrong_ver["schema"] = json!("axio.evidence.causal/2");
    let err_ver = validate_causal_input_bytes(&serde_json::to_vec(&wrong_ver).unwrap(), &anchors)
        .unwrap_err();
    assert_valid_error_envelope(&err_ver);
    assert_eq!(
        err_ver.codes(),
        vec![DiagnosticCode::InputUnsupportedVersion]
    );

    // Unknown field
    let mut unknown = build_valid_input(vec![]);
    unknown
        .as_object_mut()
        .unwrap()
        .insert("sneaky".to_owned(), json!("x"));
    let err_unk =
        validate_causal_input_bytes(&serde_json::to_vec(&unknown).unwrap(), &anchors).unwrap_err();
    assert_valid_error_envelope(&err_unk);
    assert_eq!(err_unk.codes(), vec![DiagnosticCode::InputUnknownField]);
    assert_eq!(err_unk.diagnostics()[0].id.as_deref(), Some("sneaky"));

    // Float and unsafe integer and reserved serde key
    let err_float = parse_strict_causal_json(br#"{"v":1.5}"#, CAUSAL_LIMITS_V1).unwrap_err();
    assert_eq!(
        err_float.codes(),
        vec![DiagnosticCode::InputNonIntegerFloat]
    );
    let err_unsafe =
        parse_strict_causal_json(br#"{"v":9007199254740992}"#, CAUSAL_LIMITS_V1).unwrap_err();
    assert_eq!(err_unsafe.codes(), vec![DiagnosticCode::InputUnsafeInteger]);
    let err_reserved =
        parse_strict_causal_json(br#"{"$serde_json::private::Number":"1"}"#, CAUSAL_LIMITS_V1)
            .unwrap_err();
    assert_eq!(err_reserved.codes(), vec![DiagnosticCode::InputReservedKey]);
}

#[test]
fn stage1_raw_input_bytes_boundary_minus_one_equal_plus_one() {
    // Oracle: docs/adr/causal-evidence/boundary.md Table 2 (8 MiB = 8,388,608 bytes).
    assert_eq!(MAX_CAUSAL_INPUT_BYTES, 8 * 1024 * 1024);
    let anchors = default_anchors();
    let base = serde_json::to_vec(&build_valid_input(vec![])).unwrap();
    assert!(base.len() < MAX_CAUSAL_INPUT_BYTES);

    let mut at_minus_one = base.clone();
    at_minus_one.resize(MAX_CAUSAL_INPUT_BYTES - 1, b' ');
    assert!(validate_causal_input_bytes(&at_minus_one, &anchors).is_ok());

    let mut at_limit = base.clone();
    at_limit.resize(MAX_CAUSAL_INPUT_BYTES, b' ');
    assert!(validate_causal_input_bytes(&at_limit, &anchors).is_ok());

    // Append invalid UTF-8 at limit + 1 to prove byte bound fires BEFORE UTF-8 / JSON decode.
    let mut at_plus_one = at_limit;
    at_plus_one.push(0xFF);
    assert_eq!(at_plus_one.len(), MAX_CAUSAL_INPUT_BYTES + 1);
    let err = validate_causal_input_bytes(&at_plus_one, &anchors).unwrap_err();
    assert_valid_error_envelope(&err);
    assert_eq!(err.codes(), vec![DiagnosticCode::LimitInputBytesExceeded]);
}

#[test]
fn stage1_json_nesting_depth_boundary_minus_one_equal_plus_one_and_hostile_depth() {
    // Oracle: docs/adr/causal-evidence/boundary.md Table 2 (32 nesting levels).
    assert_eq!(MAX_CAUSAL_JSON_NESTING, 32);
    let make_nested = |depth: usize| -> Vec<u8> {
        let mut s = String::with_capacity(depth * 2 + 1);
        for _ in 0..depth {
            s.push('[');
        }
        s.push('0');
        for _ in 0..depth {
            s.push(']');
        }
        s.into_bytes()
    };

    assert!(parse_strict_causal_json(&make_nested(31), CAUSAL_LIMITS_V1).is_ok());
    assert!(parse_strict_causal_json(&make_nested(32), CAUSAL_LIMITS_V1).is_ok());

    let err_33 = parse_strict_causal_json(&make_nested(33), CAUSAL_LIMITS_V1).unwrap_err();
    assert_valid_error_envelope(&err_33);
    assert_eq!(
        err_33.codes(),
        vec![DiagnosticCode::LimitJsonNestingExceeded]
    );

    // Hostile 10,000-deep nesting must be rejected iteratively without stack overflow.
    let err_hostile = parse_strict_causal_json(&make_nested(10_000), CAUSAL_LIMITS_V1).unwrap_err();
    assert_eq!(
        err_hostile.codes(),
        vec![DiagnosticCode::LimitJsonNestingExceeded]
    );

    // Truncated `\u` escape right before a closing quote must not swallow subsequent `[` nesting.
    let mut truncated_escape = br#"["\u00""#.to_vec();
    truncated_escape.extend(std::iter::repeat_n(b'[', 40));
    let err_trunc = parse_strict_causal_json(&truncated_escape, CAUSAL_LIMITS_V1).unwrap_err();
    assert_eq!(
        err_trunc.codes(),
        vec![DiagnosticCode::LimitJsonNestingExceeded]
    );

    // Also test full pipeline around lawful depth 6 (root -> graphs -> graph -> records -> record -> parents).
    let anchors = default_anchors();
    let payload = serde_json::to_vec(&build_valid_input(vec![make_graph(
        "review",
        "alice",
        vec![make_record("e0", &[])],
    )]))
    .unwrap();
    let mut lim = CAUSAL_LIMITS_V1;
    lim.max_json_nesting = 7;
    assert!(validate_causal_input_bytes_with_limits(&payload, &anchors, lim).is_ok());
    lim.max_json_nesting = 6;
    assert!(validate_causal_input_bytes_with_limits(&payload, &anchors, lim).is_ok());
    lim.max_json_nesting = 5;
    let err_pipe = validate_causal_input_bytes_with_limits(&payload, &anchors, lim).unwrap_err();
    assert_eq!(
        err_pipe.codes(),
        vec![DiagnosticCode::LimitJsonNestingExceeded]
    );
}

#[test]
fn stage1_graph_count_boundary_minus_one_equal_plus_one() {
    // Oracle: docs/adr/causal-evidence/boundary.md Table 2 (1,024 graphs).
    assert_eq!(MAX_CAUSAL_GRAPHS, 1_024);
    let anchors = default_anchors();
    let make_graphs = |count: usize| -> Vec<u8> {
        let graphs: Vec<Value> = (0..count)
            .map(|i| make_graph("review", &format!("g{i:04}"), vec![]))
            .collect();
        serde_json::to_vec(&build_valid_input(graphs)).unwrap()
    };

    let ok_minus =
        validate_causal_input_bytes(&make_graphs(MAX_CAUSAL_GRAPHS - 1), &anchors).unwrap();
    assert_eq!(ok_minus.graph_count(), MAX_CAUSAL_GRAPHS - 1);

    let ok_eq = validate_causal_input_bytes(&make_graphs(MAX_CAUSAL_GRAPHS), &anchors).unwrap();
    assert_eq!(ok_eq.graph_count(), MAX_CAUSAL_GRAPHS);

    let err_plus =
        validate_causal_input_bytes(&make_graphs(MAX_CAUSAL_GRAPHS + 1), &anchors).unwrap_err();
    assert_valid_error_envelope(&err_plus);
    assert_eq!(
        err_plus.codes(),
        vec![DiagnosticCode::LimitGraphCountExceeded]
    );
}

#[test]
fn stage1_event_count_boundary_minus_one_equal_plus_one() {
    // Oracle: docs/adr/causal-evidence/boundary.md Table 2 (4,096 events).
    assert_eq!(MAX_CAUSAL_EVENTS, 4_096);
    let anchors = default_anchors();
    let make_events = |count: usize| -> Vec<u8> {
        let records: Vec<Value> = (0..count)
            .map(|i| make_record(&format!("e{i:04}"), &[]))
            .collect();
        serde_json::to_vec(&build_valid_input(vec![make_graph(
            "review", "alice", records,
        )]))
        .unwrap()
    };

    let ok_minus =
        validate_causal_input_bytes(&make_events(MAX_CAUSAL_EVENTS - 1), &anchors).unwrap();
    assert_eq!(ok_minus.total_events(), MAX_CAUSAL_EVENTS - 1);

    let ok_eq = validate_causal_input_bytes(&make_events(MAX_CAUSAL_EVENTS), &anchors).unwrap();
    assert_eq!(ok_eq.total_events(), MAX_CAUSAL_EVENTS);

    let err_plus =
        validate_causal_input_bytes(&make_events(MAX_CAUSAL_EVENTS + 1), &anchors).unwrap_err();
    assert_valid_error_envelope(&err_plus);
    assert_eq!(
        err_plus.codes(),
        vec![DiagnosticCode::LimitEventCountExceeded]
    );
}

#[test]
fn stage1_edge_count_boundary_minus_one_equal_plus_one() {
    // Oracle: docs/adr/causal-evidence/boundary.md Table 2 (16,384 edges).
    // Valid transitive-reduced complete bipartite join K_{128, 128} has 256 nodes and 16,384 edges.
    assert_eq!(MAX_CAUSAL_EDGES, 16_384);
    let anchors = default_anchors();
    let roots: Vec<String> = (0..128).map(|i| format!("r{i:03}")).collect();
    let root_refs: Vec<&str> = roots.iter().map(String::as_str).collect();

    let make_bipartite = |edge_count: usize| -> Vec<u8> {
        let mut records: Vec<Value> = roots.iter().map(|r| make_record(r, &[])).collect();
        let full_joins = edge_count / 128;
        let rem = edge_count % 128;
        for j in 0..full_joins {
            records.push(make_record(&format!("j{j:03}"), &root_refs));
        }
        if rem > 0 {
            records.push(make_record(&format!("j{full_joins:03}"), &root_refs[..rem]));
        }
        serde_json::to_vec(&build_valid_input(vec![make_graph(
            "review", "dense", records,
        )]))
        .unwrap()
    };

    let ok_minus =
        validate_causal_input_bytes(&make_bipartite(MAX_CAUSAL_EDGES - 1), &anchors).unwrap();
    assert_eq!(ok_minus.total_edges(), MAX_CAUSAL_EDGES - 1);

    let ok_eq = validate_causal_input_bytes(&make_bipartite(MAX_CAUSAL_EDGES), &anchors).unwrap();
    assert_eq!(ok_eq.total_edges(), MAX_CAUSAL_EDGES);

    let err_plus =
        validate_causal_input_bytes(&make_bipartite(MAX_CAUSAL_EDGES + 1), &anchors).unwrap_err();
    assert_valid_error_envelope(&err_plus);
    assert_eq!(
        err_plus.codes(),
        vec![DiagnosticCode::LimitEdgeCountExceeded]
    );
}

#[test]
fn output_serialization_byte_limit_minus_one_equal_plus_one_and_stage_precedence() {
    // Oracle: docs/adr/causal-evidence/boundary.md Table 2 (16 MiB = 16,777,216 bytes).
    assert_eq!(MAX_CAUSAL_OUTPUT_BYTES, 16 * 1024 * 1024);
    // JCS of a JSON string `"a...a"` has length payload.len() + 2.
    let s_minus = "a".repeat(MAX_CAUSAL_OUTPUT_BYTES - 3);
    let out_minus = encode_bounded_canonical_jcs(&s_minus, MAX_CAUSAL_OUTPUT_BYTES).unwrap();
    assert_eq!(out_minus.len(), MAX_CAUSAL_OUTPUT_BYTES - 1);

    let s_eq = "a".repeat(MAX_CAUSAL_OUTPUT_BYTES - 2);
    let out_eq = encode_bounded_canonical_jcs(&s_eq, MAX_CAUSAL_OUTPUT_BYTES).unwrap();
    assert_eq!(out_eq.len(), MAX_CAUSAL_OUTPUT_BYTES);

    let s_plus = "a".repeat(MAX_CAUSAL_OUTPUT_BYTES - 1);
    let err_plus = encode_bounded_canonical_jcs(&s_plus, MAX_CAUSAL_OUTPUT_BYTES).unwrap_err();
    assert_valid_error_envelope(&err_plus);
    assert_eq!(
        err_plus.codes(),
        vec![DiagnosticCode::LimitOutputBytesExceeded]
    );

    // Stage 1-3 validation failures take precedence over canonical output overflow.
    let anchors = default_anchors();
    let cyclic = build_valid_input(vec![make_graph(
        "review",
        "alice",
        vec![make_record("e0", &["e1"]), make_record("e1", &["e0"])],
    )]);
    let mut tiny_output_limit = CAUSAL_LIMITS_V1;
    tiny_output_limit.max_output_bytes = 16;
    let err = validate_causal_input_bytes_with_limits(
        &serde_json::to_vec(&cyclic).unwrap(),
        &anchors,
        tiny_output_limit,
    )
    .unwrap_err();
    assert_eq!(err.codes(), vec![DiagnosticCode::GraphCycleDetected]);

    // Valid input with tiny max_output_bytes fails deterministically with output overflow.
    let valid = build_valid_input(vec![]);
    let err_out = validate_causal_input_bytes_with_limits(
        &serde_json::to_vec(&valid).unwrap(),
        &anchors,
        tiny_output_limit,
    )
    .unwrap_err();
    assert_eq!(
        err_out.codes(),
        vec![DiagnosticCode::LimitOutputBytesExceeded]
    );
}

#[test]
fn stage2_admission_manifest_rejects_mismatches_partial_coverage_and_substitution() {
    let anchors = default_anchors();
    let valid_doc = build_valid_input(vec![make_graph(
        "review",
        "alice",
        vec![make_record("e0", &[])],
    )]);

    // Partial coverage refusal
    let mut partial = valid_doc.clone();
    partial["admission"]["coverage"] = json!("partial");
    let err =
        validate_causal_input_bytes(&serde_json::to_vec(&partial).unwrap(), &anchors).unwrap_err();
    assert_valid_error_envelope(&err);
    assert_eq!(err.codes(), vec![DiagnosticCode::AdmissionPartialCoverage]);

    // Missing selected tip
    let mut missing_tip = valid_doc.clone();
    missing_tip["admission"]["selected_tips"] = json!(["tip-laptop-1"]);
    let err = validate_causal_input_bytes(&serde_json::to_vec(&missing_tip).unwrap(), &anchors)
        .unwrap_err();
    assert_eq!(
        err.codes(),
        vec![DiagnosticCode::AdmissionMissingSelectedTip]
    );
    assert_eq!(err.diagnostics()[0].id.as_deref(), Some("tip-laptop-2"));

    // Substituted projection digest
    let mut bad_digest = valid_doc.clone();
    bad_digest["admission"]["projection_digest"] = json!("0".repeat(64));
    let err = validate_causal_input_bytes(&serde_json::to_vec(&bad_digest).unwrap(), &anchors)
        .unwrap_err();
    assert_eq!(
        err.codes(),
        vec![DiagnosticCode::AdmissionProjectionDigestMismatch]
    );

    // Subject mismatch, frontier mismatch, untrusted adapter, graph admission_ref mismatch
    let mut bad_meta = valid_doc.clone();
    bad_meta["admission"]["adapter_id"] = json!("rogue-adapter/1");
    bad_meta["admission"]["subject_ref"] = json!("patch/999");
    bad_meta["admission"]["frontier_ref"] = json!("frontier/wrong");
    bad_meta["graphs"][0]["admission_ref"] = json!("adm/other");
    let err =
        validate_causal_input_bytes(&serde_json::to_vec(&bad_meta).unwrap(), &anchors).unwrap_err();
    assert_valid_error_envelope(&err);
    assert!(
        err.codes()
            .contains(&DiagnosticCode::AdmissionUntrustedAdapter)
    );
    assert!(
        err.codes()
            .contains(&DiagnosticCode::AdmissionSubjectMismatch)
    );
    assert!(
        err.codes()
            .contains(&DiagnosticCode::AdmissionFrontierMismatch)
    );
    assert!(
        err.codes()
            .contains(&DiagnosticCode::AdmissionManifestRefMismatch)
    );

    // Duplicate selected tips, duplicate scopes, and missing required scopes
    let mut dup_sets = valid_doc.clone();
    dup_sets["admission"]["selected_tips"] =
        json!(["tip-laptop-1", "tip-laptop-1", "tip-laptop-2"]);
    dup_sets["admission"]["scope_inventory"] = json!(["review", "review"]);
    let err_sets =
        validate_causal_input_bytes(&serde_json::to_vec(&dup_sets).unwrap(), &anchors).unwrap_err();
    assert_valid_error_envelope(&err_sets);
    assert_eq!(
        err_sets.codes(),
        vec![
            DiagnosticCode::AdmissionDuplicateScope,
            DiagnosticCode::AdmissionDuplicateSelectedTip,
            DiagnosticCode::AdmissionMissingScope,
        ]
    );

    // Invalid recipient anchors (empty expected_selected_tips)
    let mut bad_anchors = anchors;
    bad_anchors.expected_selected_tips.clear();
    let err = validate_causal_input_bytes(&serde_json::to_vec(&valid_doc).unwrap(), &bad_anchors)
        .unwrap_err();
    assert_eq!(err.codes(), vec![DiagnosticCode::AdmissionInvalidAnchors]);
}

#[test]
fn stage3_rejects_duplicates_self_loops_dangling_and_cross_key_edges_without_repair() {
    let anchors = default_anchors();

    // Duplicate typed graph key
    let dup_key = build_valid_input(vec![
        make_graph("review", "alice", vec![make_record("e0", &[])]),
        make_graph("review", "alice", vec![make_record("e1", &[])]),
    ]);
    let err =
        validate_causal_input_bytes(&serde_json::to_vec(&dup_key).unwrap(), &anchors).unwrap_err();
    assert_valid_error_envelope(&err);
    assert_eq!(err.codes(), vec![DiagnosticCode::GraphDuplicateGraphKey]);

    // Duplicate event ID within graph
    let dup_ev_in = build_valid_input(vec![make_graph(
        "review",
        "alice",
        vec![make_record("e0", &[]), make_record("e0", &[])],
    )]);
    let err = validate_causal_input_bytes(&serde_json::to_vec(&dup_ev_in).unwrap(), &anchors)
        .unwrap_err();
    assert_eq!(err.codes(), vec![DiagnosticCode::GraphDuplicateEventId]);

    // Duplicate event ID across graphs
    let dup_ev_across = build_valid_input(vec![
        make_graph("review", "alice", vec![make_record("shared", &[])]),
        make_graph("challenge", "sec", vec![make_record("shared", &[])]),
    ]);
    let err = validate_causal_input_bytes(&serde_json::to_vec(&dup_ev_across).unwrap(), &anchors)
        .unwrap_err();
    assert_eq!(
        err.codes(),
        vec![
            DiagnosticCode::GraphDuplicateEventId,
            DiagnosticCode::GraphDuplicateEventId,
        ]
    );

    // Repeated parent, self reference, dangling parent, cross-key parent
    let mixed = build_valid_input(vec![
        make_graph(
            "review",
            "alice",
            vec![
                make_record("e0", &["e0"]),
                make_record("e1", &["e0", "e0"]),
                make_record("e2", &["missing"]),
                make_record("e3", &["other_key_ev"]),
            ],
        ),
        make_graph("challenge", "sec", vec![make_record("other_key_ev", &[])]),
    ]);
    let err =
        validate_causal_input_bytes(&serde_json::to_vec(&mixed).unwrap(), &anchors).unwrap_err();
    assert_valid_error_envelope(&err);
    assert_eq!(
        err.codes(),
        vec![
            DiagnosticCode::GraphCrossKeyParent,
            DiagnosticCode::GraphDanglingParent,
            DiagnosticCode::GraphDuplicateParent,
            DiagnosticCode::GraphSelfReference,
        ]
    );
}

#[test]
fn stage3_rejects_cycles_including_4096_node_cycle_without_stack_overflow() {
    let anchors = default_anchors();

    // Small cycle + trailing tail (tail must not affect canonical cycle witness ID)
    let cycle_with_tail = build_valid_input(vec![make_graph(
        "review",
        "alice",
        vec![
            make_record("z_tail", &["c_b"]),
            make_record("c_b", &["c_a"]),
            make_record("c_a", &["c_b"]),
        ],
    )]);
    let err = validate_causal_input_bytes(&serde_json::to_vec(&cycle_with_tail).unwrap(), &anchors)
        .unwrap_err();
    assert_valid_error_envelope(&err);
    assert_eq!(err.codes(), vec![DiagnosticCode::GraphCycleDetected]);
    assert_eq!(err.diagnostics()[0].id.as_deref(), Some("c_a"));

    // Hostile 4,096-node directed cycle (iterative walk, zero stack overflow).
    let ids: Vec<String> = (0..MAX_CAUSAL_EVENTS).map(|i| format!("n{i:04}")).collect();
    let mut records = Vec::with_capacity(MAX_CAUSAL_EVENTS);
    for i in 0..MAX_CAUSAL_EVENTS {
        let prev = if i == 0 { MAX_CAUSAL_EVENTS - 1 } else { i - 1 };
        records.push(make_record(&ids[i], &[&ids[prev]]));
    }
    let big_cycle = build_valid_input(vec![make_graph("review", "cycle", records)]);
    let err_big = validate_causal_input_bytes(&serde_json::to_vec(&big_cycle).unwrap(), &anchors)
        .unwrap_err();
    assert_valid_error_envelope(&err_big);
    assert_eq!(err_big.codes(), vec![DiagnosticCode::GraphCycleDetected]);
    assert_eq!(err_big.diagnostics()[0].id.as_deref(), Some("n0000"));
}

#[test]
fn stage3_rejects_redundant_transitive_edges_and_accepts_valid_diamond() {
    let anchors = default_anchors();

    // Valid diamond: e0 -> e1, e0 -> e2, e1 -> e3, e2 -> e3
    let diamond = build_valid_input(vec![make_graph(
        "review",
        "alice",
        vec![
            make_record("e0", &[]),
            make_record("e1", &["e0"]),
            make_record("e2", &["e0"]),
            make_record("e3", &["e1", "e2"]),
        ],
    )]);
    assert!(validate_causal_input_bytes(&serde_json::to_vec(&diamond).unwrap(), &anchors).is_ok());

    // Redundant transitive shortcut e0 -> e3 when e0 -> e1 -> e2 -> e3 exists.
    let redundant = build_valid_input(vec![make_graph(
        "review",
        "alice",
        vec![
            make_record("e0", &[]),
            make_record("e1", &["e0"]),
            make_record("e2", &["e1"]),
            make_record("e3", &["e0", "e2"]),
        ],
    )]);
    let err = validate_causal_input_bytes(&serde_json::to_vec(&redundant).unwrap(), &anchors)
        .unwrap_err();
    assert_valid_error_envelope(&err);
    assert_eq!(
        err.codes(),
        vec![DiagnosticCode::GraphRedundantTransitiveEdge]
    );
    assert_eq!(err.diagnostics()[0].id.as_deref(), Some("e3"));
    assert_eq!(err.diagnostics()[0].related_id.as_deref(), Some("e0"));
}

#[test]
fn stage5_multi_stage_ordering_sorts_stages_1_through_4_in_utf8_order() {
    let bmp = "\u{E000}";
    let sup = "\u{10000}";

    let unordered = vec![
        CausalDiagnostic::new(
            ValidationStage::Stage4Profile,
            DiagnosticCode::ProfileInvalidMembership,
            Some(TypedGraphKey::new("review", "alice")),
            Some("c0".to_owned()),
            None,
        ),
        CausalDiagnostic::new(
            ValidationStage::Stage3Structure,
            DiagnosticCode::GraphDanglingParent,
            Some(TypedGraphKey::new("review", format!("k-{sup}"))),
            Some("e1".to_owned()),
            Some("missing".to_owned()),
        ),
        CausalDiagnostic::new(
            ValidationStage::Stage3Structure,
            DiagnosticCode::GraphDanglingParent,
            Some(TypedGraphKey::new("review", format!("k-{bmp}"))),
            Some("e1".to_owned()),
            Some("missing".to_owned()),
        ),
        CausalDiagnostic::new(
            ValidationStage::Stage2Admission,
            DiagnosticCode::AdmissionMissingSelectedTip,
            None,
            Some(format!("tip-{sup}")),
            None,
        ),
        CausalDiagnostic::new(
            ValidationStage::Stage2Admission,
            DiagnosticCode::AdmissionMissingSelectedTip,
            None,
            Some(format!("tip-{bmp}")),
            None,
        ),
        CausalDiagnostic::new(
            ValidationStage::Stage1Input,
            DiagnosticCode::InputUnknownField,
            None,
            Some("extra".to_owned()),
            None,
        ),
    ];
    let err = CausalValidationError::from_diagnostics(unordered);
    assert_valid_error_envelope(&err);
    let stages: Vec<u8> = err.diagnostics().iter().map(|d| d.stage.as_u8()).collect();
    assert_eq!(stages, vec![1, 2, 2, 3, 3, 4]);
    assert_eq!(
        err.diagnostics()[1].id.as_deref(),
        Some(format!("tip-{bmp}").as_str())
    );
    assert_eq!(
        err.diagnostics()[2].id.as_deref(),
        Some(format!("tip-{sup}").as_str())
    );
    assert_eq!(
        err.diagnostics()[3]
            .graph_key
            .as_ref()
            .map(|k| k.id.as_str()),
        Some(format!("k-{bmp}").as_str())
    );
    assert_eq!(
        err.diagnostics()[4]
            .graph_key
            .as_ref()
            .map(|k| k.id.as_str()),
        Some(format!("k-{sup}").as_str())
    );
}

#[test]
fn stage5_combined_stage2_and_stage3_errors_are_permutation_invariant() {
    let bmp = "\u{E000}";
    let sup = "\u{10000}";

    let anchors = RecipientAnchors {
        trusted_policy_id: "policy/patch/1".to_owned(),
        evaluation_instant: 100,
        trusted_adapters: str_set(&["desk-adapter/1"]),
        expected_subject_ref: "patch/42".to_owned(),
        expected_frontier_ref: "frontier/f1".to_owned(),
        expected_selected_tips: str_set(&[&format!("tip-{bmp}"), &format!("tip-{sup}")]),
        required_scopes: str_set(&["review"]),
    };
    let make_bad_bundle = |reverse: bool| -> Vec<u8> {
        let mut g1_recs = vec![
            make_record("e0", &[]),
            make_record("e1", &["e0"]),
            make_record("e2", &["e0", "e1"]),
        ];
        let mut g2_recs = vec![
            make_record(&format!("d-{bmp}"), &["missing_a"]),
            make_record(&format!("d-{sup}"), &["missing_b"]),
        ];
        if reverse {
            g1_recs.reverse();
            g2_recs.reverse();
        }
        let g1 = make_graph("review", &format!("k-{bmp}"), g1_recs);
        let g2 = make_graph("review", &format!("k-{sup}"), g2_recs);
        let graphs = if reverse { vec![g2, g1] } else { vec![g1, g2] };
        let mut doc = build_valid_input(graphs);
        doc["admission"]["selected_tips"] = json!([]);
        doc["admission"]["coverage"] = json!("partial");
        serde_json::to_vec(&doc).unwrap()
    };

    let err_fwd = validate_causal_input_bytes(&make_bad_bundle(false), &anchors).unwrap_err();
    let err_rev = validate_causal_input_bytes(&make_bad_bundle(true), &anchors).unwrap_err();
    assert_valid_error_envelope(&err_fwd);
    assert_eq!(
        err_fwd
            .encode_canonical_bytes(MAX_CAUSAL_OUTPUT_BYTES)
            .unwrap(),
        err_rev
            .encode_canonical_bytes(MAX_CAUSAL_OUTPUT_BYTES)
            .unwrap()
    );
    assert!(
        err_fwd
            .diagnostics()
            .windows(2)
            .all(|w| w[0].stage <= w[1].stage)
    );
    assert!(
        err_fwd
            .diagnostics()
            .iter()
            .any(|d| d.stage == ValidationStage::Stage2Admission)
    );
    assert!(
        err_fwd
            .diagnostics()
            .iter()
            .any(|d| d.stage == ValidationStage::Stage3Structure)
    );
}

#[test]
fn stress_deep_4096_chain_broad_4096_antichain_and_dense_16384_join() {
    // Oracle: docs/adr/causal-evidence/boundary.md Table 2 benchmark gate in flyingrobots/axio#135.
    let anchors = default_anchors();

    // 1. Deep 4,096-node linear chain (depth 4,095; iterative topological + bitset walk).
    let chain_ids: Vec<String> = (0..MAX_CAUSAL_EVENTS).map(|i| format!("c{i:04}")).collect();
    let mut chain_recs = Vec::with_capacity(MAX_CAUSAL_EVENTS);
    for i in 0..MAX_CAUSAL_EVENTS {
        if i == 0 {
            chain_recs.push(make_record(&chain_ids[i], &[]));
        } else {
            chain_recs.push(make_record(&chain_ids[i], &[&chain_ids[i - 1]]));
        }
    }
    let chain_bytes = serde_json::to_vec(&build_valid_input(vec![make_graph(
        "review", "chain", chain_recs,
    )]))
    .unwrap();
    let t_chain = Instant::now();
    let chain_ok = validate_causal_input_bytes(&chain_bytes, &anchors).unwrap();
    let chain_us = t_chain.elapsed().as_micros();
    assert_eq!(chain_ok.total_events(), MAX_CAUSAL_EVENTS);
    assert_eq!(chain_ok.total_edges(), MAX_CAUSAL_EVENTS - 1);

    // 2. Broad 4,096-node antichain across 1,024 graphs (4 roots per graph).
    let mut antichain_graphs = Vec::with_capacity(MAX_CAUSAL_GRAPHS);
    for g in 0..MAX_CAUSAL_GRAPHS {
        let recs: Vec<Value> = (0..4)
            .map(|r| make_record(&format!("a{g:04}_{r}"), &[]))
            .collect();
        antichain_graphs.push(make_graph("review", &format!("ag{g:04}"), recs));
    }
    let antichain_bytes = serde_json::to_vec(&build_valid_input(antichain_graphs)).unwrap();
    let t_anti = Instant::now();
    let antichain_ok = validate_causal_input_bytes(&antichain_bytes, &anchors).unwrap();
    let anti_us = t_anti.elapsed().as_micros();
    assert_eq!(antichain_ok.graph_count(), MAX_CAUSAL_GRAPHS);
    assert_eq!(antichain_ok.total_events(), MAX_CAUSAL_EVENTS);
    assert_eq!(antichain_ok.total_edges(), 0);

    // 3. Dense 16,384-edge join at simultaneous max events (4,096) and max edges (16,384).
    let roots: Vec<String> = (0..128).map(|i| format!("r{i:03}")).collect();
    let root_refs: Vec<&str> = roots.iter().map(String::as_str).collect();
    let mut dense_recs = Vec::with_capacity(MAX_CAUSAL_EVENTS);
    for r in &roots {
        dense_recs.push(make_record(r, &[]));
    }
    for j in 0..128 {
        dense_recs.push(make_record(&format!("j{j:03}"), &root_refs));
    }
    for pad in 256..MAX_CAUSAL_EVENTS {
        dense_recs.push(make_record(&format!("p{pad:04}"), &[]));
    }
    let dense_bytes = serde_json::to_vec(&build_valid_input(vec![make_graph(
        "review", "dense", dense_recs,
    )]))
    .unwrap();
    let t_dense = Instant::now();
    let dense_ok = validate_causal_input_bytes(&dense_bytes, &anchors).unwrap();
    let dense_us = t_dense.elapsed().as_micros();
    assert_eq!(dense_ok.total_events(), MAX_CAUSAL_EVENTS);
    assert_eq!(dense_ok.total_edges(), MAX_CAUSAL_EDGES);

    println!(
        "{}",
        json!({
            "benchmark": "causal_validation_limits_v1",
            "deep_chain_4096": {
                "raw_bytes": chain_bytes.len(),
                "canonical_bytes": chain_ok.canonical_bytes().len(),
                "elapsed_us": chain_us,
            },
            "broad_antichain_1024x4": {
                "raw_bytes": antichain_bytes.len(),
                "canonical_bytes": antichain_ok.canonical_bytes().len(),
                "elapsed_us": anti_us,
            },
            "dense_join_4096n_16384e": {
                "raw_bytes": dense_bytes.len(),
                "canonical_bytes": dense_ok.canonical_bytes().len(),
                "elapsed_us": dense_us,
            }
        })
    );
}
