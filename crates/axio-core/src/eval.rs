//! Pure, effect-free v1 merge acceptance evaluator.
//!
//! This module owns policy validation, transitive acyclic dependency closure,
//! duplicate-identity refusal, exact subject binding, producer authority, freshness,
//! completeness, attempt supersession, contradiction detection, and exception grants.
#![deny(clippy::arithmetic_side_effects)]

use crate::{
    ERROR_SCHEMA, EVALUATOR_SEMANTICS, RESULT_KIND_ERROR,
    contract::{EvaluationError, EvaluationOutcome, MergeInput},
};

/// Evaluate a v1 merge input bundle deterministically without I/O, clocks, or ambient state.
pub fn evaluate(input: &MergeInput) -> EvaluationOutcome {
    EvaluationOutcome::Error(EvaluationError {
        schema: ERROR_SCHEMA.to_owned(),
        evaluator_semantics: EVALUATOR_SEMANTICS.to_owned(),
        result_kind: RESULT_KIND_ERROR.to_owned(),
        subject_id: Some(input.subject.id.clone()),
        policy_id: Some(input.policy.id.clone()),
        error_category: "not-implemented".to_owned(),
        reason: "evaluator.not_implemented".to_owned(),
    })
}
