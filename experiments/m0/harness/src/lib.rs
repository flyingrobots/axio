//! Isolated M0.2 comparison harness: input assembly, candidate execution, grading, and diagnostics.
//!
//! This crate owns transport, isolation, grading, and measurement only. It MUST NOT perform
//! semantic acceptance evaluation (applicability, trust, freshness, completeness, supersession,
//! contradiction, obligation satisfaction, policy validation, exceptions, or eligibility).
#![forbid(unsafe_code)]
#![deny(missing_docs, clippy::print_stdout, clippy::print_stderr, clippy::exit)]

mod assemble;
mod grade;
mod runner;

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};
use thiserror::Error;

/// Errors returned by harness assembly, execution, or grading.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum HarnessError {
    /// Filesystem I/O failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// JSON parse or serialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// CSV decode failure.
    #[error("csv error: {0}")]
    Csv(#[from] csv::Error),
    /// Fixture manifest or digest mismatch.
    #[error("manifest error: {0}")]
    Manifest(String),
    /// Invalid fixture reference or table shape.
    #[error("fixture error: {0}")]
    Fixture(String),
}

/// Oracle-free subject identity supplied to every candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectInput {
    /// Opaque subject token (`S`).
    pub id: String,
    /// Repository slug (`example/project`).
    pub repository: String,
    /// Pull request identifier (`7`).
    pub pull_request: String,
    /// Target branch name (`main`).
    pub target: String,
    /// Base commit token (`B2`).
    pub base: String,
    /// Candidate head token (`H2`).
    pub head: String,
    /// Integration candidate token (`I2`).
    pub integration: String,
}

/// Explicit trusted evaluation context supplied to every candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextInput {
    /// Synthetic evaluation tick (`100`).
    pub evaluation_tick: i64,
    /// Inclusive lower bound of the observation freshness window (`80`).
    pub window_start_tick: i64,
    /// Inclusive upper bound of the observation freshness window (`100`).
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
    /// Required prerequisite obligation id.
    pub to: String,
}

/// Authoritative policy supplied to a candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyInput {
    /// Policy identifier (`standard`, `ci-only`, `future`, `cycle`).
    pub id: String,
    /// Policy semantics identifier (`baseline`, `unsupported`).
    pub semantics: String,
    /// Required obligation identifiers.
    pub required: Vec<String>,
    /// Declared dependency edges.
    pub dependencies: Vec<PolicyDependency>,
    /// Obligations for which an authorized exception may apply.
    pub exception_allowed: Vec<String>,
}

/// Single observation record with fixture row keys stripped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservationInput {
    /// Semantic observation identity (collisions preserved verbatim).
    pub identity: String,
    /// Obligation targeted by this observation (`ci` or `review`).
    pub obligation: String,
    /// Producer identity (`runner`, `reviewer`, `guest`).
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
    /// Collection completeness marker (`complete` or `page1of2`).
    pub collection: String,
    /// Producer outcome (`success`, `failure`, `approved`, `changes_requested`).
    pub outcome: String,
}

/// Optional exception grant with fixture lookup key stripped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantInput {
    /// Issuing principal identity (`maintainer` or `guest`).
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

/// Self-contained, oracle-free semantic input document supplied to each candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateInput {
    /// Experimental input schema identifier.
    pub schema: String,
    /// Exact evaluated subject.
    pub subject: SubjectInput,
    /// Explicit evaluation context and trust rules.
    pub context: ContextInput,
    /// Authoritative policy for this evaluation.
    pub policy: PolicyInput,
    /// Ordered observations with fixture row keys removed.
    pub observations: Vec<ObservationInput>,
    /// Optional exception grant with fixture lookup key removed.
    pub grant: Option<GrantInput>,
}

