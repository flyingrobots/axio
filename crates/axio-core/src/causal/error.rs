//! Stage 5 canonical causal validation error types and unsigned UTF-8 byte ordering.
//!
//! This module owns `ValidationStage`, `DiagnosticCode`, `CausalDiagnostic`,
//! `CausalValidationError`, and the deterministic Stage 5 comparator.
#![deny(clippy::arithmetic_side_effects)]

use super::{
    CAUSAL_ERROR_SCHEMA, CAUSAL_EVALUATOR_SEMANTICS, CAUSAL_RESULT_KIND_ERROR,
    canonical::encode_bounded_canonical_jcs, wire::TypedGraphKey,
};
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, fmt};
use thiserror::Error;

/// Compare two strings lexicographically in unsigned UTF-8 byte order.
///
/// Under unsigned UTF-8 byte order, BMP code point `U+E000` (`[0xEE, 0x80, 0x80]`)
/// sorts strictly before supplementary-plane `U+10000` (`[0xF0, 0x90, 0x80, 0x80]`),
/// matching `axio.evidence.causal/1` normalized sets and Stage 5 diagnostics.
pub fn cmp_utf8_bytes(left: &str, right: &str) -> Ordering {
    left.as_bytes().cmp(right.as_bytes())
}

/// Deterministic admission and validation stage ordering (`1 -> 2 -> 3 -> 4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ValidationStage {
    /// Stage 1: pre-index byte, UTF-8, nesting, syntax, version, schema, and count bounds.
    Stage1Input = 1,
    /// Stage 2: recipient anchors and admission manifest reconciliation.
    Stage2Admission = 2,
    /// Stage 3: structural graph indexing, acyclicity, and transitive-reduction checks.
    Stage3Structure = 3,
    /// Stage 4: profile membership and evidence binding checks.
    Stage4Profile = 4,
}

impl ValidationStage {
    /// Return the wire integer stage number (`1..=4`).
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Stage1Input => 1,
            Self::Stage2Admission => 2,
            Self::Stage3Structure => 3,
            Self::Stage4Profile => 4,
        }
    }
}

impl Serialize for ValidationStage {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_u8(self.as_u8())
    }
}

impl<'de> Deserialize<'de> for ValidationStage {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = u8::deserialize(deserializer)?;
        match raw {
            1 => Ok(Self::Stage1Input),
            2 => Ok(Self::Stage2Admission),
            3 => Ok(Self::Stage3Structure),
            4 => Ok(Self::Stage4Profile),
            other => Err(serde::de::Error::custom(format!(
                "invalid validation stage {other}"
            ))),
        }
    }
}

