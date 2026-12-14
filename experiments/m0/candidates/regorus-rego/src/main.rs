//! CLI binary for Candidate 2 (`Regorus executing Rego`).
#![forbid(unsafe_code)]

use axio_m0_regorus::{
    CandidateInput, EvaluationOutput, EvaluatorError, diff_policy, encode_output_jcs,
    evaluate_input, run_bench, to_jcs_bytes, verify_replay,
};
use std::{
    env, fs,
    io::{self, Write},
    process::ExitCode,
};

fn read_input(path: &str) -> Result<CandidateInput, EvaluatorError> {
    let raw = fs::read(path)?;
    Ok(serde_json::from_slice(&raw)?)
}

fn write_stdout_exact(bytes: &[u8]) -> Result<(), EvaluatorError> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(bytes)?;
    stdout.flush()?;
    Ok(())
}

fn cmd_evaluate(input_path: &str) -> Result<ExitCode, EvaluatorError> {
    let input = read_input(input_path)?;
    let output = evaluate_input(&input)?;
    let bytes = encode_output_jcs(&output)?;
    write_stdout_exact(&bytes)?;
    match output {
        EvaluationOutput::Receipt(_) => Ok(ExitCode::SUCCESS),
        EvaluationOutput::Error(_) => Ok(ExitCode::FAILURE),
    }
}

fn cmd_verify(input_path: &str, receipt_path: &str) -> Result<ExitCode, EvaluatorError> {
    let input = read_input(input_path)?;
    let expected = fs::read(receipt_path)?;
    if verify_replay(&input, &expected)? {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::FAILURE)
    }
}

fn cmd_diff_policy(from_path: &str, to_path: &str) -> Result<ExitCode, EvaluatorError> {
    let from_input = read_input(from_path)?;
    let to_input = read_input(to_path)?;
    let report = diff_policy(&from_input, &to_input)?;
    let value = serde_json::to_value(&report)?;
    let bytes = to_jcs_bytes(&value)?;
    write_stdout_exact(&bytes)?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_bench(input_path: &str, iterations_raw: &str) -> Result<ExitCode, EvaluatorError> {
    let input = read_input(input_path)?;
    let iterations: u64 = iterations_raw.parse().map_err(|_| {
        EvaluatorError::InvalidInput(format!("invalid iterations count: {iterations_raw}"))
    })?;
    let report = run_bench(&input, iterations)?;
    let value = serde_json::to_value(&report)?;
    let bytes = to_jcs_bytes(&value)?;
    write_stdout_exact(&bytes)?;
    Ok(ExitCode::SUCCESS)
}

fn run(args: &[String]) -> Result<ExitCode, EvaluatorError> {
    match args {
        [cmd, input] if cmd == "evaluate" => cmd_evaluate(input),
        [cmd, input, receipt] if cmd == "verify" => cmd_verify(input, receipt),
        [cmd, from_input, to_input] if cmd == "diff-policy" => cmd_diff_policy(from_input, to_input),
        [cmd, input, iterations] if cmd == "bench" => cmd_bench(input, iterations),
        _ => Err(EvaluatorError::InvalidInput(
            "usage: axio-m0-regorus <evaluate <input.json> | verify <input.json> <receipt.json> | diff-policy <from.json> <to.json> | bench <input.json> <iterations>>".to_owned(),
        )),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
