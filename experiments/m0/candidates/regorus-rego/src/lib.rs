//! Candidate 2 (`Regorus executing Rego`) for the Axio M0.2 implementation comparison.
//!
//! This crate wraps the pinned `regorus` Rego interpreter with compile-time disabled
//! effectful/nondeterministic features, explicit evaluation time supplied via input,
//! independent RFC 8785 (JCS) canonical serialization, offline receipt replay,
//! counterfactual policy comparison, phase-separated benchmarking, and in-toto Statement v1
//! witness validation.
#![forbid(unsafe_code)]
#![deny(missing_docs, clippy::print_stdout, clippy::print_stderr, clippy::exit)]

mod bench;
mod diff;
mod engine;
mod in_toto;
mod jcs;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Semantic evaluator version identifier emitted inside receipts and evaluation errors.
pub const EVALUATOR_SEMANTICS: &str = "axio.m0.2.eval/1";
/// Receipt schema identifier.
pub const RECEIPT_SCHEMA: &str = "axio.m0.2.receipt/1";
/// Evaluation error schema identifier.
pub const ERROR_SCHEMA: &str = "axio.m0.2.error/1";
/// Expected input schema identifier.
pub const INPUT_SCHEMA: &str = "axio.m0.2.input/1";

/// Embedded standard Rego policy source executed by `regorus::Engine`.
pub const POLICY_SOURCE: &str = include_str!("../policy/axio.rego");
/// Virtual path used when registering the Rego module with `regorus::Engine`.
pub const POLICY_PATH: &str = "policy/axio.rego";

/// Errors returned by the Regorus candidate wrapper.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum EvaluatorError {
    /// Filesystem I/O failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// JSON decode or encode failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// Regorus policy load or evaluation engine error (distinct from undefined or negative results).
    #[error("regorus engine error: {0}")]
    Engine(String),
    /// Rego rule evaluated to undefined (distinct from engine error or negative decision).
    #[error("rego rule evaluated to undefined: {rule}")]
    UndefinedResult {
        /// Rule path that produced an undefined result.
        rule: String,
    },
    /// Input document failed structural validation.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// RFC 8785 canonicalization error (for example, non-finite JSON numbers).
    #[error("jcs canonicalization error: {0}")]
    Jcs(String),
    /// in-toto Statement v1 witness validation failure.
    #[error("in-toto validation error: {0}")]
    InToto(String),
    /// Placeholder error for unimplemented RED stubs.
    #[error("not yet implemented: {0}")]
    NotImplemented(&'static str),
}

/// Exact evaluated subject supplied in `axio.m0.2.input/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectInput {
    /// Opaque subject token.
    pub id: String,
    /// Repository slug.
    pub repository: String,
    /// Pull request identifier.
    pub pull_request: String,
    /// Target branch name.
    pub target: String,
    /// Base commit token.
    pub base: String,
    /// Candidate head token.
    pub head: String,
    /// Integration candidate token.
    pub integration: String,
}

/// Explicit trusted evaluation context supplied in `axio.m0.2.input/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextInput {
    /// Synthetic evaluation tick supplied explicitly (no ambient wall clock).
    pub evaluation_tick: i64,
    /// Inclusive lower bound of the observation freshness window.
    pub window_start_tick: i64,
    /// Inclusive upper bound of the observation freshness window.
    pub window_end_tick: i64,
    /// Trusted producer identities keyed by obligation id.
    pub trusted_producers: BTreeMap<String, Vec<String>>,
    /// Trusted exception grant issuer identities.
    pub trusted_grant_issuers: Vec<String>,
}

/// Directed obligation dependency (`from` requires `to`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyDependency {
    /// Dependent obligation id.
    pub from: String,
    /// Prerequisite obligation id.
    pub to: String,
}

/// Authoritative policy supplied in `axio.m0.2.input/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyInput {
    /// Policy identifier.
    pub id: String,
    /// Policy semantics identifier.
    pub semantics: String,
    /// Required obligation identifiers.
    pub required: Vec<String>,
    /// Declared dependency edges.
    pub dependencies: Vec<PolicyDependency>,
    /// Obligations for which an authorized exception may apply.
    pub exception_allowed: Vec<String>,
}

/// Single observation record supplied in `axio.m0.2.input/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservationInput {
    /// Semantic observation identity.
    pub identity: String,
    /// Obligation targeted by this observation.
    pub obligation: String,
    /// Producer identity.
    pub producer: String,
    /// Repository slug.
    pub repository: String,
    /// Pull request identifier.
    pub pull_request: String,
    /// Target branch name.
    pub target: String,
    /// Base commit token.
    pub base: String,
    /// Observed head token.
    pub head: String,
    /// Observed integration candidate token.
    pub integration: String,
    /// Attempt sequence number.
    pub attempt: i64,
    /// Synthetic observation tick.
    pub tick: i64,
    /// Collection completeness marker.
    pub collection: String,
    /// Producer outcome.
    pub outcome: String,
}

