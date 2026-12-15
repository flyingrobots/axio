//! Strict v1 input parsing and pre-allocation resource limit validation.
//!
//! This module owns raw-byte size caps, duplicate JSON key rejection, safe-integer
//! validation, schema-version gating, and structural limit checks.
#![deny(clippy::arithmetic_side_effects)]

use crate::{
    ERROR_SCHEMA, EVALUATOR_SEMANTICS, INPUT_SCHEMA, MAX_DEPENDENCY_DEPTH, MAX_INPUT_BYTES,
    MAX_OBLIGATIONS, MAX_OBSERVATIONS, MAX_TRUSTED_GRANT_ISSUERS, MAX_TRUSTED_PRODUCERS,
    RESULT_KIND_ERROR,
    contract::{
        EvaluationContext, EvaluationError, ExceptionGrant, MergeInput, ObligationSpec,
        OptionalField, Policy,
    },
    jcs::{JCS_MAX_SAFE_INT, JCS_MIN_SAFE_INT},
};
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};
use thiserror::Error;

/// Errors returned when parsing or validating a raw v1 merge input payload.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum InputError {
    /// Input payload exceeds [`crate::MAX_INPUT_BYTES`].
    #[error("input length {actual} bytes exceeds maximum {limit} bytes")]
    InputTooLarge {
        /// Actual byte length.
        actual: usize,
        /// Configured maximum byte length.
        limit: usize,
    },
    /// Input payload is not valid UTF-8.
    #[error("input payload is not valid UTF-8")]
    InvalidUtf8,
    /// Input payload contains invalid JSON syntax.
    #[error("invalid JSON syntax: {message}")]
    JsonSyntax {
        /// Syntax error detail.
        message: String,
    },
    /// Input payload contains a duplicate JSON object key.
    #[error("duplicate JSON object key: {key}")]
    DuplicateKey {
        /// Repeated key name.
        key: String,
    },
    /// Input declares an unsupported schema identifier.
    #[error("unsupported input schema {found:?}, expected {expected:?}")]
    UnsupportedSchema {
        /// Schema string found in payload.
        found: String,
        /// Expected normative schema string.
        expected: &'static str,
    },
    /// Integer falls outside IEEE-754 exact safe integer bounds.
    #[error("integer outside IEEE-754 safe bounds: {value}")]
    UnsafeInteger {
        /// String representation of the offending integer.
        value: String,
    },
    /// Floating-point number is forbidden in v1 inputs.
    #[error("floating-point number is forbidden in v1 input")]
    NonIntegerFloat,
    /// Input exceeds a structural resource limit.
    #[error("resource limit exceeded for {resource}: {actual} > {limit}")]
    ResourceLimitExceeded {
        /// Resource name (`obligations`, `observations`, or `dependency_depth`).
        resource: &'static str,
        /// Observed count or depth.
        actual: usize,
        /// Configured maximum limit.
        limit: usize,
    },
    /// Evaluation context violates as-of temporal ordering (`window_start_tick <= window_end_tick <= evaluation_tick`).
    #[error("invalid evaluation context: {message}")]
    InvalidContext {
        /// Diagnostic detail.
        message: String,
    },
    /// Structural validation failure (missing field, unknown field, empty string, duplicate item).
    #[error("input validation failed: {message}")]
    Validation {
        /// Validation failure detail.
        message: String,
    },
}

