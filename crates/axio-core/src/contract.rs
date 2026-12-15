//! Normative v1 wire contract types for Axio merge eligibility evaluation.
//!
//! This module owns the JSON-serializable input, receipt, error, verification,
//! explanation, policy-diff, and in-toto Statement v1 envelope structures matching
//! `contracts/v1/*.schema.json`.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

/// Three-state JSON optional field distinguishing omission, explicit `null`, and a present value.
///
/// Used for wire fields whose normative JSON Schema permits both omission and explicit `null`
/// (such as [`Observation::occurrence_tick`]), ensuring RFC 8785 (JCS) canonicalization never
/// collapses explicit `null` into an absent key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum OptionalField<T> {
    /// Field was omitted from the JSON object.
    #[default]
    Absent,
    /// Field was explicitly present with JSON `null`.
    Null,
    /// Field was explicitly present with a non-null value.
    Value(T),
}

impl<T> OptionalField<T> {
    /// Return `true` when the field was omitted from the JSON object.
    pub const fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }

    /// Return the inner value when present and non-null.
    pub const fn as_value(&self) -> Option<&T> {
        match self {
            Self::Value(value) => Some(value),
            Self::Absent | Self::Null => None,
        }
    }
}

impl<T: Serialize> Serialize for OptionalField<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Absent | Self::Null => serializer.serialize_none(),
            Self::Value(value) => value.serialize(serializer),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for OptionalField<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        match Option::<T>::deserialize(deserializer)? {
            None => Ok(Self::Null),
            Some(value) => Ok(Self::Value(value)),
        }
    }
}

/// Deserialize an optional-but-non-nullable JSON field: when the key is omitted,
/// `#[serde(default)]` yields `None`; when the key is present, explicit `null` is rejected.
pub(crate) fn deserialize_present_non_null<'de, D, T>(
    deserializer: D,
) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Exact merge subject evaluated for eligibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subject {
    /// Opaque subject identifier.
    pub id: String,
    /// Repository slug (for example, `owner/repo`).
    pub repository: String,
    /// Pull request number (`>= 1`, within IEEE-754 safe integer bounds).
    pub pull_request: i64,
    /// Target branch or ref name.
    pub target: String,
    /// Base commit identifier.
    pub base: String,
    /// Candidate head commit identifier.
    pub head: String,
    /// Integration candidate commit identifier.
    pub integration: String,
}

/// Explicit injected trust and freshness evaluation context.
///
/// Enforces explicit as-of evaluation semantics:
/// `window_start_tick <= window_end_tick <= evaluation_tick`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluationContext {
    /// Logical as-of evaluation tick (`>= window_end_tick`) and exception validity clock.
    pub evaluation_tick: i64,
    /// Inclusive lower bound of the observation freshness window.
    pub window_start_tick: i64,
    /// Inclusive upper bound of the observation freshness window (`<= evaluation_tick`).
    pub window_end_tick: i64,
    /// Permitted observation producers scoped by obligation identifier.
    pub trusted_producers: BTreeMap<String, Vec<String>>,
    /// Permitted exception grant issuers (capped at `64` entries).
    pub trusted_grant_issuers: Vec<String>,
}

/// Data-driven positive and adverse outcome specification for an obligation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationSpec {
    /// Outcomes that establish the obligation as `met`.
    pub positive_outcomes: Vec<String>,
    /// Outcomes that establish the obligation as `failed`.
    pub adverse_outcomes: Vec<String>,
}

/// Merge acceptance policy definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// Policy identifier.
    pub id: String,
    /// Semantic version identifier (must match supported v1 semantics).
    pub semantics: String,
    /// Required obligation identifiers.
    pub required: Vec<String>,
    /// Directed dependency adjacency lists (`obligation -> prerequisites`).
    pub dependencies: BTreeMap<String, Vec<String>>,
    /// Whether authorized exception grants may adjust effective eligibility.
    pub exception_allowed: bool,
    /// Obligation identifiers that can never be waived by an exception grant.
    pub nonwaivable: Vec<String>,
    /// Optional policy-declared data-driven obligation outcome specifications.
    #[serde(
        default,
        deserialize_with = "deserialize_present_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub obligation_specs: Option<BTreeMap<String, ObligationSpec>>,
}

