//! Standalone M1 merge acceptance CLI subcommands backed by `axio-core`.
//!
//! This module owns argument parsing, bounded file I/O, and canonical JSON or
//! human-readable rendering for `evaluate`, `verify`, `explain`, and `diff-policy`.

use axio_core::{
    BatchPolicyDiffReport, ERROR_SCHEMA, EVALUATOR_SEMANTICS, EvaluationError, EvaluationOutcome,
    INPUT_SCHEMA, MAX_INPUT_BYTES, MERGE_PROFILE, MergeInput, MergeReceipt, Policy,
    PolicyDiffReport, RECEIPT_SCHEMA, RESULT_KIND_ERROR, RESULT_KIND_RECEIPT, ReceiptExplanation,
    VerificationError, VerificationReport, build_in_toto_decision_statement, diff_policy,
    diff_policy_batch, encode_canonical_jcs, evaluate, explain_receipt, parse_and_validate_input,
    sha256_hex, verify_receipt,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::ExitCode,
};

const EXIT_OK: u8 = 0;
const EXIT_NEGATIVE_OR_MISMATCH: u8 = 1;
const EXIT_EVAL_ERROR: u8 = 2;
const EXIT_USAGE: u8 = 3;
const EXIT_IO: u8 = 4;

enum ReadFileError {
    Io(std::io::Error),
    TooLarge,
}

enum ParseFlagOutcome<T> {
    Parsed(T),
    Help { human: bool },
    Usage { message: String, human: bool },
}

struct EvaluateArgs {
    bundle: PathBuf,
    out: Option<PathBuf>,
    in_toto: Option<PathBuf>,
    human: bool,
}

struct VerifyArgs {
    bundle: PathBuf,
    receipt: PathBuf,
    human: bool,
}

struct ExplainArgs {
    receipt: PathBuf,
    human: bool,
}

enum DiffTarget {
    Bundle(PathBuf),
    Batch(PathBuf),
}

struct DiffPolicyArgs {
    target: DiffTarget,
    to_policy: PathBuf,
    human: bool,
}

/// Dispatch a standalone M1 subcommand (`evaluate`, `verify`, `explain`, or `diff-policy`).
pub(crate) fn run(args: &[OsString]) -> ExitCode {
    let subcommand = args.get(1).and_then(|arg| arg.to_str()).unwrap_or_default();
    let rest = args.get(2..).unwrap_or(&[]);
    match subcommand {
        "evaluate" => run_evaluate(rest),
        "verify" => run_verify(rest),
        "explain" => run_explain(rest),
        "diff-policy" => run_diff_policy(rest),
        _ => emit_cli_error(
            "cli.usage",
            "unknown standalone subcommand",
            false,
            EXIT_USAGE,
        ),
    }
}

fn is_human_flag(flag: &str) -> bool {
    matches!(flag, "--human" | "--humanize")
}

fn is_help_flag(flag: &str) -> bool {
    matches!(flag, "--help" | "-h")
}

fn has_human_flag(args: &[OsString]) -> bool {
    args.iter()
        .filter_map(|arg| arg.to_str())
        .any(is_human_flag)
}

fn take_path_value(args: &[OsString], index: &mut usize, flag: &str) -> Result<PathBuf, String> {
    let next_index = index.saturating_add(1);
    let Some(value) = args.get(next_index) else {
        return Err(format!("missing value for {flag}"));
    };
    *index = next_index;
    Ok(PathBuf::from(value))
}

fn read_bounded_file(path: &Path) -> Result<Vec<u8>, ReadFileError> {
    let file = fs::File::open(path).map_err(ReadFileError::Io)?;
    let cap = MAX_INPUT_BYTES.saturating_add(1);
    let cap_u64 = u64::try_from(cap).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    file.take(cap_u64)
        .read_to_end(&mut bytes)
        .map_err(ReadFileError::Io)?;
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReadFileError::TooLarge);
    }
    Ok(bytes)
}

fn make_eval_error(category: &str, reason: &str) -> EvaluationError {
    EvaluationError {
        schema: ERROR_SCHEMA.to_owned(),
        evaluator_semantics: EVALUATOR_SEMANTICS.to_owned(),
        result_kind: RESULT_KIND_ERROR.to_owned(),
        subject_id: None,
        policy_id: None,
        error_category: category.to_owned(),
        reason: reason.to_owned(),
    }
}