impl InputError {
    /// Project an [`InputError`] into a normative v1 [`EvaluationError`] with
    /// `subject_id: None` and `policy_id: None` (appropriate for pre-deserialization
    /// wire errors where typed subject and policy identifiers are not yet trusted).
    ///
    /// Resource-limit violations map to their normative domain-specific `reason` codes
    /// (`policy.dependency_depth_exceeded`, `policy.obligations_limit_exceeded`,
    /// `evidence.observations_limit_exceeded`, or `input.resource_limit_exceeded`).
    pub fn to_evaluation_error(&self) -> EvaluationError {
        let (error_category, reason) = match self {
            Self::InputTooLarge { .. } => ("resource-limit-exceeded", "input.too_large"),
            Self::InvalidUtf8 => ("invalid-input", "input.invalid_utf8"),
            Self::JsonSyntax { .. } => ("invalid-input", "input.invalid_json"),
            Self::DuplicateKey { .. } => ("invalid-input", "input.duplicate_key"),
            Self::UnsupportedSchema { .. } => ("unsupported-schema", "input.unsupported_schema"),
            Self::UnsafeInteger { .. } => ("invalid-input", "input.unsafe_integer"),
            Self::NonIntegerFloat => ("invalid-input", "input.non_integer_float"),
            Self::ResourceLimitExceeded { resource, .. } => match *resource {
                "dependency_depth" => (
                    "resource-limit-exceeded",
                    "policy.dependency_depth_exceeded",
                ),
                "obligations" => (
                    "resource-limit-exceeded",
                    "policy.obligations_limit_exceeded",
                ),
                "observations" => (
                    "resource-limit-exceeded",
                    "evidence.observations_limit_exceeded",
                ),
                _ => ("resource-limit-exceeded", "input.resource_limit_exceeded"),
            },
            Self::InvalidContext { .. } => ("invalid-context", "context.invalid_window"),
            Self::Validation { .. } => ("invalid-input", "input.validation_failed"),
        };
        EvaluationError {
            schema: ERROR_SCHEMA.to_owned(),
            evaluator_semantics: EVALUATOR_SEMANTICS.to_owned(),
            result_kind: RESULT_KIND_ERROR.to_owned(),
            subject_id: None,
            policy_id: None,
            error_category: error_category.to_owned(),
            reason: reason.to_owned(),
        }
    }
}

enum StrictParseFault {
    DuplicateKey(String),
    UnsafeInteger(String),
    NonIntegerFloat,
    ResourceLimitExceeded {
        resource: &'static str,
        actual: usize,
        limit: usize,
    },
}

struct StrictJsonSeed<'a> {
    fault: &'a mut Option<StrictParseFault>,
}

impl<'de> DeserializeSeed<'de> for StrictJsonSeed<'_> {
    type Value = Value;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        deserializer.deserialize_any(StrictJsonVisitor { fault: self.fault })
    }
}

struct StrictJsonVisitor<'a> {
    fault: &'a mut Option<StrictParseFault>,
}

impl<'de> Visitor<'de> for StrictJsonVisitor<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("strict RFC 8785-compatible JSON value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        if !(JCS_MIN_SAFE_INT..=JCS_MAX_SAFE_INT).contains(&value) {
            *self.fault = Some(StrictParseFault::UnsafeInteger(value.to_string()));
            return Err(E::custom("unsafe integer"));
        }
        Ok(Value::Number(Number::from(value)))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        let Ok(signed) = i64::try_from(value) else {
            *self.fault = Some(StrictParseFault::UnsafeInteger(value.to_string()));
            return Err(E::custom("unsafe integer"));
        };
        if signed > JCS_MAX_SAFE_INT {
            *self.fault = Some(StrictParseFault::UnsafeInteger(value.to_string()));
            return Err(E::custom("unsafe integer"));
        }
        Ok(Value::Number(Number::from(signed)))
    }

    fn visit_f64<E>(self, _value: f64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        *self.fault = Some(StrictParseFault::NonIntegerFloat);
        Err(E::custom("floating-point number forbidden"))
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E> {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
        Ok(Value::String(value))
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(Value::Null)
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(Value::Null)
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element_seed(StrictJsonSeed { fault: self.fault })? {
            if items.len() >= MAX_OBSERVATIONS {
                let actual = items.len().saturating_add(1);
                *self.fault = Some(StrictParseFault::ResourceLimitExceeded {
                    resource: "observations",
                    actual,
                    limit: MAX_OBSERVATIONS,
                });
                return Err(de::Error::custom("array length exceeds MAX_OBSERVATIONS"));
            }
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if object.is_empty() && key == RESERVED_SERDE_NUM_KEY {
                let raw_num: String = map.next_value()?;
                if raw_num.contains(['.', 'e', 'E']) {
                    *self.fault = Some(StrictParseFault::NonIntegerFloat);
                    return Err(de::Error::custom("floating-point number forbidden"));
                }
                let Ok(signed) = raw_num.parse::<i64>() else {
                    *self.fault = Some(StrictParseFault::UnsafeInteger(raw_num));
                    return Err(de::Error::custom("unsafe integer"));
                };
                if !(JCS_MIN_SAFE_INT..=JCS_MAX_SAFE_INT).contains(&signed) {
                    *self.fault = Some(StrictParseFault::UnsafeInteger(raw_num));
                    return Err(de::Error::custom("unsafe integer"));
                }
                return Ok(Value::Number(Number::from(signed)));
            }
            if object.contains_key(&key) {
                *self.fault = Some(StrictParseFault::DuplicateKey(key));
                return Err(de::Error::custom("duplicate JSON key"));
            }
            let value = map.next_value_seed(StrictJsonSeed { fault: self.fault })?;
            object.insert(key, value);
        }
        Ok(Value::Object(object))
    }
}

