//! Structured human and machine explanation of merge decision receipts.
//!
//! This module owns deterministic receipt explanations referencing exact obligation IDs,
//! evidence identities, reason codes, and applied exceptions.

use crate::contract::{MergeReceipt, ObligationExplanation, ReceiptExplanation};

/// Produce a structured explanation for a [`MergeReceipt`].
pub fn explain_receipt(receipt: &MergeReceipt) -> ReceiptExplanation {
    let waived_id = receipt.exception.as_ref().map(|ex| ex.obligation.as_str());
    let obligations: Vec<ObligationExplanation> = receipt
        .obligations
        .iter()
        .map(|ob| {
            let waived_by_exception = waived_id == Some(ob.id.as_str());
            let evidence_text = if ob.evidence.is_empty() {
                "no supporting evidence".to_owned()
            } else {
                format!("evidence [{}]", ob.evidence.join(", "))
            };
            let waiver_suffix = if waived_by_exception {
                " (waived by authorized exception)"
            } else {
                ""
            };
            let summary = format!(
                "obligation `{}` is {} ({}; {}){waiver_suffix}",
                ob.id,
                ob.state.as_str(),
                ob.reason,
                evidence_text
            );
            ObligationExplanation {
                id: ob.id.clone(),
                state: ob.state,
                reason: ob.reason.clone(),
                evidence: ob.evidence.clone(),
                waived_by_exception,
                summary,
            }
        })
        .collect();

    let summary = match (
        receipt.ordinary_eligibility,
        receipt.effective_eligibility,
        &receipt.exception,
    ) {
        (true, true, _) => format!(
            "subject `{}` is eligible under policy `{}`",
            receipt.subject_id, receipt.policy_id
        ),
        (false, true, Some(ex)) => format!(
            "subject `{}` is ordinarily ineligible under policy `{}`, but effectively eligible via exception on `{}` by `{}` (remediation: {})",
            receipt.subject_id, receipt.policy_id, ex.obligation, ex.grant_issuer, ex.remediation
        ),
        _ => format!(
            "subject `{}` is ineligible under policy `{}`",
            receipt.subject_id, receipt.policy_id
        ),
    };

    ReceiptExplanation {
        subject_id: receipt.subject_id.clone(),
        policy_id: receipt.policy_id.clone(),
        ordinary_eligibility: receipt.ordinary_eligibility,
        effective_eligibility: receipt.effective_eligibility,
        summary,
        obligations,
        applied_exception: receipt.exception.clone(),
    }
}
