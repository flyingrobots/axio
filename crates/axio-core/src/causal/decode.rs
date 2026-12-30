//! Stage 1 closed-schema causal wire decoder and pre-index structural count bounds.
//!
//! This module owns version checking, closed-schema field checks, and pre-index
//! graph/event/edge count limits after strict JSON decoding in `json_scan`.
#![deny(clippy::arithmetic_side_effects)]

use super::{
    CAUSAL_INPUT_SCHEMA, CausalLimits,
    error::{CausalDiagnostic, CausalValidationError, DiagnosticCode, ValidationStage},
    json_scan::parse_strict_json,
    wire::{
        CoverageStatus, RawAdmissionManifest, RawCausalGraph, RawCausalInput, RawCausalRecord,
        TypedGraphKey,
    },
};
use crate::release::is_valid_sha256_hex;
use serde_json::{Map, Value};

const ROOT_FIELDS: [&str; 3] = ["schema", "admission", "graphs"];
const ADMISSION_FIELDS: [&str; 10] = [
    "admission_ref",
    "source_law",
    "source_schema",
    "subject_ref",
    "frontier_ref",
    "selected_tips",
    "scope_inventory",
    "coverage",
    "projection_digest",
    "adapter_id",
];
const GRAPH_FIELDS: [&str; 5] = [
    "graph_key",
    "subject_ref",
    "frontier_ref",
    "admission_ref",
    "records",
];
const GRAPH_KEY_FIELDS: [&str; 2] = ["kind", "id"];
const RECORD_FIELDS: [&str; 7] = [
    "event_id",
    "producer",
    "reviewed_basis",
    "kind",
    "payload_ref",
    "evidence_ref",
    "parents",
];

fn stage1(code: DiagnosticCode, id: Option<&str>) -> CausalDiagnostic {
    CausalDiagnostic::new(
        ValidationStage::Stage1Input,
        code,
        None,
        id.map(ToOwned::to_owned),
        None,
    )
}

fn single_stage1(code: DiagnosticCode, id: Option<&str>) -> CausalValidationError {
    CausalValidationError::from_diagnostics(vec![stage1(code, id)])
}

fn check_closed_keys(
    obj: &Map<String, Value>,
    allowed: &[&str],
    diagnostics: &mut Vec<CausalDiagnostic>,
) {
    for key in obj.keys() {
        if !allowed.contains(&key.as_str()) {
            diagnostics.push(stage1(DiagnosticCode::InputUnknownField, Some(key)));
        }
    }
    for &req in allowed {
        if !obj.contains_key(req) {
            diagnostics.push(stage1(DiagnosticCode::InputMissingField, Some(req)));
        }
    }
}

fn extract_non_empty_string(
    obj: &Map<String, Value>,
    field: &str,
    diagnostics: &mut Vec<CausalDiagnostic>,
) -> String {
    match obj.get(field) {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        Some(_) => {
            diagnostics.push(stage1(DiagnosticCode::InputMalformedValue, Some(field)));
            String::new()
        }
        None => String::new(),
    }
}

fn extract_non_empty_string_array(
    obj: &Map<String, Value>,
    field: &str,
    diagnostics: &mut Vec<CausalDiagnostic>,
) -> Vec<String> {
    let Some(val) = obj.get(field) else {
        return Vec::new();
    };
    let Some(arr) = val.as_array() else {
        diagnostics.push(stage1(DiagnosticCode::InputMalformedValue, Some(field)));
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        match item.as_str() {
            Some(text) if !text.is_empty() => out.push(text.to_owned()),
            _ => diagnostics.push(stage1(DiagnosticCode::InputMalformedValue, Some(field))),
        }
    }
    out
}

fn check_pre_index_counts(
    graphs: &[Value],
    limits: CausalLimits,
) -> Result<(usize, usize), CausalValidationError> {
    let mut limit_diags = Vec::new();
    if graphs.len() > limits.max_graphs {
        limit_diags.push(stage1(DiagnosticCode::LimitGraphCountExceeded, None));
    }
    let mut total_events: usize = 0;
    let mut total_edges: usize = 0;
    for graph in graphs {
        if let Some(records) = graph.get("records").and_then(Value::as_array) {
            total_events = total_events.saturating_add(records.len());
            for record in records {
                if let Some(parents) = record.get("parents").and_then(Value::as_array) {
                    total_edges = total_edges.saturating_add(parents.len());
                }
            }
        }
    }
    if total_events > limits.max_events {
        limit_diags.push(stage1(DiagnosticCode::LimitEventCountExceeded, None));
    }
    if total_edges > limits.max_edges {
        limit_diags.push(stage1(DiagnosticCode::LimitEdgeCountExceeded, None));
    }
    if !limit_diags.is_empty() {
        return Err(CausalValidationError::from_diagnostics(limit_diags));
    }
    Ok((total_events, total_edges))
}

