//! in-toto Statement v1 outer decision envelope construction.
//!
//! This module owns building conforming `https://in-toto.io/Statement/v1` envelopes
//! matching `contracts/v1/in-toto-decision.schema.json`.

use crate::{
    IN_TOTO_PREDICATE_TYPE, IN_TOTO_STATEMENT_TYPE,
    contract::{
        DecisionPayload, DigestSet, EvidenceReference, InTotoDecisionStatement,
        InTotoEvaluationContext, MergeDecisionPredicate, MergeInput, MergeReceipt, Observation,
        ResourceDescriptor,
    },
    eval::compare_observations,
    jcs::{JcsError, encode_canonical_jcs, sha256_hex},
};

/// Build a conforming in-toto Statement v1 decision envelope from a merge input and receipt.
///
/// # Errors
///
/// Returns [`JcsError`] if canonical JCS encoding of the subject, receipt, or observations fails.
pub fn build_in_toto_decision_statement(
    input: &MergeInput,
    receipt: &MergeReceipt,
) -> Result<InTotoDecisionStatement, JcsError> {
    let subject_bytes = encode_canonical_jcs(&input.subject)?;
    let subject_name = format!(
        "axio:subject:{}/pr/{}:{}..{}:{}",
        input.subject.repository,
        input.subject.pull_request,
        input.subject.base,
        input.subject.head,
        input.subject.integration
    );
    let subject = vec![ResourceDescriptor {
        name: subject_name,
        digest: DigestSet {
            sha256: sha256_hex(&subject_bytes),
        },
    }];

    let receipt_bytes = encode_canonical_jcs(receipt)?;
    let decision = DecisionPayload {
        decision_digest: DigestSet {
            sha256: sha256_hex(&receipt_bytes),
        },
        receipt: receipt.clone(),
    };

    let mut sorted_observations: Vec<&Observation> = input.observations.iter().collect();
    sorted_observations.sort_by(|left, right| compare_observations(left, right));
    let evidence_references = if sorted_observations.is_empty() {
        None
    } else {
        let mut refs = Vec::with_capacity(sorted_observations.len());
        for obs in sorted_observations {
            let obs_bytes = encode_canonical_jcs(obs)?;
            refs.push(EvidenceReference {
                identity: obs.identity.clone(),
                obligation: obs.obligation.clone(),
                producer: obs.producer.clone(),
                digest: DigestSet {
                    sha256: sha256_hex(&obs_bytes),
                },
            });
        }
        Some(refs)
    };

    let evaluation_context = Some(InTotoEvaluationContext {
        evaluation_tick: input.context.evaluation_tick,
        window_start_tick: input.context.window_start_tick,
        window_end_tick: input.context.window_end_tick,
    });

    Ok(InTotoDecisionStatement {
        statement_type: IN_TOTO_STATEMENT_TYPE.to_owned(),
        subject,
        predicate_type: IN_TOTO_PREDICATE_TYPE.to_owned(),
        predicate: MergeDecisionPredicate {
            decision,
            evidence_references,
            evaluation_context,
        },
    })
}
