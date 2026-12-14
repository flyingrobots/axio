//! Regorus policy engine loader and evaluator.
//!
//! This module owns policy compilation, strict built-in error enforcement,
//! input binding, and distinguishing engine errors, undefined results, and negative decisions.

use crate::{
    CandidateInput, DecisionReceipt, EvaluationErrorRecord, EvaluationOutput, EvaluatorError,
    INPUT_SCHEMA, POLICY_PATH, POLICY_SOURCE,
};
use serde_json::Value;

const RESULT_RULE: &str = "data.axio.m0.result";

/// Preloaded `regorus::Engine` holding a compiled Rego policy module.
#[derive(Clone)]
pub struct LoadedPolicyEngine {
    engine: regorus::Engine,
}

impl LoadedPolicyEngine {
    /// Load the embedded `policy/axio.rego` module into a fresh constrained `regorus::Engine`.
    ///
    /// # Errors
    /// Returns `EvaluatorError::Engine` if Regorus rejects the policy.
    pub fn load_embedded() -> Result<Self, EvaluatorError> {
        Self::load_source(POLICY_PATH, POLICY_SOURCE)
    }

    /// Load an arbitrary Rego source module into a fresh constrained `regorus::Engine`.
    ///
    /// # Errors
    /// Returns `EvaluatorError::Engine` if Regorus rejects the policy.
    pub fn load_source(path: &str, source: &str) -> Result<Self, EvaluatorError> {
        let mut engine = regorus::Engine::new();
        engine.set_strict_builtin_errors(true);
        engine
            .add_policy(path.to_owned(), source.to_owned())
            .map_err(|err| EvaluatorError::Engine(err.to_string()))?;
        Ok(Self { engine })
    }

    /// Evaluate a `CandidateInput` against the loaded policy without reloading it.
    ///
    /// # Errors
    /// Returns `EvaluatorError` on invalid input schema, Regorus engine error, or undefined rule result.
    pub fn evaluate(&self, input: &CandidateInput) -> Result<EvaluationOutput, EvaluatorError> {
        if input.schema != INPUT_SCHEMA {
            return Err(EvaluatorError::InvalidInput(format!(
                "expected schema {INPUT_SCHEMA}, got {}",
                input.schema
            )));
        }

        let input_json = serde_json::to_string(input)?;
        let rego_input = regorus::Value::from_json_str(&input_json)
            .map_err(|err| EvaluatorError::Engine(err.to_string()))?;

        let mut run_engine = self.engine.clone();
        run_engine.set_input(rego_input);

        let evaluated = run_engine
            .eval_rule(RESULT_RULE.to_owned())
            .map_err(|err| EvaluatorError::Engine(err.to_string()))?;

        if matches!(evaluated, regorus::Value::Undefined) {
            return Err(EvaluatorError::UndefinedResult {
                rule: RESULT_RULE.to_owned(),
            });
        }

        let raw_json = evaluated
            .to_json_str()
            .map_err(|err| EvaluatorError::Engine(err.to_string()))?;
        let parsed: Value = serde_json::from_str(&raw_json)?;

        let kind = parsed
            .get("result_kind")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                EvaluatorError::Engine("rego result missing string result_kind".to_owned())
            })?;

        match kind {
            "receipt" => {
                let mut receipt: DecisionReceipt = serde_json::from_value(parsed)?;
                receipt.obligations.sort_by(|a, b| a.id.cmp(&b.id));
                for ob in &mut receipt.obligations {
                    ob.evidence.sort();
                }
                Ok(EvaluationOutput::Receipt(receipt))
            }
            "evaluation_error" => {
                let record: EvaluationErrorRecord = serde_json::from_value(parsed)?;
                Ok(EvaluationOutput::Error(record))
            }
            other => Err(EvaluatorError::Engine(format!(
                "unexpected rego result_kind: {other}"
            ))),
        }
    }
}
