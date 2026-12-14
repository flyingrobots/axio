//! in-toto Statement v1 outer decision envelope construction.
//!
//! This module owns building conforming `https://in-toto.io/Statement/v1` envelopes
//! matching `contracts/v1/in-toto-decision.schema.json`.

use crate::{
    contract::{InTotoDecisionStatement, MergeInput, MergeReceipt},
    jcs::JcsError,
};

/// Build a conforming in-toto Statement v1 decision envelope from a merge input and receipt.
///
/// # Errors
///
/// Returns [`JcsError`] if canonical JCS encoding of the subject, receipt, or observations fails.
pub fn build_in_toto_decision_statement(
    _input: &MergeInput,
    _receipt: &MergeReceipt,
) -> Result<InTotoDecisionStatement, JcsError> {
    Err(JcsError::Serialization {
        message: "not yet implemented".to_owned(),
    })
}