const RESERVED_SERDE_NUM_KEY: &str = "$serde_json::private::Number";

fn advance_reserved_key_match(match_pos: &mut Option<usize>, ch: char) {
    if let Some(pos) = *match_pos {
        let matches_byte = u8::try_from(ch)
            .ok()
            .and_then(|byte| {
                RESERVED_SERDE_NUM_KEY
                    .as_bytes()
                    .get(pos)
                    .map(|expected| *expected == byte)
            })
            .unwrap_or(false);
        *match_pos = if matches_byte {
            Some(pos.saturating_add(1))
        } else {
            None
        };
    }
}

fn decode_json_escape<I>(chars: &mut I) -> Option<char>
where
    I: Iterator<Item = char>,
{
    match chars.next()? {
        '"' => Some('"'),
        '\\' => Some('\\'),
        '/' => Some('/'),
        'b' => Some('\u{0008}'),
        'f' => Some('\u{000C}'),
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        'u' => {
            let mut code: u32 = 0;
            for _ in 0..4 {
                let digit = chars.next()?.to_digit(16)?;
                code = code.saturating_mul(16).saturating_add(digit);
            }
            char::from_u32(code)
        }
        _ => None,
    }
}

/// Reject any literal or `\u`-escaped object key equal to `serde_json`'s internal
/// `arbitrary_precision` pseudo-map key before invoking `serde_json::Deserializer`.
fn reject_reserved_serde_number_key(text: &str) -> Result<(), InputError> {
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '"' {
            continue;
        }
        let mut match_pos: Option<usize> = Some(0);
        let mut closed = false;
        while let Some(inner) = chars.next() {
            if inner == '"' {
                closed = true;
                break;
            }
            if inner == '\\' {
                if let Some(decoded) = decode_json_escape(&mut chars) {
                    advance_reserved_key_match(&mut match_pos, decoded);
                } else {
                    match_pos = None;
                }
            } else {
                advance_reserved_key_match(&mut match_pos, inner);
            }
        }
        if closed && match_pos == Some(RESERVED_SERDE_NUM_KEY.len()) {
            while let Some(&ws) = chars.peek() {
                if matches!(ws, ' ' | '\t' | '\r' | '\n') {
                    let _ = chars.next();
                } else {
                    break;
                }
            }
            if chars.peek() == Some(&':') {
                return Err(InputError::Validation {
                    message: "reserved internal number key is forbidden".to_owned(),
                });
            }
        }
    }
    Ok(())
}

/// Parse a raw UTF-8 JSON document under strict v1 decoding rules:
/// raw byte cap (`MAX_INPUT_BYTES`), valid UTF-8, duplicate object-key rejection at
/// every nesting depth, IEEE-754 exact safe integer bounds (`±(2^53 - 1)`), and
/// rejection of floating-point numbers and trailing tokens.
///
/// # Errors
///
/// Returns [`InputError`] if the payload violates any strict decoding or pre-parse
/// resource limit rule.
pub fn parse_strict_json_value(bytes: &[u8]) -> Result<Value, InputError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(InputError::InputTooLarge {
            actual: bytes.len(),
            limit: MAX_INPUT_BYTES,
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|_| InputError::InvalidUtf8)?;
    reject_reserved_serde_number_key(text)?;
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let mut fault = None;
    let parsed = StrictJsonSeed { fault: &mut fault }.deserialize(&mut deserializer);
    if let Some(strict_fault) = fault {
        return Err(match strict_fault {
            StrictParseFault::DuplicateKey(key) => InputError::DuplicateKey { key },
            StrictParseFault::UnsafeInteger(value) => InputError::UnsafeInteger { value },
            StrictParseFault::NonIntegerFloat => InputError::NonIntegerFloat,
            StrictParseFault::ResourceLimitExceeded {
                resource,
                actual,
                limit,
            } => InputError::ResourceLimitExceeded {
                resource,
                actual,
                limit,
            },
        });
    }
    let value = parsed.map_err(|err| InputError::JsonSyntax {
        message: err.to_string(),
    })?;
    deserializer.end().map_err(|err| InputError::JsonSyntax {
        message: err.to_string(),
    })?;
    Ok(value)
}

pub(crate) fn require_non_empty(value: &str, field: &str) -> Result<(), InputError> {
    if value.is_empty() {
        return Err(InputError::Validation {
            message: format!("{field} must be non-empty"),
        });
    }
    Ok(())
}