/// Optional exception grant supplied in `axio.m0.2.input/1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantInput {
    /// Issuing principal identity.
    pub issuer: String,
    /// Policy identifier the grant targets.
    pub policy: String,
    /// Subject identifier the grant targets.
    pub subject: String,
    /// Obligation identifier the grant excuses.
    pub obligation: String,
    /// Inclusive first valid tick.
    pub first_tick: i64,
    /// Inclusive last valid tick.
    pub last_tick: i64,
    /// Recorded exception reason.
    pub reason: String,
    /// Recorded remediation obligation.
    pub remediation: String,
}

/// Self-contained, oracle-free semantic input document (`axio.m0.2.input/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateInput {
    /// Input schema identifier (`axio.m0.2.input/1`).
    pub schema: String,
    /// Exact evaluated subject.
    pub subject: SubjectInput,
    /// Explicit evaluation context and trust rules.
    pub context: ContextInput,
    /// Authoritative policy for this evaluation.
    pub policy: PolicyInput,
    /// Observations for this evaluation.
    pub observations: Vec<ObservationInput>,
    /// Optional exception grant.
    pub grant: Option<GrantInput>,
}

/// Obligation decision record inside a canonical receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObligationOutcome {
    /// Sorted ascending supporting observation identities.
    pub evidence: Vec<String>,
    /// Obligation identifier.
    pub id: String,
    /// Machine-readable reason code.
    pub reason: String,
    /// Obligation state (`met`, `failed`, or `unknown`).
    pub state: String,
}

/// Applicable exception grant recorded inside a canonical receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExceptionRecord {
    /// Authenticated grant issuer.
    pub grant_issuer: String,
    /// Excused obligation identifier.
    pub obligation: String,
    /// Original obligation state before the exception (`failed`).
    pub original_state: String,
    /// Recorded exception reason.
    pub reason: String,
    /// Recorded remediation obligation.
    pub remediation: String,
    /// Inclusive validity tick interval `[first_tick, last_tick]`.
    pub validity_interval: [i64; 2],
}

/// Canonical decision receipt (`axio.m0.2.receipt/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionReceipt {
    /// Effective eligibility after any authorized exception.
    pub effective_eligibility: bool,
    /// Semantic evaluator identifier.
    pub evaluator_semantics: String,
    /// Applicable exception record, if any.
    pub exception: Option<ExceptionRecord>,
    /// Required obligation outcomes, sorted ascending by `id`.
    pub obligations: Vec<ObligationOutcome>,
    /// Ordinary eligibility before exceptions.
    pub ordinary_eligibility: bool,
    /// Policy identifier.
    pub policy_id: String,
    /// Result kind discriminator (`receipt`).
    pub result_kind: String,
    /// Schema identifier (`axio.m0.2.receipt/1`).
    pub schema: String,
    /// Subject identifier.
    pub subject_id: String,
}

/// Canonical evaluation error (`axio.m0.2.error/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationErrorRecord {
    /// Error category (`unsupported-semantics`, `invalid-policy`, or `duplicate-identity`).
    pub error_category: String,
    /// Semantic evaluator identifier.
    pub evaluator_semantics: String,
    /// Policy identifier.
    pub policy_id: String,
    /// Machine-readable reason code.
    pub reason: String,
    /// Result kind discriminator (`evaluation_error`).
    pub result_kind: String,
    /// Schema identifier (`axio.m0.2.error/1`).
    pub schema: String,
    /// Subject identifier.
    pub subject_id: String,
}

/// Structured evaluation outcome separating receipts from semantic evaluation errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationOutput {
    /// Normal decision receipt (CLI exits 0).
    Receipt(DecisionReceipt),
    /// Semantic evaluation error (CLI exits 1).
    Error(EvaluationErrorRecord),
}

/// Counterfactual policy comparison result preserving the original receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyDiffReport {
    /// Schema identifier (`axio.m0.2.diff/1`).
    pub schema: String,
    /// Policy identifier of the baseline evaluation.
    pub from_policy_id: String,
    /// Policy identifier of the counterfactual evaluation.
    pub to_policy_id: String,
    /// Preserved original baseline receipt (or error JSON value).
    pub original_receipt: serde_json::Value,
    /// Counterfactual receipt (or error JSON value).
    pub counterfactual_receipt: serde_json::Value,
    /// Obligations added in `to_policy_id` compared to `from_policy_id`, sorted ascending.
    pub added_obligations: Vec<String>,
    /// Obligations removed in `to_policy_id` compared to `from_policy_id`, sorted ascending.
    pub removed_obligations: Vec<String>,
    /// Obligations in the counterfactual policy with missing evidence (`evidence.missing`), sorted ascending.
    pub missing_evidence_obligations: Vec<String>,
    /// Whether ordinary eligibility changed between baseline and counterfactual.
    pub ordinary_eligibility_changed: bool,
    /// Whether effective eligibility changed between baseline and counterfactual.
    pub effective_eligibility_changed: bool,
}

