//! Warm-loop phase-separated benchmarking (`bench`).
//!
//! This module owns measuring policy load, evaluation, canonical receipt encoding,
//! and offline verification separately.

use crate::{BenchReport, CandidateInput, EvaluatorError};

pub(crate) fn run_bench(
    _input: &CandidateInput,
    _iterations: u64,
) -> Result<BenchReport, EvaluatorError> {
    Err(EvaluatorError::NotImplemented("bench::run_bench"))
}