fn emit_read_error(err: &ReadFileError, path: &Path, human: bool) -> ExitCode {
    match err {
        ReadFileError::TooLarge => emit_eval_error(
            &make_eval_error("resource-limit-exceeded", "input.too_large"),
            human,
        ),
        ReadFileError::Io(io_err) => emit_cli_error(
            "cli.io",
            &format!("failed to read {}: {io_err}", path.display()),
            human,
            EXIT_IO,
        ),
    }
}

fn emit_eval_error(err: &EvaluationError, human: bool) -> ExitCode {
    if human {
        eprintln!("evaluation error ({}): {}", err.error_category, err.reason);
    } else if let Ok(bytes) = encode_canonical_jcs(err)
        && let Ok(text) = std::str::from_utf8(&bytes)
    {
        eprintln!("{text}");
    } else {
        eprintln!(
            "{}",
            json!({
                "schema": ERROR_SCHEMA,
                "evaluator_semantics": EVALUATOR_SEMANTICS,
                "result_kind": RESULT_KIND_ERROR,
                "subject_id": null,
                "policy_id": null,
                "error_category": err.error_category,
                "reason": err.reason
            })
        );
    }
    ExitCode::from(EXIT_EVAL_ERROR)
}

fn emit_cli_error(code: &str, message: &str, human: bool, exit_code: u8) -> ExitCode {
    if human {
        eprintln!("{code}: {message}");
    } else {
        eprintln!(
            "{}",
            json!({
                "kind": "cli_error",
                "code": code,
                "message": message
            })
        );
    }
    ExitCode::from(exit_code)
}

fn emit_canonical_stdout<T: Serialize>(value: &T, success_code: u8, human: bool) -> ExitCode {
    match encode_canonical_jcs(value) {
        Ok(bytes) => match std::str::from_utf8(&bytes) {
            Ok(text) => {
                println!("{text}");
                ExitCode::from(success_code)
            }
            Err(_) => emit_eval_error(
                &make_eval_error("invalid-input", "canonical.invalid_utf8"),
                human,
            ),
        },
        Err(_) => emit_eval_error(
            &make_eval_error("invalid-input", "canonical.encode_failed"),
            human,
        ),
    }
}

fn emit_help(subcommand: &str, usage: &str, human: bool) -> ExitCode {
    if human {
        println!("{usage}");
    } else {
        println!(
            "{}",
            json!({
                "kind": "help",
                "command": subcommand,
                "usage": usage
            })
        );
    }
    ExitCode::from(EXIT_OK)
}

fn parse_evaluate_args(args: &[OsString]) -> ParseFlagOutcome<EvaluateArgs> {
    let human_any = has_human_flag(args);
    let mut bundle = None;
    let mut out = None;
    let mut in_toto = None;
    let mut human = false;
    let mut index = 0;

    while let Some(raw) = args.get(index) {
        let Some(flag) = raw.to_str() else {
            return ParseFlagOutcome::Usage {
                message: "non-UTF-8 flag in evaluate arguments".to_owned(),
                human: human_any,
            };
        };
        if is_help_flag(flag) {
            return ParseFlagOutcome::Help { human: human_any };
        }
        match flag {
            "--bundle" => match take_path_value(args, &mut index, "--bundle") {
                Ok(path) if bundle.is_none() => bundle = Some(path),
                Ok(_) => {
                    return ParseFlagOutcome::Usage {
                        message: "duplicate --bundle flag".to_owned(),
                        human: human_any,
                    };
                }
                Err(message) => {
                    return ParseFlagOutcome::Usage {
                        message,
                        human: human_any,
                    };
                }
            },
            "--out" => match take_path_value(args, &mut index, "--out") {
                Ok(path) if out.is_none() => out = Some(path),
                Ok(_) => {
                    return ParseFlagOutcome::Usage {
                        message: "duplicate --out flag".to_owned(),
                        human: human_any,
                    };
                }
                Err(message) => {
                    return ParseFlagOutcome::Usage {
                        message,
                        human: human_any,
                    };
                }
            },
            "--in-toto" => match take_path_value(args, &mut index, "--in-toto") {
                Ok(path) if in_toto.is_none() => in_toto = Some(path),
                Ok(_) => {
                    return ParseFlagOutcome::Usage {
                        message: "duplicate --in-toto flag".to_owned(),
                        human: human_any,
                    };
                }
                Err(message) => {
                    return ParseFlagOutcome::Usage {
                        message,
                        human: human_any,
                    };
                }
            },
            f if is_human_flag(f) => human = true,
            other => {
                return ParseFlagOutcome::Usage {
                    message: format!("unexpected argument: {other}"),
                    human: human_any,
                };
            }
        }
        index = index.saturating_add(1);
    }

    let Some(bundle) = bundle else {
        return ParseFlagOutcome::Usage {
            message: "missing required --bundle <file>".to_owned(),
            human: human_any,
        };
    };
    ParseFlagOutcome::Parsed(EvaluateArgs {
        bundle,
        out,
        in_toto,
        human,
    })
}

