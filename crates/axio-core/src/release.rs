//! Pure, effect-free M3 verifiable release acceptance evaluation, exact-byte
//! verification, in-toto Statement v1 envelope construction, and publication
//! outcome reconciliation.
//!
//! This module contains zero filesystem, network, environment, or wall-clock
//! dependencies. All artifact byte verification operates on caller-supplied
//! in-memory byte maps so the core crate remains strictly pure.
#![deny(clippy::arithmetic_side_effects)]

use crate::{
    IN_TOTO_STATEMENT_TYPE, MAX_DEPENDENCY_DEPTH, MAX_OBLIGATIONS, MAX_OBSERVATIONS,
    RESULT_KIND_ERROR, RESULT_KIND_RECEIPT,
    contract::{
        AppliedException, CollectionState, DigestSet, EvaluationContext, EvaluationError,
        ExceptionGrant, ObligationOutcome, ObligationSpec, ObligationState, Policy,
        ResourceDescriptor, ValidityInterval,
    },
    eval::CanonicalEvaluationContext,
    jcs::{JcsError, cmp_utf16, encode_canonical_jcs, sha256_hex},
    parse::{
        InputError, parse_strict_json_value, require_non_empty, require_safe_int,
        validate_evaluation_context, validate_exception_grant, validate_policy_structure,
    },
    registry::{OutcomePolarity, RegistryError},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};
use thiserror::Error;

/// Normative v1 release input schema identifier.
pub const RELEASE_INPUT_SCHEMA: &str = "axio.release.input/1";
/// Normative v1 release receipt schema identifier.
pub const RELEASE_RECEIPT_SCHEMA: &str = "axio.release.receipt/1";
/// Normative v1 release error schema identifier.
pub const RELEASE_ERROR_SCHEMA: &str = "axio.release.error/1";
/// Normative v1 release profile identifier.
pub const RELEASE_PROFILE: &str = "release/1";
/// Normative v1 release evaluator semantics identifier.
pub const RELEASE_EVALUATOR_SEMANTICS: &str = "axio.release.eval/1";
/// Normative domain separator for canonical release evaluation-input digests.
pub const RELEASE_EVALUATION_INPUT_DOMAIN: &str = "axio.release.evaluation_input/1";
/// Normative v1 release publication authorization schema identifier.
pub const RELEASE_AUTHORIZATION_SCHEMA: &str = "axio.release.authorization/1";
/// Normative v1 observed target publication schema identifier.
pub const RELEASE_PUBLICATION_SCHEMA: &str = "axio.release.publication/1";
/// Normative v1 publication reconciliation output schema identifier.
pub const RELEASE_RECONCILIATION_SCHEMA: &str = "axio.release.reconciliation/1";
/// Normative in-toto Statement v1 predicateType URI for Axio release receipts.
pub const IN_TOTO_RELEASE_PREDICATE_TYPE: &str = "https://axio.dev/release-receipt/v1";
/// Maximum artifact entries permitted in a single release subject.
pub const MAX_ARTIFACTS: usize = 256;

/// Exact release artifact bound by relative filename, SHA-256 hex digest, and byte length.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseArtifact {
    /// Safe relative artifact filename (never a receipt filename or traversal path).
    pub name: String,
    /// Lowercase 64-character hexadecimal SHA-256 digest of the exact artifact bytes.
    pub sha256: String,
    /// Exact byte length of the artifact (`>= 0`).
    pub size_bytes: i64,
}

/// Exact release subject bound to source identity, publication intent, and artifact digests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseSubject {
    /// Opaque release subject identifier.
    pub id: String,
    /// Repository slug (for example, `owner/repo`).
    pub repository: String,
    /// Release version string.
    pub version: String,
    /// Accepted source commit identifier.
    pub source_commit: String,
    /// Intended publication target registry or channel.
    pub target_registry: String,
    /// Exact artifact manifest (non-empty, cycle-free, unique filenames).
    pub artifacts: Vec<ReleaseArtifact>,
}

/// Single observation recorded against a release subject and obligation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseObservation {
    /// Unique observation identity.
    pub identity: String,
    /// Target obligation identifier.
    pub obligation: String,
    /// Observation producer identifier.
    pub producer: String,
    /// Observed release subject identifier.
    pub subject_id: String,
    /// Observed source repository identifier.
    pub repository: String,
    /// Observed release version.
    pub version: String,
    /// Observed source commit identifier.
    pub source_commit: String,
    /// Observed target registry.
    pub target_registry: String,
    /// Canonical SHA-256 digest of the observed artifact manifest.
    pub artifact_manifest_digest: String,
    /// Non-negative attempt number for supersession ordering.
    pub attempt: i64,
    /// Observation tick checked against `[window_start_tick, window_end_tick]`.
    pub tick: i64,
    /// Completeness state of the observation collection.
    pub collection: CollectionState,
    /// Recorded outcome string interpreted by the release obligation registry.
    pub outcome: String,
    /// Optional SLSA or in-toto provenance attestation URI.
    #[serde(
        default,
        deserialize_with = "crate::contract::deserialize_present_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub attestation_uri: Option<String>,
    /// Optional in-toto/SLSA predicate type URI.
    #[serde(
        default,
        deserialize_with = "crate::contract::deserialize_present_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub predicate_type: Option<String>,
}

/// Complete self-contained v1 release acceptance evaluation input bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseInput {
    /// Normative schema identifier (`axio.release.input/1`).
    pub schema: String,
    /// Exact release subject.
    pub subject: ReleaseSubject,
    /// Injected trust and freshness evaluation context.
    pub context: EvaluationContext,
    /// Release acceptance policy.
    pub policy: Policy,
    /// Collected release observations.
    pub observations: Vec<ReleaseObservation>,
    /// Optional exception grant.
    pub grant: Option<ExceptionGrant>,
}

/// Normative v1 canonical release acceptance receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseReceipt {
    /// Schema identifier (`axio.release.receipt/1`).
    pub schema: String,
    /// Profile identifier (`release/1`).
    pub profile: String,
    /// Evaluator semantics identifier (`axio.release.eval/1`).
    pub evaluator_semantics: String,
    /// Domain separator (`receipt`).
    pub result_kind: String,
    /// Evaluated release subject identifier.
    pub subject_id: String,
    /// Evaluated release version.
    pub version: String,
    /// Intended publication target registry.
    pub target_registry: String,
    /// Accepted source commit identifier.
    pub source_commit: String,
    /// Exact accepted artifacts sorted ascending by UTF-16 code-unit order of `name`.
    pub artifacts: Vec<ReleaseArtifact>,
    /// Lowercase SHA-256 hex digest of `JCS(artifacts)`.
    pub artifact_manifest_digest: String,
    /// Evaluated policy identifier.
    pub policy_id: String,
    /// Lowercase SHA-256 hex digest of the canonical policy.
    pub policy_digest: String,
    /// Lowercase SHA-256 hex digest of the canonical evidence manifest.
    pub evidence_manifest_digest: String,
    /// Lowercase SHA-256 hex digest of the domain-separated canonical release evaluation input.
    pub evaluation_input_digest: String,
    /// Whether ordinary eligibility holds without exceptions.
    pub ordinary_eligibility: bool,
    /// Whether effective eligibility holds (including any valid applied exception).
    pub effective_eligibility: bool,
    /// Evaluated obligation outcomes sorted by UTF-16 code-unit order of `id`.
    pub obligations: Vec<ObligationOutcome>,
    /// Applied exception metadata, if any.
    pub exception: Option<AppliedException>,
}

/// Discriminated output of [`evaluate_release`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ReleaseEvaluationOutcome {
    /// Valid positive or negative release acceptance receipt.
    Receipt(Box<ReleaseReceipt>),
    /// Structured evaluation error when no valid receipt can be produced.
    Error(EvaluationError),
}

/// Predicate payload inside an in-toto Statement v1 release receipt envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseReceiptPredicate {
    /// Canonical SHA-256 digest of `receipt`.
    pub receipt_digest: DigestSet,
    /// Embedded Axio v1 release acceptance receipt.
    pub receipt: ReleaseReceipt,
}

