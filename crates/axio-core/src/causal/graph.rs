//! Stage 3 bounded iterative structural graph validation without repair.
//!
//! This module owns unique key/event indexing, parent edge validation, iterative
//! topological cycle detection, bitset ancestor closure, and redundant transitive edge rejection.
#![deny(clippy::arithmetic_side_effects)]

use super::{
    error::{CausalDiagnostic, DiagnosticCode, ValidationStage, cmp_utf8_bytes},
    wire::{RawCausalGraph, RawCausalInput, TypedGraphKey},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn stage3(
    code: DiagnosticCode,
    graph_key: &TypedGraphKey,
    id: Option<&str>,
    related_id: Option<&str>,
) -> CausalDiagnostic {
    CausalDiagnostic::new(
        ValidationStage::Stage3Structure,
        code,
        Some(graph_key.clone()),
        id.map(ToOwned::to_owned),
        related_id.map(ToOwned::to_owned),
    )
}

/// Compact flat bitset matrix storing `n` rows of `words = ceil(n / 64)` `u64` words.
struct BitsetMatrix {
    words_per_row: usize,
    words: Vec<u64>,
}

impl BitsetMatrix {
    fn new(node_count: usize) -> Option<Self> {
        let words_per_row = node_count.div_ceil(64);
        let total = node_count.checked_mul(words_per_row)?;
        Some(Self {
            words_per_row,
            words: vec![0u64; total],
        })
    }

    fn row_range(&self, row: usize) -> Option<std::ops::Range<usize>> {
        let start = row.checked_mul(self.words_per_row)?;
        let end = start.checked_add(self.words_per_row)?;
        Some(start..end)
    }

    fn set_bit(&mut self, row: usize, bit: usize) {
        let word_offset = bit / 64;
        let bit_offset = bit % 64;
        if let Some(range) = self.row_range(row)
            && let Some(row_slice) = self.words.get_mut(range)
            && let Some(word) = row_slice.get_mut(word_offset)
            && let Ok(shift) = u32::try_from(bit_offset)
            && let Some(mask) = 1u64.checked_shl(shift)
        {
            *word |= mask;
        }
    }

    fn or_row_into(&self, src_row: usize, dst: &mut [u64]) {
        if let Some(range) = self.row_range(src_row)
            && let Some(src_slice) = self.words.get(range)
        {
            for (d, &s) in dst.iter_mut().zip(src_slice.iter()) {
                *d |= s;
            }
        }
    }

    fn or_row_into_row(&mut self, src_row: usize, dst_row: usize) {
        if src_row == dst_row {
            return;
        }
        let (Some(src_range), Some(dst_range)) = (self.row_range(src_row), self.row_range(dst_row))
        else {
            return;
        };
        for offset in 0..self.words_per_row {
            if let Some(src_idx) = src_range.start.checked_add(offset)
                && let Some(dst_idx) = dst_range.start.checked_add(offset)
                && let Some(&src_word) = self.words.get(src_idx)
                && let Some(dst_word) = self.words.get_mut(dst_idx)
            {
                *dst_word |= src_word;
            }
        }
    }
}

fn slice_has_bit(words: &[u64], bit: usize) -> bool {
    let word_offset = bit / 64;
    let bit_offset = bit % 64;
    words
        .get(word_offset)
        .and_then(|&w| {
            u32::try_from(bit_offset)
                .ok()
                .and_then(|shift| 1u64.checked_shl(shift).map(|mask| (w & mask) != 0))
        })
        .unwrap_or(false)
}

/// Validate Stage 3 structural invariants across all graphs without repairing input.
pub(crate) fn validate_stage3_structure(
    raw: &RawCausalInput,
    diagnostics: &mut Vec<CausalDiagnostic>,
) {
    let mut key_counts: BTreeMap<&TypedGraphKey, usize> = BTreeMap::new();
    let mut global_event_owners: BTreeMap<&str, Vec<&TypedGraphKey>> = BTreeMap::new();

    for graph in &raw.graphs {
        let count = key_counts.entry(&graph.graph_key).or_insert(0);
        *count = count.saturating_add(1);
        for record in &graph.records {
            global_event_owners
                .entry(record.event_id.as_str())
                .or_default()
                .push(&graph.graph_key);
        }
    }

    for (&key, &count) in &key_counts {
        if count > 1 {
            diagnostics.push(stage3(
                DiagnosticCode::GraphDuplicateGraphKey,
                key,
                None,
                None,
            ));
        }
    }

    for (&event_id, owners) in &global_event_owners {
        if owners.len() > 1 {
            for &owner_key in owners {
                diagnostics.push(stage3(
                    DiagnosticCode::GraphDuplicateEventId,
                    owner_key,
                    Some(event_id),
                    None,
                ));
            }
        }
    }

    for graph in &raw.graphs {
        if key_counts.get(&graph.graph_key).copied().unwrap_or(0) == 1 {
            validate_single_graph(graph, &global_event_owners, diagnostics);
        }
    }
}

fn validate_single_graph(
    graph: &RawCausalGraph,
    global_event_owners: &BTreeMap<&str, Vec<&TypedGraphKey>>,
    diagnostics: &mut Vec<CausalDiagnostic>,
) {
    let mut local_ids: BTreeSet<&str> = BTreeSet::new();
    let mut has_local_duplicate = false;
    for record in &graph.records {
        if !local_ids.insert(record.event_id.as_str()) {
            has_local_duplicate = true;
        }
    }

    let mut has_edge_error = false;
    for record in &graph.records {
        let mut seen_parents: BTreeSet<&str> = BTreeSet::new();
        for parent in &record.parents {
            let p = parent.as_str();
            if p == record.event_id.as_str() {
                has_edge_error = true;
                diagnostics.push(stage3(
                    DiagnosticCode::GraphSelfReference,
                    &graph.graph_key,
                    Some(record.event_id.as_str()),
                    Some(p),
                ));
            }
            if !seen_parents.insert(p) {
                has_edge_error = true;
                diagnostics.push(stage3(
                    DiagnosticCode::GraphDuplicateParent,
                    &graph.graph_key,
                    Some(record.event_id.as_str()),
                    Some(p),
                ));
            }
            if !local_ids.contains(p) {
                has_edge_error = true;
                let code = if global_event_owners.contains_key(p) {
                    DiagnosticCode::GraphCrossKeyParent
                } else {
                    DiagnosticCode::GraphDanglingParent
                };
                diagnostics.push(stage3(
                    code,
                    &graph.graph_key,
                    Some(record.event_id.as_str()),
                    Some(p),
                ));
            }
        }
    }

    if has_local_duplicate || has_edge_error {
        return;
    }
    validate_dag_and_transitive_reduction(graph, diagnostics);
}

fn validate_dag_and_transitive_reduction(
    graph: &RawCausalGraph,
    diagnostics: &mut Vec<CausalDiagnostic>,
) {
    let n = graph.records.len();
    if n == 0 {
        return;
    }

    let mut sorted_records: Vec<&super::wire::RawCausalRecord> = graph.records.iter().collect();
    sorted_records.sort_by(|a, b| cmp_utf8_bytes(&a.event_id, &b.event_id));

    let id_to_idx: BTreeMap<&str, usize> = sorted_records
        .iter()
        .enumerate()
        .map(|(idx, rec)| (rec.event_id.as_str(), idx))
        .collect();

    let mut parents_idx: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut children_idx: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indegree: Vec<usize> = vec![0usize; n];
    let mut outdegree: Vec<usize> = vec![0usize; n];

    for (v_idx, rec) in sorted_records.iter().enumerate() {
        for parent in &rec.parents {
            if let Some(&p_idx) = id_to_idx.get(parent.as_str()) {
                if let Some(p_vec) = parents_idx.get_mut(v_idx) {
                    p_vec.push(p_idx);
                }
                if let Some(c_vec) = children_idx.get_mut(p_idx) {
                    c_vec.push(v_idx);
                }
                if let Some(indeg) = indegree.get_mut(v_idx) {
                    *indeg = indeg.saturating_add(1);
                }
                if let Some(outdeg) = outdegree.get_mut(p_idx) {
                    *outdeg = outdeg.saturating_add(1);
                }
            }
        }
    }

    let mut queue: VecDeque<usize> = indegree
        .iter()
        .enumerate()
        .filter_map(|(idx, &deg)| (deg == 0).then_some(idx))
        .collect();
    let mut topo_order: Vec<usize> = Vec::with_capacity(n);

    while let Some(node) = queue.pop_front() {
        topo_order.push(node);
        if let Some(children) = children_idx.get(node) {
            for &child in children {
                if let Some(deg) = indegree.get_mut(child) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        queue.push_back(child);
                    }
                }
            }
        }
    }

    if topo_order.len() != n {
        let min_cycle_id =
            find_canonical_cycle_vertex(&sorted_records, &parents_idx, &indegree, &mut outdegree);
        diagnostics.push(stage3(
            DiagnosticCode::GraphCycleDetected,
            &graph.graph_key,
            min_cycle_id,
            None,
        ));
        return;
    }

    check_redundant_transitive_edges(
        &graph.graph_key,
        &sorted_records,
        &parents_idx,
        &topo_order,
        diagnostics,
    );
}