fn decode_admission(
    value: &Value,
    limits: CausalLimits,
    diagnostics: &mut Vec<CausalDiagnostic>,
) -> RawAdmissionManifest {
    let Some(obj) = value.as_object() else {
        diagnostics.push(stage1(
            DiagnosticCode::InputMalformedValue,
            Some("admission"),
        ));
        return empty_admission();
    };
    check_closed_keys(obj, &ADMISSION_FIELDS, diagnostics);
    let coverage = match obj.get("coverage").and_then(Value::as_str) {
        Some("complete") => CoverageStatus::Complete,
        Some("partial") => CoverageStatus::Partial,
        Some(_) => {
            diagnostics.push(stage1(
                DiagnosticCode::InputMalformedValue,
                Some("coverage"),
            ));
            CoverageStatus::Partial
        }
        None => {
            if obj.contains_key("coverage") {
                diagnostics.push(stage1(
                    DiagnosticCode::InputMalformedValue,
                    Some("coverage"),
                ));
            }
            CoverageStatus::Partial
        }
    };
    let projection_digest = extract_non_empty_string(obj, "projection_digest", diagnostics);
    if !projection_digest.is_empty() && !is_valid_sha256_hex(&projection_digest) {
        diagnostics.push(stage1(
            DiagnosticCode::InputMalformedValue,
            Some("projection_digest"),
        ));
    }
    let selected_tips = extract_non_empty_string_array(obj, "selected_tips", diagnostics);
    if selected_tips.len() > limits.max_events {
        diagnostics.push(stage1(
            DiagnosticCode::InputMalformedValue,
            Some("selected_tips"),
        ));
    }
    let scope_inventory = extract_non_empty_string_array(obj, "scope_inventory", diagnostics);
    if scope_inventory.len() > limits.max_graphs {
        diagnostics.push(stage1(
            DiagnosticCode::InputMalformedValue,
            Some("scope_inventory"),
        ));
    }
    RawAdmissionManifest {
        admission_ref: extract_non_empty_string(obj, "admission_ref", diagnostics),
        source_law: extract_non_empty_string(obj, "source_law", diagnostics),
        source_schema: extract_non_empty_string(obj, "source_schema", diagnostics),
        subject_ref: extract_non_empty_string(obj, "subject_ref", diagnostics),
        frontier_ref: extract_non_empty_string(obj, "frontier_ref", diagnostics),
        selected_tips,
        scope_inventory,
        coverage,
        projection_digest,
        adapter_id: extract_non_empty_string(obj, "adapter_id", diagnostics),
    }
}

fn empty_admission() -> RawAdmissionManifest {
    RawAdmissionManifest {
        admission_ref: String::new(),
        source_law: String::new(),
        source_schema: String::new(),
        subject_ref: String::new(),
        frontier_ref: String::new(),
        selected_tips: Vec::new(),
        scope_inventory: Vec::new(),
        coverage: CoverageStatus::Partial,
        projection_digest: String::new(),
        adapter_id: String::new(),
    }
}

fn decode_graph_key(value: &Value, diagnostics: &mut Vec<CausalDiagnostic>) -> TypedGraphKey {
    let Some(obj) = value.as_object() else {
        diagnostics.push(stage1(
            DiagnosticCode::InputMalformedValue,
            Some("graph_key"),
        ));
        return TypedGraphKey::new(String::new(), String::new());
    };
    check_closed_keys(obj, &GRAPH_KEY_FIELDS, diagnostics);
    TypedGraphKey {
        kind: extract_non_empty_string(obj, "kind", diagnostics),
        id: extract_non_empty_string(obj, "id", diagnostics),
    }
}

