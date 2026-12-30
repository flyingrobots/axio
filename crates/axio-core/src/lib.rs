//! Pure, effect-free v1 merge acceptance evaluation core for Axio.
//!
//! This crate implements the normative v1 contract defined in `contracts/v1/`
//! with zero filesystem, network, environment, or wall-clock dependencies:
//!
//! - strict wire decoding and pre-allocation resource limits (`parse_and_validate_input`,
//!   `parse_wire_merge_input`, `parse_and_validate_release_input`, `parse_wire_release_input`;
//!   untrusted UTF-8 JSON bytes must enter through these decoders so wire-only lexical hazards
//!   such as duplicate keys and float tokens are rejected before typed evaluation),
//! - bounded data-driven obligation registry (`ObligationRegistry`),
//! - deterministic v1 merge and release acceptance evaluation (`evaluate`, `evaluate_release`,
//!   which enforce all typed structural, temporal, safe-integer, and resource-limit invariants),
//! - RFC 8785 (JCS) canonical JSON serialization (`encode_canonical_jcs`),
//! - offline deterministic receipt verification (`verify_receipt`),
//! - structured receipt explanation (`explain_receipt`),
//! - single-bundle and batch counterfactual policy comparison (`diff_policy`, `diff_policy_batch`),
//! - and in-toto Statement v1 decision envelope construction (`build_in_toto_decision_statement`).

#![forbid(unsafe_code)]
#![deny(missing_docs, clippy::print_stdout, clippy::print_stderr, clippy::exit)]

pub mod causal;
pub mod contract;
pub mod diff;
pub mod eval;
pub mod explain;
pub mod in_toto;
pub mod jcs;
pub mod parse;
pub mod registry;
pub mod release;
pub mod verify;

pub use contract::{
    AppliedException, BatchPolicyDiffReport, CollectionState, DecisionPayload, DigestSet,
    EvaluationContext, EvaluationError, EvaluationOutcome, EvidenceReference, ExceptionGrant,
    InTotoDecisionStatement, InTotoEvaluationContext, MergeDecisionPredicate, MergeInput,
    MergeReceipt, ObligationExplanation, ObligationOutcome, ObligationSpec, ObligationState,
    Observation, OptionalField, Policy, PolicyDiffReport, ReceiptExplanation, ResourceDescriptor,
    Subject, ValidityInterval, VerificationReport,
};
pub use diff::{DiffPolicyError, diff_policy, diff_policy_batch, diff_policy_inputs};
pub use eval::{compute_merge_evaluation_input_digest, evaluate};
pub use explain::explain_receipt;
pub use in_toto::build_in_toto_decision_statement;
pub use jcs::{
    JCS_MAX_SAFE_INT, JCS_MIN_SAFE_INT, JcsError, cmp_utf16, encode_canonical_jcs,
    encode_value_jcs, sha256_hex,
};
pub use parse::{
    InputError, parse_and_validate_input, parse_and_validate_policy, parse_strict_json_value,
    parse_wire_merge_input, validate_merge_input_structure,
};
pub use registry::{ObligationRegistry, OutcomePolarity, RegistryError};
pub use release::{
    ArtifactMismatch, IN_TOTO_RELEASE_PREDICATE_TYPE, InTotoReleaseStatement, MAX_ARTIFACTS,
    ObservedPublication, ObservedPublicationStatus, PublicationAuthorization,
    PublicationReconciliation, RELEASE_AUTHORIZATION_SCHEMA, RELEASE_ERROR_SCHEMA,
    RELEASE_EVALUATION_INPUT_DOMAIN, RELEASE_EVALUATOR_SEMANTICS, RELEASE_INPUT_SCHEMA,
    RELEASE_PROFILE, RELEASE_PUBLICATION_SCHEMA, RELEASE_RECEIPT_SCHEMA,
    RELEASE_RECONCILIATION_SCHEMA, ReleaseArtifact, ReleaseEvaluationOutcome, ReleaseInput,
    ReleaseObservation, ReleaseReceipt, ReleaseReceiptPredicate, ReleaseSubject,
    ReleaseVerificationError, ReleaseVerificationReport, build_in_toto_release_statement,
    builtin_release_obligation_specs, compute_artifact_manifest_digest,
    compute_release_evaluation_input_digest, evaluate_release, is_valid_sha256_hex,
    parse_and_validate_release_input, parse_observed_publication, parse_publication_authorization,
    parse_release_receipt, parse_wire_release_input, reconcile_publication, validate_artifact_name,
    validate_release_input_structure, verify_release_bytes, verify_release_digests,
};
pub use verify::{VerificationError, verify_receipt};

/// Normative v1 merge input schema identifier.
pub const INPUT_SCHEMA: &str = "axio.merge.input/1";
/// Normative v1 merge receipt schema identifier.
pub const RECEIPT_SCHEMA: &str = "axio.merge.receipt/1";
/// Normative v1 evaluation error schema identifier.
pub const ERROR_SCHEMA: &str = "axio.merge.error/1";
/// Normative v1 merge profile identifier.
pub const MERGE_PROFILE: &str = "merge/1";
/// Normative v1 evaluator semantics identifier.
pub const EVALUATOR_SEMANTICS: &str = "axio.merge.eval/1";
/// Normative domain separator for canonical merge evaluation-input digests.
pub const MERGE_EVALUATION_INPUT_DOMAIN: &str = "axio.merge.evaluation_input/1";
/// Domain separator for merge decision receipts.
pub const RESULT_KIND_RECEIPT: &str = "receipt";
/// Domain separator for structured evaluation errors.
pub const RESULT_KIND_ERROR: &str = "evaluation_error";
/// Normative in-toto Statement v1 type URI.
pub const IN_TOTO_STATEMENT_TYPE: &str = "https://in-toto.io/Statement/v1";
/// Normative Axio v1 merge decision predicate type URI.
pub const IN_TOTO_PREDICATE_TYPE: &str =
    "https://axio.flyingrobots.dev/predicates/merge-decision/v1";

/// Maximum raw UTF-8 byte length accepted for any input payload (`16 MiB`).
pub const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;
/// Maximum required obligations or `obligation_specs` entries in a policy.
pub const MAX_OBLIGATIONS: usize = 64;
/// Maximum trusted producer entries per obligation or distinct obligation keys in `trusted_producers`.
pub const MAX_TRUSTED_PRODUCERS: usize = 64;
/// Maximum authorized exception grant issuers in `trusted_grant_issuers`.
pub const MAX_TRUSTED_GRANT_ISSUERS: usize = 64;
/// Maximum observation entries in a merge input bundle.
pub const MAX_OBSERVATIONS: usize = 4096;
/// Maximum acyclic dependency depth across obligations.
pub const MAX_DEPENDENCY_DEPTH: usize = 32;
