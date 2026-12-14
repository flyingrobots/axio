//! Isolated process execution for candidate evaluators.
//!
//! Launches each candidate in a fresh temporary working directory containing only the
//! serialized semantic input file, preserving exact raw stdout and stderr bytes.

use crate::{CandidateInput, HarnessError, RawCandidateRun};
use sha2::{Digest, Sha256};
use std::{fs, process::Command, time::Instant};
use tempfile::TempDir;

/// Run `<program> <args...> evaluate input.json` in a fresh isolated temporary directory.
pub(crate) fn run_candidate_isolated(
    program: &str,
    args: &[String],
    input: &CandidateInput,
) -> Result<RawCandidateRun, HarnessError> {
    let sandbox = TempDir::new()?;
    let input_path = sandbox.path().join("input.json");
    let payload = serde_json::to_vec(input)?;
    fs::write(&input_path, payload)?;

    let mut cmd = Command::new(program);
    cmd.args(args)
        .arg("evaluate")
        .arg("input.json")
        .current_dir(sandbox.path())
        .env_clear()
        .env("LC_ALL", "C")
        .env("TZ", "UTC");
    if let Ok(path_var) = std::env::var("PATH") {
        cmd.env("PATH", path_var);
    }

    let started = Instant::now();
    let output = cmd.output()?;
    let duration_micros = started.elapsed().as_micros();
    let raw_stdout_sha256 = hex::encode(Sha256::digest(&output.stdout));

    Ok(RawCandidateRun {
        exit_code: output.status.code(),
        raw_stdout: output.stdout,
        raw_stdout_sha256,
        raw_stderr: output.stderr,
        duration_micros,
    })
}
