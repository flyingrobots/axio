//! Wire types, validated normalized causal inputs, and unsigned UTF-8 normalization.
//!
//! This module owns `TypedGraphKey`, `CoverageStatus`, `RecipientAnchors`, raw/normalized
//! causal input structures, `ValidatedCausalInput`, and deterministic UTF-8 normalization.
#![deny(clippy::arithmetic_side_effects)]

use super::error::cmp_utf8_bytes;
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::BTreeSet};

/// Unique typed graph key ordered by `(kind, id)` in unsigned UTF-8 byte order.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TypedGraphKey {
    /// Non-empty graph kind discriminator (e.g. `"review"`, `"challenge"`).
    pub kind: String,
    /// Non-empty graph identifier within `kind`.
    pub id: String,
}

impl TypedGraphKey {
    /// Construct a typed graph key.
    pub fn new(kind: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            id: id.into(),
        }
    }
}

impl Ord for TypedGraphKey {
    fn cmp(&self, other: &Self) -> Ordering {
        cmp_utf8_bytes(&self.kind, &other.kind).then_with(|| cmp_utf8_bytes(&self.id, &other.id))
    }
}

impl PartialOrd for TypedGraphKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Coverage completeness reported by the Stage 2 admission manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoverageStatus {
    /// Every recipient-selected tip and scope is completely covered.
    Complete,
    /// Projection is incomplete and MUST fail admission for complete evaluation.
    Partial,
}

/// Recipient-supplied trust anchors checked out-of-band at Stage 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientAnchors {
    /// Trusted policy identity chosen by recipient configuration.
    pub trusted_policy_id: String,
    /// Evaluation instant as an IEEE-754 safe integer.
    pub evaluation_instant: i64,
    /// Set of trusted admission adapter identities.
    pub trusted_adapters: BTreeSet<String>,
    /// Expected subject reference bound by the manifest and every graph.
    pub expected_subject_ref: String,
    /// Expected evaluated frontier reference bound by the manifest and every graph.
    pub expected_frontier_ref: String,
    /// Recipient-selected tips that MUST all appear in `admission.selected_tips`.
    pub expected_selected_tips: BTreeSet<String>,
    /// Scopes that MUST appear in `admission.scope_inventory`.
    pub required_scopes: BTreeSet<String>,
}

/// Decoded Stage 1 admission manifest prior to Stage 2/3 validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawAdmissionManifest {
    pub(crate) admission_ref: String,
    pub(crate) source_law: String,
    pub(crate) source_schema: String,
    pub(crate) subject_ref: String,
    pub(crate) frontier_ref: String,
    pub(crate) selected_tips: Vec<String>,
    pub(crate) scope_inventory: Vec<String>,
    pub(crate) coverage: CoverageStatus,
    pub(crate) projection_digest: String,
    pub(crate) adapter_id: String,
}

/// Decoded Stage 1 causal record prior to Stage 3 validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawCausalRecord {
    pub(crate) event_id: String,
    pub(crate) producer: String,
    pub(crate) reviewed_basis: String,
    pub(crate) kind: String,
    pub(crate) payload_ref: String,
    pub(crate) evidence_ref: String,
    pub(crate) parents: Vec<String>,
}

/// Decoded Stage 1 causal graph prior to Stage 2/3 validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawCausalGraph {
    pub(crate) graph_key: TypedGraphKey,
    pub(crate) subject_ref: String,
    pub(crate) frontier_ref: String,
    pub(crate) admission_ref: String,
    pub(crate) records: Vec<RawCausalRecord>,
}

/// Decoded Stage 1 causal input bundle prior to Stage 2/3 validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawCausalInput {
    pub(crate) admission: RawAdmissionManifest,
    pub(crate) graphs: Vec<RawCausalGraph>,
    pub(crate) total_events: usize,
    pub(crate) total_edges: usize,
}

