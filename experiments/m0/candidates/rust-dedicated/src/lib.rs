//! Candidate 3: constrained dedicated Rust evaluator for M0.2 merge comparison.
//!
//! This crate implements the smallest typed predicate algebra required by the M0 corpus
//! with no ad hoc expression language, no ambient I/O or clocks in the pure evaluation core,
//! and an independent RFC 8785 (JCS) canonical serializer.
#![forbid(unsafe_code)]
#![deny(missing_docs, clippy::print_stdout, clippy::print_stderr, clippy::exit)]

pub mod eval;
pub mod jcs;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Canonical evaluator semantics identifier embedded inside decision receipts and errors.
pub const EVALUATOR_SEMANTICS: &str = "axio.m0.2.eval/1";
/// Canonical receipt schema identifier.
pub const RECEIPT_SCHEMA: &str = "axio.m0.2.receipt/1";
/// Canonical evaluation error schema identifier.
pub const ERROR_SCHEMA: &str = "axio.m0.2.error/1";
/// Expected input document schema identifier.
pub const INPUT_SCHEMA: &str = "axio.m0.2.input/1";
/// Result kind tag for a decision receipt.
pub const RESULT_KIND_RECEIPT: &str = "receipt";
/// Result kind tag for an evaluation error.
pub const RESULT_KIND_ERROR: &str = "evaluation_error";

/// Input decoding errors at the boundary before pure evaluation.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum DecodeError {
    /// Failed to parse JSON input bytes.
    #[error("invalid input json: {0}")]
    Json(#[from] serde_json::Error),
    /// Input document schema did not match `axio.m0.2.input/1`.
    #[error("unexpected input schema {observed}, expected {expected}")]
    SchemaMismatch {
        /// Expected schema string.
        expected: &'static str,
        /// Observed schema string.
        observed: String,
    },
}

/// Closed vocabulary of supported baseline obligations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationKind {
    /// Continuous integration check.
    Ci,
    /// Independent code review.
    Review,
}

impl ObligationKind {
    /// Parse a baseline obligation token into a closed enum variant.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "ci" => Some(Self::Ci),
            "review" => Some(Self::Review),
            _ => None,
        }
    }

    /// Canonical wire string for this obligation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ci => "ci",
            Self::Review => "review",
        }
    }
}

/// Closed vocabulary of observation outcomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationOutcome {
    /// Successful CI execution.
    Success,
    /// Failed CI execution.
    Failure,
    /// Approved independent review.
    Approved,
    /// Review requesting changes.
    ChangesRequested,
}

impl ObservationOutcome {
    /// Parse an observation outcome token into a closed enum variant.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "success" => Some(Self::Success),
            "failure" => Some(Self::Failure),
            "approved" => Some(Self::Approved),
            "changes_requested" => Some(Self::ChangesRequested),
            _ => None,
        }
    }
}

/// Closed evaluated state of a required obligation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationState {
    /// Required obligation is established by applicable positive evidence.
    Met,
    /// Required obligation has adverse applicable evidence.
    Failed,
    /// Required obligation is unestablished (missing or contradictory evidence).
    Unknown,
}

impl ObligationState {
    /// Canonical wire string for this obligation state.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Met => "met",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
        }
    }
}

/// Closed reason code explaining an obligation's evaluated state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObligationReason {
    /// Latest applicable evidence establishes the obligation.
    #[serde(rename = "evidence.satisfied")]
    EvidenceSatisfied,
    /// Latest applicable evidence records an adverse outcome.
    #[serde(rename = "evidence.failed")]
    EvidenceFailed,
    /// Distinct observations disagree at the latest attempt.
    #[serde(rename = "evidence.contradiction")]
    EvidenceContradiction,
    /// No complete, fresh, trusted, subject-matching observation exists.
    #[serde(rename = "evidence.missing")]
    EvidenceMissing,
}

impl ObligationReason {
    /// Canonical wire string for this obligation reason.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EvidenceSatisfied => "evidence.satisfied",
            Self::EvidenceFailed => "evidence.failed",
            Self::EvidenceContradiction => "evidence.contradiction",
            Self::EvidenceMissing => "evidence.missing",
        }
    }
}

/// Closed error category for non-receipt evaluation refusals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCategory {
    /// Policy requests unsupported evaluation semantics.
    #[serde(rename = "unsupported-semantics")]
    UnsupportedSemantics,
    /// Policy definition is structurally invalid (e.g., dependency cycle).
    #[serde(rename = "invalid-policy")]
    InvalidPolicy,
    /// Conflicting observation payloads reuse one observation identity.
    #[serde(rename = "duplicate-identity")]
    DuplicateIdentity,
}

impl ErrorCategory {
    /// Canonical wire string for this error category.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnsupportedSemantics => "unsupported-semantics",
            Self::InvalidPolicy => "invalid-policy",
            Self::DuplicateIdentity => "duplicate-identity",
        }
    }
}