fn run_evaluate(args: &[OsString]) -> ExitCode {
    let parsed = match parse_evaluate_args(args) {
        ParseFlagOutcome::Parsed(parsed) => parsed,
        ParseFlagOutcome::Help { human } => {
            return emit_help(
                "evaluate",
                "axio evaluate --bundle <file> [--out <receipt.json>] [--in-toto <stmt.json>] [--human]",
                human,
            );
        }
        ParseFlagOutcome::Usage { message, human } => {
            return emit_cli_error("cli.usage", &message, human, EXIT_USAGE);
        }
    };

    let bytes = match read_bounded_file(&parsed.bundle) {
        Ok(bytes) => bytes,
        Err(err) => return emit_read_error(&err, &parsed.bundle, parsed.human),
    };
    let input = match parse_and_validate_input(&bytes) {
        Ok(input) => input,
        Err(err) => return emit_eval_error(&err.to_evaluation_error(), parsed.human),
    };

    match evaluate(&input) {
        EvaluationOutcome::Error(err) => emit_eval_error(&err, parsed.human),
        EvaluationOutcome::Receipt(receipt) => write_and_render_receipt(&input, &receipt, &parsed),
    }
}

fn write_and_render_receipt(
    input: &MergeInput,
    receipt: &MergeReceipt,
    parsed: &EvaluateArgs,
) -> ExitCode {
    let Ok(canonical_bytes) = encode_canonical_jcs(receipt) else {
        return emit_eval_error(
            &make_eval_error("invalid-input", "canonical.encode_failed"),
            parsed.human,
        );
    };

    if let Some(out_path) = &parsed.out
        && let Err(io_err) = fs::write(out_path, &canonical_bytes)
    {
        return emit_cli_error(
            "cli.io",
            &format!("failed to write {}: {io_err}", out_path.display()),
            parsed.human,
            EXIT_IO,
        );
    }

    if let Some(in_toto_path) = &parsed.in_toto {
        let Ok(statement) = build_in_toto_decision_statement(input, receipt) else {
            return emit_eval_error(
                &make_eval_error("invalid-input", "in_toto.encode_failed"),
                parsed.human,
            );
        };
        let Ok(stmt_bytes) = encode_canonical_jcs(&statement) else {
            return emit_eval_error(
                &make_eval_error("invalid-input", "in_toto.canonical_encode_failed"),
                parsed.human,
            );
        };
        if let Err(io_err) = fs::write(in_toto_path, &stmt_bytes) {
            return emit_cli_error(
                "cli.io",
                &format!("failed to write {}: {io_err}", in_toto_path.display()),
                parsed.human,
                EXIT_IO,
            );
        }
    }

    let status = if receipt.effective_eligibility {
        EXIT_OK
    } else {
        EXIT_NEGATIVE_OR_MISMATCH
    };

    if parsed.human {
        let explanation = explain_receipt(receipt);
        print_human_explanation(&explanation);
        ExitCode::from(status)
    } else {
        emit_canonical_stdout(receipt, status, false)
    }
}

