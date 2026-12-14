//! Regorus policy engine loader and evaluator.
//!
//! This module owns policy compilation, strict built-in error enforcement,
//! input binding, and distinguishing engine errors, undefined results, and negative decisions.

use crate::{CandidateInput, EvaluationOutput, EvaluatorError};

/// Preloaded `regorus::Engine` holding the compiled `policy/axio.rego` module.
pub struct LoadedPolicyEngine {
    _private: (),
}

impl LoadedPolicyEngine {
    /// Load the embedded `policy/axio.rego` module into a fresh `regorus::Engine`.
    ///
    /// # Errors
    /// Returns `EvaluatorError::Engine` if Regorus rejects the policy.
    pub fn load_embedded() -> Result<Self, EvaluatorError> {
        Err(EvaluatorError::NotImplemented(
            "LoadedPolicyEngine::load_embedded",
        ))
    }

    /// Load an arbitrary Rego source module into a fresh constrained `regorus::Engine`.
    ///
    /// # Errors
    /// Returns `EvaluatorError::Engine` if Regorus rejects the policy.
    pub fn load_source(_path: &str, _source: &str) -> Result<Self, EvaluatorError> {
        Err(EvaluatorError::NotImplemented(
            "LoadedPolicyEngine::load_source",
        ))
    }

    /// Evaluate a `CandidateInput` against the loaded policy without reloading it.
    ///
    /// # Errors
    /// Returns `EvaluatorError` on invalid input, engine error, or undefined result.
    pub fn evaluate(&self, _input: &CandidateInput) -> Result<EvaluationOutput, EvaluatorError> {
        Err(EvaluatorError::NotImplemented(
            "LoadedPolicyEngine::evaluate",
        ))
    }
}