/// Completeness state of an observation collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CollectionState {
    /// All pages and items for the observation source were collected.
    Complete,
    /// Collection was partial or truncated.
    Incomplete,
}

/// Single observation recorded against a merge subject and obligation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    /// Unique observation identity.
    pub identity: String,
    /// Target obligation identifier.
    pub obligation: String,
    /// Observation producer identifier.
    pub producer: String,
    /// Observed repository slug.
    pub repository: String,
    /// Observed pull request number.
    pub pull_request: i64,
    /// Observed target branch or ref name.
    pub target: String,
    /// Observed base commit identifier.
    pub base: String,
    /// Observed head commit identifier.
    pub head: String,
    /// Observed integration candidate commit identifier.
    pub integration: String,
    /// Non-negative attempt number for supersession ordering.
    pub attempt: i64,
    /// Observation tick checked against `[window_start_tick, window_end_tick]`.
    pub tick: i64,
    /// Optional occurrence tick preserving absent vs explicit `null` vs integer value.
    #[serde(default, skip_serializing_if = "OptionalField::is_absent")]
    pub occurrence_tick: OptionalField<i64>,
    /// Completeness state of the observation collection.
    pub collection: CollectionState,
    /// Recorded outcome string interpreted by the obligation registry.
    pub outcome: String,
}

/// Time-bounded exception grant for a single obligation on a specific subject and policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExceptionGrant {
    /// Principal issuing the grant.
    pub issuer: String,
    /// Policy identifier the grant applies to.
    pub policy: String,
    /// Subject identifier the grant applies to.
    pub subject: String,
    /// Obligation identifier the grant targets.
    pub obligation: String,
    /// Inclusive first valid tick.
    pub first_tick: i64,
    /// Inclusive last valid tick.
    pub last_tick: i64,
    /// Human-readable justification for the exception.
    pub reason: String,
    /// Required follow-up remediation.
    pub remediation: String,
}

/// Complete self-contained v1 merge evaluation input bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MergeInput {
    /// Normative schema identifier (`axio.merge.input/1`).
    pub schema: String,
    /// Exact merge subject.
    pub subject: Subject,
    /// Injected trust and freshness context.
    pub context: EvaluationContext,
    /// Merge acceptance policy.
    pub policy: Policy,
    /// Collected observations.
    pub observations: Vec<Observation>,
    /// Optional exception grant.
    pub grant: Option<ExceptionGrant>,
}

/// Four-valued obligation evaluation state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObligationState {
    /// Obligation satisfied by complete, fresh, trusted positive evidence.
    Met,
    /// Obligation failed due to complete, fresh, trusted adverse evidence.
    Failed,
    /// Obligation unestablished due to missing, stale, untrusted, incomplete, or contradictory evidence.
    Unknown,
    /// Obligation not applicable under the evaluated policy.
    Na,
}

impl ObligationState {
    /// Return the canonical lowercase wire representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Met => "met",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
            Self::Na => "na",
        }
    }
}

/// Per-obligation evaluation outcome in a [`MergeReceipt`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationOutcome {
    /// Obligation identifier.
    pub id: String,
    /// Four-valued obligation state.
    pub state: ObligationState,
    /// Stable machine-readable reason code.
    pub reason: String,
    /// Sorted unique supporting observation identities.
    pub evidence: Vec<String>,
}

/// Inclusive tick interval during which an applied exception is valid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidityInterval {
    /// Inclusive first valid tick.
    pub first_tick: i64,
    /// Inclusive last valid tick.
    pub last_tick: i64,
}

/// Recorded exception applied on top of an unmodified adverse obligation state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppliedException {
    /// Authorized issuer who granted the exception.
    pub grant_issuer: String,
    /// Waived obligation identifier.
    pub obligation: String,
    /// Preserved original adverse state of the obligation.
    pub original_state: ObligationState,
    /// Justification from the grant.
    pub reason: String,
    /// Required follow-up remediation from the grant.
    pub remediation: String,
    /// Inclusive validity tick interval.
    pub validity_interval: ValidityInterval,
}