/// Frozen oracle expectation held back by the harness during candidate execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseOracle {
    /// Fixture case identifier (never passed to candidates).
    pub case_id: String,
    /// Expected CI obligation state (`met`, `failed`, `unknown`, or `-` on error).
    pub ci: String,
    /// Expected review obligation state (`met`, `failed`, `unknown`, `na`, or `-` on error).
    pub review: String,
    /// Expected ordinary eligibility (`yes`, `no`, or `-` on error).
    pub ordinary: String,
    /// Expected effective eligibility (`yes`, `no`, or `-` on error).
    pub effective: String,
    /// Expected error category (`-` when a receipt is expected).
    pub error: String,
    /// Fixture rationale (never passed to candidates).
    pub rationale: String,
}

/// One assembled corpus case pairing its oracle-free input with its held-back oracle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssembledCase {
    /// Oracle-free input delivered to candidates.
    pub input: CandidateInput,
    /// Frozen expectation kept inside the harness.
    pub oracle: CaseOracle,
}

/// Raw, un-normalized capture of one isolated candidate execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawCandidateRun {
    /// Process exit code, if terminated normally.
    pub exit_code: Option<i32>,
    /// Exact raw stdout bytes preserved before any parsing or normalization.
    pub raw_stdout: Vec<u8>,
    /// SHA-256 hex digest of `raw_stdout`.
    pub raw_stdout_sha256: String,
    /// Exact raw stderr bytes preserved before any parsing or normalization.
    pub raw_stderr: Vec<u8>,
    /// Observed wall-clock duration in microseconds.
    pub duration_micros: u128,
}

/// Provenance envelope kept strictly outside the canonical decision receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceEnvelope {
    /// Candidate identifier.
    pub candidate_id: String,
    /// SHA-256 hex digest of the canonical decision bytes.
    pub decision_digest: String,
    /// Measured wall-clock duration in microseconds.
    pub duration_micros: u128,
    /// Exit code reported by the candidate process.
    pub exit_code: Option<i32>,
}

/// Semantic grading result for one candidate on one case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseGrade {
    /// Fixture case identifier.
    pub case_id: String,
    /// Whether the candidate's semantic outcome matched the frozen oracle.
    pub semantic_match: bool,
    /// Whether the candidate produced a false-positive eligibility determination.
    pub false_positive: bool,
    /// Human-readable mismatch descriptions, empty when `semantic_match` is true.
    pub mismatches: Vec<String>,
    /// Whether two repeated isolated runs produced byte-identical raw stdout.
    pub repeatable_bytes: bool,
    /// Provenance envelope for run 1 (kept outside the decision digest).
    pub provenance: ProvenanceEnvelope,
}

/// Cross-implementation canonical byte comparison for one case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossImplComparison {
    /// Fixture case identifier.
    pub case_id: String,
    /// Number of candidates that finished and were compared.
    pub compared_count: usize,
    /// Expected candidates missing from this comparison (e.g., timed out or omitted).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_candidates: Vec<String>,
    /// Whether at least two participating candidates finished and all agreed semantically.
    pub semantic_agreement: bool,
    /// Whether at least two participating candidates finished and produced byte-identical raw stdout.
    pub byte_identical: bool,
    /// Per-candidate raw stdout SHA-256 digests.
    pub digests_by_candidate: BTreeMap<String, String>,
}

/// One unscored metamorphic or boundary diagnostic case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticCase {
    /// Stable diagnostic identifier matching `experiments/m0/manifest.json`.
    pub id: String,
    /// Oracle-free input for the diagnostic scenario.
    pub input: CandidateInput,
    /// Optional second input for relational checks (renaming, permutation).
    pub comparison_input: Option<CandidateInput>,
    /// Description of the expected property.
    pub expected_property: String,
}

/// Separate unscored provider-refusal demonstration derived from `docs/m0/provider.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderBoundaryDemo {
    /// Scenario name (`prior-head-refusal`).
    pub scenario: String,
    /// Eligibility established independently for the current head.
    pub eligibility_established: bool,
    /// Independent merge authorization status.
    pub authorization_granted: bool,
    /// Execution outcome reported by the provider.
    pub execution_outcome: String,
    /// Provider refusal reason.
    pub execution_reason: String,
    /// Whether the pull request merged (`false`).
    pub merged: bool,
    /// Explicitly excluded from scored candidate comparisons (`"excluded"`).
    pub scoring_disposition: String,
}