/// Normalized Stage 2 admission manifest (`selected_tips` and `scope_inventory` sorted in UTF-8 order).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedAdmissionManifest {
    /// Admission reference shared by all graphs in this input.
    pub admission_ref: String,
    /// Source history law identifier.
    pub source_law: String,
    /// Source schema identifier.
    pub source_schema: String,
    /// Bound subject reference.
    pub subject_ref: String,
    /// Bound evaluated frontier reference.
    pub frontier_ref: String,
    /// Selected tips sorted in unsigned UTF-8 byte order.
    pub selected_tips: Vec<String>,
    /// Scope inventory sorted in unsigned UTF-8 byte order.
    pub scope_inventory: Vec<String>,
    /// Coverage completeness status.
    pub coverage: CoverageStatus,
    /// Lowercase 64-char hex SHA-256 projection digest over normalized graphs.
    pub projection_digest: String,
    /// Adapter identity that produced the projection.
    pub adapter_id: String,
}

/// Normalized causal record with `parents` sorted in unsigned UTF-8 byte order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedCausalRecord {
    /// Immutable content identity of the original statement.
    pub event_id: String,
    /// Authenticated principal identifier.
    pub producer: String,
    /// Opaque original observation coordinate.
    pub reviewed_basis: String,
    /// Profile-defined fact kind.
    pub kind: String,
    /// Immutable payload reference.
    pub payload_ref: String,
    /// Immutable supporting evidence reference.
    pub evidence_ref: String,
    /// Immediate predecessor event IDs sorted in unsigned UTF-8 byte order.
    pub parents: Vec<String>,
}

/// Normalized causal graph with `records` sorted by `event_id` in unsigned UTF-8 byte order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedCausalGraph {
    /// Unique typed key for this graph.
    pub graph_key: TypedGraphKey,
    /// Bound subject reference.
    pub subject_ref: String,
    /// Bound frontier reference.
    pub frontier_ref: String,
    /// Bound admission reference.
    pub admission_ref: String,
    /// Validated records sorted in unsigned UTF-8 byte order of `event_id`.
    pub records: Vec<NormalizedCausalRecord>,
}

/// Normalized `axio.evidence.causal/1` wire input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedCausalInput {
    /// Fixed input schema identifier (`"axio.evidence.causal/1"`).
    pub schema: String,
    /// Normalized admission manifest.
    pub admission: NormalizedAdmissionManifest,
    /// Normalized graphs sorted by `graph_key` in unsigned UTF-8 byte order.
    pub graphs: Vec<NormalizedCausalGraph>,
}

/// Validated, normalized, and bounded `axio.evidence.causal/1` input bundle.
///
/// Constructible only after passing Stage 1 pre-index bounds, Stage 2 admission
/// manifest reconciliation, Stage 3 iterative structural validation, and bounded
/// canonical serialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedCausalInput {
    pub(crate) normalized: NormalizedCausalInput,
    pub(crate) canonical_bytes: Vec<u8>,
    pub(crate) projection_digest: String,
    pub(crate) input_digest: String,
    pub(crate) total_events: usize,
    pub(crate) total_edges: usize,
}

impl ValidatedCausalInput {
    /// Borrow the normalized wire input.
    pub fn normalized(&self) -> &NormalizedCausalInput {
        &self.normalized
    }

    /// Borrow the canonical RFC 8785 JCS UTF-8 bytes of the normalized input.
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.canonical_bytes
    }

    /// Borrow the versioned SHA-256 projection digest (`axio.evidence.causal.projection/1`).
    pub fn projection_digest(&self) -> &str {
        &self.projection_digest
    }

    /// Borrow the versioned SHA-256 normalized input digest (`axio.evidence.causal.input/1`).
    pub fn input_digest(&self) -> &str {
        &self.input_digest
    }

    /// Return the number of graphs in the validated input.
    pub fn graph_count(&self) -> usize {
        self.normalized.graphs.len()
    }

    /// Return the total number of events across all graphs.
    pub fn total_events(&self) -> usize {
        self.total_events
    }

    /// Return the total number of parent edges across all graphs.
    pub fn total_edges(&self) -> usize {
        self.total_edges
    }
}