/// Phase-separated warm-loop benchmark measurements in microseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchReport {
    /// Schema identifier (`axio.m0.2.bench/1`).
    pub schema: String,
    /// Number of warm iterations executed per phase.
    pub iterations: u64,
    /// Total microseconds spent loading and compiling `policy/axio.rego` across `iterations`.
    pub policy_load_micros: u128,
    /// Total microseconds spent evaluating the loaded policy across `iterations`.
    pub eval_micros: u128,
    /// Total microseconds spent serializing canonical JCS receipts across `iterations`.
    pub receipt_encode_micros: u128,
    /// Total microseconds spent verifying byte-for-byte replay across `iterations`.
    pub verify_micros: u128,
}

/// Validated summary of an in-toto Statement v1 JSON witness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InTotoWitnessSummary {
    /// Statement `_type` URI (`https://in-toto.io/Statement/v1`).
    pub statement_type: String,
    /// Predicate type URI.
    pub predicate_type: String,
    /// Number of subject entries with valid digest maps.
    pub subject_count: usize,
    /// Number of supporting evidence references embedded in the predicate.
    pub evidence_reference_count: usize,
}

/// Reusable Regorus policy engine with `policy/axio.rego` already loaded.
pub use engine::LoadedPolicyEngine;

/// Serialize a `serde_json::Value` to RFC 8785 (JCS) canonical JSON bytes with no trailing newline.
///
/// # Errors
/// Returns `EvaluatorError::Jcs` if the value contains non-finite numbers or cannot be encoded.
pub fn to_jcs_bytes(value: &serde_json::Value) -> Result<Vec<u8>, EvaluatorError> {
    jcs::to_jcs_bytes(value)
}

/// Serialize an `EvaluationOutput` into RFC 8785 (JCS) canonical JSON bytes with no trailing newline.
///
/// # Errors
/// Returns `EvaluatorError::Json` or `EvaluatorError::Jcs` if serialization fails.
pub fn encode_output_jcs(output: &EvaluationOutput) -> Result<Vec<u8>, EvaluatorError> {
    jcs::encode_output_jcs(output)
}

/// Load `policy/axio.rego` into a constrained `regorus::Engine` instance.
///
/// # Errors
/// Returns `EvaluatorError::Engine` if Regorus fails to parse or load the policy.
pub fn load_policy_engine() -> Result<LoadedPolicyEngine, EvaluatorError> {
    engine::LoadedPolicyEngine::load_embedded()
}

/// Evaluate a `CandidateInput` by loading `policy/axio.rego` and executing it via Regorus.
///
/// # Errors
/// Returns `EvaluatorError` on invalid input schema, Regorus engine error, or undefined rule result.
pub fn evaluate_input(input: &CandidateInput) -> Result<EvaluationOutput, EvaluatorError> {
    let loaded = load_policy_engine()?;
    loaded.evaluate(input)
}

/// Verify offline that re-evaluating `input` reproduces `expected_receipt_bytes` byte-for-byte.
///
/// # Errors
/// Returns `EvaluatorError` if evaluation or canonical encoding fails.
pub fn verify_replay(
    input: &CandidateInput,
    expected_receipt_bytes: &[u8],
) -> Result<bool, EvaluatorError> {
    let output = evaluate_input(input)?;
    let actual_bytes = encode_output_jcs(&output)?;
    Ok(actual_bytes == expected_receipt_bytes)
}

/// Perform a counterfactual policy comparison between `from_input` and `to_input`, preserving the original receipt.
///
/// # Errors
/// Returns `EvaluatorError` if either evaluation or JSON conversion fails.
pub fn diff_policy(
    from_input: &CandidateInput,
    to_input: &CandidateInput,
) -> Result<PolicyDiffReport, EvaluatorError> {
    diff::diff_policy(from_input, to_input)
}

/// Run warm-loop phase-separated benchmarks measuring policy load, evaluation, JCS encoding, and verification.
///
/// # Errors
/// Returns `EvaluatorError` if `iterations` is zero or any benchmarked phase fails.
pub fn run_bench(input: &CandidateInput, iterations: u64) -> Result<BenchReport, EvaluatorError> {
    bench::run_bench(input, iterations)
}

/// Validate an in-toto Statement v1 JSON document for structural conformance and Axio decision binding.
///
/// # Errors
/// Returns `EvaluatorError::InToto` if the JSON does not conform to in-toto Statement v1 or lacks required Axio fields.
pub fn validate_in_toto_witness(raw_json: &[u8]) -> Result<InTotoWitnessSummary, EvaluatorError> {
    in_toto::validate_in_toto_witness(raw_json)
}
