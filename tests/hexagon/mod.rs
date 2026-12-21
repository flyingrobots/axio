//! Offline development probes for the distribution fitness experiments in RFC III §4.

mod ci;
mod dependencies;
mod differential;
mod files;

pub(super) use dependencies::{checker_imports, dependencies};
pub(super) use files::{Verifier, isolated_evaluation, verify};

use axio_core::{encode_canonical_jcs, evaluate_release, parse_and_validate_release_input};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(super) fn import_jobs(frozen: Value, jobs: &Value) -> Result<Value, &'static str> {
    let result = ci::import_jobs(frozen, jobs);
    println!(
        "{}",
        json!({
            "probe": "ci-import",
            "jobs_sha256": digest(&serde_json::to_vec(jobs).unwrap()),
            "input_sha256": result.as_ref().ok().map(|value| digest(&serde_json::to_vec(value).unwrap())),
            "error": result.as_ref().err(),
        })
    );
    result
}

// Enter the same pure kernel without a CLI, account, clock, adapter or provider.
pub(super) fn pure_receipt(input: &Value) -> Value {
    let bytes = serde_json::to_vec(input).unwrap();
    let bundle = parse_and_validate_release_input(&bytes).unwrap();
    let canonical = encode_canonical_jcs(&evaluate_release(&bundle)).unwrap();
    let receipt = serde_json::from_slice(&canonical).unwrap();
    println!(
        "{}",
        json!({"probe": "kernel", "input_sha256": digest(&bytes),
            "receipt_sha256": digest(&canonical), "receipt": receipt})
    );
    receipt
}