/// Normative in-toto Statement v1 outer envelope carrying an Axio v1 release receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InTotoReleaseStatement {
    /// in-toto Statement type URI (`https://in-toto.io/Statement/v1`).
    #[serde(rename = "_type")]
    pub statement_type: String,
    /// Exact release artifact resource descriptors (`name` + `digest.sha256`).
    pub subject: Vec<ResourceDescriptor>,
    /// Axio release receipt predicate type URI (`https://axio.dev/release-receipt/v1`).
    #[serde(rename = "predicateType")]
    pub predicate_type: String,
    /// Release receipt predicate payload.
    pub predicate: ReleaseReceiptPredicate,
}

/// Detail of a single artifact mismatch encountered during exact-byte verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactMismatch {
    /// Artifact relative filename.
    pub name: String,
    /// Machine-readable mismatch reason (`artifact.missing`, `artifact.digest_mismatch`, `artifact.size_mismatch`, `artifact.unexpected`).
    pub reason: String,
    /// Expected SHA-256 hex digest from the release receipt (empty for unexpected artifacts).
    pub expected_sha256: String,
    /// Actual SHA-256 hex digest of observed bytes, if present.
    pub actual_sha256: Option<String>,
}

/// Result of offline exact-byte release and receipt verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseVerificationReport {
    /// True only when both canonical receipt replay AND all exact artifact bytes match.
    pub verified: bool,
    /// True when canonical replay reproduced `receipt_bytes` byte-for-byte.
    pub receipt_verified: bool,
    /// True when every declared artifact matched exact byte length and SHA-256 digest with no extras.
    pub artifacts_verified: bool,
    /// SHA-256 hex digest of the supplied receipt bytes.
    pub expected_receipt_digest: String,
    /// SHA-256 hex digest of the re-computed canonical receipt bytes.
    pub actual_receipt_digest: String,
    /// Artifact names whose bytes matched exact declared digests.
    pub verified_artifacts: Vec<String>,
    /// Artifact mismatches (missing, tampered, size mismatch, or unexpected).
    pub mismatched_artifacts: Vec<ArtifactMismatch>,
    /// Top-level diagnostic reason when `verified` is `false`.
    pub mismatch_reason: Option<String>,
}

/// Errors returned when [`verify_release_bytes`] cannot run verification due to malformed inputs.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ReleaseVerificationError {
    /// Release input bundle failed parsing or resource limit validation.
    #[error("release input error: {0}")]
    Input(#[from] InputError),
    /// Supplied receipt bytes are not a valid v1 release receipt.
    #[error("invalid release receipt: {message}")]
    InvalidReceipt {
        /// Diagnostic detail.
        message: String,
    },
    /// Evaluating the release bundle returned an evaluation error rather than a receipt.
    #[error("release evaluation failed: {}: {}", .0.error_category, .0.reason)]
    EvaluationFailed(Box<EvaluationError>),
    /// Canonical JCS serialization failed.
    #[error("canonical encoding error: {0}")]
    CanonicalEncode(#[from] JcsError),
}

/// Independent publication authorization record, strictly separate from eligibility and publication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicationAuthorization {
    /// Normative schema identifier (`axio.release.authorization/1`).
    pub schema: String,
    /// Release subject identifier being authorized.
    pub subject_id: String,
    /// Lowercase SHA-256 hex digest of the canonical `ReleaseReceipt` being authorized.
    pub receipt_digest: String,
    /// Intended publication target registry.
    pub target_registry: String,
    /// Whether publication is authorized by `authorizer`.
    pub authorized: bool,
    /// Principal granting or denying publication authorization.
    pub authorizer: String,
    /// Logical authorization tick.
    pub tick: i64,
    /// Optional human-readable justification.
    #[serde(
        default,
        deserialize_with = "crate::contract::deserialize_present_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub reason: Option<String>,
}

/// Observed publication state on a distribution target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObservedPublicationStatus {
    /// All accepted artifacts were observed live on the target.
    Published,
    /// Target refused publication.
    Refused,
    /// Only a subset of artifacts reached the target.
    Partial,
    /// Artifacts were subsequently yanked or withdrawn from the target.
    Withdrawn,
    /// Publication has not yet completed on the target.
    Pending,
}

impl ObservedPublicationStatus {
    /// Return the canonical lowercase wire string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::Refused => "refused",
            Self::Partial => "partial",
            Self::Withdrawn => "withdrawn",
            Self::Pending => "pending",
        }
    }
}

/// Observed target publication record matching `contracts/v1/release-publication.schema.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedPublication {
    /// Normative schema identifier (`axio.release.publication/1`).
    pub schema: String,
    /// Release subject identifier.
    pub subject_id: String,
    /// Distribution target registry observed.
    pub target_registry: String,
    /// Observed release version.
    pub version: String,
    /// Observed publication status on the target.
    pub status: ObservedPublicationStatus,
    /// Artifacts actually observed on the target registry (empty if refused/pending/withdrawn).
    pub observed_artifacts: Vec<ReleaseArtifact>,
    /// Observer identity that recorded the target state.
    pub observer: String,
    /// Logical observation tick.
    pub observed_tick: i64,
    /// Optional human-readable detail.
    #[serde(
        default,
        deserialize_with = "crate::contract::deserialize_present_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub detail: Option<String>,
}

/// Three-fact publication reconciliation output preserving eligibility, authorization,
/// and observed target publication as strictly distinct facts.
#[allow(
    clippy::struct_excessive_bools,
    reason = "wire contract exposes eligible, authorized, published, and artifact_match as distinct boolean fields"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicationReconciliation {
    /// Normative schema identifier (`axio.release.reconciliation/1`).
    pub schema: String,
    /// Release subject identifier.
    pub subject_id: String,
    /// Release version.
    pub version: String,
    /// Target registry.
    pub target_registry: String,
    /// Lowercase SHA-256 hex digest of the canonical `ReleaseReceipt`.
    pub receipt_digest: String,
    /// Fact 1: whether the release receipt established effective eligibility.
    pub eligible: bool,
    /// Fact 2: whether an independent matching authorization record authorized publication.
    pub authorized: bool,
    /// Fact 3: whether the exact accepted artifact bytes were observed `published` on the target.
    pub published: bool,
    /// Observed target status (`published`, `refused`, `partial`, `withdrawn`, `pending`, or `unobserved`).
    pub observed_status: String,
    /// Whether observed artifacts match the receipt's accepted artifacts byte-for-byte.
    pub artifact_match: bool,
    /// Explicit machine-readable discrepancy codes, empty only when eligible + authorized + published cleanly.
    pub discrepancies: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Visiting,
    Visited,
}

#[derive(Serialize)]
struct ReleaseEvidenceManifest<'a> {
    observations: Vec<&'a ReleaseObservation>,
}

/// Return `true` iff `value` is a 64-character lowercase hexadecimal SHA-256 digest.
pub fn is_valid_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_receipt_cycle_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let basename = lower.rsplit('/').next().unwrap_or(lower.as_str());
    matches!(
        basename,
        "acceptance.axio.json" | "release-receipt.json" | "receipt.json"
    ) || basename.ends_with(".axio.json")
        || basename.ends_with(".intoto.json")
        || basename.ends_with(".intoto.jsonl")
        || basename.contains("release-receipt")
        || basename.contains("release_receipt")
}

/// Validate a release artifact relative path, rejecting traversal, absolute paths,
/// backslashes, null bytes, and receipt filenames that would introduce a digest cycle.
///
/// # Errors
///
/// Returns [`InputError::Validation`] when `name` violates path safety or cycle rules.
pub fn validate_artifact_name(name: &str) -> Result<(), InputError> {
    if name.is_empty() {
        return Err(InputError::Validation {
            message: "artifact.name must be non-empty".to_owned(),
        });
    }
    if name.starts_with('/') || name.contains('\\') || name.contains('\0') {
        return Err(InputError::Validation {
            message: format!("artifact.name {name:?} must be a safe relative POSIX path"),
        });
    }
    for segment in name.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(InputError::Validation {
                message: format!("artifact.name {name:?} contains forbidden path segment"),
            });
        }
    }
    if is_receipt_cycle_filename(name) {
        return Err(InputError::Validation {
            message: format!(
                "artifact.name {name:?} references a release receipt and would create a digest cycle"
            ),
        });
    }
    Ok(())
}

