//! Internal offline causal graph encoding and bounded validation (`axio.evidence.causal/1`).
//!
//! This module owns the closed wire encoding, Stage 1 pre-index input bounds,
//! Stage 2 recipient-anchor and admission-manifest reconciliation, Stage 3
//! iterative structural graph validation without repair, Stage 5 canonical
//! multi-error diagnostics in unsigned UTF-8 byte order, RFC 8785 JCS
//! normalization with bounded canonical output serialization, and versioned
//! domain SHA-256 digests.
//!
//! Kernel reachability and evaluation operations remain crate-internal per
//! `docs/rfc/causal-evidence/README.md`; this module exposes no public causal
//! policy evaluator and leaves the frozen v1 merge and release evaluators
//! (`crate::eval`, `crate::release`) untouched.
#![deny(clippy::arithmetic_side_effects)]

mod admission;
mod canonical;
mod decode;
mod error;
mod graph;
mod json_scan;
mod wire;

pub use canonical::{compute_domain_digest, encode_bounded_canonical_jcs};
pub use error::{
    CausalDiagnostic, CausalValidationError, DiagnosticCode, ValidationStage, cmp_utf8_bytes,
};
pub use wire::{
    CoverageStatus, NormalizedAdmissionManifest, NormalizedCausalGraph, NormalizedCausalInput,
    NormalizedCausalRecord, RecipientAnchors, TypedGraphKey, ValidatedCausalInput,
};

use serde_json::Value;

/// Normative causal evidence input schema identifier.
pub const CAUSAL_INPUT_SCHEMA: &str = "axio.evidence.causal/1";
/// Normative causal validation error schema identifier.
pub const CAUSAL_ERROR_SCHEMA: &str = "axio.evidence.causal.error/1";
/// Reserved causal evaluator semantics identifier.
pub const CAUSAL_EVALUATOR_SEMANTICS: &str = "axio.evidence.eval/1";
/// Result discriminator for causal validation errors.
pub const CAUSAL_RESULT_KIND_ERROR: &str = "validation_error";

/// Distinct versioned digest domain for normalized causal projection graphs.
pub const CAUSAL_PROJECTION_DIGEST_DOMAIN: &str = "axio.evidence.causal.projection/1";
/// Distinct versioned digest domain for normalized causal input bundles.
pub const CAUSAL_INPUT_DIGEST_DOMAIN: &str = "axio.evidence.causal.input/1";
/// Distinct versioned digest domain for causal policy commitments.
pub const CAUSAL_POLICY_DIGEST_DOMAIN: &str = "axio.evidence.causal.policy/1";
/// Distinct versioned digest domain for causal snapshot/frontier commitments.
pub const CAUSAL_SNAPSHOT_DIGEST_DOMAIN: &str = "axio.evidence.causal.snapshot/1";
/// Distinct versioned digest domain for causal receipt payload commitments.
pub const CAUSAL_RECEIPT_DIGEST_DOMAIN: &str = "axio.evidence.causal.receipt/1";

/// Approved initial raw UTF-8 input byte limit (`8 MiB`).
pub const MAX_CAUSAL_INPUT_BYTES: usize = 8 * 1024 * 1024;
/// Approved initial JSON nesting depth limit (`32` levels).
pub const MAX_CAUSAL_JSON_NESTING: usize = 32;
/// Approved initial maximum graphs per input (`1,024`).
pub const MAX_CAUSAL_GRAPHS: usize = 1_024;
/// Approved initial maximum total events across all graphs (`4,096`).
pub const MAX_CAUSAL_EVENTS: usize = 4_096;
/// Approved initial maximum total parent edges across all graphs (`16,384`).
pub const MAX_CAUSAL_EDGES: usize = 16_384;
/// Approved initial canonical UTF-8 output serialization byte limit (`16 MiB`).
pub const MAX_CAUSAL_OUTPUT_BYTES: usize = 16 * 1024 * 1024;

/// Bounded engineering limits enforced during causal input admission and output serialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CausalLimits {
    /// Maximum raw UTF-8 input payload length in bytes before decoding.
    pub max_input_bytes: usize,
    /// Maximum JSON container nesting depth (`{` / `[`) before decoding.
    pub max_json_nesting: usize,
    /// Maximum number of graphs per input before indexing.
    pub max_graphs: usize,
    /// Maximum total event records across all graphs before indexing.
    pub max_events: usize,
    /// Maximum total parent edges across all graphs before indexing.
    pub max_edges: usize,
    /// Maximum canonical UTF-8 output serialization length in bytes.
    pub max_output_bytes: usize,
}