pub(crate) fn require_safe_int(value: i64, _field: &str) -> Result<(), InputError> {
    if !(JCS_MIN_SAFE_INT..=JCS_MAX_SAFE_INT).contains(&value) {
        return Err(InputError::UnsafeInteger {
            value: value.to_string(),
        });
    }
    Ok(())
}

pub(crate) fn require_unique_non_empty(items: &[String], field: &str) -> Result<(), InputError> {
    let mut seen = BTreeSet::new();
    for item in items {
        require_non_empty(item, field)?;
        if !seen.insert(item.as_str()) {
            return Err(InputError::Validation {
                message: format!("{field} contains duplicate entry {item:?}"),
            });
        }
    }
    Ok(())
}

pub(crate) fn validate_evaluation_context(context: &EvaluationContext) -> Result<(), InputError> {
    require_safe_int(context.evaluation_tick, "context.evaluation_tick")?;
    require_safe_int(context.window_start_tick, "context.window_start_tick")?;
    require_safe_int(context.window_end_tick, "context.window_end_tick")?;
    if context.window_start_tick > context.window_end_tick
        || context.window_end_tick > context.evaluation_tick
    {
        return Err(InputError::InvalidContext {
            message: format!(
                "as-of evaluation requires window_start_tick ({}) <= window_end_tick ({}) <= evaluation_tick ({})",
                context.window_start_tick, context.window_end_tick, context.evaluation_tick
            ),
        });
    }
    if context.trusted_producers.len() > MAX_TRUSTED_PRODUCERS {
        return Err(InputError::ResourceLimitExceeded {
            resource: "trusted_producers",
            actual: context.trusted_producers.len(),
            limit: MAX_TRUSTED_PRODUCERS,
        });
    }
    for (ob, producers) in &context.trusted_producers {
        require_non_empty(ob, "context.trusted_producers key")?;
        if producers.len() > MAX_TRUSTED_PRODUCERS {
            return Err(InputError::ResourceLimitExceeded {
                resource: "trusted_producers",
                actual: producers.len(),
                limit: MAX_TRUSTED_PRODUCERS,
            });
        }
        require_unique_non_empty(producers, "context.trusted_producers")?;
    }
    if context.trusted_grant_issuers.len() > MAX_TRUSTED_GRANT_ISSUERS {
        return Err(InputError::ResourceLimitExceeded {
            resource: "trusted_grant_issuers",
            actual: context.trusted_grant_issuers.len(),
            limit: MAX_TRUSTED_GRANT_ISSUERS,
        });
    }
    require_unique_non_empty(
        &context.trusted_grant_issuers,
        "context.trusted_grant_issuers",
    )?;
    Ok(())
}

pub(crate) fn validate_exception_grant(grant: &ExceptionGrant) -> Result<(), InputError> {
    require_non_empty(&grant.issuer, "grant.issuer")?;
    require_non_empty(&grant.policy, "grant.policy")?;
    require_non_empty(&grant.subject, "grant.subject")?;
    require_non_empty(&grant.obligation, "grant.obligation")?;
    require_safe_int(grant.first_tick, "grant.first_tick")?;
    require_safe_int(grant.last_tick, "grant.last_tick")?;
    require_non_empty(&grant.reason, "grant.reason")?;
    require_non_empty(&grant.remediation, "grant.remediation")?;
    Ok(())
}

fn validate_obligation_spec(name: &str, spec: &ObligationSpec) -> Result<(), InputError> {
    require_non_empty(name, "policy.obligation_specs key")?;
    if spec.positive_outcomes.is_empty() {
        return Err(InputError::Validation {
            message: format!("obligation_specs.{name}.positive_outcomes must be non-empty"),
        });
    }
    if spec.positive_outcomes.len() > MAX_OBLIGATIONS {
        return Err(InputError::ResourceLimitExceeded {
            resource: "obligations",
            actual: spec.positive_outcomes.len(),
            limit: MAX_OBLIGATIONS,
        });
    }
    if spec.adverse_outcomes.len() > MAX_OBLIGATIONS {
        return Err(InputError::ResourceLimitExceeded {
            resource: "obligations",
            actual: spec.adverse_outcomes.len(),
            limit: MAX_OBLIGATIONS,
        });
    }
    require_unique_non_empty(&spec.positive_outcomes, "obligation_spec.positive_outcomes")?;
    require_unique_non_empty(&spec.adverse_outcomes, "obligation_spec.adverse_outcomes")?;
    Ok(())
}