fn validate_artifact_entry(artifact: &ReleaseArtifact) -> Result<(), InputError> {
    validate_artifact_name(&artifact.name)?;
    if !is_valid_sha256_hex(&artifact.sha256) {
        return Err(InputError::Validation {
            message: format!(
                "artifact.sha256 for {:?} must be 64 lowercase hex characters",
                artifact.name
            ),
        });
    }
    require_safe_int(artifact.size_bytes, "artifact.size_bytes")?;
    if artifact.size_bytes < 0 {
        return Err(InputError::Validation {
            message: format!("artifact.size_bytes for {:?} must be >= 0", artifact.name),
        });
    }
    Ok(())
}

fn sort_artifacts(artifacts: &[ReleaseArtifact]) -> Vec<ReleaseArtifact> {
    let mut sorted = artifacts.to_vec();
    sorted.sort_by(|left, right| cmp_utf16(&left.name, &right.name));
    sorted
}

/// Compute the canonical SHA-256 hex digest of a release artifact manifest.
///
/// # Errors
///
/// Returns [`JcsError`] if canonical JCS serialization fails.
pub fn compute_artifact_manifest_digest(artifacts: &[ReleaseArtifact]) -> Result<String, JcsError> {
    let sorted = sort_artifacts(artifacts);
    let bytes = encode_canonical_jcs(&sorted)?;
    Ok(sha256_hex(&bytes))
}

fn validate_artifacts_list(
    artifacts: &[ReleaseArtifact],
    allow_empty: bool,
) -> Result<(), InputError> {
    if !allow_empty && artifacts.is_empty() {
        return Err(InputError::Validation {
            message: "artifacts must contain at least one entry".to_owned(),
        });
    }
    if artifacts.len() > MAX_ARTIFACTS {
        return Err(InputError::ResourceLimitExceeded {
            resource: "artifacts",
            actual: artifacts.len(),
            limit: MAX_ARTIFACTS,
        });
    }
    let mut seen_names = BTreeSet::new();
    for artifact in artifacts {
        validate_artifact_entry(artifact)?;
        if !seen_names.insert(artifact.name.as_str()) {
            return Err(InputError::Validation {
                message: format!("duplicate artifact filename {:?}", artifact.name),
            });
        }
    }
    Ok(())
}

/// Validate structural invariants, IEEE-754 safe-integer bounds, resource limits,
/// and as-of temporal ordering on a typed [`ReleaseInput`].
///
/// Shared by both [`parse_and_validate_release_input`] and [`evaluate_release`] so
/// public typed and wire entry points enforce identical structural constraints.
///
/// # Errors
///
/// Returns [`InputError`] if any structural, domain, temporal, or resource constraint is violated.
pub fn validate_release_input_structure(input: &ReleaseInput) -> Result<(), InputError> {
    if input.schema != RELEASE_INPUT_SCHEMA {
        return Err(InputError::UnsupportedSchema {
            found: input.schema.clone(),
            expected: RELEASE_INPUT_SCHEMA,
        });
    }
    require_non_empty(&input.subject.id, "subject.id")?;
    require_non_empty(&input.subject.repository, "subject.repository")?;
    require_non_empty(&input.subject.version, "subject.version")?;
    require_non_empty(&input.subject.source_commit, "subject.source_commit")?;
    require_non_empty(&input.subject.target_registry, "subject.target_registry")?;
    validate_artifacts_list(&input.subject.artifacts, false)?;

    validate_evaluation_context(&input.context)?;
    validate_policy_structure(&input.policy)?;

    if input.observations.len() > MAX_OBSERVATIONS {
        return Err(InputError::ResourceLimitExceeded {
            resource: "observations",
            actual: input.observations.len(),
            limit: MAX_OBSERVATIONS,
        });
    }
    for obs in &input.observations {
        require_non_empty(&obs.identity, "observation.identity")?;
        require_non_empty(&obs.obligation, "observation.obligation")?;
        require_non_empty(&obs.producer, "observation.producer")?;
        require_non_empty(&obs.subject_id, "observation.subject_id")?;
        require_non_empty(&obs.repository, "observation.repository")?;
        require_non_empty(&obs.version, "observation.version")?;
        require_non_empty(&obs.source_commit, "observation.source_commit")?;
        require_non_empty(&obs.target_registry, "observation.target_registry")?;
        if !is_valid_sha256_hex(&obs.artifact_manifest_digest) {
            return Err(InputError::Validation {
                message: "observation.artifact_manifest_digest must be 64 lowercase hex characters"
                    .to_owned(),
            });
        }
        require_safe_int(obs.attempt, "observation.attempt")?;
        if obs.attempt < 0 {
            return Err(InputError::Validation {
                message: "observation.attempt must be >= 0".to_owned(),
            });
        }
        require_safe_int(obs.tick, "observation.tick")?;
        require_non_empty(&obs.outcome, "observation.outcome")?;
        if let Some(uri) = &obs.attestation_uri {
            require_non_empty(uri, "observation.attestation_uri")?;
        }
        if let Some(pt) = &obs.predicate_type {
            require_non_empty(pt, "observation.predicate_type")?;
        }
    }

    if let Some(grant) = &input.grant {
        validate_exception_grant(grant)?;
    }
    Ok(())
}

/// Strictly decode raw UTF-8 JSON bytes into a [`ReleaseInput`] struct without running
/// post-deserialization structural or domain validation, allowing
/// [`crate::evaluate_release`] to project domain/context/resource errors with populated
/// `subject_id` and `policy_id`.
///
/// # Errors
///
/// Returns [`InputError`] on any pre-deserialization wire or schema-type violation.
pub fn parse_wire_release_input(bytes: &[u8]) -> Result<ReleaseInput, InputError> {
    let value = parse_strict_json_value(bytes)?;
    let Some(obj) = value.as_object() else {
        return Err(InputError::Validation {
            message: "root release input value must be a JSON object".to_owned(),
        });
    };
    let Some(schema) = obj.get("schema").and_then(Value::as_str) else {
        return Err(InputError::Validation {
            message: "missing string field \"schema\"".to_owned(),
        });
    };
    if schema != RELEASE_INPUT_SCHEMA {
        return Err(InputError::UnsupportedSchema {
            found: schema.to_owned(),
            expected: RELEASE_INPUT_SCHEMA,
        });
    }
    if !obj.contains_key("grant") {
        return Err(InputError::Validation {
            message: "missing required field \"grant\"".to_owned(),
        });
    }
    serde_json::from_value(value).map_err(|err| InputError::Validation {
        message: err.to_string(),
    })
}

/// Parse and strictly validate a raw UTF-8 JSON v1 release input bundle.
///
/// # Errors
///
/// Returns [`InputError`] if the payload exceeds resource limits, contains invalid
/// UTF-8 or JSON, repeats a key, uses an unsafe integer or float, declares an
/// unsupported schema, introduces a receipt/manifest digest cycle, uses path
/// traversal, or fails structural validation.
pub fn parse_and_validate_release_input(bytes: &[u8]) -> Result<ReleaseInput, InputError> {
    let input = parse_wire_release_input(bytes)?;
    validate_release_input_structure(&input)?;
    Ok(input)
}

fn validate_release_receipt_exception(receipt: &ReleaseReceipt) -> Result<(), InputError> {
    let Some(ref exc) = receipt.exception else {
        return Ok(());
    };
    if !matches!(
        exc.original_state,
        ObligationState::Failed | ObligationState::Unknown
    ) {
        return Err(InputError::Validation {
            message: format!(
                "release receipt exception.original_state must be failed or unknown, got {}",
                exc.original_state.as_str()
            ),
        });
    }
    match receipt
        .obligations
        .iter()
        .find(|ob| ob.id == exc.obligation)
    {
        Some(ob) if ob.state == exc.original_state => Ok(()),
        Some(ob) => Err(InputError::Validation {
            message: format!(
                "release receipt exception.original_state ({}) does not match preserved obligation {:?} state ({})",
                exc.original_state.as_str(),
                exc.obligation,
                ob.state.as_str()
            ),
        }),
        None => Err(InputError::Validation {
            message: format!(
                "release receipt exception targets obligation {:?} not present in receipt.obligations",
                exc.obligation
            ),
        }),
    }
}