fn cmp_vec_utf8(left: &[String], right: &[String]) -> Ordering {
    for (a, b) in left.iter().zip(right.iter()) {
        let ord = cmp_utf8_bytes(a, b);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    left.len().cmp(&right.len())
}

fn cmp_normalized_record(
    left: &NormalizedCausalRecord,
    right: &NormalizedCausalRecord,
) -> Ordering {
    cmp_utf8_bytes(&left.event_id, &right.event_id)
        .then_with(|| cmp_utf8_bytes(&left.producer, &right.producer))
        .then_with(|| cmp_utf8_bytes(&left.reviewed_basis, &right.reviewed_basis))
        .then_with(|| cmp_utf8_bytes(&left.kind, &right.kind))
        .then_with(|| cmp_utf8_bytes(&left.payload_ref, &right.payload_ref))
        .then_with(|| cmp_utf8_bytes(&left.evidence_ref, &right.evidence_ref))
        .then_with(|| cmp_vec_utf8(&left.parents, &right.parents))
}

fn cmp_normalized_graph(left: &NormalizedCausalGraph, right: &NormalizedCausalGraph) -> Ordering {
    left.graph_key
        .cmp(&right.graph_key)
        .then_with(|| cmp_utf8_bytes(&left.subject_ref, &right.subject_ref))
        .then_with(|| cmp_utf8_bytes(&left.frontier_ref, &right.frontier_ref))
        .then_with(|| cmp_utf8_bytes(&left.admission_ref, &right.admission_ref))
}

/// Normalize raw graphs in unsigned UTF-8 byte order (permutation-invariant).
pub(crate) fn normalize_raw_graphs(raw_graphs: &[RawCausalGraph]) -> Vec<NormalizedCausalGraph> {
    let mut graphs: Vec<NormalizedCausalGraph> = raw_graphs
        .iter()
        .map(|graph| {
            let mut records: Vec<NormalizedCausalRecord> = graph
                .records
                .iter()
                .map(|rec| {
                    let mut parents = rec.parents.clone();
                    parents.sort_by(|a, b| cmp_utf8_bytes(a, b));
                    NormalizedCausalRecord {
                        event_id: rec.event_id.clone(),
                        producer: rec.producer.clone(),
                        reviewed_basis: rec.reviewed_basis.clone(),
                        kind: rec.kind.clone(),
                        payload_ref: rec.payload_ref.clone(),
                        evidence_ref: rec.evidence_ref.clone(),
                        parents,
                    }
                })
                .collect();
            records.sort_by(cmp_normalized_record);
            NormalizedCausalGraph {
                graph_key: graph.graph_key.clone(),
                subject_ref: graph.subject_ref.clone(),
                frontier_ref: graph.frontier_ref.clone(),
                admission_ref: graph.admission_ref.clone(),
                records,
            }
        })
        .collect();
    graphs.sort_by(cmp_normalized_graph);
    graphs
}

/// Normalize a raw admission manifest in unsigned UTF-8 byte order.
pub(crate) fn normalize_raw_admission(raw: &RawAdmissionManifest) -> NormalizedAdmissionManifest {
    let mut selected_tips = raw.selected_tips.clone();
    selected_tips.sort_by(|a, b| cmp_utf8_bytes(a, b));
    let mut scope_inventory = raw.scope_inventory.clone();
    scope_inventory.sort_by(|a, b| cmp_utf8_bytes(a, b));
    NormalizedAdmissionManifest {
        admission_ref: raw.admission_ref.clone(),
        source_law: raw.source_law.clone(),
        source_schema: raw.source_schema.clone(),
        subject_ref: raw.subject_ref.clone(),
        frontier_ref: raw.frontier_ref.clone(),
        selected_tips,
        scope_inventory,
        coverage: raw.coverage,
        projection_digest: raw.projection_digest.clone(),
        adapter_id: raw.adapter_id.clone(),
    }
}