/// Illustrative experimental external-consumer projection for Baton and SLAPS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsumerProjection {
    /// Evaluation lifecycle state (`completed` or `failed`).
    pub evaluation: String,
    /// Ordinary eligibility before exceptions.
    pub ordinary_eligibility: bool,
    /// Effective eligibility after any authorized exception.
    pub effective_eligibility: bool,
    /// Obligation-level outcomes for orchestrator reaction planning.
    pub obligations: Vec<serde_json::Value>,
    /// Always `false`: Axio eligibility never grants execution authority.
    pub authorizes_merge: bool,
}

/// Verify all five `docs/m0/` fixture digests against `experiments/m0/manifest.json`.
///
/// # Errors
/// Returns `HarnessError` if the manifest or any fixture is missing or mismatches its SHA-256.
pub fn verify_manifest(repo_root: &Path) -> Result<BTreeMap<String, String>, HarnessError> {
    assemble::verify_manifest(repo_root)
}

/// Assemble all 18 oracle-free candidate inputs and held-back oracles from `docs/m0/`.
///
/// # Errors
/// Returns `HarnessError` if fixture verification or CSV decoding fails.
pub fn assemble_corpus(repo_root: &Path) -> Result<Vec<AssembledCase>, HarnessError> {
    assemble::assemble_corpus(repo_root)
}

/// Build the nine unscored metamorphic and boundary diagnostic cases from the assembled corpus.
///
/// # Errors
/// Returns `HarnessError` if required base cases are missing.
pub fn build_diagnostics(corpus: &[AssembledCase]) -> Result<Vec<DiagnosticCase>, HarnessError> {
    assemble::build_diagnostics(corpus)
}

/// Run a candidate command in an isolated temporary directory with only `input.json` present.
///
/// # Errors
/// Returns `HarnessError` if the isolated directory cannot be prepared or the process cannot spawn.
pub fn run_candidate_isolated(
    program: &str,
    args: &[String],
    input: &CandidateInput,
) -> Result<RawCandidateRun, HarnessError> {
    runner::run_candidate_isolated(program, args, input)
}

/// Grade two repeated raw candidate runs against a held-back oracle without normalizing raw bytes.
pub fn grade_case(
    candidate_id: &str,
    oracle: &CaseOracle,
    run1: &RawCandidateRun,
    run2: &RawCandidateRun,
) -> CaseGrade {
    grade::grade_case(candidate_id, oracle, run1, run2)
}

/// Compare raw outputs across multiple candidates for semantic and byte-level equivalence.
pub fn compare_cross_implementation(
    case_id: &str,
    runs: &BTreeMap<String, (bool, RawCandidateRun)>,
) -> CrossImplComparison {
    grade::compare_cross_implementation(case_id, runs, &[])
}

/// Compare raw outputs across multiple candidates while tracking expected missing candidates.
pub fn compare_cross_implementation_with_expected(
    case_id: &str,
    runs: &BTreeMap<String, (bool, RawCandidateRun)>,
    expected_candidates: &[String],
) -> CrossImplComparison {
    grade::compare_cross_implementation(case_id, runs, expected_candidates)
}

/// Load and project the separate unscored `docs/m0/provider.json` boundary demonstration.
///
/// # Errors
/// Returns `HarnessError` if `provider.json` cannot be read or decoded.
pub fn load_provider_boundary_demo(repo_root: &Path) -> Result<ProviderBoundaryDemo, HarnessError> {
    assemble::load_provider_boundary_demo(repo_root)
}

/// Project a raw candidate receipt JSON into an illustrative Baton/SLAPS consumer view.
///
/// # Errors
/// Returns `HarnessError` if the raw bytes are not valid UTF-8 JSON.
pub fn project_consumer_view(raw_stdout: &[u8]) -> Result<ConsumerProjection, HarnessError> {
    grade::project_consumer_view(raw_stdout)
}
