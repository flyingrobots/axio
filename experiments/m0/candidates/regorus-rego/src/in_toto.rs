//! in-toto Statement v1 witness validation.
//!
//! This module owns validating that `in-toto-witness.json` conforms to the
//! in-toto Statement v1 envelope, embeds Axio decision and evidence references,
//! and binds the canonical JCS receipt SHA-256 digest deterministically.

use crate::{EvaluatorError, InTotoWitnessSummary, RECEIPT_SCHEMA, to_jcs_bytes};
use serde_json::Value;
use sha2::{Digest, Sha256};

const IN_TOTO_STATEMENT_V1: &str = "https://in-toto.io/Statement/v1";

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn require_str<'a>(obj: &'a Value, field: &str) -> Result<&'a str, EvaluatorError> {
    obj.get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| EvaluatorError::InToto(format!("missing or empty string field `{field}`")))
}

fn validate_subjects(subjects: &[Value]) -> Result<(), EvaluatorError> {
    if subjects.is_empty() {
        return Err(EvaluatorError::InToto(
            "statement.subject must contain at least one subject".to_owned(),
        ));
    }
    for subject in subjects {
        let _name = require_str(subject, "name")?;
        let digest_map = subject
            .get("digest")
            .and_then(Value::as_object)
            .ok_or_else(|| EvaluatorError::InToto("subject.digest must be an object".to_owned()))?;
        let sha = digest_map
            .get("sha256")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                EvaluatorError::InToto("subject.digest.sha256 is required".to_owned())
            })?;
        if !is_valid_sha256_hex(sha) {
            return Err(EvaluatorError::InToto(format!(
                "invalid subject sha256 digest: {sha}"
            )));
        }
    }
    Ok(())
}

pub(crate) fn validate_in_toto_witness(
    raw_json: &[u8],
) -> Result<InTotoWitnessSummary, EvaluatorError> {
    let doc: Value = serde_json::from_slice(raw_json)?;
    let statement_type = require_str(&doc, "_type")?;
    if statement_type != IN_TOTO_STATEMENT_V1 {
        return Err(EvaluatorError::InToto(format!(
            "expected _type {IN_TOTO_STATEMENT_V1}, got {statement_type}"
        )));
    }

    let subjects = doc
        .get("subject")
        .and_then(Value::as_array)
        .ok_or_else(|| EvaluatorError::InToto("statement.subject must be an array".to_owned()))?;
    validate_subjects(subjects)?;

    let predicate_type = require_str(&doc, "predicateType")?;
    let predicate = doc
        .get("predicate")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            EvaluatorError::InToto("statement.predicate must be an object".to_owned())
        })?;

    let decision = predicate
        .get("decision")
        .ok_or_else(|| EvaluatorError::InToto("predicate.decision is required".to_owned()))?;
    let receipt = decision.get("receipt").ok_or_else(|| {
        EvaluatorError::InToto("predicate.decision.receipt is required".to_owned())
    })?;
    let receipt_schema = require_str(receipt, "schema")?;
    if receipt_schema != RECEIPT_SCHEMA {
        return Err(EvaluatorError::InToto(format!(
            "expected receipt schema {RECEIPT_SCHEMA}, got {receipt_schema}"
        )));
    }
    let declared_digest = decision
        .get("decision_digest")
        .and_then(|d| d.get("sha256"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            EvaluatorError::InToto(
                "predicate.decision.decision_digest.sha256 is required".to_owned(),
            )
        })?;
    if !is_valid_sha256_hex(declared_digest) {
        return Err(EvaluatorError::InToto(format!(
            "invalid declared decision sha256 digest: {declared_digest}"
        )));
    }

    // Deterministic offline check: recompute SHA-256 over JCS(predicate.decision.receipt).
    let canonical_receipt = to_jcs_bytes(receipt)?;
    let computed_digest = hex::encode(Sha256::digest(&canonical_receipt));
    if computed_digest != declared_digest {
        return Err(EvaluatorError::InToto(format!(
            "decision digest mismatch: declared {declared_digest}, computed {computed_digest}"
        )));
    }

    let evidence_refs = predicate
        .get("evidence_references")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            EvaluatorError::InToto("predicate.evidence_references must be an array".to_owned())
        })?;
    if evidence_refs.is_empty() {
        return Err(EvaluatorError::InToto(
            "predicate.evidence_references must be non-empty".to_owned(),
        ));
    }
    for entry in evidence_refs {
        let _id = require_str(entry, "identity")?;
        let _ob = require_str(entry, "obligation")?;
        let _prod = require_str(entry, "producer")?;
        let sha = entry
            .get("digest")
            .and_then(|d| d.get("sha256"))
            .and_then(Value::as_str)
            .ok_or_else(|| {
                EvaluatorError::InToto("evidence_references[].digest.sha256 is required".to_owned())
            })?;
        if !is_valid_sha256_hex(sha) {
            return Err(EvaluatorError::InToto(format!(
                "invalid evidence reference sha256 digest: {sha}"
            )));
        }
    }

    Ok(InTotoWitnessSummary {
        statement_type: statement_type.to_owned(),
        predicate_type: predicate_type.to_owned(),
        subject_count: subjects.len(),
        evidence_reference_count: evidence_refs.len(),
    })
}
