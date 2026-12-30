//! Stage 2 recipient-anchor and admission-manifest reconciliation.
//!
//! This module owns adapter trust verification, subject/frontier/manifest binding,
//! complete-coverage enforcement, selected-tip reconciliation, and projection digest binding.
#![deny(clippy::arithmetic_side_effects)]

use super::{
    canonical::compute_projection_digest,
    error::{CausalDiagnostic, DiagnosticCode, ValidationStage},
    wire::{
        CoverageStatus, NormalizedCausalGraph, RawCausalInput, RecipientAnchors, TypedGraphKey,
    },
};
use crate::jcs::{JCS_MAX_SAFE_INT, JCS_MIN_SAFE_INT};
use std::collections::BTreeSet;

fn stage2(
    code: DiagnosticCode,
    graph_key: Option<TypedGraphKey>,
    id: Option<String>,
) -> CausalDiagnostic {
    CausalDiagnostic::new(ValidationStage::Stage2Admission, code, graph_key, id, None)
}

fn validate_anchors(anchors: &RecipientAnchors, diagnostics: &mut Vec<CausalDiagnostic>) {
    if anchors.trusted_policy_id.is_empty() {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionInvalidAnchors,
            None,
            Some("trusted_policy_id".to_owned()),
        ));
    }
    if !(JCS_MIN_SAFE_INT..=JCS_MAX_SAFE_INT).contains(&anchors.evaluation_instant) {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionInvalidAnchors,
            None,
            Some("evaluation_instant".to_owned()),
        ));
    }
    if anchors.expected_subject_ref.is_empty() {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionInvalidAnchors,
            None,
            Some("expected_subject_ref".to_owned()),
        ));
    }
    if anchors.expected_frontier_ref.is_empty() {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionInvalidAnchors,
            None,
            Some("expected_frontier_ref".to_owned()),
        ));
    }
    if anchors.trusted_adapters.is_empty() || anchors.trusted_adapters.iter().any(String::is_empty)
    {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionInvalidAnchors,
            None,
            Some("trusted_adapters".to_owned()),
        ));
    }
    if anchors.expected_selected_tips.is_empty()
        || anchors.expected_selected_tips.iter().any(String::is_empty)
    {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionInvalidAnchors,
            None,
            Some("expected_selected_tips".to_owned()),
        ));
    }
    if anchors.required_scopes.iter().any(String::is_empty) {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionInvalidAnchors,
            None,
            Some("required_scopes".to_owned()),
        ));
    }
}

fn check_manifest_sets(
    raw: &RawCausalInput,
    anchors: &RecipientAnchors,
    diagnostics: &mut Vec<CausalDiagnostic>,
) {
    let mut tip_set = BTreeSet::new();
    for tip in &raw.admission.selected_tips {
        if !tip_set.insert(tip.as_str()) {
            diagnostics.push(stage2(
                DiagnosticCode::AdmissionDuplicateSelectedTip,
                None,
                Some(tip.clone()),
            ));
        }
    }
    for expected_tip in &anchors.expected_selected_tips {
        if !expected_tip.is_empty() && !tip_set.contains(expected_tip.as_str()) {
            diagnostics.push(stage2(
                DiagnosticCode::AdmissionMissingSelectedTip,
                None,
                Some(expected_tip.clone()),
            ));
        }
    }

    let mut scope_set = BTreeSet::new();
    for scope in &raw.admission.scope_inventory {
        if !scope_set.insert(scope.as_str()) {
            diagnostics.push(stage2(
                DiagnosticCode::AdmissionDuplicateScope,
                None,
                Some(scope.clone()),
            ));
        }
    }
    for required_scope in &anchors.required_scopes {
        if !required_scope.is_empty() && !scope_set.contains(required_scope.as_str()) {
            diagnostics.push(stage2(
                DiagnosticCode::AdmissionMissingScope,
                None,
                Some(required_scope.clone()),
            ));
        }
    }
}

/// Reconcile Stage 2 recipient anchors and admission manifest bindings, returning
/// the computed projection digest when serialization fits inside `max_output_bytes`.
pub(crate) fn validate_stage2_admission(
    raw: &RawCausalInput,
    normalized_graphs: &[NormalizedCausalGraph],
    anchors: &RecipientAnchors,
    max_output_bytes: usize,
    diagnostics: &mut Vec<CausalDiagnostic>,
) -> Option<String> {
    validate_anchors(anchors, diagnostics);

    let adm = &raw.admission;
    if !anchors.trusted_adapters.is_empty() && !anchors.trusted_adapters.contains(&adm.adapter_id) {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionUntrustedAdapter,
            None,
            Some(adm.adapter_id.clone()),
        ));
    }
    if !anchors.expected_subject_ref.is_empty() && adm.subject_ref != anchors.expected_subject_ref {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionSubjectMismatch,
            None,
            Some(adm.subject_ref.clone()),
        ));
    }
    if !anchors.expected_frontier_ref.is_empty()
        && adm.frontier_ref != anchors.expected_frontier_ref
    {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionFrontierMismatch,
            None,
            Some(adm.frontier_ref.clone()),
        ));
    }
    if adm.coverage != CoverageStatus::Complete {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionPartialCoverage,
            None,
            Some(adm.subject_ref.clone()),
        ));
    }

    check_manifest_sets(raw, anchors, diagnostics);

    for graph in &raw.graphs {
        if graph.subject_ref != adm.subject_ref
            || (!anchors.expected_subject_ref.is_empty()
                && graph.subject_ref != anchors.expected_subject_ref)
        {
            diagnostics.push(stage2(
                DiagnosticCode::AdmissionSubjectMismatch,
                Some(graph.graph_key.clone()),
                Some(graph.subject_ref.clone()),
            ));
        }
        if graph.frontier_ref != adm.frontier_ref
            || (!anchors.expected_frontier_ref.is_empty()
                && graph.frontier_ref != anchors.expected_frontier_ref)
        {
            diagnostics.push(stage2(
                DiagnosticCode::AdmissionFrontierMismatch,
                Some(graph.graph_key.clone()),
                Some(graph.frontier_ref.clone()),
            ));
        }
        if graph.admission_ref != adm.admission_ref {
            diagnostics.push(stage2(
                DiagnosticCode::AdmissionManifestRefMismatch,
                Some(graph.graph_key.clone()),
                Some(graph.admission_ref.clone()),
            ));
        }
    }

    // Bind projection digest using the default/configured output budget (never letting
    // a tiny post-evaluation output cap mask Stage 2/3 errors; compare using unbounded
    // internal digest cap up to MAX_CAUSAL_OUTPUT_BYTES when computing projection digest).
    let digest_cap = max_output_bytes.max(super::MAX_CAUSAL_OUTPUT_BYTES);
    if let Ok(computed) = compute_projection_digest(normalized_graphs, digest_cap) {
        if adm.projection_digest != computed {
            diagnostics.push(stage2(
                DiagnosticCode::AdmissionProjectionDigestMismatch,
                None,
                None,
            ));
        }
        Some(computed)
    } else {
        diagnostics.push(stage2(
            DiagnosticCode::AdmissionProjectionDigestMismatch,
            None,
            None,
        ));
        None
    }
}