fn check_acyclic_depth(deps: &BTreeMap<String, Vec<String>>) -> Result<(), InputError> {
    // Only reject acyclic chains exceeding MAX_DEPENDENCY_DEPTH; cycles are
    // handled by `evaluate` as `invalid-policy`.
    fn dfs<'a>(
        node: &'a str,
        deps: &'a BTreeMap<String, Vec<String>>,
        visiting: &mut BTreeSet<&'a str>,
        memo: &mut BTreeMap<&'a str, usize>,
    ) -> Result<usize, InputError> {
        if let Some(&depth) = memo.get(node) {
            return Ok(depth);
        }
        if !visiting.insert(node) {
            return Ok(0);
        }
        let mut max_child = 0usize;
        if let Some(children) = deps.get(node) {
            for child in children {
                let child_depth = dfs(child.as_str(), deps, visiting, memo)?;
                let edge_depth =
                    child_depth
                        .checked_add(1)
                        .ok_or(InputError::ResourceLimitExceeded {
                            resource: "dependency_depth",
                            actual: usize::MAX,
                            limit: MAX_DEPENDENCY_DEPTH,
                        })?;
                if edge_depth > max_child {
                    max_child = edge_depth;
                }
            }
        }
        visiting.remove(node);
        if max_child > MAX_DEPENDENCY_DEPTH {
            return Err(InputError::ResourceLimitExceeded {
                resource: "dependency_depth",
                actual: max_child,
                limit: MAX_DEPENDENCY_DEPTH,
            });
        }
        memo.insert(node, max_child);
        Ok(max_child)
    }

    let mut memo = BTreeMap::new();
    let mut visiting = BTreeSet::new();
    for node in deps.keys() {
        let _ = dfs(node.as_str(), deps, &mut visiting, &mut memo)?;
    }
    Ok(())
}

pub(crate) fn validate_policy_structure(policy: &Policy) -> Result<(), InputError> {
    require_non_empty(&policy.id, "policy.id")?;
    require_non_empty(&policy.semantics, "policy.semantics")?;
    if policy.required.len() > MAX_OBLIGATIONS {
        return Err(InputError::ResourceLimitExceeded {
            resource: "obligations",
            actual: policy.required.len(),
            limit: MAX_OBLIGATIONS,
        });
    }
    if policy.dependencies.len() > MAX_OBLIGATIONS {
        return Err(InputError::ResourceLimitExceeded {
            resource: "obligations",
            actual: policy.dependencies.len(),
            limit: MAX_OBLIGATIONS,
        });
    }
    if policy.nonwaivable.len() > MAX_OBLIGATIONS {
        return Err(InputError::ResourceLimitExceeded {
            resource: "obligations",
            actual: policy.nonwaivable.len(),
            limit: MAX_OBLIGATIONS,
        });
    }
    require_unique_non_empty(&policy.required, "policy.required")?;
    require_unique_non_empty(&policy.nonwaivable, "policy.nonwaivable")?;
    for (from, targets) in &policy.dependencies {
        require_non_empty(from, "policy.dependencies key")?;
        if targets.len() > MAX_OBLIGATIONS {
            return Err(InputError::ResourceLimitExceeded {
                resource: "obligations",
                actual: targets.len(),
                limit: MAX_OBLIGATIONS,
            });
        }
        require_unique_non_empty(targets, "policy.dependencies targets")?;
    }
    if let Some(specs) = &policy.obligation_specs {
        if specs.len() > MAX_OBLIGATIONS {
            return Err(InputError::ResourceLimitExceeded {
                resource: "obligations",
                actual: specs.len(),
                limit: MAX_OBLIGATIONS,
            });
        }
        for (name, spec) in specs {
            validate_obligation_spec(name, spec)?;
        }
    }
    check_acyclic_depth(&policy.dependencies)
}