/// Parse and strictly validate a raw UTF-8 JSON v1 release receipt.
///
/// # Errors
///
/// Returns [`InputError`] if the payload is malformed, declares an unsupported
/// schema/profile/semantics, or contains invalid artifact entries.
pub fn parse_release_receipt(bytes: &[u8]) -> Result<ReleaseReceipt, InputError> {
    let value = parse_strict_json_value(bytes)?;
    let Some(obj) = value.as_object() else {
        return Err(InputError::Validation {
            message: "root release receipt value must be a JSON object".to_owned(),
        });
    };
    let Some(schema) = obj.get("schema").and_then(Value::as_str) else {
        return Err(InputError::Validation {
            message: "missing string field \"schema\"".to_owned(),
        });
    };
    if schema != RELEASE_RECEIPT_SCHEMA {
        return Err(InputError::UnsupportedSchema {
            found: schema.to_owned(),
            expected: RELEASE_RECEIPT_SCHEMA,
        });
    }
    if !obj.contains_key("exception") {
        return Err(InputError::Validation {
            message: "missing required field \"exception\"".to_owned(),
        });
    }
    let receipt: ReleaseReceipt =
        serde_json::from_value(value).map_err(|err| InputError::Validation {
            message: err.to_string(),
        })?;
    if receipt.profile != RELEASE_PROFILE
        || receipt.evaluator_semantics != RELEASE_EVALUATOR_SEMANTICS
        || receipt.result_kind != RESULT_KIND_RECEIPT
    {
        return Err(InputError::UnsupportedSchema {
            found: format!(
                "{}:{}:{}",
                receipt.profile, receipt.evaluator_semantics, receipt.result_kind
            ),
            expected: RELEASE_RECEIPT_SCHEMA,
        });
    }
    validate_artifacts_list(&receipt.artifacts, false)?;
    if receipt.subject_id.trim().is_empty()
        || receipt.version.trim().is_empty()
        || receipt.target_registry.trim().is_empty()
        || receipt.source_commit.trim().is_empty()
        || receipt.policy_id.trim().is_empty()
    {
        return Err(InputError::Validation {
            message: "release receipt required string fields must not be empty".to_owned(),
        });
    }
    if !is_valid_sha256_hex(&receipt.artifact_manifest_digest)
        || !is_valid_sha256_hex(&receipt.policy_digest)
        || !is_valid_sha256_hex(&receipt.evidence_manifest_digest)
        || !is_valid_sha256_hex(&receipt.evaluation_input_digest)
    {
        return Err(InputError::Validation {
            message: "release receipt digest fields must be 64 lowercase hex characters".to_owned(),
        });
    }
    let expected_manifest_digest =
        compute_artifact_manifest_digest(&receipt.artifacts).map_err(|err| {
            InputError::Validation {
                message: format!("failed to compute artifact manifest digest: {err}"),
            }
        })?;
    if receipt.artifact_manifest_digest != expected_manifest_digest {
        return Err(InputError::Validation {
            message: "release receipt artifact_manifest_digest does not match declared artifacts"
                .to_owned(),
        });
    }
    validate_release_receipt_exception(&receipt)?;
    Ok(receipt)
}

/// Parse and strictly validate a raw UTF-8 JSON v1 publication authorization record.
///
/// # Errors
///
/// Returns [`InputError`] if the payload is malformed or declares an unsupported schema.
pub fn parse_publication_authorization(
    bytes: &[u8],
) -> Result<PublicationAuthorization, InputError> {
    let value = parse_strict_json_value(bytes)?;
    let Some(obj) = value.as_object() else {
        return Err(InputError::Validation {
            message: "root authorization value must be a JSON object".to_owned(),
        });
    };
    let Some(schema) = obj.get("schema").and_then(Value::as_str) else {
        return Err(InputError::Validation {
            message: "missing string field \"schema\"".to_owned(),
        });
    };
    if schema != RELEASE_AUTHORIZATION_SCHEMA {
        return Err(InputError::UnsupportedSchema {
            found: schema.to_owned(),
            expected: RELEASE_AUTHORIZATION_SCHEMA,
        });
    }
    let auth: PublicationAuthorization =
        serde_json::from_value(value).map_err(|err| InputError::Validation {
            message: err.to_string(),
        })?;
    require_non_empty(&auth.subject_id, "authorization.subject_id")?;
    require_non_empty(&auth.target_registry, "authorization.target_registry")?;
    require_non_empty(&auth.authorizer, "authorization.authorizer")?;
    require_safe_int(auth.tick, "authorization.tick")?;
    if !is_valid_sha256_hex(&auth.receipt_digest) {
        return Err(InputError::Validation {
            message: "authorization.receipt_digest must be 64 lowercase hex characters".to_owned(),
        });
    }
    if let Some(reason) = &auth.reason {
        require_non_empty(reason, "authorization.reason")?;
    }
    Ok(auth)
}

/// Parse and strictly validate a raw UTF-8 JSON v1 observed publication record.
///
/// # Errors
///
/// Returns [`InputError`] if the payload is malformed or declares an unsupported schema.
pub fn parse_observed_publication(bytes: &[u8]) -> Result<ObservedPublication, InputError> {
    let value = parse_strict_json_value(bytes)?;
    let Some(obj) = value.as_object() else {
        return Err(InputError::Validation {
            message: "root publication value must be a JSON object".to_owned(),
        });
    };
    let Some(schema) = obj.get("schema").and_then(Value::as_str) else {
        return Err(InputError::Validation {
            message: "missing string field \"schema\"".to_owned(),
        });
    };
    if schema != RELEASE_PUBLICATION_SCHEMA {
        return Err(InputError::UnsupportedSchema {
            found: schema.to_owned(),
            expected: RELEASE_PUBLICATION_SCHEMA,
        });
    }
    let pub_rec: ObservedPublication =
        serde_json::from_value(value).map_err(|err| InputError::Validation {
            message: err.to_string(),
        })?;
    require_non_empty(&pub_rec.subject_id, "publication.subject_id")?;
    require_non_empty(&pub_rec.target_registry, "publication.target_registry")?;
    require_non_empty(&pub_rec.version, "publication.version")?;
    require_non_empty(&pub_rec.observer, "publication.observer")?;
    require_safe_int(pub_rec.observed_tick, "publication.observed_tick")?;
    validate_artifacts_list(&pub_rec.observed_artifacts, true)?;
    if let Some(detail) = &pub_rec.detail {
        require_non_empty(detail, "publication.detail")?;
    }
    Ok(pub_rec)
}

/// Return the built-in v1 release obligation specifications bound to `axio.release.eval/1`.
pub fn builtin_release_obligation_specs() -> BTreeMap<String, ObligationSpec> {
    builtin_release_specs()
}

struct ReleaseObligationRegistry {
    specs: BTreeMap<String, ObligationSpec>,
}

fn builtin_release_specs() -> BTreeMap<String, ObligationSpec> {
    let mut specs = BTreeMap::new();
    specs.insert(
        "slsa_provenance".to_owned(),
        ObligationSpec {
            positive_outcomes: vec![
                "verified".to_owned(),
                "passed".to_owned(),
                "valid".to_owned(),
            ],
            adverse_outcomes: vec![
                "failed".to_owned(),
                "invalid".to_owned(),
                "missing".to_owned(),
                "tampered".to_owned(),
            ],
        },
    );
    specs.insert(
        "build_reproducible".to_owned(),
        ObligationSpec {
            positive_outcomes: vec![
                "reproducible".to_owned(),
                "verified".to_owned(),
                "matched".to_owned(),
            ],
            adverse_outcomes: vec![
                "mismatch".to_owned(),
                "non_reproducible".to_owned(),
                "failed".to_owned(),
            ],
        },
    );
    specs.insert(
        "security_scan".to_owned(),
        ObligationSpec {
            positive_outcomes: vec![
                "clean".to_owned(),
                "passed".to_owned(),
                "pass".to_owned(),
                "no_critical_findings".to_owned(),
            ],
            adverse_outcomes: vec![
                "vulnerable".to_owned(),
                "failed".to_owned(),
                "fail".to_owned(),
                "critical_findings".to_owned(),
            ],
        },
    );
    specs.insert(
        "release_approval".to_owned(),
        ObligationSpec {
            positive_outcomes: vec!["approved".to_owned()],
            adverse_outcomes: vec![
                "rejected".to_owned(),
                "changes_requested".to_owned(),
                "revoked".to_owned(),
            ],
        },
    );
    specs
}

