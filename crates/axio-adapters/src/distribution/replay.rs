//! Offline replay of retained distribution evidence and release v1 decisions.

use super::{DistributionError, DistributionEvaluation, TrustedCapture};
use axio_core::{InputError, ReleaseVerificationReport};
use std::collections::BTreeMap;
use thiserror::Error;

/// Untrusted retained documents and payloads for a single historical decision.
pub struct ReplayBundle<'a> {
    /// Original profile documents, versioned contract files, v1 input and receipt.
    pub documents: BTreeMap<&'a str, &'a [u8]>,
    /// Raw payload bytes keyed by manifest name.
    pub artifacts: BTreeMap<&'a str, &'a [u8]>,
}

/// Reproduced historical decision. A verified decision can be ineligible.
#[non_exhaustive]
pub struct DistributionReplay {
    /// Reconstructed per-key outcomes, projected input and decision.
    pub evaluation: DistributionEvaluation,
    /// Receipt and artifact checks from the release v1 verifier.
    pub verification: ReleaseVerificationReport,
}

/// Why historical replay could not verify the saved decision.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ReplayError {
    /// A document or payload needed to reconstruct the decision is missing.
    #[error("incomplete distribution replay, missing {name}")]
    Incomplete {
        /// Required document name or the payload category.
        name: &'static str,
    },
    /// A retained public file differs from the original policy snapshot.
    #[error("retained contract differs from the snapshot for {name}")]
    ContractMismatch {
        /// Required contract path.
        name: &'static str,
    },
    /// The submitted evidence could not reproduce the historical evaluation.
    #[error("incomplete distribution replay, original evidence failed validation")]
    Reconstruction(#[from] DistributionError),
    /// Strict decoding of the retained release input failed.
    #[error("invalid retained release input")]
    InvalidProjection(#[from] InputError),
    /// A projected field differs from the reconstructed release input.
    #[error("retained release input differs from the reconstruction")]
    ProjectionMismatch,
    /// The saved decision differs from the canonical release receipt.
    #[error("retained release receipt differs from the reconstruction")]
    ReceiptMismatch,
    /// Temporary refusal during the test-first checkpoint.
    #[error("distribution replay is not implemented")]
    NotImplemented,
}

/// Replay a retained decision using independently trusted historical pins.
///
/// # Errors
///
/// The checkpoint refuses all replays until verification is implemented.
pub fn replay_distribution(
    _bundle: &ReplayBundle<'_>,
    _capture: &TrustedCapture<'_>,
) -> Result<DistributionReplay, ReplayError> {
    Err(ReplayError::NotImplemented)
}
