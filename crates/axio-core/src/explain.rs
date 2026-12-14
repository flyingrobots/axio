//! Structured human and machine explanation of merge decision receipts.
//!
//! This module owns deterministic receipt explanations referencing exact obligation IDs,
//! evidence identities, reason codes, and applied exceptions.

use crate::contract::{MergeReceipt, ReceiptExplanation};

/// Produce a structured explanation for a [`MergeReceipt`].
pub fn explain_receipt(receipt: &MergeReceipt) -> ReceiptExplanation {
    ReceiptExplanation {
        subject_id: receipt.subject_id.clone(),
        policy_id: receipt.policy_id.clone(),
        ordinary_eligibility: receipt.ordinary_eligibility,
        effective_eligibility: receipt.effective_eligibility,
        summary: String::new(),
        obligations: Vec::new(),
        applied_exception: None,
    }
}
