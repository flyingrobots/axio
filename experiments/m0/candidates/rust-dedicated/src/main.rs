//! Thin CLI entrypoint for Candidate 3 (`axio-m0-rust-dedicated`).
//!
//! All filesystem I/O, process exit codes, and wall-clock timing live in this binary;
//! the library evaluation core remains strictly pure and effect-free.
#![forbid(unsafe_code)]

use axio_m0_rust_dedicated::{
    EvaluationOutcome, decode_input,
    eval::{diff_policy, encode_outcome_jcs, evaluate, validate_policy, verify_bytes},
};
use serde::Serialize;
use std::{
    env, fs,
    hint::black_box,
    io::{self, Write},
    path::Path,
    process::ExitCode,
    time::Instant,
};

#[derive(Serialize)]
struct BenchReport {
    iterations: u64,
    policy_load_micros: u128,
    eval_micros: u128,
    receipt_encode_micros: u128,
    verify_micros: u128,
}

fn read_input_file(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|err| format!("failed to read {}: {err}", path.display()))
}

fn cmd_evaluate(input_path: &Path) -> Result<ExitCode, String> {
    let raw = read_input_file(input_path)?;
    let input = decode_input(&raw).map_err(|err| err.to_string())?;
    let outcome = evaluate(&input);
    let canonical = encode_outcome_jcs(&outcome).map_err(|err| err.to_string())?;
    io::stdout()
        .write_all(&canonical)
        .map_err(|err| format!("failed to write stdout: {err}"))?;
    Ok(match outcome {
        EvaluationOutcome::Receipt(_) => ExitCode::SUCCESS,
        EvaluationOutcome::Error(_) => ExitCode::from(1),
    })
}

fn cmd_verify(input_path: &Path, receipt_path: &Path) -> Result<ExitCode, String> {
    let raw = read_input_file(input_path)?;
    let input = decode_input(&raw).map_err(|err| err.to_string())?;
    let expected = read_input_file(receipt_path)?;
    let report = verify_bytes(&input, &expected).map_err(|err| err.to_string())?;
    let json = serde_json::to_vec(&report).map_err(|err| err.to_string())?;
    io::stdout()
        .write_all(&json)
        .map_err(|err| format!("failed to write stdout: {err}"))?;
    Ok(if report.verified {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn cmd_diff_policy(from_path: &Path, to_path: &Path) -> Result<ExitCode, String> {
    let from_raw = read_input_file(from_path)?;
    let to_raw = read_input_file(to_path)?;
    let from_input = decode_input(&from_raw).map_err(|err| err.to_string())?;
    let to_input = decode_input(&to_raw).map_err(|err| err.to_string())?;
    let report = diff_policy(&from_input, &to_input).map_err(|err| err.to_string())?;
    let json = serde_json::to_vec(&report).map_err(|err| err.to_string())?;
    io::stdout()
        .write_all(&json)
        .map_err(|err| format!("failed to write stdout: {err}"))?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_bench(input_path: &Path, iterations_raw: &str) -> Result<ExitCode, String> {
    let iterations: u64 = iterations_raw
        .parse()
        .map_err(|err| format!("invalid iterations {iterations_raw}: {err}"))?;
    if iterations == 0 {
        return Err("iterations must be >= 1".to_owned());
    }
    let raw = read_input_file(input_path)?;
    let input = decode_input(&raw).map_err(|err| err.to_string())?;
    let outcome = evaluate(&input);
    let canonical = encode_outcome_jcs(&outcome).map_err(|err| err.to_string())?;

    let start_load = Instant::now();
    for _ in 0..iterations {
        let decoded = decode_input(black_box(&raw)).map_err(|err| err.to_string())?;
        let _ = black_box(validate_policy(&decoded.policy));
    }
    let policy_load_micros = start_load.elapsed().as_micros();

    let start_eval = Instant::now();
    for _ in 0..iterations {
        let _ = black_box(evaluate(black_box(&input)));
    }
    let eval_micros = start_eval.elapsed().as_micros();

    let start_encode = Instant::now();
    for _ in 0..iterations {
        let encoded = encode_outcome_jcs(black_box(&outcome)).map_err(|err| err.to_string())?;
        let _ = black_box(encoded);
    }
    let receipt_encode_micros = start_encode.elapsed().as_micros();

    let start_verify = Instant::now();
    for _ in 0..iterations {
        let verified = verify_bytes(black_box(&input), black_box(&canonical))
            .map_err(|err| err.to_string())?;
        let _ = black_box(verified);
    }
    let verify_micros = start_verify.elapsed().as_micros();

    let report = BenchReport {
        iterations,
        policy_load_micros,
        eval_micros,
        receipt_encode_micros,
        verify_micros,
    };
    let json = serde_json::to_vec(&report).map_err(|err| err.to_string())?;
    io::stdout()
        .write_all(&json)
        .map_err(|err| format!("failed to write stdout: {err}"))?;
    Ok(ExitCode::SUCCESS)
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    match args.get(1).map(String::as_str) {
        Some("evaluate") => {
            let input = args
                .get(2)
                .ok_or_else(|| "usage: axio-m0-rust-dedicated evaluate <input.json>".to_owned())?;
            cmd_evaluate(Path::new(input))
        }
        Some("verify") => {
            let (Some(input), Some(receipt)) = (args.get(2), args.get(3)) else {
                return Err(
                    "usage: axio-m0-rust-dedicated verify <input.json> <receipt.json>".to_owned(),
                );
            };
            cmd_verify(Path::new(input), Path::new(receipt))
        }
        Some("diff-policy") => {
            let (Some(from), Some(to)) = (args.get(2), args.get(3)) else {
                return Err(
                    "usage: axio-m0-rust-dedicated diff-policy <from_input.json> <to_input.json>"
                        .to_owned(),
                );
            };
            cmd_diff_policy(Path::new(from), Path::new(to))
        }
        Some("bench") => {
            let (Some(input), Some(iterations)) = (args.get(2), args.get(3)) else {
                return Err(
                    "usage: axio-m0-rust-dedicated bench <input.json> <iterations>".to_owned(),
                );
            };
            cmd_bench(Path::new(input), iterations)
        }
        _ => Err(
            "usage: axio-m0-rust-dedicated <evaluate|verify|diff-policy|bench> <args...>"
                .to_owned(),
        ),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    match run(&args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}