impl ReleaseObligationRegistry {
    fn from_policy_specs(
        policy_specs: Option<&BTreeMap<String, ObligationSpec>>,
    ) -> Result<Self, RegistryError> {
        let mut specs = builtin_release_specs();
        if let Some(declared) = policy_specs {
            if declared.len() > MAX_OBLIGATIONS {
                return Err(RegistryError::LimitExceeded {
                    actual: declared.len(),
                    limit: MAX_OBLIGATIONS,
                });
            }
            for (name, spec) in declared {
                if name.is_empty() {
                    return Err(RegistryError::InvalidSpec {
                        obligation: name.clone(),
                        reason: "obligation identifier must be non-empty",
                    });
                }
                if spec.positive_outcomes.is_empty() {
                    return Err(RegistryError::InvalidSpec {
                        obligation: name.clone(),
                        reason: "positive_outcomes must be non-empty",
                    });
                }
                if spec.positive_outcomes.len() > MAX_OBLIGATIONS
                    || spec.adverse_outcomes.len() > MAX_OBLIGATIONS
                {
                    return Err(RegistryError::LimitExceeded {
                        actual: spec
                            .positive_outcomes
                            .len()
                            .max(spec.adverse_outcomes.len()),
                        limit: MAX_OBLIGATIONS,
                    });
                }
                let positives: BTreeSet<&str> =
                    spec.positive_outcomes.iter().map(String::as_str).collect();
                if spec
                    .adverse_outcomes
                    .iter()
                    .any(|item| positives.contains(item.as_str()))
                {
                    return Err(RegistryError::InvalidSpec {
                        obligation: name.clone(),
                        reason: "positive_outcomes and adverse_outcomes must be disjoint",
                    });
                }
                specs.insert(name.clone(), spec.clone());
            }
        }
        Ok(Self { specs })
    }

    fn contains(&self, id: &str) -> bool {
        self.specs.contains_key(id)
    }

    fn classify(&self, id: &str, outcome: &str) -> Option<OutcomePolarity> {
        let spec = self.specs.get(id)?;
        if spec.positive_outcomes.iter().any(|item| item == outcome) {
            return Some(OutcomePolarity::Positive);
        }
        if spec.adverse_outcomes.iter().any(|item| item == outcome) {
            return Some(OutcomePolarity::Adverse);
        }
        None
    }
}

fn collection_str(state: CollectionState) -> &'static str {
    match state {
        CollectionState::Complete => "complete",
        CollectionState::Incomplete => "incomplete",
    }
}

fn compare_opt_utf16(left: Option<&str>, right: Option<&str>) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(l), Some(r)) => cmp_utf16(l, r),
    }
}

fn compare_release_observations(left: &ReleaseObservation, right: &ReleaseObservation) -> Ordering {
    cmp_utf16(&left.identity, &right.identity)
        .then_with(|| cmp_utf16(&left.obligation, &right.obligation))
        .then_with(|| cmp_utf16(&left.producer, &right.producer))
        .then_with(|| left.attempt.cmp(&right.attempt))
        .then_with(|| left.tick.cmp(&right.tick))
        .then_with(|| cmp_utf16(&left.subject_id, &right.subject_id))
        .then_with(|| cmp_utf16(&left.repository, &right.repository))
        .then_with(|| cmp_utf16(&left.version, &right.version))
        .then_with(|| cmp_utf16(&left.source_commit, &right.source_commit))
        .then_with(|| cmp_utf16(&left.target_registry, &right.target_registry))
        .then_with(|| {
            cmp_utf16(
                &left.artifact_manifest_digest,
                &right.artifact_manifest_digest,
            )
        })
        .then_with(|| {
            cmp_utf16(
                collection_str(left.collection),
                collection_str(right.collection),
            )
        })
        .then_with(|| cmp_utf16(&left.outcome, &right.outcome))
        .then_with(|| {
            compare_opt_utf16(
                left.attestation_uri.as_deref(),
                right.attestation_uri.as_deref(),
            )
        })
        .then_with(|| {
            compare_opt_utf16(
                left.predicate_type.as_deref(),
                right.predicate_type.as_deref(),
            )
        })
}

#[derive(Serialize)]
struct CanonicalReleaseSubject<'a> {
    id: &'a str,
    repository: &'a str,
    version: &'a str,
    source_commit: &'a str,
    target_registry: &'a str,
    artifacts: Vec<ReleaseArtifact>,
}

#[derive(Serialize)]
struct ReleaseEvaluationInputPreimage<'a> {
    domain: &'static str,
    schema: &'a str,
    subject: CanonicalReleaseSubject<'a>,
    context: CanonicalEvaluationContext<'a>,
    policy: &'a Policy,
    observations: Vec<&'a ReleaseObservation>,
    grant: Option<&'a ExceptionGrant>,
}

/// Compute the normative domain-separated SHA-256 hex digest of a [`ReleaseInput`].
///
/// The canonical preimage uses `"domain": "axio.release.evaluation_input/1"`, sorts
/// `subject.artifacts` by UTF-16 `name`, sorts `context.trusted_producers[k]` and
/// `context.trusted_grant_issuers` by UTF-16 code-unit order, and sorts `observations`
/// by the normative release-observation comparison order.
///
/// # Errors
///
/// Returns [`JcsError`] if canonical RFC 8785 serialization fails.
pub fn compute_release_evaluation_input_digest(input: &ReleaseInput) -> Result<String, JcsError> {
    let mut sorted_observations: Vec<&ReleaseObservation> = input.observations.iter().collect();
    sorted_observations.sort_by(|left, right| compare_release_observations(left, right));
    let preimage = ReleaseEvaluationInputPreimage {
        domain: RELEASE_EVALUATION_INPUT_DOMAIN,
        schema: &input.schema,
        subject: CanonicalReleaseSubject {
            id: &input.subject.id,
            repository: &input.subject.repository,
            version: &input.subject.version,
            source_commit: &input.subject.source_commit,
            target_registry: &input.subject.target_registry,
            artifacts: sort_artifacts(&input.subject.artifacts),
        },
        context: CanonicalEvaluationContext::from_context(&input.context),
        policy: &input.policy,
        observations: sorted_observations,
        grant: input.grant.as_ref(),
    };
    let bytes = encode_canonical_jcs(&preimage)?;
    Ok(sha256_hex(&bytes))
}

fn build_release_error(
    input: &ReleaseInput,
    error_category: &str,
    reason: &str,
) -> ReleaseEvaluationOutcome {
    ReleaseEvaluationOutcome::Error(EvaluationError {
        schema: RELEASE_ERROR_SCHEMA.to_owned(),
        evaluator_semantics: RELEASE_EVALUATOR_SEMANTICS.to_owned(),
        result_kind: RESULT_KIND_ERROR.to_owned(),
        subject_id: (!input.subject.id.is_empty()).then(|| input.subject.id.clone()),
        policy_id: (!input.policy.id.is_empty()).then(|| input.policy.id.clone()),
        error_category: error_category.to_owned(),
        reason: reason.to_owned(),
    })
}

fn has_dependency_cycle(deps: &BTreeMap<String, Vec<String>>) -> bool {
    let mut nodes: BTreeSet<&str> = BTreeSet::new();
    for (from, targets) in deps {
        nodes.insert(from.as_str());
        for to in targets {
            nodes.insert(to.as_str());
        }
    }
    let mut state: BTreeMap<&str, VisitState> = BTreeMap::new();
    for node in nodes {
        if !state.contains_key(node) && dfs_cycle(node, deps, &mut state) {
            return true;
        }
    }
    false
}

fn dfs_cycle<'a>(
    node: &'a str,
    deps: &'a BTreeMap<String, Vec<String>>,
    state: &mut BTreeMap<&'a str, VisitState>,
) -> bool {
    state.insert(node, VisitState::Visiting);
    if let Some(neighbors) = deps.get(node) {
        for next in neighbors {
            match state.get(next.as_str()) {
                Some(VisitState::Visiting) => return true,
                Some(VisitState::Visited) => {}
                None => {
                    if dfs_cycle(next.as_str(), deps, state) {
                        return true;
                    }
                }
            }
        }
    }
    state.insert(node, VisitState::Visited);
    false
}