/// Closed stable diagnostic codes for `axio.evidence.causal.error/1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiagnosticCode {
    /// Duplicate JSON object member in wire input.
    #[serde(rename = "input.duplicate_key")]
    InputDuplicateKey,
    /// Malformed JSON syntax or trailing tokens.
    #[serde(rename = "input.invalid_json")]
    InputInvalidJson,
    /// Raw payload bytes are not valid UTF-8.
    #[serde(rename = "input.invalid_utf8")]
    InputInvalidUtf8,
    /// Wire value has wrong type, empty canonical string, or malformed format.
    #[serde(rename = "input.malformed_value")]
    InputMalformedValue,
    /// Required wire field is absent.
    #[serde(rename = "input.missing_field")]
    InputMissingField,
    /// Floating-point numeric literal is forbidden.
    #[serde(rename = "input.non_integer_float")]
    InputNonIntegerFloat,
    /// Reserved internal decoder key is forbidden.
    #[serde(rename = "input.reserved_key")]
    InputReservedKey,
    /// Unknown additional property rejected by closed schema.
    #[serde(rename = "input.unknown_field")]
    InputUnknownField,
    /// Integer falls outside IEEE-754 safe bounds.
    #[serde(rename = "input.unsafe_integer")]
    InputUnsafeInteger,
    /// Declared schema version is unsupported.
    #[serde(rename = "input.unsupported_version")]
    InputUnsupportedVersion,
    /// Total parent edge count exceeds `max_edges`.
    #[serde(rename = "limit.edge_count_exceeded")]
    LimitEdgeCountExceeded,
    /// Total event record count exceeds `max_events`.
    #[serde(rename = "limit.event_count_exceeded")]
    LimitEventCountExceeded,
    /// Total graph count exceeds `max_graphs`.
    #[serde(rename = "limit.graph_count_exceeded")]
    LimitGraphCountExceeded,
    /// Raw UTF-8 input length exceeds `max_input_bytes`.
    #[serde(rename = "limit.input_bytes_exceeded")]
    LimitInputBytesExceeded,
    /// JSON container nesting depth exceeds `max_json_nesting`.
    #[serde(rename = "limit.json_nesting_exceeded")]
    LimitJsonNestingExceeded,
    /// Canonical UTF-8 output serialization exceeds `max_output_bytes`.
    #[serde(rename = "limit.output_bytes_exceeded")]
    LimitOutputBytesExceeded,
    /// Duplicate scope entry in `admission.scope_inventory`.
    #[serde(rename = "admission.duplicate_scope")]
    AdmissionDuplicateScope,
    /// Duplicate tip entry in `admission.selected_tips`.
    #[serde(rename = "admission.duplicate_selected_tip")]
    AdmissionDuplicateSelectedTip,
    /// Manifest or graph frontier reference does not match expected frontier.
    #[serde(rename = "admission.frontier_mismatch")]
    AdmissionFrontierMismatch,
    /// Caller-supplied recipient anchors are incomplete or invalid.
    #[serde(rename = "admission.invalid_anchors")]
    AdmissionInvalidAnchors,
    /// Graph `admission_ref` does not match `admission.admission_ref`.
    #[serde(rename = "admission.manifest_ref_mismatch")]
    AdmissionManifestRefMismatch,
    /// Required recipient scope is absent from `admission.scope_inventory`.
    #[serde(rename = "admission.missing_scope")]
    AdmissionMissingScope,
    /// Recipient-selected tip is absent from `admission.selected_tips`.
    #[serde(rename = "admission.missing_selected_tip")]
    AdmissionMissingSelectedTip,
    /// Admission manifest reports `partial` coverage, blocking complete evaluation.
    #[serde(rename = "admission.partial_coverage")]
    AdmissionPartialCoverage,
    /// Admission manifest `projection_digest` does not match the normalized graphs.
    #[serde(rename = "admission.projection_digest_mismatch")]
    AdmissionProjectionDigestMismatch,
    /// Manifest or graph subject reference does not match expected subject.
    #[serde(rename = "admission.subject_mismatch")]
    AdmissionSubjectMismatch,
    /// Admission manifest `adapter_id` is not trusted by recipient anchors.
    #[serde(rename = "admission.untrusted_adapter")]
    AdmissionUntrustedAdapter,
    /// Parent references an event that belongs to a different typed graph key.
    #[serde(rename = "graph.cross_key_parent")]
    GraphCrossKeyParent,
    /// Causal graph contains a directed cycle.
    #[serde(rename = "graph.cycle_detected")]
    GraphCycleDetected,
    /// Parent references an event ID absent from the entire input.
    #[serde(rename = "graph.dangling_parent")]
    GraphDanglingParent,
    /// Event ID is duplicated within a graph or across graphs.
    #[serde(rename = "graph.duplicate_event_id")]
    GraphDuplicateEventId,
    /// Typed graph key is duplicated across the input graph set.
    #[serde(rename = "graph.duplicate_graph_key")]
    GraphDuplicateGraphKey,
    /// Record lists the same parent ID more than once.
    #[serde(rename = "graph.duplicate_parent")]
    GraphDuplicateParent,
    /// Record lists a parent that is already a strict ancestor of another parent.
    #[serde(rename = "graph.redundant_transitive_edge")]
    GraphRedundantTransitiveEdge,
    /// Record lists itself as a parent.
    #[serde(rename = "graph.self_reference")]
    GraphSelfReference,
    /// Stage 4 profile evidence binding violation.
    #[serde(rename = "profile.invalid_evidence_binding")]
    ProfileInvalidEvidenceBinding,
    /// Stage 4 profile membership violation.
    #[serde(rename = "profile.invalid_membership")]
    ProfileInvalidMembership,
}

impl DiagnosticCode {
    /// Return the stable canonical string identifier for this diagnostic code.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InputDuplicateKey => "input.duplicate_key",
            Self::InputInvalidJson => "input.invalid_json",
            Self::InputInvalidUtf8 => "input.invalid_utf8",
            Self::InputMalformedValue => "input.malformed_value",
            Self::InputMissingField => "input.missing_field",
            Self::InputNonIntegerFloat => "input.non_integer_float",
            Self::InputReservedKey => "input.reserved_key",
            Self::InputUnknownField => "input.unknown_field",
            Self::InputUnsafeInteger => "input.unsafe_integer",
            Self::InputUnsupportedVersion => "input.unsupported_version",
            Self::LimitEdgeCountExceeded => "limit.edge_count_exceeded",
            Self::LimitEventCountExceeded => "limit.event_count_exceeded",
            Self::LimitGraphCountExceeded => "limit.graph_count_exceeded",
            Self::LimitInputBytesExceeded => "limit.input_bytes_exceeded",
            Self::LimitJsonNestingExceeded => "limit.json_nesting_exceeded",
            Self::LimitOutputBytesExceeded => "limit.output_bytes_exceeded",
            Self::AdmissionDuplicateScope => "admission.duplicate_scope",
            Self::AdmissionDuplicateSelectedTip => "admission.duplicate_selected_tip",
            Self::AdmissionFrontierMismatch => "admission.frontier_mismatch",
            Self::AdmissionInvalidAnchors => "admission.invalid_anchors",
            Self::AdmissionManifestRefMismatch => "admission.manifest_ref_mismatch",
            Self::AdmissionMissingScope => "admission.missing_scope",
            Self::AdmissionMissingSelectedTip => "admission.missing_selected_tip",
            Self::AdmissionPartialCoverage => "admission.partial_coverage",
            Self::AdmissionProjectionDigestMismatch => "admission.projection_digest_mismatch",
            Self::AdmissionSubjectMismatch => "admission.subject_mismatch",
            Self::AdmissionUntrustedAdapter => "admission.untrusted_adapter",
            Self::GraphCrossKeyParent => "graph.cross_key_parent",
            Self::GraphCycleDetected => "graph.cycle_detected",
            Self::GraphDanglingParent => "graph.dangling_parent",
            Self::GraphDuplicateEventId => "graph.duplicate_event_id",
            Self::GraphDuplicateGraphKey => "graph.duplicate_graph_key",
            Self::GraphDuplicateParent => "graph.duplicate_parent",
            Self::GraphRedundantTransitiveEdge => "graph.redundant_transitive_edge",
            Self::GraphSelfReference => "graph.self_reference",
            Self::ProfileInvalidEvidenceBinding => "profile.invalid_evidence_binding",
            Self::ProfileInvalidMembership => "profile.invalid_membership",
        }
    }
}