/// Approved initial offline engineering limit defaults (`docs/adr/causal-evidence/boundary.md`).
pub const CAUSAL_LIMITS_V1: CausalLimits = CausalLimits {
    max_input_bytes: MAX_CAUSAL_INPUT_BYTES,
    max_json_nesting: MAX_CAUSAL_JSON_NESTING,
    max_graphs: MAX_CAUSAL_GRAPHS,
    max_events: MAX_CAUSAL_EVENTS,
    max_edges: MAX_CAUSAL_EDGES,
    max_output_bytes: MAX_CAUSAL_OUTPUT_BYTES,
};

/// Strictly decode raw UTF-8 JSON bytes under Stage 1 causal wire bounds.
///
/// # Errors
///
/// Returns [`CausalValidationError`] on any Stage 1 byte, UTF-8, nesting, duplicate-key,
/// numeric, or JSON syntax violation.
pub fn parse_strict_causal_json(
    bytes: &[u8],
    limits: CausalLimits,
) -> Result<Value, CausalValidationError> {
    json_scan::parse_strict_json(bytes, limits)
}

/// Validate raw `axio.evidence.causal/1` UTF-8 JSON bytes against recipient anchors
/// using [`CAUSAL_LIMITS_V1`].
///
/// # Errors
///
/// Returns [`CausalValidationError`] with Stage 5 canonically ordered diagnostics
/// whenever any Stage 1, Stage 2, Stage 3, or output-serialization bound fails.
pub fn validate_causal_input_bytes(
    bytes: &[u8],
    anchors: &RecipientAnchors,
) -> Result<ValidatedCausalInput, CausalValidationError> {
    validate_causal_input_bytes_with_limits(bytes, anchors, CAUSAL_LIMITS_V1)
}

/// Validate raw `axio.evidence.causal/1` UTF-8 JSON bytes against recipient anchors
/// using caller-supplied [`CausalLimits`].
///
/// # Errors
///
/// Returns [`CausalValidationError`] with Stage 5 canonically ordered diagnostics
/// whenever any Stage 1, Stage 2, Stage 3, or output-serialization bound fails.
pub fn validate_causal_input_bytes_with_limits(
    bytes: &[u8],
    anchors: &RecipientAnchors,
    limits: CausalLimits,
) -> Result<ValidatedCausalInput, CausalValidationError> {
    // Stage 1: pre-index byte, UTF-8, nesting, duplicate-key, closed-schema, and count limits.
    let raw = decode::decode_stage1_input(bytes, limits)?;
    let normalized_graphs = wire::normalize_raw_graphs(&raw.graphs);

    // Stage 2 & Stage 3: collect all admission and structural diagnostics deterministically.
    let mut diagnostics = Vec::new();
    let computed_projection = admission::validate_stage2_admission(
        &raw,
        &normalized_graphs,
        anchors,
        limits.max_output_bytes,
        &mut diagnostics,
    );
    graph::validate_stage3_structure(&raw, &mut diagnostics);

    if !diagnostics.is_empty() {
        return Err(CausalValidationError::from_diagnostics(diagnostics));
    }

    let projection_digest = computed_projection.ok_or_else(|| {
        CausalValidationError::from_diagnostics(vec![CausalDiagnostic::new(
            ValidationStage::Stage2Admission,
            DiagnosticCode::AdmissionProjectionDigestMismatch,
            None,
            None,
            None,
        )])
    })?;

    let normalized = NormalizedCausalInput {
        schema: CAUSAL_INPUT_SCHEMA.to_owned(),
        admission: wire::normalize_raw_admission(&raw.admission),
        graphs: normalized_graphs,
    };

    // Post-validation canonical serialization bounded by `limits.max_output_bytes`.
    let canonical_bytes =
        canonical::encode_bounded_canonical_jcs(&normalized, limits.max_output_bytes)?;
    let input_digest =
        canonical::compute_causal_input_digest(&normalized, limits.max_output_bytes)?;

    Ok(ValidatedCausalInput {
        normalized,
        canonical_bytes,
        projection_digest,
        input_digest,
        total_events: raw.total_events,
        total_edges: raw.total_edges,
    })
}
