//! Warm-loop phase-separated benchmarking (`bench`).
//!
//! This module owns measuring policy load, evaluation, canonical receipt encoding,
//! and offline verification separately.

use crate::{BenchReport, CandidateInput, EvaluatorError, LoadedPolicyEngine, encode_output_jcs};
use std::time::Instant;

pub(crate) fn run_bench(
    input: &CandidateInput,
    iterations: u64,
) -> Result<BenchReport, EvaluatorError> {
    if iterations == 0 {
        return Err(EvaluatorError::InvalidInput(
            "bench iterations must be greater than zero".to_owned(),
        ));
    }

    // Warmup one full pass before timing.
    let loaded = LoadedPolicyEngine::load_embedded()?;
    let warmup_output = loaded.evaluate(input)?;
    let expected_bytes = encode_output_jcs(&warmup_output)?;

    let load_start = Instant::now();
    for _ in 0..iterations {
        let _engine = LoadedPolicyEngine::load_embedded()?;
    }
    let policy_load_micros = load_start.elapsed().as_micros();

    let eval_start = Instant::now();
    for _ in 0..iterations {
        let _output = loaded.evaluate(input)?;
    }
    let eval_micros = eval_start.elapsed().as_micros();

    let encode_start = Instant::now();
    for _ in 0..iterations {
        let _bytes = encode_output_jcs(&warmup_output)?;
    }
    let receipt_encode_micros = encode_start.elapsed().as_micros();

    let verify_start = Instant::now();
    for _ in 0..iterations {
        let replayed = loaded.evaluate(input)?;
        let actual_bytes = encode_output_jcs(&replayed)?;
        if actual_bytes != expected_bytes {
            return Err(EvaluatorError::Engine(
                "non-deterministic replay detected during bench".to_owned(),
            ));
        }
    }
    let verify_micros = verify_start.elapsed().as_micros();

    Ok(BenchReport {
        schema: "axio.m0.2.bench/1".to_owned(),
        iterations,
        policy_load_micros,
        eval_micros,
        receipt_encode_micros,
        verify_micros,
    })
}