fn parse_verify_args(args: &[OsString]) -> ParseFlagOutcome<VerifyArgs> {
    let human_any = has_human_flag(args);
    let mut bundle = None;
    let mut receipt = None;
    let mut human = false;
    let mut index = 0;

    while let Some(raw) = args.get(index) {
        let Some(flag) = raw.to_str() else {
            return ParseFlagOutcome::Usage {
                message: "non-UTF-8 flag in verify arguments".to_owned(),
                human: human_any,
            };
        };
        if is_help_flag(flag) {
            return ParseFlagOutcome::Help { human: human_any };
        }
        match flag {
            "--bundle" => match take_path_value(args, &mut index, "--bundle") {
                Ok(path) if bundle.is_none() => bundle = Some(path),
                Ok(_) => {
                    return ParseFlagOutcome::Usage {
                        message: "duplicate --bundle flag".to_owned(),
                        human: human_any,
                    };
                }
                Err(message) => {
                    return ParseFlagOutcome::Usage {
                        message,
                        human: human_any,
                    };
                }
            },
            "--receipt" => match take_path_value(args, &mut index, "--receipt") {
                Ok(path) if receipt.is_none() => receipt = Some(path),
                Ok(_) => {
                    return ParseFlagOutcome::Usage {
                        message: "duplicate --receipt flag".to_owned(),
                        human: human_any,
                    };
                }
                Err(message) => {
                    return ParseFlagOutcome::Usage {
                        message,
                        human: human_any,
                    };
                }
            },
            f if is_human_flag(f) => human = true,
            other => {
                return ParseFlagOutcome::Usage {
                    message: format!("unexpected argument: {other}"),
                    human: human_any,
                };
            }
        }
        index = index.saturating_add(1);
    }

    let (Some(bundle), Some(receipt)) = (bundle, receipt) else {
        return ParseFlagOutcome::Usage {
            message: "missing required --bundle <file> and --receipt <receipt.json>".to_owned(),
            human: human_any,
        };
    };
    ParseFlagOutcome::Parsed(VerifyArgs {
        bundle,
        receipt,
        human,
    })
}

fn detect_incomplete_or_redacted_bundle(
    bundle_bytes: &[u8],
    receipt_bytes: &[u8],
) -> Option<VerificationReport> {
    let value: Value = serde_json::from_slice(bundle_bytes).ok()?;
    let obj = value.as_object()?;

    let is_redacted = obj.get("redacted").and_then(Value::as_bool) == Some(true);
    let required_fields = ["subject", "context", "policy", "observations", "grant"];
    let missing_required = obj.get("schema").and_then(Value::as_str) == Some(INPUT_SCHEMA)
        && required_fields
            .iter()
            .any(|field| !obj.contains_key(*field));

    if !is_redacted && !missing_required {
        return None;
    }

    let reason = if is_redacted {
        "redacted bundle cannot perform complete replay".to_owned()
    } else {
        "incomplete bundle missing required fields for complete replay".to_owned()
    };

    Some(VerificationReport {
        verified: false,
        expected_digest: sha256_hex(receipt_bytes),
        actual_digest: String::new(),
        expected_byte_len: receipt_bytes.len(),
        actual_byte_len: 0,
        mismatch_reason: Some(reason),
    })
}

fn emit_verification_report(report: &VerificationReport, human: bool) -> ExitCode {
    let status = if report.verified {
        EXIT_OK
    } else {
        EXIT_NEGATIVE_OR_MISMATCH
    };
    if human {
        if report.verified {
            println!(
                "verified: receipt reproduced byte-for-byte (sha256: {})",
                report.actual_digest
            );
        } else {
            let reason = report
                .mismatch_reason
                .as_deref()
                .unwrap_or("receipt verification failed");
            println!("verification failed: {reason}");
        }
        ExitCode::from(status)
    } else {
        emit_canonical_stdout(report, status, false)
    }
}

fn run_verify(args: &[OsString]) -> ExitCode {
    let parsed = match parse_verify_args(args) {
        ParseFlagOutcome::Parsed(parsed) => parsed,
        ParseFlagOutcome::Help { human } => {
            return emit_help(
                "verify",
                "axio verify --bundle <file> --receipt <receipt.json> [--human]",
                human,
            );
        }
        ParseFlagOutcome::Usage { message, human } => {
            return emit_cli_error("cli.usage", &message, human, EXIT_USAGE);
        }
    };

    let bundle_bytes = match read_bounded_file(&parsed.bundle) {
        Ok(bytes) => bytes,
        Err(err) => return emit_read_error(&err, &parsed.bundle, parsed.human),
    };
    let receipt_bytes = match read_bounded_file(&parsed.receipt) {
        Ok(bytes) => bytes,
        Err(err) => return emit_read_error(&err, &parsed.receipt, parsed.human),
    };

    if let Some(refusal) = detect_incomplete_or_redacted_bundle(&bundle_bytes, &receipt_bytes) {
        return emit_verification_report(&refusal, parsed.human);
    }

    match verify_receipt(&bundle_bytes, &receipt_bytes) {
        Ok(report) => emit_verification_report(&report, parsed.human),
        Err(VerificationError::Input(input_err)) => {
            emit_eval_error(&input_err.to_evaluation_error(), parsed.human)
        }
        Err(VerificationError::InvalidReceipt { .. }) => emit_eval_error(
            &make_eval_error("invalid-input", "receipt.invalid"),
            parsed.human,
        ),
        Err(_) => emit_eval_error(
            &make_eval_error("invalid-input", "verification.failed"),
            parsed.human,
        ),
    }
}

