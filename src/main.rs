//! Native Axio command binding, discovery and evidence.
#![forbid(unsafe_code)]

mod corpus;
mod inputs;

use parley_vous::{
    Adapter, AdapterError,
    bridge::{
        DeclaredCommand, DeclaredEffects, DeclaredType, HookAction, HookReply, HookRequest,
        ToolDeclaration,
    },
};
use serde_json::{Value, json};
use std::process::ExitCode;
use wesley_cli_canon::{CanonV1, CommandSpec, ResultRef, fingerprint_v1};

fn main() -> ExitCode {
    ExitCode::from(run().unwrap_or(4))
}

fn run() -> Result<u8, Box<dyn std::error::Error>> {
    let ir = wesley_core::lower_schema_sdl(include_str!("../schemas/axio.graphql"))?;
    let canon = wesley_cli_lowering::lower_ir(&ir)?;
    let [check] = canon.commands.as_slice() else {
        return Err("expected one command".into());
    };
    let [result] = check.emits.as_slice() else {
        return Err("expected one result".into());
    };
    if check.args_type != "CheckArgs"
        || check.network
        || !check.flags.is_empty()
        || !check.positionals.is_empty()
        || canon.tool.version != env!("CARGO_PKG_VERSION")
    {
        return Err("unsupported command contract".into());
    }
    let tool = declaration(&canon, check, result)?;
    let fingerprint = fingerprint_v1(&canon)?;
    let (argv, rejected) = arguments(check);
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
        emit(api, run, result, &fingerprint, &outcome)
    })?;
    let status = match (handled.end, handled.close) {
        (Some(end), Some(close)) if close.outcome.code == "run.closed" => end.status,
        (None, None) if handled.start.stderr_refused != Some(true) => handled.start.status,
        _ => None,
    };
    Ok(status.and_then(|code| u8::try_from(code).ok()).unwrap_or(4))
}

fn declaration(
    canon: &CanonV1,
    check: &CommandSpec,
    result: &ResultRef,
) -> serde_json::Result<ToolDeclaration> {
    let mut emits: Vec<_> = ["run.bootstrap", "warning", "end"]
        .iter()
        .map(|name| DeclaredType {
            id: format!("parley-vous.{name}"),
            version: "1.0.0".to_owned(),
            schema: None,
        })
        .collect();
    emits.push(DeclaredType {
        id: result.id.clone(),
        version: result.version.clone(),
        schema: Some(serde_json::from_str(include_str!("../schemas/check.json"))?),
    });
    Ok(ToolDeclaration {
        tool: canon.tool.name.clone(),
        version: canon.tool.version.clone(),
        retention: None,
        commands: vec![DeclaredCommand {
            name: check.id.clone(),
            intent: check.intent.clone(),
            effects: DeclaredEffects {
                reads: vec!["<cwd>/docs/m0/**".to_owned()],
                writes: vec![],
                network: check.network,
                idempotent: check.idempotent,
            },
            secrets: vec![],
            emits,
            errors: None,
        }],
    })
}

// Only recognized tokens cross the writer boundary. A rejected argument still
// belongs to the declared command, but its value must never reach the receipt.
fn arguments(check: &CommandSpec) -> (Vec<String>, bool) {
    let mut argv = Vec::new();
    let mut rejected = false;
    let mut human = false;
    let mut discovery = false;
    let mut found = false;
    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some(flag @ ("--human" | "--humanize")) if !human => {
                human = true;
                argv.push(flag.to_owned());
            }
            Some(flag @ ("--help" | "-h" | "--schema")) if !discovery => {
                discovery = true;
                argv.push(flag.to_owned());
            }
            Some(name) if !found && name == check.id => {
                found = true;
                argv.push(check.id.clone());
            }
            _ => rejected = true,
        }
    }
    if !found && !rejected && !discovery {
        argv.push("--help".to_owned());
    }
    if rejected {
        argv.retain(|arg| matches!(arg.as_str(), "--human" | "--humanize") || *arg == check.id);
        argv.push("invalid".to_owned());
    }
    (argv, rejected)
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
    fingerprint: &str,
    outcome: &Outcome,
) -> Result<u8, AdapterError> {
    let (status, cases, reason) = match outcome {
        Outcome::Checked(Ok(count)) => (0, *count, json!("verified")),
        Outcome::Rejected => (2, 0, json!("arguments")),
        Outcome::RecordingFailed => (2, 0, json!("recording")),
        Outcome::Checked(Err(reason)) => (1, 0, json!(reason)),
    };
    let event = serde_json::from_value(json!({
        "record":{"event":"result","_schema":result,"canon":fingerprint,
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