fn find_canonical_cycle_vertex<'a>(
    sorted_records: &[&'a super::wire::RawCausalRecord],
    parents_idx: &[Vec<usize>],
    remaining_indegree: &[usize],
    outdegree: &mut [usize],
) -> Option<&'a str> {
    let n = sorted_records.len();
    let mut active: Vec<bool> = remaining_indegree.iter().map(|&deg| deg > 0).collect();
    let mut rev_queue: VecDeque<usize> = (0..n)
        .filter(|&i| {
            active.get(i).copied().unwrap_or(false) && outdegree.get(i).copied().unwrap_or(0) == 0
        })
        .collect();

    while let Some(node) = rev_queue.pop_front() {
        if let Some(slot) = active.get_mut(node) {
            *slot = false;
        }
        if let Some(parents) = parents_idx.get(node) {
            for &p in parents {
                if active.get(p).copied().unwrap_or(false)
                    && let Some(outdeg) = outdegree.get_mut(p)
                {
                    *outdeg = outdeg.saturating_sub(1);
                    if *outdeg == 0 {
                        rev_queue.push_back(p);
                    }
                }
            }
        }
    }

    // `sorted_records` is ordered in unsigned UTF-8 byte order of `event_id`, so the
    // first active vertex index is the canonically smallest event ID on a cycle.
    let witness_idx = active
        .iter()
        .position(|&is_cycle| is_cycle)
        .or_else(|| remaining_indegree.iter().position(|&deg| deg > 0));
    witness_idx
        .and_then(|idx| sorted_records.get(idx))
        .map(|rec| rec.event_id.as_str())
}