fn parse_explain_args(args: &[OsString]) -> ParseFlagOutcome<ExplainArgs> {
    let human_any = has_human_flag(args);
    let mut receipt = None;
    let mut human = false;
    let mut index = 0;

    while let Some(raw) = args.get(index) {
        let Some(flag) = raw.to_str() else {
            return ParseFlagOutcome::Usage {
                message: "non-UTF-8 flag in explain arguments".to_owned(),
                human: human_any,
            };
        };
        if is_help_flag(flag) {
            return ParseFlagOutcome::Help { human: human_any };
        }
        match flag {
            "--receipt" => match take_path_value(args, &mut index, "--receipt") {
                Ok(path) if receipt.is_none() => receipt = Some(path),
                Ok(_) => {
                    return ParseFlagOutcome::Usage {
                        message: "duplicate --receipt flag".to_owned(),
                        human: human_any,
                    };
                }
                Err(message) => {
                    return ParseFlagOutcome::Usage {
                        message,
                        human: human_any,
                    };
                }
            },
            f if is_human_flag(f) => human = true,
            other => {
                return ParseFlagOutcome::Usage {
                    message: format!("unexpected argument: {other}"),
                    human: human_any,
                };
            }
        }
        index = index.saturating_add(1);
    }

    let Some(receipt) = receipt else {
        return ParseFlagOutcome::Usage {
            message: "missing required --receipt <receipt.json>".to_owned(),
            human: human_any,
        };
    };
    ParseFlagOutcome::Parsed(ExplainArgs { receipt, human })
}

fn parse_receipt_bytes(bytes: &[u8]) -> Result<MergeReceipt, (&'static str, &'static str)> {
    let receipt: MergeReceipt =
        serde_json::from_slice(bytes).map_err(|_| ("invalid-input", "receipt.invalid"))?;
    if receipt.schema != RECEIPT_SCHEMA
        || receipt.profile != MERGE_PROFILE
        || receipt.evaluator_semantics != EVALUATOR_SEMANTICS
        || receipt.result_kind != RESULT_KIND_RECEIPT
    {
        return Err(("unsupported-schema", "receipt.unsupported_schema"));
    }
    Ok(receipt)
}

fn print_human_explanation(explanation: &ReceiptExplanation) {
    println!("{}", explanation.summary);
    for ob in &explanation.obligations {
        println!("  - {}", ob.summary);
    }
}

fn run_explain(args: &[OsString]) -> ExitCode {
    let parsed = match parse_explain_args(args) {
        ParseFlagOutcome::Parsed(parsed) => parsed,
        ParseFlagOutcome::Help { human } => {
            return emit_help(
                "explain",
                "axio explain --receipt <receipt.json> [--human]",
                human,
            );
        }
        ParseFlagOutcome::Usage { message, human } => {
            return emit_cli_error("cli.usage", &message, human, EXIT_USAGE);
        }
    };

    let bytes = match read_bounded_file(&parsed.receipt) {
        Ok(bytes) => bytes,
        Err(err) => return emit_read_error(&err, &parsed.receipt, parsed.human),
    };
    let receipt = match parse_receipt_bytes(&bytes) {
        Ok(receipt) => receipt,
        Err((category, reason)) => {
            return emit_eval_error(&make_eval_error(category, reason), parsed.human);
        }
    };

    let explanation = explain_receipt(&receipt);
    if parsed.human {
        print_human_explanation(&explanation);
        ExitCode::from(EXIT_OK)
    } else {
        emit_canonical_stdout(&explanation, EXIT_OK, false)
    }
}