fn decode_record(value: &Value, diagnostics: &mut Vec<CausalDiagnostic>) -> RawCausalRecord {
    let Some(obj) = value.as_object() else {
        diagnostics.push(stage1(DiagnosticCode::InputMalformedValue, Some("records")));
        return RawCausalRecord {
            event_id: String::new(),
            producer: String::new(),
            reviewed_basis: String::new(),
            kind: String::new(),
            payload_ref: String::new(),
            evidence_ref: String::new(),
            parents: Vec::new(),
        };
    };
    check_closed_keys(obj, &RECORD_FIELDS, diagnostics);
    RawCausalRecord {
        event_id: extract_non_empty_string(obj, "event_id", diagnostics),
        producer: extract_non_empty_string(obj, "producer", diagnostics),
        reviewed_basis: extract_non_empty_string(obj, "reviewed_basis", diagnostics),
        kind: extract_non_empty_string(obj, "kind", diagnostics),
        payload_ref: extract_non_empty_string(obj, "payload_ref", diagnostics),
        evidence_ref: extract_non_empty_string(obj, "evidence_ref", diagnostics),
        parents: extract_non_empty_string_array(obj, "parents", diagnostics),
    }
}

fn decode_graph(value: &Value, diagnostics: &mut Vec<CausalDiagnostic>) -> RawCausalGraph {
    let Some(obj) = value.as_object() else {
        diagnostics.push(stage1(DiagnosticCode::InputMalformedValue, Some("graphs")));
        return RawCausalGraph {
            graph_key: TypedGraphKey::new(String::new(), String::new()),
            subject_ref: String::new(),
            frontier_ref: String::new(),
            admission_ref: String::new(),
            records: Vec::new(),
        };
    };
    check_closed_keys(obj, &GRAPH_FIELDS, diagnostics);
    let graph_key = obj.get("graph_key").map_or_else(
        || TypedGraphKey::new(String::new(), String::new()),
        |v| decode_graph_key(v, diagnostics),
    );
    let records = match obj.get("records") {
        Some(Value::Array(arr)) => arr
            .iter()
            .map(|item| decode_record(item, diagnostics))
            .collect(),
        Some(_) => {
            diagnostics.push(stage1(DiagnosticCode::InputMalformedValue, Some("records")));
            Vec::new()
        }
        None => Vec::new(),
    };
    RawCausalGraph {
        graph_key,
        subject_ref: extract_non_empty_string(obj, "subject_ref", diagnostics),
        frontier_ref: extract_non_empty_string(obj, "frontier_ref", diagnostics),
        admission_ref: extract_non_empty_string(obj, "admission_ref", diagnostics),
        records,
    }
}

/// Decode raw UTF-8 JSON bytes through Stage 1 pre-index validation into [`RawCausalInput`].
pub(crate) fn decode_stage1_input(
    bytes: &[u8],
    limits: CausalLimits,
) -> Result<RawCausalInput, CausalValidationError> {
    let root_value = parse_strict_json(bytes, limits)?;
    let Some(root_obj) = root_value.as_object() else {
        return Err(single_stage1(
            DiagnosticCode::InputMalformedValue,
            Some("root"),
        ));
    };
    match root_obj.get("schema") {
        None => {
            return Err(single_stage1(
                DiagnosticCode::InputMissingField,
                Some("schema"),
            ));
        }
        Some(Value::String(schema)) if schema == CAUSAL_INPUT_SCHEMA => {}
        Some(Value::String(other)) => {
            return Err(single_stage1(
                DiagnosticCode::InputUnsupportedVersion,
                Some(other),
            ));
        }
        Some(_) => {
            return Err(single_stage1(
                DiagnosticCode::InputMalformedValue,
                Some("schema"),
            ));
        }
    }

    let mut diagnostics = Vec::new();
    check_closed_keys(root_obj, &ROOT_FIELDS, &mut diagnostics);

    let graphs_arr = match root_obj.get("graphs") {
        Some(Value::Array(arr)) => Some(arr),
        Some(_) => {
            diagnostics.push(stage1(DiagnosticCode::InputMalformedValue, Some("graphs")));
            None
        }
        None => None,
    };

    // Enforce pre-index count limits BEFORE indexing or decoding individual graphs/records.
    let (total_events, total_edges) = if let Some(arr) = graphs_arr {
        check_pre_index_counts(arr, limits)?
    } else {
        (0, 0)
    };

    let admission = root_obj.get("admission").map_or_else(empty_admission, |v| {
        decode_admission(v, limits, &mut diagnostics)
    });

    let graphs = graphs_arr.map_or_else(Vec::new, |arr| {
        arr.iter()
            .map(|g| decode_graph(g, &mut diagnostics))
            .collect()
    });

    if !diagnostics.is_empty() {
        return Err(CausalValidationError::from_diagnostics(diagnostics));
    }

    Ok(RawCausalInput {
        admission,
        graphs,
        total_events,
        total_edges,
    })
}