fn max_dependency_depth(deps: &BTreeMap<String, Vec<String>>) -> Option<usize> {
    fn dfs<'a>(
        node: &'a str,
        deps: &'a BTreeMap<String, Vec<String>>,
        memo: &mut BTreeMap<&'a str, usize>,
    ) -> Option<usize> {
        if let Some(&depth) = memo.get(node) {
            return Some(depth);
        }
        let mut deepest = 0usize;
        if let Some(children) = deps.get(node) {
            for child in children {
                let child_depth = dfs(child.as_str(), deps, memo)?;
                let candidate = child_depth.checked_add(1)?;
                if candidate > deepest {
                    deepest = candidate;
                }
            }
        }
        memo.insert(node, deepest);
        Some(deepest)
    }

    let mut memo = BTreeMap::new();
    let mut overall = 0usize;
    for node in deps.keys() {
        let depth = dfs(node.as_str(), deps, &mut memo)?;
        if depth > overall {
            overall = depth;
        }
    }
    Some(overall)
}

fn validate_release_policy(
    policy: &Policy,
) -> Result<(ReleaseObligationRegistry, Vec<String>), (&'static str, &'static str)> {
    if policy.required.len() > MAX_OBLIGATIONS
        || policy.dependencies.len() > MAX_OBLIGATIONS
        || policy.nonwaivable.len() > MAX_OBLIGATIONS
    {
        return Err((
            "resource-limit-exceeded",
            "policy.obligations_limit_exceeded",
        ));
    }
    if policy.semantics != RELEASE_EVALUATOR_SEMANTICS && policy.semantics != "baseline" {
        return Err(("unsupported-semantics", "policy.unsupported_semantics"));
    }

    let registry = ReleaseObligationRegistry::from_policy_specs(policy.obligation_specs.as_ref())
        .map_err(|err| match err {
        RegistryError::LimitExceeded { .. } => (
            "resource-limit-exceeded",
            "policy.obligations_limit_exceeded",
        ),
        RegistryError::InvalidSpec { .. } => ("invalid-policy", "policy.invalid_obligation_spec"),
    })?;

    let mut required = BTreeSet::new();
    for id in &policy.required {
        if !registry.contains(id) {
            return Err(("unsupported-semantics", "policy.unsupported_obligation"));
        }
        required.insert(id.clone());
    }
    for (from, targets) in &policy.dependencies {
        if !registry.contains(from) {
            return Err(("invalid-policy", "policy.unknown_dependency"));
        }
        for to in targets {
            if !registry.contains(to) {
                return Err(("invalid-policy", "policy.unknown_dependency"));
            }
        }
    }
    for id in &policy.nonwaivable {
        if !registry.contains(id) {
            return Err(("invalid-policy", "policy.unknown_nonwaivable"));
        }
    }
    if has_dependency_cycle(&policy.dependencies) {
        return Err(("invalid-policy", "policy.dependency_cycle"));
    }
    let Some(depth) = max_dependency_depth(&policy.dependencies) else {
        return Err((
            "resource-limit-exceeded",
            "policy.dependency_depth_exceeded",
        ));
    };
    if depth > MAX_DEPENDENCY_DEPTH {
        return Err((
            "resource-limit-exceeded",
            "policy.dependency_depth_exceeded",
        ));
    }

    let mut worklist: Vec<String> = required.iter().cloned().collect();
    while let Some(current) = worklist.pop() {
        if let Some(prereqs) = policy.dependencies.get(&current) {
            for prereq in prereqs {
                if required.insert(prereq.clone()) {
                    worklist.push(prereq.clone());
                }
            }
        }
    }
    if required.len() > MAX_OBLIGATIONS {
        return Err((
            "resource-limit-exceeded",
            "policy.obligations_limit_exceeded",
        ));
    }

    let mut ordered: Vec<String> = required.into_iter().collect();
    ordered.sort_by(|left, right| cmp_utf16(left, right));
    Ok((registry, ordered))
}

fn detect_duplicate_release_identities(
    observations: &[ReleaseObservation],
) -> Result<(), (&'static str, &'static str)> {
    let mut seen: BTreeMap<&str, &ReleaseObservation> = BTreeMap::new();
    for obs in observations {
        if let Some(previous) = seen.insert(obs.identity.as_str(), obs)
            && previous != obs
        {
            return Err(("duplicate-identity", "evidence.duplicate_identity"));
        }
    }
    Ok(())
}

fn release_observation_applicable(
    obligation_id: &str,
    obs: &ReleaseObservation,
    subject: &ReleaseSubject,
    artifact_manifest_digest: &str,
    context: &EvaluationContext,
) -> bool {
    let trusted = context
        .trusted_producers
        .get(obligation_id)
        .is_some_and(|allowed| allowed.iter().any(|item| item == &obs.producer));
    let fresh = obs.tick >= context.window_start_tick && obs.tick <= context.window_end_tick;
    obs.obligation == obligation_id
        && obs.subject_id == subject.id
        && obs.repository == subject.repository
        && obs.version == subject.version
        && obs.source_commit == subject.source_commit
        && obs.target_registry == subject.target_registry
        && obs.artifact_manifest_digest == artifact_manifest_digest
        && trusted
        && fresh
}

fn evaluate_release_obligation(
    obligation_id: &str,
    registry: &ReleaseObligationRegistry,
    input: &ReleaseInput,
    artifact_manifest_digest: &str,
) -> ObligationOutcome {
    // Retain every applicable observation (including incomplete collections and
    // unrecognized outcomes) before computing `max_attempt` so a newer incomplete
    // or unrecognized attempt supersedes an older complete attempt.
    let applicable: Vec<(&ReleaseObservation, Option<OutcomePolarity>)> = input
        .observations
        .iter()
        .filter(|obs| {
            release_observation_applicable(
                obligation_id,
                obs,
                &input.subject,
                artifact_manifest_digest,
                &input.context,
            )
        })
        .map(|obs| (obs, registry.classify(obligation_id, &obs.outcome)))
        .collect();

    let Some(max_attempt) = applicable.iter().map(|(obs, _)| obs.attempt).max() else {
        return ObligationOutcome {
            id: obligation_id.to_owned(),
            state: ObligationState::Unknown,
            reason: "evidence.missing".to_owned(),
            evidence: Vec::new(),
        };
    };

    let mut evidence_set = BTreeSet::new();
    let mut has_positive = false;
    let mut has_adverse = false;
    let mut has_unrecognized = false;
    let mut has_incomplete = false;
    for (obs, polarity) in applicable {
        if obs.attempt == max_attempt {
            if obs.collection == CollectionState::Incomplete {
                has_incomplete = true;
                continue;
            }
            match polarity {
                Some(OutcomePolarity::Positive) => {
                    evidence_set.insert(obs.identity.clone());
                    has_positive = true;
                }
                Some(OutcomePolarity::Adverse) => {
                    evidence_set.insert(obs.identity.clone());
                    has_adverse = true;
                }
                None => {
                    has_unrecognized = true;
                }
            }
        }
    }

    let (state, reason) = if has_incomplete {
        evidence_set.clear();
        (ObligationState::Unknown, "evidence.missing")
    } else {
        match (has_positive, has_adverse, has_unrecognized) {
            (true, true, _) => (ObligationState::Unknown, "evidence.contradiction"),
            (true, false, false) => (ObligationState::Met, "evidence.satisfied"),
            (false, true, false) => (ObligationState::Failed, "evidence.adverse"),
            _ => {
                evidence_set.clear();
                (ObligationState::Unknown, "evidence.missing")
            }
        }
    };

    let mut evidence: Vec<String> = evidence_set.into_iter().collect();
    evidence.sort_by(|left, right| cmp_utf16(left, right));

    ObligationOutcome {
        id: obligation_id.to_owned(),
        state,
        reason: reason.to_owned(),
        evidence,
    }
}

