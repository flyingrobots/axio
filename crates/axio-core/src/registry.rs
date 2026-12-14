//! Bounded, data-driven obligation registry.
//!
//! This module owns the built-in v1 obligation outcome definitions (`ci`, `review`,
//! `conversations_resolved`, `attestation_present`) and merges policy-declared
//! `obligation_specs` without any expression parser or scripting language.

use crate::{MAX_OBLIGATIONS, contract::ObligationSpec};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

/// Interpreted polarity of an observation outcome for a given obligation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutcomePolarity {
    /// Positive outcome establishing the obligation.
    Positive,
    /// Adverse outcome failing the obligation.
    Adverse,
}

/// Errors returned when constructing an [`ObligationRegistry`] from policy specs.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RegistryError {
    /// Too many obligation specifications declared.
    #[error("obligation spec count {actual} exceeds maximum {limit}")]
    LimitExceeded {
        /// Observed spec count.
        actual: usize,
        /// Configured maximum.
        limit: usize,
    },
    /// An obligation spec has empty positive outcomes or overlapping positive/adverse outcomes.
    #[error("invalid obligation spec for {obligation}: {reason}")]
    InvalidSpec {
        /// Obligation identifier.
        obligation: String,
        /// Reason the specification is invalid.
        reason: &'static str,
    },
}

/// Bounded data-driven registry mapping obligation IDs to positive and adverse outcomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObligationRegistry {
    specs: BTreeMap<String, ObligationSpec>,
}

fn builtin_specs() -> BTreeMap<String, ObligationSpec> {
    let mut specs = BTreeMap::new();
    specs.insert(
        "ci".to_owned(),
        ObligationSpec {
            positive_outcomes: vec!["success".to_owned(), "pass".to_owned()],
            adverse_outcomes: vec!["failure".to_owned(), "fail".to_owned()],
        },
    );
    specs.insert(
        "review".to_owned(),
        ObligationSpec {
            positive_outcomes: vec!["approved".to_owned()],
            adverse_outcomes: vec!["changes_requested".to_owned()],
        },
    );
    specs.insert(
        "conversations_resolved".to_owned(),
        ObligationSpec {
            positive_outcomes: vec!["resolved".to_owned()],
            adverse_outcomes: vec!["unresolved".to_owned()],
        },
    );
    specs.insert(
        "attestation_present".to_owned(),
        ObligationSpec {
            positive_outcomes: vec!["verified".to_owned()],
            adverse_outcomes: vec!["missing".to_owned(), "invalid".to_owned()],
        },
    );
    specs
}

fn validate_spec(name: &str, spec: &ObligationSpec) -> Result<(), RegistryError> {
    if name.is_empty() {
        return Err(RegistryError::InvalidSpec {
            obligation: name.to_owned(),
            reason: "obligation identifier must be non-empty",
        });
    }
    if spec.positive_outcomes.is_empty() {
        return Err(RegistryError::InvalidSpec {
            obligation: name.to_owned(),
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
    let positives: BTreeSet<&str> = spec.positive_outcomes.iter().map(String::as_str).collect();
    if spec
        .adverse_outcomes
        .iter()
        .any(|outcome| positives.contains(outcome.as_str()))
    {
        return Err(RegistryError::InvalidSpec {
            obligation: name.to_owned(),
            reason: "positive_outcomes and adverse_outcomes must be disjoint",
        });
    }
    Ok(())
}

impl ObligationRegistry {
    /// Return the built-in v1 merge obligation specifications bound to `axio.merge.eval/1`.
    pub fn builtin_specs() -> BTreeMap<String, ObligationSpec> {
        builtin_specs()
    }

    /// Build a registry with built-in v1 defaults merged with optional policy-declared specs.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError`] if the spec count exceeds [`crate::MAX_OBLIGATIONS`] or
    /// any specification is invalid.
    pub fn from_policy_specs(
        policy_specs: Option<&BTreeMap<String, ObligationSpec>>,
    ) -> Result<Self, RegistryError> {
        let mut specs = builtin_specs();
        if let Some(declared) = policy_specs {
            if declared.len() > MAX_OBLIGATIONS {
                return Err(RegistryError::LimitExceeded {
                    actual: declared.len(),
                    limit: MAX_OBLIGATIONS,
                });
            }
            for (name, spec) in declared {
                validate_spec(name, spec)?;
                specs.insert(name.clone(), spec.clone());
            }
        }
        Ok(Self { specs })
    }

    /// Return whether `obligation_id` is registered.
    pub fn contains(&self, obligation_id: &str) -> bool {
        self.specs.contains_key(obligation_id)
    }

    /// Classify an observation outcome for `obligation_id`.
    pub fn classify(&self, obligation_id: &str, outcome: &str) -> Option<OutcomePolarity> {
        let spec = self.specs.get(obligation_id)?;
        if spec.positive_outcomes.iter().any(|item| item == outcome) {
            return Some(OutcomePolarity::Positive);
        }
        if spec.adverse_outcomes.iter().any(|item| item == outcome) {
            return Some(OutcomePolarity::Adverse);
        }
        None
    }
}