impl Ord for DiagnosticCode {
    fn cmp(&self, other: &Self) -> Ordering {
        cmp_utf8_bytes(self.as_str(), other.as_str())
    }
}

impl PartialOrd for DiagnosticCode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// One canonical diagnostic entry carrying zero parser offsets or input array indices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CausalDiagnostic {
    /// Validation stage (`1..=4`).
    pub stage: ValidationStage,
    /// Stable diagnostic code.
    pub code: DiagnosticCode,
    /// Offending typed graph key when graph-scoped.
    pub graph_key: Option<TypedGraphKey>,
    /// Offending entity identifier (event ID, tip, scope, or field name).
    pub id: Option<String>,
    /// Secondary entity identifier (for example, offending parent event ID).
    pub related_id: Option<String>,
}

impl CausalDiagnostic {
    /// Construct a new canonical diagnostic entry.
    pub fn new(
        stage: ValidationStage,
        code: DiagnosticCode,
        graph_key: Option<TypedGraphKey>,
        id: Option<String>,
        related_id: Option<String>,
    ) -> Self {
        Self {
            stage,
            code,
            graph_key,
            id,
            related_id,
        }
    }
}

fn cmp_opt_utf8(left: Option<&str>, right: Option<&str>) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(a), Some(b)) => cmp_utf8_bytes(a, b),
    }
}

impl Ord for CausalDiagnostic {
    fn cmp(&self, other: &Self) -> Ordering {
        self.stage
            .cmp(&other.stage)
            .then_with(|| self.code.cmp(&other.code))
            .then_with(|| self.graph_key.cmp(&other.graph_key))
            .then_with(|| cmp_opt_utf8(self.id.as_deref(), other.id.as_deref()))
            .then_with(|| cmp_opt_utf8(self.related_id.as_deref(), other.related_id.as_deref()))
    }
}

impl PartialOrd for CausalDiagnostic {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Canonical multi-error validation refusal conforming to `axio.evidence.causal.error/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
pub struct CausalValidationError {
    /// Fixed error schema identifier (`"axio.evidence.causal.error/1"`).
    pub schema: String,
    /// Reserved evaluator semantics identifier (`"axio.evidence.eval/1"`).
    pub evaluator_semantics: String,
    /// Fixed result discriminator (`"validation_error"`).
    pub result_kind: String,
    /// Canonically ordered, deduplicated Stage 5 diagnostics.
    pub diagnostics: Vec<CausalDiagnostic>,
}

impl fmt::Display for CausalValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "causal validation failed with {} diagnostic(s)",
            self.diagnostics.len()
        )
    }
}

impl CausalValidationError {
    /// Construct a canonically sorted, deduplicated [`CausalValidationError`].
    pub fn from_diagnostics(mut diagnostics: Vec<CausalDiagnostic>) -> Self {
        diagnostics.sort();
        diagnostics.dedup();
        Self {
            schema: CAUSAL_ERROR_SCHEMA.to_owned(),
            evaluator_semantics: CAUSAL_EVALUATOR_SEMANTICS.to_owned(),
            result_kind: CAUSAL_RESULT_KIND_ERROR.to_owned(),
            diagnostics,
        }
    }

    /// Borrow the canonically ordered diagnostics slice.
    pub fn diagnostics(&self) -> &[CausalDiagnostic] {
        &self.diagnostics
    }

    /// Return the ordered list of diagnostic codes.
    pub fn codes(&self) -> Vec<DiagnosticCode> {
        self.diagnostics.iter().map(|d| d.code).collect()
    }

    /// Serialize this validation error into bounded RFC 8785 JCS UTF-8 bytes.
    ///
    /// # Errors
    ///
    /// Returns [`CausalValidationError`] with `limit.output_bytes_exceeded` if
    /// canonical serialization exceeds `max_output_bytes`.
    pub fn encode_canonical_bytes(
        &self,
        max_output_bytes: usize,
    ) -> Result<Vec<u8>, CausalValidationError> {
        encode_bounded_canonical_jcs(self, max_output_bytes)
    }
}