/// Validate structural invariants, IEEE-754 safe-integer bounds, resource limits,
/// and as-of temporal ordering on a typed [`MergeInput`].
///
/// Shared by both [`parse_and_validate_input`] and [`crate::evaluate`] so public
/// typed and wire entry points enforce identical structural constraints.
///
/// # Errors
///
/// Returns [`InputError`] if any structural, domain, temporal, or resource constraint is violated.
pub fn validate_merge_input_structure(input: &MergeInput) -> Result<(), InputError> {
    if input.schema != INPUT_SCHEMA {
        return Err(InputError::UnsupportedSchema {
            found: input.schema.clone(),
            expected: INPUT_SCHEMA,
        });
    }
    require_non_empty(&input.subject.id, "subject.id")?;
    require_non_empty(&input.subject.repository, "subject.repository")?;
    require_safe_int(input.subject.pull_request, "subject.pull_request")?;
    if input.subject.pull_request < 1 {
        return Err(InputError::Validation {
            message: "subject.pull_request must be >= 1".to_owned(),
        });
    }
    require_non_empty(&input.subject.target, "subject.target")?;
    require_non_empty(&input.subject.base, "subject.base")?;
    require_non_empty(&input.subject.head, "subject.head")?;
    require_non_empty(&input.subject.integration, "subject.integration")?;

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
        require_non_empty(&obs.repository, "observation.repository")?;
        require_safe_int(obs.pull_request, "observation.pull_request")?;
        if obs.pull_request < 1 {
            return Err(InputError::Validation {
                message: "observation.pull_request must be >= 1".to_owned(),
            });
        }
        require_non_empty(&obs.target, "observation.target")?;
        require_non_empty(&obs.base, "observation.base")?;
        require_non_empty(&obs.head, "observation.head")?;
        require_non_empty(&obs.integration, "observation.integration")?;
        require_safe_int(obs.attempt, "observation.attempt")?;
        if obs.attempt < 0 {
            return Err(InputError::Validation {
                message: "observation.attempt must be >= 0".to_owned(),
            });
        }
        require_safe_int(obs.tick, "observation.tick")?;
        if let OptionalField::Value(occ) = obs.occurrence_tick {
            require_safe_int(occ, "observation.occurrence_tick")?;
        }
        require_non_empty(&obs.outcome, "observation.outcome")?;
    }

    if let Some(grant) = &input.grant {
        validate_exception_grant(grant)?;
    }
    Ok(())
}

/// Strictly decode raw UTF-8 JSON bytes into a [`MergeInput`] struct without running
/// post-deserialization structural or domain validation, allowing [`crate::evaluate`]
/// to project domain/context/resource errors with populated `subject_id` and `policy_id`.
///
/// Enforces `MAX_INPUT_BYTES`, UTF-8 validity, duplicate-key rejection, IEEE-754 safe
/// integers, no floating-point tokens, `MAX_OBSERVATIONS` pre-decode array bounds,
/// `schema == "axio.merge.input/1"`, and explicit `"grant"` property presence.
///
/// # Errors
///
/// Returns [`InputError`] on any pre-deserialization wire or schema-type violation.
pub fn parse_wire_merge_input(bytes: &[u8]) -> Result<MergeInput, InputError> {
    let value = parse_strict_json_value(bytes)?;
    let Some(obj) = value.as_object() else {
        return Err(InputError::Validation {
            message: "root input value must be a JSON object".to_owned(),
        });
    };
    let Some(schema) = obj.get("schema").and_then(Value::as_str) else {
        return Err(InputError::Validation {
            message: "missing string field \"schema\"".to_owned(),
        });
    };
    if schema != INPUT_SCHEMA {
        return Err(InputError::UnsupportedSchema {
            found: schema.to_owned(),
            expected: INPUT_SCHEMA,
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

/// Parse and strictly validate a raw UTF-8 JSON v1 merge input bundle.
///
/// # Errors
///
/// Returns [`InputError`] if the payload exceeds resource limits, contains invalid
/// UTF-8 or JSON, repeats an object key, uses an unsafe integer or float, declares
/// an unsupported schema, or fails structural validation.
pub fn parse_and_validate_input(bytes: &[u8]) -> Result<MergeInput, InputError> {
    let input = parse_wire_merge_input(bytes)?;
    validate_merge_input_structure(&input)?;
    Ok(input)
}

/// Parse and strictly validate a standalone v1 [`Policy`] JSON document.
///
/// Enforces the shared strict JSON decoder (`MAX_INPUT_BYTES`, UTF-8, duplicate-key
/// rejection at every nesting depth including `dependencies` and `obligation_specs`,
/// IEEE-754 safe integers, and no floats) as well as structural policy bounds.
///
/// # Errors
///
/// Returns [`InputError`] if decoding or structural validation fails.
pub fn parse_and_validate_policy(bytes: &[u8]) -> Result<Policy, InputError> {
    let value = parse_strict_json_value(bytes)?;
    let policy: Policy = serde_json::from_value(value).map_err(|err| InputError::Validation {
        message: err.to_string(),
    })?;
    validate_policy_structure(&policy)?;
    Ok(policy)
}
