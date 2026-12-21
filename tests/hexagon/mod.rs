//! Development probes for the distribution fitness experiments in RFC III §4.

use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Evaluation {
    pub(super) status: Option<i32>,
    pub(super) stdout: Vec<u8>,
    pub(super) stderr: Vec<u8>,
    pub(super) receipt: Option<Vec<u8>>,
}

pub(super) enum Verifier {
    Axio,
    Python,
}

// No observation is evidence of success until the offline probes are implemented.
pub(super) fn isolated_evaluation(_wire: &[u8]) -> Evaluation {
    Evaluation::default()
}

pub(super) fn verify(_checker: Verifier, _wire: &[u8], _receipt: &[u8]) -> (Option<i32>, Value) {
    (None, Value::Null)
}

pub(super) fn import_jobs(_frozen: Value, _jobs: &Value) -> Result<Value, &'static str> {
    Err("no CI importer")
}

pub(super) fn dependencies(_package: &str) -> BTreeSet<String> {
    BTreeSet::new()
}

pub(super) fn checker_imports(_source: &str) -> BTreeSet<String> {
    BTreeSet::new()
}

pub(super) fn pure_receipt(_input: &Value) -> Value {
    Value::Null
}