fn parse_diff_policy_args(args: &[OsString]) -> ParseFlagOutcome<DiffPolicyArgs> {
    let human_any = has_human_flag(args);
    let mut bundle = None;
    let mut batch = None;
    let mut to_policy = None;
    let mut human = false;
    let mut index = 0;

    while let Some(raw) = args.get(index) {
        let Some(flag) = raw.to_str() else {
            return ParseFlagOutcome::Usage {
                message: "non-UTF-8 flag in diff-policy arguments".to_owned(),
                human: human_any,
            };
        };
        if is_help_flag(flag) {
            return ParseFlagOutcome::Help { human: human_any };
        }
        match flag {
            "--bundle" => match take_path_value(args, &mut index, "--bundle") {
                Ok(path) if bundle.is_none() => bundle = Some(path),
                Ok(_) => {
                    return ParseFlagOutcome::Usage {
                        message: "duplicate --bundle flag".to_owned(),
                        human: human_any,
                    };
                }
                Err(message) => {
                    return ParseFlagOutcome::Usage {
                        message,
                        human: human_any,
                    };
                }
            },
            "--batch" => match take_path_value(args, &mut index, "--batch") {
                Ok(path) if batch.is_none() => batch = Some(path),
                Ok(_) => {
                    return ParseFlagOutcome::Usage {
                        message: "duplicate --batch flag".to_owned(),
                        human: human_any,
                    };
                }
                Err(message) => {
                    return ParseFlagOutcome::Usage {
                        message,
                        human: human_any,
                    };
                }
            },
            "--to-policy" => match take_path_value(args, &mut index, "--to-policy") {
                Ok(path) if to_policy.is_none() => to_policy = Some(path),
                Ok(_) => {
                    return ParseFlagOutcome::Usage {
                        message: "duplicate --to-policy flag".to_owned(),
                        human: human_any,
                    };
                }
                Err(message) => {
                    return ParseFlagOutcome::Usage {
                        message,
                        human: human_any,
                    };
                }
            },
            f if is_human_flag(f) => human = true,
            other => {
                return ParseFlagOutcome::Usage {
                    message: format!("unexpected argument: {other}"),
                    human: human_any,
                };
            }
        }
        index = index.saturating_add(1);
    }

    let target = match (bundle, batch) {
        (Some(path), None) => DiffTarget::Bundle(path),
        (None, Some(dir)) => DiffTarget::Batch(dir),
        (Some(_), Some(_)) => {
            return ParseFlagOutcome::Usage {
                message: "specify exactly one of --bundle <file> or --batch <dir>".to_owned(),
                human: human_any,
            };
        }
        (None, None) => {
            return ParseFlagOutcome::Usage {
                message: "missing required --bundle <file> or --batch <dir>".to_owned(),
                human: human_any,
            };
        }
    };
    let Some(to_policy) = to_policy else {
        return ParseFlagOutcome::Usage {
            message: "missing required --to-policy <policy.json>".to_owned(),
            human: human_any,
        };
    };
    ParseFlagOutcome::Parsed(DiffPolicyArgs {
        target,
        to_policy,
        human,
    })
}

fn parse_policy_bytes(bytes: &[u8]) -> Result<Policy, (&'static str, &'static str)> {
    let policy: Policy =
        serde_json::from_slice(bytes).map_err(|_| ("invalid-policy", "policy.invalid_json"))?;
    if policy.id.is_empty() || policy.semantics.is_empty() {
        return Err(("invalid-policy", "policy.validation_failed"));
    }
    Ok(policy)
}

fn print_human_policy_diff(report: &PolicyDiffReport) {
    println!(
        "policy diff: {} -> {} (ordinary_changed={}, effective_changed={})",
        report.from_policy_id,
        report.to_policy_id,
        report.ordinary_eligibility_changed,
        report.effective_eligibility_changed
    );
    if !report.added_obligations.is_empty() {
        println!(
            "  added obligations: {}",
            report.added_obligations.join(", ")
        );
    }
    if !report.removed_obligations.is_empty() {
        println!(
            "  removed obligations: {}",
            report.removed_obligations.join(", ")
        );
    }
    if !report.unestablished_obligations.is_empty() {
        println!(
            "  unestablished obligations: {}",
            report.unestablished_obligations.join(", ")
        );
    }
}

fn print_human_batch_diff(report: &BatchPolicyDiffReport) {
    println!(
        "batch policy diff -> {}: {} bundles ({} ordinary changed, {} effective changed, {} counterfactual errors)",
        report.to_policy_id,
        report.total_bundles,
        report.ordinary_changed_count,
        report.effective_changed_count,
        report.counterfactual_error_count
    );
    for item in &report.reports {
        print_human_policy_diff(item);
    }
}