/// Closed machine-readable reason code for evaluation errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorReason {
    /// Policy semantics identifier or obligation vocabulary is unsupported.
    #[serde(rename = "policy.unsupported_semantics")]
    PolicyUnsupportedSemantics,
    /// Policy dependency graph contains a cycle.
    #[serde(rename = "policy.dependency_cycle")]
    PolicyDependencyCycle,
    /// Policy dependency references an unknown obligation identifier.
    #[serde(rename = "policy.unknown_dependency")]
    PolicyUnknownDependency,
    /// Two observations share an identity with conflicting payloads.
    #[serde(rename = "evidence.duplicate_identity")]
    EvidenceDuplicateIdentity,
}

impl ErrorReason {
    /// Canonical wire string for this error reason.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PolicyUnsupportedSemantics => "policy.unsupported_semantics",
            Self::PolicyDependencyCycle => "policy.dependency_cycle",
            Self::PolicyUnknownDependency => "policy.unknown_dependency",
            Self::EvidenceDuplicateIdentity => "evidence.duplicate_identity",
        }
    }
}

/// Errors returned when counterfactual policy comparison cannot be performed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum DiffPolicyError {
    /// Non-policy inputs differed between `from` and `to`.
    #[error("non-policy inputs differ across counterfactual comparison: {field}")]
    NonPolicyInputMismatch {
        /// Name of the differing non-policy field.
        field: &'static str,
    },
    /// Canonical JCS encoding failed for an evaluation outcome.
    #[error("canonical encoding error: {0}")]
    CanonicalEncode(#[from] jcs::JcsError),
}

/// Exact subject identity supplied to the evaluator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subject {
    /// Opaque subject identifier.
    pub id: String,
    /// Repository slug.
    pub repository: String,
    /// Pull request identifier.
    pub pull_request: String,
    /// Target branch name.
    pub target: String,
    /// Base commit token.
    pub base: String,
    /// Candidate head commit token.
    pub head: String,
    /// Integration candidate token.
    pub integration: String,
}

/// Explicit trusted evaluation context (no ambient clock or trust store).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationContext {
    /// Synthetic evaluation tick.
    pub evaluation_tick: i64,
    /// Inclusive lower bound of the freshness window.
    pub window_start_tick: i64,
    /// Inclusive upper bound of the freshness window.
    pub window_end_tick: i64,
    /// Trusted producer identities keyed by obligation string.
    pub trusted_producers: BTreeMap<String, Vec<String>>,
    /// Trusted exception grant issuer identities.
    pub trusted_grant_issuers: Vec<String>,
}

/// Directed obligation dependency (`from` requires `to`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyDependency {
    /// Dependent obligation identifier.
    pub from: String,
    /// Prerequisite obligation identifier.
    pub to: String,
}

/// Authoritative policy supplied for evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    /// Policy identifier.
    pub id: String,
    /// Policy semantics tag (`baseline` supported).
    pub semantics: String,
    /// Required obligation identifiers.
    pub required: Vec<String>,
    /// Declared dependency edges.
    pub dependencies: Vec<PolicyDependency>,
    /// Obligations eligible for an authorized exception grant.
    pub exception_allowed: Vec<String>,
}

/// Single observation record supplied to the evaluator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    /// Semantic observation identity.
    pub identity: String,
    /// Target obligation identifier.
    pub obligation: String,
    /// Producer principal identity.
    pub producer: String,
    /// Repository slug.
    pub repository: String,
    /// Pull request identifier.
    pub pull_request: String,
    /// Target branch name.
    pub target: String,
    /// Base commit token.
    pub base: String,
    /// Observed head commit token.
    pub head: String,
    /// Observed integration candidate token.
    pub integration: String,
    /// Attempt sequence number.
    pub attempt: i64,
    /// Synthetic observation tick.
    pub tick: i64,
    /// Collection completeness marker (`complete` required for admissibility).
    pub collection: String,
    /// Producer outcome token.
    pub outcome: String,
}

/// Optional exception grant supplied with the input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExceptionGrant {
    /// Issuing principal identity.
    pub issuer: String,
    /// Policy identifier targeted by the grant.
    pub policy: String,
    /// Subject identifier targeted by the grant.
    pub subject: String,
    /// Obligation identifier excused by the grant.
    pub obligation: String,
    /// Inclusive first valid tick.
    pub first_tick: i64,
    /// Inclusive last valid tick.
    pub last_tick: i64,
    /// Recorded exception rationale.
    pub reason: String,
    /// Recorded follow-up remediation requirement.
    pub remediation: String,
}

/// Self-contained, oracle-free input document (`axio.m0.2.input/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationInput {
    /// Input schema identifier.
    pub schema: String,
    /// Evaluated subject.
    pub subject: Subject,
    /// Explicit evaluation context.
    pub context: EvaluationContext,
    /// Authoritative policy.
    pub policy: Policy,
    /// Observation records.
    pub observations: Vec<Observation>,
    /// Optional exception grant.
    pub grant: Option<ExceptionGrant>,
}

