//! Bounded, data-driven obligation registry.
//!
//! This module owns the built-in v1 obligation outcome definitions (`ci`, `review`,
//! `conversations_resolved`, `attestation_present`) and merges policy-declared
//! `obligation_specs` without any expression parser or scripting language.

use crate::contract::ObligationSpec;
use std::collections::BTreeMap;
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

impl ObligationRegistry {
    /// Build a registry with built-in v1 defaults merged with optional policy-declared specs.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError`] if the spec count exceeds [`crate::MAX_OBLIGATIONS`] or
    /// any specification is invalid.
    pub fn from_policy_specs(
        _policy_specs: Option<&BTreeMap<String, ObligationSpec>>,
    ) -> Result<Self, RegistryError> {
        Ok(Self {
            specs: BTreeMap::new(),
        })
    }

    /// Return whether `obligation_id` is registered.
    pub fn contains(&self, obligation_id: &str) -> bool {
        self.specs.contains_key(obligation_id)
    }

    /// Classify an observation outcome for `obligation_id`.
    pub fn classify(&self, _obligation_id: &str, _outcome: &str) -> Option<OutcomePolarity> {
        None
    }
}