fn run_diff_policy(args: &[OsString]) -> ExitCode {
    let parsed = match parse_diff_policy_args(args) {
        ParseFlagOutcome::Parsed(parsed) => parsed,
        ParseFlagOutcome::Help { human } => {
            return emit_help(
                "diff-policy",
                "axio diff-policy (--bundle <file> | --batch <dir>) --to-policy <policy.json> [--human]",
                human,
            );
        }
        ParseFlagOutcome::Usage { message, human } => {
            return emit_cli_error("cli.usage", &message, human, EXIT_USAGE);
        }
    };

    let policy_bytes = match read_bounded_file(&parsed.to_policy) {
        Ok(bytes) => bytes,
        Err(err) => return emit_read_error(&err, &parsed.to_policy, parsed.human),
    };
    let to_policy = match parse_policy_bytes(&policy_bytes) {
        Ok(policy) => policy,
        Err((category, reason)) => {
            return emit_eval_error(&make_eval_error(category, reason), parsed.human);
        }
    };

    match &parsed.target {
        DiffTarget::Bundle(bundle_path) => {
            run_diff_policy_single(bundle_path, &to_policy, parsed.human)
        }
        DiffTarget::Batch(dir_path) => run_diff_policy_batch(dir_path, &to_policy, parsed.human),
    }
}

fn run_diff_policy_single(bundle_path: &Path, to_policy: &Policy, human: bool) -> ExitCode {
    let bytes = match read_bounded_file(bundle_path) {
        Ok(bytes) => bytes,
        Err(err) => return emit_read_error(&err, bundle_path, human),
    };
    let input = match parse_and_validate_input(&bytes) {
        Ok(input) => input,
        Err(err) => return emit_eval_error(&err.to_evaluation_error(), human),
    };
    let Ok(report) = diff_policy(&input, to_policy) else {
        return emit_eval_error(
            &make_eval_error("invalid-input", "diff_policy.failed"),
            human,
        );
    };
    if let EvaluationOutcome::Error(err) = &report.to_outcome {
        return emit_eval_error(err, human);
    }
    if let EvaluationOutcome::Error(err) = &report.from_outcome {
        return emit_eval_error(err, human);
    }
    if human {
        print_human_policy_diff(&report);
        ExitCode::from(EXIT_OK)
    } else {
        emit_canonical_stdout(&report, EXIT_OK, false)
    }
}

fn run_diff_policy_batch(dir_path: &Path, to_policy: &Policy, human: bool) -> ExitCode {
    let entries = match fs::read_dir(dir_path) {
        Ok(entries) => entries,
        Err(io_err) => {
            return emit_cli_error(
                "cli.io",
                &format!("failed to read directory {}: {io_err}", dir_path.display()),
                human,
                EXIT_IO,
            );
        }
    };

    let mut json_paths = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            return emit_cli_error(
                "cli.io",
                &format!("failed to list entry in {}", dir_path.display()),
                human,
                EXIT_IO,
            );
        };
        let path = entry.path();
        if path.is_file() && path.extension().is_some_and(|ext| ext == "json") {
            json_paths.push(path);
        }
    }
    json_paths.sort();

    let mut bundles = Vec::with_capacity(json_paths.len());
    for path in &json_paths {
        let bytes = match read_bounded_file(path) {
            Ok(bytes) => bytes,
            Err(err) => return emit_read_error(&err, path, human),
        };
        match parse_and_validate_input(&bytes) {
            Ok(input) => bundles.push(input),
            Err(err) => return emit_eval_error(&err.to_evaluation_error(), human),
        }
    }

    let Ok(report) = diff_policy_batch(&bundles, to_policy) else {
        return emit_eval_error(
            &make_eval_error("invalid-input", "diff_policy.batch_failed"),
            human,
        );
    };

    if report.counterfactual_error_count > 0
        && let Some(EvaluationOutcome::Error(err)) =
            report
                .reports
                .iter()
                .find_map(|item| match &item.to_outcome {
                    err @ EvaluationOutcome::Error(_) => Some(err),
                    EvaluationOutcome::Receipt(_) => None,
                })
    {
        return emit_eval_error(err, human);
    }

    if human {
        print_human_batch_diff(&report);
        ExitCode::from(EXIT_OK)
    } else {
        emit_canonical_stdout(&report, EXIT_OK, false)
    }
}
