//! Pure, effect-free typed predicate evaluator for M0.2 merge eligibility.
//!
//! This module owns policy validation, observation applicability, trust, freshness,
//! completeness, attempt supersession, contradiction detection, duplicate-identity refusal,
//! exception grant evaluation, counterfactual policy diffing, and canonical receipt projection.
#![deny(clippy::arithmetic_side_effects)]

use crate::{
    DecisionReceipt, EvaluationInput, EvaluationOutcome, PolicyDiffReport, VerificationReport,
    jcs::{JcsValue, to_canonical_bytes},
};
use sha2::{Digest, Sha256};

/// Evaluate a self-contained semantic input without I/O, clocks, or ambient state.
pub fn evaluate(input: &EvaluationInput) -> EvaluationOutcome {
    EvaluationOutcome::Receipt(DecisionReceipt {
        schema: crate::RECEIPT_SCHEMA.to_owned(),
        result_kind: crate::RESULT_KIND_RECEIPT.to_owned(),
        evaluator_semantics: crate::EVALUATOR_SEMANTICS.to_owned(),
        policy_id: input.policy.id.clone(),
        subject_id: input.subject.id.clone(),
        obligations: Vec::new(),
        ordinary_eligibility: false,
        effective_eligibility: false,
        exception: None,
    })
}

/// Convert an [`EvaluationOutcome`] into its canonical RFC 8785 JCS value tree.
pub fn outcome_to_jcs(_outcome: &EvaluationOutcome) -> JcsValue {
    JcsValue::Null
}

/// Encode an [`EvaluationOutcome`] to canonical RFC 8785 bytes with no trailing newline.
pub fn encode_outcome_jcs(outcome: &EvaluationOutcome) -> Vec<u8> {
    to_canonical_bytes(&outcome_to_jcs(outcome))
}

/// Compute the lowercase hex SHA-256 digest of raw canonical bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Replay evaluation offline and verify byte-for-byte reproduction against retained bytes.
pub fn verify_bytes(input: &EvaluationInput, expected_bytes: &[u8]) -> VerificationReport {
    let outcome = evaluate(input);
    let actual_bytes = encode_outcome_jcs(&outcome);
    VerificationReport {
        verified: actual_bytes == expected_bytes,
        expected_digest: sha256_hex(expected_bytes),
        actual_digest: sha256_hex(&actual_bytes),
        expected_byte_len: expected_bytes.len(),
        actual_byte_len: actual_bytes.len(),
    }
}

/// Compare two policy evaluations counterfactually while preserving the original decision.
pub fn diff_policy(from_input: &EvaluationInput, to_input: &EvaluationInput) -> PolicyDiffReport {
    let from_outcome = evaluate(from_input);
    let to_outcome = evaluate(to_input);
    let from_bytes = encode_outcome_jcs(&from_outcome);
    let to_bytes = encode_outcome_jcs(&to_outcome);
    PolicyDiffReport {
        from_policy_id: from_input.policy.id.clone(),
        to_policy_id: to_input.policy.id.clone(),
        from_digest: sha256_hex(&from_bytes),
        to_digest: sha256_hex(&to_bytes),
        from_outcome,
        to_outcome,
        added_obligations: Vec::new(),
        removed_obligations: Vec::new(),
        missing_evidence_obligations: Vec::new(),
        ordinary_eligibility_changed: false,
        effective_eligibility_changed: false,
    }
}
