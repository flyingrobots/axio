//! Native Axio command binding, discovery and evidence.
#![forbid(unsafe_code)]

mod cli;
mod corpus;
mod filesystem;
pub mod generated;
mod inputs;

use generated::ResultRef;
use parley_vous::{
    Adapter, AdapterError,
    bridge::{HookAction, HookReply, HookRequest},
};
use serde_json::{Value, json};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(subcommand) = args.get(1).and_then(|arg| arg.to_str())
        && matches!(
            subcommand,
            "evaluate"
                | "evaluate-filesystem"
                | "verify"
                | "explain"
                | "diff-policy"
                | "evaluate-release"
                | "verify-release"
                | "reconcile-release"
        )
    {
        return cli::run(&args);
    }
    ExitCode::from(run().unwrap_or(4))
}

fn run() -> Result<u8, Box<dyn std::error::Error>> {
    let [check] = generated::COMMANDS else {
        return Err("expected one command".into());
    };
    let [result] = check.emits else {
        return Err("expected one result".into());
    };
    if check.args_type != "CheckArgs"
        || check.network
        || check.human
        || generated::VERSION != env!("CARGO_PKG_VERSION")
    {
        return Err("unsupported command contract".into());
    }
    let schema: Value = serde_json::from_str(include_str!("../schemas/check.json"))?;
    let tool = check
        .declaration(&["<cwd>/docs/m0/**"], &[], generated::lifecycle(), |_| {
            Some(schema.clone())
        })
        .ok_or("invalid declaration")?;
    let (argv, rejected) = arguments();
    let inputs = if rejected {
        vec![]
    } else {
        inputs::PATHS.map(|path| json!({"path":path})).to_vec()
    };
    let config =
        serde_json::from_value(json!({"argv":argv,"humanRenderer":{"slot":1},"inputs":inputs}))?;
    let mut adapter = Adapter::with_callbacks(|_, request| Ok::<_, ()>(render(request)))?;
    let handled = adapter.run(&tool, &config, |api, run| {
        let outcome = if rejected {
            Outcome::Rejected
        } else if let Some(snapshot) = inputs::acquire(api, run)? {
            Outcome::Checked(corpus::check(&snapshot))
        } else {
            Outcome::RecordingFailed
        };
        emit(api, run, result, &outcome)
    })?;
    let status = match (handled.end, handled.close) {
        (Some(end), Some(close)) if close.outcome.code == "run.closed" => end.status,
        (None, None) if handled.start.stderr_refused != Some(true) => handled.start.status,
        _ => None,
    };
    Ok(status.and_then(|code| u8::try_from(code).ok()).unwrap_or(4))
}

// Only recognized tokens cross the writer boundary. A rejected argument still
// belongs to the declared command, but its value must never reach the receipt.
fn arguments() -> (Vec<String>, bool) {
    let mut argv = Vec::new();
    let mut domain = Vec::new();
    let mut human = false;
    let mut discovery = false;
    for arg in std::env::args_os().skip(1) {
        // The empty token cannot name a Wesley command.
        let token = arg.into_string().unwrap_or_default();
        match token.as_str() {
            word if !human && generated::human_flag(word) => human = true,
            "--help" | "-h" | "--schema" if !discovery => discovery = true,
            _ => domain.push(token.clone()),
        }
        argv.push(token);
    }
    if domain.is_empty() {
        if !discovery {
            argv.push("--help".to_owned());
        }
        return (argv, false);
    }
    if generated::parse(&domain).is_some() {
        return (argv, false);
    }

    // Keep at most one known command and renderer switch for failed runs.
    let mut keep_command = true;
    argv.retain(|arg| match arg.as_str() {
        word if generated::human_flag(word) => std::mem::take(&mut human),
        name if generated::lookup(name).is_some() => std::mem::take(&mut keep_command),
        _ => false,
    });
    argv.push("invalid".to_owned());
    (argv, true)
}

enum Outcome {
    Rejected,
    RecordingFailed,
    Checked(Result<usize, corpus::Refusal>),
}

fn emit(
    api: &mut Adapter,
    run: u32,
    result: &ResultRef,
    outcome: &Outcome,
) -> Result<u8, AdapterError> {
    let (status, cases, reason) = match outcome {
        Outcome::Checked(Ok(count)) => (0, *count, json!("verified")),
        Outcome::Rejected => (2, 0, json!("arguments")),
        Outcome::RecordingFailed => (2, 0, json!("recording")),
        Outcome::Checked(Err(reason)) => (1, 0, json!(reason)),
    };
    let event = serde_json::from_value(json!({
        "record":{"event":"result","_schema":{"id":result.id,"version":result.version},
        "canon":generated::FINGERPRINT,
        "ok":status==0,"cases":cases,"reason":reason},
        "route":"stdout"
    }))?;
    if status == 2 {
        let (code, problem, remedy) = match outcome {
            Outcome::RecordingFailed => (
                "axio.recording",
                "The writer could not record all input observations.",
                "Inspect the receipt before retrying.",
            ),
            _ => (
                "axio.arguments",
                "Expected the check command without operands.",
                "Run axio check --help for usage.",
            ),
        };
        let error = serde_json::from_value(json!({
            "record":{"event":"error","_schema":{"id":"parley-vous.error","version":"1.0.0"},
            "code":code,"problem":problem,"remedy":remedy},"route":"stderr"
        }))?;
        if api.emit(run, &error)?.outcome.code != "write.written" {
            return Ok(4);
        }
    }
    Ok(if api.emit(run, &event)?.outcome.code == "write.written" {
        status
    } else {
        4
    })
}

fn render(request: HookRequest) -> HookReply {
    let line = request.record;
    let text = match line.get("event").and_then(Value::as_str) {
        Some("command") => Some(format!(
            "axio {} [--human]  {}",
            line.get("name").and_then(Value::as_str).unwrap_or_default(),
            line.get("intent")
                .and_then(Value::as_str)
                .unwrap_or_default()
        )),
        Some("schema") => Some(format!(
            "  {} @ {}",
            line.get("id").and_then(Value::as_str).unwrap_or_default(),
            line.get("version")
                .and_then(Value::as_str)
                .unwrap_or_default()
        )),
        Some("result") if line.get("ok") == Some(&Value::Bool(true)) => Some(format!(
            "Verified {} M0 cases",
            line.get("cases").unwrap_or(&Value::Null)
        )),
        Some("result") => Some(format!(
            "Check failed ({})",
            line.get("reason")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        )),
        _ => None,
    };
    HookReply {
        contract: request.contract,
        action: if text.is_some() {
            HookAction::Render
        } else {
            HookAction::DefaultProse
        },
        text,
        record: None,
        diagnostic: None,
    }
}