fn check_redundant_transitive_edges(
    graph_key: &TypedGraphKey,
    sorted_records: &[&super::wire::RawCausalRecord],
    parents_idx: &[Vec<usize>],
    topo_order: &[usize],
    diagnostics: &mut Vec<CausalDiagnostic>,
) {
    let n = sorted_records.len();
    let Some(mut ancestors) = BitsetMatrix::new(n) else {
        return;
    };
    let mut union_parent_anc = vec![0u64; ancestors.words_per_row];

    for &v_idx in topo_order {
        union_parent_anc.fill(0);
        let Some(parents) = parents_idx.get(v_idx) else {
            continue;
        };
        for &p_idx in parents {
            ancestors.or_row_into(p_idx, &mut union_parent_anc);
            ancestors.or_row_into_row(p_idx, v_idx);
            ancestors.set_bit(v_idx, p_idx);
        }
        for &p_idx in parents {
            if slice_has_bit(&union_parent_anc, p_idx)
                && let Some(v_rec) = sorted_records.get(v_idx)
                && let Some(p_rec) = sorted_records.get(p_idx)
            {
                diagnostics.push(stage3(
                    DiagnosticCode::GraphRedundantTransitiveEdge,
                    graph_key,
                    Some(v_rec.event_id.as_str()),
                    Some(p_rec.event_id.as_str()),
                ));
            }
        }
    }
}
