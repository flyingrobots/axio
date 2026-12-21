//! Private shapes for the closed AX01 fixture envelope.

use super::{BindingError, DistributionFiles, TrustedCapture};
use axio_core::{
    InputError, ReleaseArtifact, ReleaseSubject, cmp_utf16, encode_value_jcs,
    parse_strict_json_value, sha256_hex, validate_artifact_name,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) const FORMAT: &str = "ax01-fixture/1";

pub(super) fn invalid(message: &str) -> BindingError {
    InputError::Validation {
        message: message.to_owned(),
    }
    .into()
}

// Always check the original bytes with the bounded decoder before using serde
// shapes. The equality check also rejects positional arrays in place of named
// objects, which serde can otherwise deserialize into structs.
pub(super) fn decode<T: DeserializeOwned + Serialize>(
    bytes: &[u8],
) -> Result<(T, String), BindingError> {
    let value = parse_strict_json_value(bytes)?;
    let document = T::deserialize(&value).map_err(|_| invalid("invalid AX01 document fields"))?;
    if serde_json::to_value(&document).map_err(|_| invalid("invalid AX01 document"))? != value {
        return Err(invalid("invalid AX01 document shape"));
    }
    let canonical = encode_value_jcs(&value).map_err(|_| invalid("invalid canonical document"))?;
    Ok((document, sha256_hex(canonical.as_bytes())))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    repository: String,
    source_commit: String,
    version: String,
    target_registry: String,
    package: String,
    build: String,
    artifacts: [ReleaseArtifact; 6],
}

pub(super) fn verify_candidate(
    files: &DistributionFiles<'_>,
    capture: &TrustedCapture<'_>,
) -> Result<ReleaseSubject, BindingError> {
    let (candidate, digest) = decode::<Candidate>(files.candidate)?;
    let id = format!("ax-subject/1:{digest}");
    if id != capture.subject_id {
        return Err(BindingError::SubjectMismatch);
    }
    let fields = [
        &candidate.repository,
        &candidate.version,
        &candidate.source_commit,
        &candidate.target_registry,
        &candidate.package,
        &candidate.build,
    ];
    if fields.iter().any(|field| field.trim().is_empty()) {
        return Err(invalid("empty candidate identity"));
    }
    let manifest = candidate.artifacts;
    if !manifest
        .iter()
        .map(|file| &file.name)
        .is_sorted_by(|a, b| cmp_utf16(a, b).is_lt())
    {
        return Err(invalid("expected unique, ordered manifest names"));
    }
    for artifact in &manifest {
        validate_artifact_name(&artifact.name)?;
        let bytes = files
            .artifacts
            .get(artifact.name.as_str())
            .ok_or(BindingError::PayloadUnavailable)?;
        if usize::try_from(artifact.size_bytes) != Ok(bytes.len())
            || sha256_hex(bytes) != artifact.sha256
        {
            return Err(BindingError::PayloadMismatch);
        }
    }
    if files.artifacts.len() != manifest.len() {
        return Err(BindingError::PayloadMismatch);
    }
    Ok(ReleaseSubject {
        id,
        repository: candidate.repository,
        source_commit: candidate.source_commit,
        version: candidate.version,
        target_registry: candidate.target_registry,
        artifacts: manifest.into(),
    })
}

// Preserve the exact positional encoding. Every nullable dimension is required.
#[derive(Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Key(
    pub(super) String,         // family
    pub(super) String,         // control
    pub(super) Option<String>, // platform
    pub(super) Option<String>, // architecture
    pub(super) Option<String>, // scenario
    pub(super) Option<String>, // executable or global artifact
    pub(super) Option<String>, // archive
    pub(super) Option<String>, // contract
    pub(super) String,         // participant
);

impl Key {
    pub(super) fn target(&self) -> (&str, &str, [Option<&str>; 6]) {
        let Self(family, control, platform, architecture, scenario, artifact, archive, contract, _) =
            self;
        (
            family,
            control,
            [
                platform.as_deref(),
                architecture.as_deref(),
                scenario.as_deref(),
                artifact.as_deref(),
                archive.as_deref(),
                contract.as_deref(),
            ],
        )
    }

    pub(super) fn participant(&self) -> &str {
        &self.8
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Matrix {
    pub(super) format: String,
    pub(super) subject_id: String,
    pub(super) columns: [String; 9],
    pub(super) rows: [Key; 30],
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Authority {
    pub(super) basis: String,
    pub(super) issuer: String,
    pub(super) valid_ticks: [i64; 2],
    pub(super) revocations: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Exclusion {
    pub(super) key: Key,
    pub(super) issuer: String,
    pub(super) reason: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    pub(super) format: String,
    pub(super) profile: String,
    pub(super) subject_id: String,
    pub(super) expected_keys_sha256: String,
    pub(super) contract_files_sha256: BTreeMap<String, String>,
    pub(super) semantics: String,
    pub(super) source: String,
    pub(super) platforms: [[String; 3]; 3],
    pub(super) window: [i64; 2],
    pub(super) cut: i64,
    pub(super) authority: Authority,
    pub(super) collector: String,
    pub(super) producers: [String; 3],
    pub(super) exception_allowed: bool,
    pub(super) nonwaivable: [String; 1],
    pub(super) exclusions: [Exclusion; 1],
    pub(super) expected_evidence: BTreeMap<String, BTreeMap<String, Value>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Observation {
    pub(super) key: Key,
    pub(super) attempt: i64,
    pub(super) tick: i64,
    pub(super) evidence: Value,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub(super) format: String,
    pub(super) subject_id: String,
    pub(super) policy_id: String,
    pub(super) collector: String,
    pub(super) attempt: i64,
    pub(super) tick: i64,
    pub(super) reported: Vec<String>,
    pub(super) observations: Vec<Observation>,
}