fn evaluate_release_exception(
    input: &ReleaseInput,
    obligations: &[ObligationOutcome],
) -> Option<AppliedException> {
    if !input.policy.exception_allowed {
        return None;
    }
    let grant = input.grant.as_ref()?;
    if input
        .policy
        .nonwaivable
        .iter()
        .any(|id| id == &grant.obligation)
    {
        return None;
    }
    let issuer_trusted = input
        .context
        .trusted_grant_issuers
        .iter()
        .any(|issuer| issuer == &grant.issuer);
    let within_interval = input.context.evaluation_tick >= grant.first_tick
        && input.context.evaluation_tick <= grant.last_tick;
    if !issuer_trusted
        || grant.policy != input.policy.id
        || grant.subject != input.subject.id
        || !within_interval
    {
        return None;
    }
    let target = obligations.iter().find(|ob| ob.id == grant.obligation)?;
    if !matches!(
        target.state,
        ObligationState::Failed | ObligationState::Unknown
    ) {
        return None;
    }
    Some(AppliedException {
        grant_issuer: grant.issuer.clone(),
        obligation: grant.obligation.clone(),
        original_state: target.state,
        reason: grant.reason.clone(),
        remediation: grant.remediation.clone(),
        validity_interval: ValidityInterval {
            first_tick: grant.first_tick,
            last_tick: grant.last_tick,
        },
    })
}

/// Evaluate a v1 release acceptance input bundle deterministically without I/O,
/// clocks, or ambient state.
///
/// Enforces all typed structural, domain, temporal (`window_start_tick <= window_end_tick <= evaluation_tick`),
/// IEEE-754 safe-integer, artifact-manifest, and resource-limit invariants internally via
/// [`crate::validate_release_input_structure`], returning [`ReleaseEvaluationOutcome::Error`]
/// with non-empty `subject_id` and `policy_id` preserved (`""` maps to `None`).
///
/// Untrusted raw UTF-8 JSON bytes MUST first enter through
/// [`crate::parse_and_validate_release_input`] or [`crate::parse_wire_release_input`] so
/// wire-only lexical hazards (`MAX_INPUT_BYTES`, invalid UTF-8, duplicate object keys,
/// float tokens, and `$serde_json::private::Number` pseudo-maps) are rejected before
/// typed deserialization.
pub fn evaluate_release(input: &ReleaseInput) -> ReleaseEvaluationOutcome {
    if input.schema != RELEASE_INPUT_SCHEMA {
        return build_release_error(input, "unsupported-schema", "input.unsupported_schema");
    }
    if let Err(err) = validate_artifacts_list(&input.subject.artifacts, false) {
        let eval_err = err.to_evaluation_error();
        return build_release_error(input, &eval_err.error_category, &eval_err.reason);
    }
    if input.observations.len() > MAX_OBSERVATIONS {
        return build_release_error(
            input,
            "resource-limit-exceeded",
            "evidence.observations_limit_exceeded",
        );
    }

    let (registry, required) = match validate_release_policy(&input.policy) {
        Ok(validated) => validated,
        Err((category, reason)) => return build_release_error(input, category, reason),
    };

    if let Err((category, reason)) = detect_duplicate_release_identities(&input.observations) {
        return build_release_error(input, category, reason);
    }

    if let Err(err) = validate_release_input_structure(input) {
        let eval_err = err.to_evaluation_error();
        return build_release_error(input, &eval_err.error_category, &eval_err.reason);
    }

    let sorted_artifacts = sort_artifacts(&input.subject.artifacts);
    let Ok(artifact_manifest_bytes) = encode_canonical_jcs(&sorted_artifacts) else {
        return build_release_error(input, "invalid-input", "artifacts.canonical_encode_failed");
    };
    let artifact_manifest_digest = sha256_hex(&artifact_manifest_bytes);

    let Ok(policy_bytes) = encode_canonical_jcs(&input.policy) else {
        return build_release_error(input, "invalid-input", "policy.canonical_encode_failed");
    };
    let policy_digest = sha256_hex(&policy_bytes);

    let mut sorted_observations: Vec<&ReleaseObservation> = input.observations.iter().collect();
    sorted_observations.sort_by(|left, right| compare_release_observations(left, right));
    let manifest = ReleaseEvidenceManifest {
        observations: sorted_observations,
    };
    let Ok(manifest_bytes) = encode_canonical_jcs(&manifest) else {
        return build_release_error(input, "invalid-input", "evidence.canonical_encode_failed");
    };
    let evidence_manifest_digest = sha256_hex(&manifest_bytes);

    let Ok(evaluation_input_digest) = compute_release_evaluation_input_digest(input) else {
        return build_release_error(input, "invalid-input", "input.canonical_encode_failed");
    };

    let obligations: Vec<ObligationOutcome> = required
        .iter()
        .map(|id| evaluate_release_obligation(id, &registry, input, &artifact_manifest_digest))
        .collect();

    let ordinary_eligibility = !obligations.is_empty()
        && obligations
            .iter()
            .all(|ob| matches!(ob.state, ObligationState::Met | ObligationState::Na));
    let exception = evaluate_release_exception(input, &obligations);
    let effective_eligibility = !obligations.is_empty()
        && obligations.iter().all(|ob| {
            matches!(ob.state, ObligationState::Met | ObligationState::Na)
                || exception.as_ref().is_some_and(|ex| ex.obligation == ob.id)
        });

    ReleaseEvaluationOutcome::Receipt(Box::new(ReleaseReceipt {
        schema: RELEASE_RECEIPT_SCHEMA.to_owned(),
        profile: RELEASE_PROFILE.to_owned(),
        evaluator_semantics: RELEASE_EVALUATOR_SEMANTICS.to_owned(),
        result_kind: RESULT_KIND_RECEIPT.to_owned(),
        subject_id: input.subject.id.clone(),
        version: input.subject.version.clone(),
        target_registry: input.subject.target_registry.clone(),
        source_commit: input.subject.source_commit.clone(),
        artifacts: sorted_artifacts,
        artifact_manifest_digest,
        policy_id: input.policy.id.clone(),
        policy_digest,
        evidence_manifest_digest,
        evaluation_input_digest,
        ordinary_eligibility,
        effective_eligibility,
        obligations,
        exception,
    }))
}

/// Build an in-toto Statement v1 outer envelope around a [`ReleaseReceipt`].
///
/// The in-toto `subject` list contains the exact accepted artifact `{name, digest: {sha256}}`
/// entries, and `predicateType` is `https://axio.dev/release-receipt/v1`.
///
/// # Errors
///
/// Returns [`JcsError`] if canonical JCS serialization of `receipt` fails.
pub fn build_in_toto_release_statement(
    receipt: &ReleaseReceipt,
) -> Result<InTotoReleaseStatement, JcsError> {
    let receipt_bytes = encode_canonical_jcs(receipt)?;
    let subject = receipt
        .artifacts
        .iter()
        .map(|art| ResourceDescriptor {
            name: art.name.clone(),
            digest: DigestSet {
                sha256: art.sha256.clone(),
            },
        })
        .collect();
    Ok(InTotoReleaseStatement {
        statement_type: IN_TOTO_STATEMENT_TYPE.to_owned(),
        subject,
        predicate_type: IN_TOTO_RELEASE_PREDICATE_TYPE.to_owned(),
        predicate: ReleaseReceiptPredicate {
            receipt_digest: DigestSet {
                sha256: sha256_hex(&receipt_bytes),
            },
            receipt: receipt.clone(),
        },
    })
}

