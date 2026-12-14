//! in-toto Statement v1 witness validation.
//!
//! This module owns validating that `in-toto-witness.json` conforms to the
//! in-toto Statement v1 envelope and embeds Axio decision and evidence references.

use crate::{EvaluatorError, InTotoWitnessSummary};

pub(crate) fn validate_in_toto_witness(
    _raw_json: &[u8],
) -> Result<InTotoWitnessSummary, EvaluatorError> {
    Err(EvaluatorError::NotImplemented(
        "in_toto::validate_in_toto_witness",
    ))
}
