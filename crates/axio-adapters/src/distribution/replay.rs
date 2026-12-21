//! Offline replay of retained distribution evidence and release v1 decisions.

use super::{
    BindingError, DistributionError, DistributionEvaluation, DistributionFiles, TrustedCapture,
    policy::CONTRACTS, projection,
};
use axio_core::{
    InputError, JcsError, ReleaseVerificationError, ReleaseVerificationReport,
    encode_canonical_jcs, encode_value_jcs, parse_strict_json_value, sha256_hex,
    verify_release_digests,
};
use std::collections::BTreeMap;
use thiserror::Error;

/// Untrusted retained documents and payloads for a single historical decision.
///
/// Names are lookup keys only. Supply the original bytes without reformatting.
/// Keep the independently obtained [`TrustedCapture`] separate.
pub struct ReplayBundle<'a> {
    /// `candidate.json`, `snapshot.json`, `expected-keys.json`, `record.json`,
    /// `release-input.json`, `release-receipt.json` and each of the six public
    /// documents by its full `contract_files_sha256` key in the snapshot.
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
    /// A reconstructed value has no canonical encoding.
    #[error("could not encode the reconstructed release decision")]
    Encoding(#[from] JcsError),
    /// The release verifier could not check the retained input and receipt.
    #[error("release verification failed")]
    Verification(#[from] ReleaseVerificationError),
}

/// Replay a retained decision using independently trusted historical pins.
///
/// Validates all evidence at the original cut and reconstructs the projection
/// before checking the saved input, canonical receipt and exact payloads.
/// Success means the historical result reproduced, including when both
/// eligibility fields are false. For a new cut or trust basis use
/// [`super::evaluate_distribution`] with a separate capture.
///
/// # Errors
///
/// Returns [`ReplayError`] without a decision if the evidence is incomplete,
/// fails validation or does not reproduce the saved decision.
pub fn replay_distribution(
    bundle: &ReplayBundle<'_>,
    capture: &TrustedCapture<'_>,
) -> Result<DistributionReplay, ReplayError> {
    let input = bundle.document("release-input.json")?;
    let receipt = bundle.document("release-receipt.json")?;
    let files = bundle.originals()?;
    let checked =
        projection::check_for_evaluation(&files, capture).map_err(|error| match error {
            BindingError::PayloadUnavailable => ReplayError::Incomplete { name: "payload" },
            other => DistributionError::Binding(other).into(),
        })?;
    for name in CONTRACTS {
        let digest = sha256_hex(bundle.document(name)?);
        if checked.policy.contract_files_sha256.get(name) != Some(&digest) {
            return Err(ReplayError::ContractMismatch { name });
        }
    }
    let evaluation = projection::evaluate_checked(checked, files.record)?;
    compare_projection(input, receipt, &evaluation)?;
    let verification = verify_release_digests(input, receipt, &bundle.payload_digests()?)?;
    if !verification.verified {
        return Err(ReplayError::ReceiptMismatch);
    }
    Ok(DistributionReplay {
        evaluation,
        verification,
    })
}

fn compare_projection(
    input: &[u8],
    receipt: &[u8],
    evaluation: &DistributionEvaluation,
) -> Result<(), ReplayError> {
    // Compare the whole saved JSON value before typed decoding can supply
    // defaults. Pretty printing is immaterial, missing fields and reordering
    // observations are not. The receipt itself must already be canonical.
    let original = parse_strict_json_value(input)?;
    if encode_value_jcs(&original)?.as_bytes() != encode_canonical_jcs(&evaluation.input)? {
        return Err(ReplayError::ProjectionMismatch);
    }
    if receipt != encode_canonical_jcs(&evaluation.receipt)? {
        return Err(ReplayError::ReceiptMismatch);
    }
    Ok(())
}

impl<'a> ReplayBundle<'a> {
    fn document(&self, name: &'static str) -> Result<&'a [u8], ReplayError> {
        self.documents
            .get(name)
            .copied()
            .filter(|bytes| !bytes.is_empty())
            .ok_or(ReplayError::Incomplete { name })
    }

    fn originals(&self) -> Result<DistributionFiles<'a>, ReplayError> {
        // The closed AX01 manifest has six entries. Bound the map copy before
        // validating the names and hashing the original borrowed payloads.
        if self.artifacts.len() > 6 {
            return Err(DistributionError::Binding(BindingError::PayloadMismatch).into());
        }
        Ok(DistributionFiles {
            candidate: self.document("candidate.json")?,
            snapshot: self.document("snapshot.json")?,
            expected_keys: self.document("expected-keys.json")?,
            record: self.document("record.json")?,
            artifacts: self.artifacts.clone(),
        })
    }

    fn payload_digests(&self) -> Result<BTreeMap<String, (String, u64)>, ReplayError> {
        self.artifacts
            .iter()
            .map(|(&name, &bytes)| {
                let size = u64::try_from(bytes.len())
                    .map_err(|_| DistributionError::Binding(BindingError::PayloadMismatch))?;
                Ok((name.to_owned(), (sha256_hex(bytes), size)))
            })
            .collect()
    }
}