/// Verify that a retained release receipt reproduces byte-for-byte from `bundle_bytes`
/// AND that every declared artifact's exact `(sha256_hex, size_bytes)` in `artifact_digests`
/// matches the receipt's declared artifacts with no missing or unexpected artifacts.
///
/// This streaming-friendly entry point avoids holding large release archives in memory.
///
/// # Errors
///
/// Returns [`ReleaseVerificationError`] if `bundle_bytes` or `receipt_bytes` fail
/// strict parsing or if evaluating the bundle yields an evaluation error.
pub fn verify_release_digests(
    bundle_bytes: &[u8],
    receipt_bytes: &[u8],
    artifact_digests: &BTreeMap<String, (String, u64)>,
) -> Result<ReleaseVerificationReport, ReleaseVerificationError> {
    let input = parse_and_validate_release_input(bundle_bytes)?;
    let _parsed_receipt = parse_release_receipt(receipt_bytes).map_err(|err| {
        ReleaseVerificationError::InvalidReceipt {
            message: err.to_string(),
        }
    })?;

    let receipt = match evaluate_release(&input) {
        ReleaseEvaluationOutcome::Receipt(receipt) => receipt,
        ReleaseEvaluationOutcome::Error(err) => {
            return Err(ReleaseVerificationError::EvaluationFailed(Box::new(err)));
        }
    };

    let canonical_bytes = encode_canonical_jcs(receipt.as_ref())?;
    let expected_receipt_digest = sha256_hex(receipt_bytes);
    let actual_receipt_digest = sha256_hex(&canonical_bytes);
    let receipt_verified = receipt_bytes == canonical_bytes.as_slice();

    let mut verified_artifacts = Vec::new();
    let mut mismatched_artifacts = Vec::new();
    let mut declared_names = BTreeSet::new();

    for artifact in &receipt.artifacts {
        declared_names.insert(artifact.name.as_str());
        match artifact_digests.get(&artifact.name) {
            None => {
                mismatched_artifacts.push(ArtifactMismatch {
                    name: artifact.name.clone(),
                    reason: "artifact.missing".to_owned(),
                    expected_sha256: artifact.sha256.clone(),
                    actual_sha256: None,
                });
            }
            Some((actual_sha, actual_size)) => {
                let size_matches = i64::try_from(*actual_size).ok() == Some(artifact.size_bytes);
                if actual_sha != &artifact.sha256 {
                    mismatched_artifacts.push(ArtifactMismatch {
                        name: artifact.name.clone(),
                        reason: "artifact.digest_mismatch".to_owned(),
                        expected_sha256: artifact.sha256.clone(),
                        actual_sha256: Some(actual_sha.clone()),
                    });
                } else if !size_matches {
                    mismatched_artifacts.push(ArtifactMismatch {
                        name: artifact.name.clone(),
                        reason: "artifact.size_mismatch".to_owned(),
                        expected_sha256: artifact.sha256.clone(),
                        actual_sha256: Some(actual_sha.clone()),
                    });
                } else {
                    verified_artifacts.push(artifact.name.clone());
                }
            }
        }
    }

    for (name, (actual_sha, _)) in artifact_digests {
        if !declared_names.contains(name.as_str()) {
            mismatched_artifacts.push(ArtifactMismatch {
                name: name.clone(),
                reason: "artifact.unexpected".to_owned(),
                expected_sha256: String::new(),
                actual_sha256: Some(actual_sha.clone()),
            });
        }
    }

    let artifacts_verified = mismatched_artifacts.is_empty();
    let verified = receipt_verified && artifacts_verified;
    let mismatch_reason = if verified {
        None
    } else if !receipt_verified {
        Some("canonical release receipt bytes did not reproduce supplied receipt".to_owned())
    } else {
        Some(format!(
            "{} artifact verification failure(s)",
            mismatched_artifacts.len()
        ))
    };

    Ok(ReleaseVerificationReport {
        verified,
        receipt_verified,
        artifacts_verified,
        expected_receipt_digest,
        actual_receipt_digest,
        verified_artifacts,
        mismatched_artifacts,
        mismatch_reason,
    })
}

/// Verify that a retained release receipt reproduces byte-for-byte from `bundle_bytes`
/// AND that every declared artifact's exact bytes in `artifact_files` match the receipt's
/// SHA-256 digests and byte lengths.
///
/// # Errors
///
/// Returns [`ReleaseVerificationError`] if `bundle_bytes` or `receipt_bytes` fail
/// strict parsing or if evaluating the bundle yields an evaluation error.
pub fn verify_release_bytes(
    bundle_bytes: &[u8],
    receipt_bytes: &[u8],
    artifact_files: &BTreeMap<String, Vec<u8>>,
) -> Result<ReleaseVerificationReport, ReleaseVerificationError> {
    let artifact_digests: BTreeMap<String, (String, u64)> = artifact_files
        .iter()
        .map(|(name, bytes)| {
            (
                name.clone(),
                (
                    sha256_hex(bytes),
                    u64::try_from(bytes.len()).unwrap_or(u64::MAX),
                ),
            )
        })
        .collect();
    verify_release_digests(bundle_bytes, receipt_bytes, &artifact_digests)
}

fn reconcile_observed_publication(
    receipt: &ReleaseReceipt,
    observed: Option<&ObservedPublication>,
    eligible: bool,
    authorized: bool,
    discrepancies: &mut Vec<String>,
) -> (bool, String, bool) {
    let expected_artifacts = sort_artifacts(&receipt.artifacts);
    let Some(obs) = observed else {
        discrepancies.push("publication.not_observed".to_owned());
        return (false, "unobserved".to_owned(), false);
    };

    let mut scope_ok = true;
    if obs.subject_id != receipt.subject_id {
        discrepancies.push("publication.subject_mismatch".to_owned());
        scope_ok = false;
    }
    if obs.target_registry != receipt.target_registry {
        discrepancies.push("publication.target_mismatch".to_owned());
        scope_ok = false;
    }
    if obs.version != receipt.version {
        discrepancies.push("publication.version_mismatch".to_owned());
        scope_ok = false;
    }

    let observed_sorted = sort_artifacts(&obs.observed_artifacts);
    let exact_match = observed_sorted == expected_artifacts;

    let is_published = match obs.status {
        ObservedPublicationStatus::Published => {
            if !exact_match {
                discrepancies.push("publication.artifact_mismatch".to_owned());
            }
            scope_ok && exact_match
        }
        ObservedPublicationStatus::Refused => {
            discrepancies.push("publication.refused".to_owned());
            false
        }
        ObservedPublicationStatus::Partial => {
            discrepancies.push("publication.partial".to_owned());
            if !exact_match {
                discrepancies.push("publication.artifact_mismatch".to_owned());
            }
            false
        }
        ObservedPublicationStatus::Withdrawn => {
            discrepancies.push("publication.withdrawn".to_owned());
            false
        }
        ObservedPublicationStatus::Pending => {
            discrepancies.push("publication.pending".to_owned());
            false
        }
    };

    if is_published && !authorized {
        discrepancies.push("publication.unauthorized_publish".to_owned());
    }
    if is_published && !eligible {
        discrepancies.push("publication.ineligible_publish".to_owned());
    }

    (is_published, obs.status.as_str().to_owned(), exact_match)
}

/// Reconcile a release acceptance receipt, an optional independent publication
/// authorization record, and an optional observed target publication record.
///
/// Eligibility, authorization, and observed target publication are strictly
/// preserved as three separate boolean facts; none implies the others, and the
/// original receipt is never mutated.
///
/// # Errors
///
/// Returns [`JcsError`] if canonical JCS serialization of `receipt` fails.
pub fn reconcile_publication(
    receipt: &ReleaseReceipt,
    authorization: Option<&PublicationAuthorization>,
    observed: Option<&ObservedPublication>,
) -> Result<PublicationReconciliation, JcsError> {
    let receipt_bytes = encode_canonical_jcs(receipt)?;
    let receipt_digest = sha256_hex(&receipt_bytes);
    let eligible = receipt.effective_eligibility;

    let mut discrepancies = Vec::new();
    if !eligible {
        discrepancies.push("eligibility.not_eligible".to_owned());
    }

    let authorized = match authorization {
        None => {
            discrepancies.push("authorization.missing".to_owned());
            false
        }
        Some(auth) => {
            let mut valid = true;
            if auth.subject_id != receipt.subject_id {
                discrepancies.push("authorization.subject_mismatch".to_owned());
                valid = false;
            }
            if auth.target_registry != receipt.target_registry {
                discrepancies.push("authorization.target_mismatch".to_owned());
                valid = false;
            }
            if auth.receipt_digest != receipt_digest {
                discrepancies.push("authorization.receipt_digest_mismatch".to_owned());
                valid = false;
            }
            if !auth.authorized {
                discrepancies.push("authorization.denied".to_owned());
                valid = false;
            }
            valid
        }
    };

    let (published, observed_status, artifact_match) =
        reconcile_observed_publication(receipt, observed, eligible, authorized, &mut discrepancies);

    Ok(PublicationReconciliation {
        schema: RELEASE_RECONCILIATION_SCHEMA.to_owned(),
        subject_id: receipt.subject_id.clone(),
        version: receipt.version.clone(),
        target_registry: receipt.target_registry.clone(),
        receipt_digest,
        eligible,
        authorized,
        published,
        observed_status,
        artifact_match,
        discrepancies,
    })
}