/// Normative v1 canonical merge eligibility decision receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MergeReceipt {
    /// Schema identifier (`axio.merge.receipt/1`).
    pub schema: String,
    /// Profile identifier (`merge/1`).
    pub profile: String,
    /// Evaluator semantics identifier (`axio.merge.eval/1`).
    pub evaluator_semantics: String,
    /// Domain separator (`receipt`).
    pub result_kind: String,
    /// Evaluated subject identifier.
    pub subject_id: String,
    /// Evaluated policy identifier.
    pub policy_id: String,
    /// Lowercase SHA-256 hex digest of the canonical policy.
    pub policy_digest: String,
    /// Lowercase SHA-256 hex digest of the canonical evidence manifest.
    pub evidence_manifest_digest: String,
    /// Lowercase SHA-256 hex digest of the domain-separated canonical evaluation input.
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

/// Normative v1 structured evaluation error, strictly distinct from a negative receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluationError {
    /// Schema identifier (`axio.merge.error/1`).
    pub schema: String,
    /// Evaluator semantics identifier (`axio.merge.eval/1`).
    pub evaluator_semantics: String,
    /// Domain separator (`evaluation_error`).
    pub result_kind: String,
    /// Subject identifier from the input, or `None` if decoding failed before subject extraction.
    pub subject_id: Option<String>,
    /// Policy identifier from the input, or `None` if decoding failed before policy extraction.
    pub policy_id: Option<String>,
    /// Stable error category.
    pub error_category: String,
    /// Stable machine-readable reason code.
    pub reason: String,
}

/// Discriminated output of [`crate::evaluate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EvaluationOutcome {
    /// Valid positive or negative merge decision receipt.
    Receipt(MergeReceipt),
    /// Structured evaluation error when no valid receipt can be produced.
    Error(EvaluationError),
}

/// Result of offline deterministic receipt verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationReport {
    /// Whether canonical replay reproduced `receipt_bytes` byte-for-byte.
    pub verified: bool,
    /// SHA-256 hex digest of the supplied receipt bytes.
    pub expected_digest: String,
    /// SHA-256 hex digest of the re-computed canonical receipt bytes.
    pub actual_digest: String,
    /// Byte length of the supplied receipt.
    pub expected_byte_len: usize,
    /// Byte length of the re-computed canonical receipt.
    pub actual_byte_len: usize,
    /// Diagnostic reason when `verified` is `false`.
    pub mismatch_reason: Option<String>,
}

/// Structured explanation for a single obligation outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObligationExplanation {
    /// Obligation identifier.
    pub id: String,
    /// Four-valued obligation state.
    pub state: ObligationState,
    /// Machine-readable reason code.
    pub reason: String,
    /// Referenced observation identities.
    pub evidence: Vec<String>,
    /// Whether an applied exception waived this obligation.
    pub waived_by_exception: bool,
    /// Concise human-readable explanation sentence.
    pub summary: String,
}

/// Structured human and machine explanation of a [`MergeReceipt`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptExplanation {
    /// Evaluated subject identifier.
    pub subject_id: String,
    /// Evaluated policy identifier.
    pub policy_id: String,
    /// Ordinary eligibility without exceptions.
    pub ordinary_eligibility: bool,
    /// Effective eligibility including any applied exception.
    pub effective_eligibility: bool,
    /// Top-level human-readable summary.
    pub summary: String,
    /// Per-obligation structured explanations.
    pub obligations: Vec<ObligationExplanation>,
    /// Applied exception details when present.
    pub applied_exception: Option<AppliedException>,
}