/// Parse and validate the schema tag of an `axio.m0.2.input/1` JSON document.
///
/// # Errors
///
/// Returns [`DecodeError::Json`] if `bytes` is not valid JSON matching [`EvaluationInput`],
/// or [`DecodeError::SchemaMismatch`] if `schema` is not `axio.m0.2.input/1`.
pub fn decode_input(bytes: &[u8]) -> Result<EvaluationInput, DecodeError> {
    let input: EvaluationInput = serde_json::from_slice(bytes)?;
    if input.schema != INPUT_SCHEMA {
        return Err(DecodeError::SchemaMismatch {
            expected: INPUT_SCHEMA,
            observed: input.schema,
        });
    }
    Ok(input)
}

/// Evaluated status of one required obligation inside a [`DecisionReceipt`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObligationResult {
    /// Obligation identifier (`ci` or `review`).
    pub id: String,
    /// Evaluated obligation state.
    pub state: ObligationState,
    /// Explanation reason code.
    pub reason: ObligationReason,
    /// Sorted supporting observation identities from the latest applicable attempt.
    pub evidence: Vec<String>,
}

/// Applied exception record preserved inside a [`DecisionReceipt`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliedException {
    /// Authorized grant issuer.
    pub grant_issuer: String,
    /// Excused obligation identifier.
    pub obligation: String,
    /// Preserved original obligation state (`failed`).
    pub original_state: ObligationState,
    /// Recorded exception reason.
    pub reason: String,
    /// Recorded remediation requirement.
    pub remediation: String,
    /// Inclusive `[first_tick, last_tick]` validity interval.
    pub validity_interval: [i64; 2],
}

/// Canonical decision receipt (`axio.m0.2.receipt/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionReceipt {
    /// Receipt schema identifier.
    pub schema: String,
    /// Result kind (`receipt`).
    pub result_kind: String,
    /// Semantic evaluator identifier.
    pub evaluator_semantics: String,
    /// Evaluated policy identifier.
    pub policy_id: String,
    /// Evaluated subject identifier.
    pub subject_id: String,
    /// Evaluated required obligations sorted ascending by `id`.
    pub obligations: Vec<ObligationResult>,
    /// Eligibility before considering any exception grant.
    pub ordinary_eligibility: bool,
    /// Eligibility after considering an applicable exception grant.
    pub effective_eligibility: bool,
    /// Applied exception details when an authorized grant excuses a failed obligation.
    pub exception: Option<AppliedException>,
}

/// Canonical evaluation error (`axio.m0.2.error/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationError {
    /// Error schema identifier.
    pub schema: String,
    /// Result kind (`evaluation_error`).
    pub result_kind: String,
    /// Semantic evaluator identifier.
    pub evaluator_semantics: String,
    /// Policy identifier from the input.
    pub policy_id: String,
    /// Subject identifier from the input.
    pub subject_id: String,
    /// Closed error category.
    pub error_category: ErrorCategory,
    /// Closed machine-readable reason code.
    pub reason: ErrorReason,
}

/// Closed evaluation outcome: either a decision receipt or an evaluation error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EvaluationOutcome {
    /// Valid decision receipt (positive or negative).
    Receipt(DecisionReceipt),
    /// Refusal due to unsupported semantics, invalid policy, or duplicate identity.
    Error(EvaluationError),
}

/// Offline replay verification report comparing reproduced canonical bytes against retained bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationReport {
    /// Whether the reproduced bytes matched the retained receipt byte-for-byte.
    pub verified: bool,
    /// SHA-256 hex digest of the retained receipt bytes.
    pub expected_digest: String,
    /// SHA-256 hex digest of the reproduced canonical bytes.
    pub actual_digest: String,
    /// Length in bytes of the retained receipt.
    pub expected_byte_len: usize,
    /// Length in bytes of the reproduced canonical bytes.
    pub actual_byte_len: usize,
}

/// Counterfactual policy comparison preserving the original decision alongside the proposed one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyDiffReport {
    /// Baseline policy identifier.
    pub from_policy_id: String,
    /// Proposed policy identifier.
    pub to_policy_id: String,
    /// SHA-256 hex digest of the original canonical decision bytes.
    pub from_digest: String,
    /// SHA-256 hex digest of the proposed canonical decision bytes.
    pub to_digest: String,
    /// Preserved original evaluation outcome.
    pub from_outcome: EvaluationOutcome,
    /// Counterfactual proposed evaluation outcome.
    pub to_outcome: EvaluationOutcome,
    /// Obligations present in `to` that were absent in `from`.
    pub added_obligations: Vec<String>,
    /// Obligations present in `from` that are absent in `to`.
    pub removed_obligations: Vec<String>,
    /// Added or existing obligations in `to` whose state is `unknown` due to missing evidence.
    pub missing_evidence_obligations: Vec<String>,
    /// Whether ordinary eligibility changed between `from` and `to`.
    pub ordinary_eligibility_changed: bool,
    /// Whether effective eligibility changed between `from` and `to`.
    pub effective_eligibility_changed: bool,
}