/// Single-bundle counterfactual policy comparison report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyDiffReport {
    /// Original policy identifier.
    pub from_policy_id: String,
    /// Proposed counterfactual policy identifier.
    pub to_policy_id: String,
    /// Canonical SHA-256 digest of the original outcome.
    pub from_digest: String,
    /// Canonical SHA-256 digest of the counterfactual outcome.
    pub to_digest: String,
    /// Preserved original evaluation outcome.
    pub from_outcome: EvaluationOutcome,
    /// Counterfactual evaluation outcome under the proposed policy.
    pub to_outcome: EvaluationOutcome,
    /// Obligation identifiers added by the proposed policy.
    pub added_obligations: Vec<String>,
    /// Obligation identifiers removed by the proposed policy.
    pub removed_obligations: Vec<String>,
    /// Obligations in the proposed policy lacking historical evidence (unestablished, not proven defect).
    pub unestablished_obligations: Vec<String>,
    /// Whether ordinary eligibility changed between original and proposed policy.
    pub ordinary_eligibility_changed: bool,
    /// Whether effective eligibility changed between original and proposed policy.
    pub effective_eligibility_changed: bool,
}

/// Aggregated batch counterfactual policy comparison report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchPolicyDiffReport {
    /// Proposed counterfactual policy identifier.
    pub to_policy_id: String,
    /// Total bundles compared.
    pub total_bundles: usize,
    /// Count of bundles whose ordinary eligibility changed.
    pub ordinary_changed_count: usize,
    /// Count of bundles whose effective eligibility changed.
    pub effective_changed_count: usize,
    /// Count of bundles where the counterfactual evaluation returned an error.
    pub counterfactual_error_count: usize,
    /// Per-bundle comparison reports in input order.
    pub reports: Vec<PolicyDiffReport>,
}

/// Lowercase SHA-256 digest set used in in-toto Statement v1 envelopes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DigestSet {
    /// Lowercase 64-character hexadecimal SHA-256 digest.
    pub sha256: String,
}

/// in-toto Statement v1 resource descriptor identifying the evaluated merge subject.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceDescriptor {
    /// Canonical subject resource name.
    pub name: String,
    /// Canonical digest set of the subject.
    pub digest: DigestSet,
}

/// Evidence reference included in the in-toto decision predicate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceReference {
    /// Observation identity.
    pub identity: String,
    /// Obligation identifier.
    pub obligation: String,
    /// Producer identifier.
    pub producer: String,
    /// Canonical SHA-256 digest of the observation.
    pub digest: DigestSet,
}

/// Evaluation context summary embedded in the in-toto decision predicate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InTotoEvaluationContext {
    /// Logical evaluation tick.
    pub evaluation_tick: i64,
    /// Inclusive lower bound of the freshness window.
    pub window_start_tick: i64,
    /// Inclusive upper bound of the freshness window.
    pub window_end_tick: i64,
}

/// Decision payload inside an in-toto merge decision predicate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionPayload {
    /// Canonical SHA-256 digest of `receipt`.
    pub decision_digest: DigestSet,
    /// Embedded Axio v1 merge receipt.
    pub receipt: MergeReceipt,
}

/// Axio merge decision predicate for an in-toto Statement v1 envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MergeDecisionPredicate {
    /// Decision receipt and its canonical digest.
    pub decision: DecisionPayload,
    /// Optional references to observations considered.
    #[serde(
        default,
        deserialize_with = "deserialize_present_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub evidence_references: Option<Vec<EvidenceReference>>,
    /// Optional tick window context.
    #[serde(
        default,
        deserialize_with = "deserialize_present_non_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub evaluation_context: Option<InTotoEvaluationContext>,
}

/// Normative in-toto Statement v1 outer envelope carrying an Axio v1 merge receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InTotoDecisionStatement {
    /// in-toto Statement type URI (`https://in-toto.io/Statement/v1`).
    #[serde(rename = "_type")]
    pub statement_type: String,
    /// Evaluated subject resource descriptors.
    pub subject: Vec<ResourceDescriptor>,
    /// Axio merge decision predicate type URI.
    #[serde(rename = "predicateType")]
    pub predicate_type: String,
    /// Decision predicate payload.
    pub predicate: MergeDecisionPredicate,
}
