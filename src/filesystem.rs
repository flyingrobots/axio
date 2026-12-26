//! Offline evaluation of the Keep retention campaign. No packet path is opened.
mod cases;
mod input;
mod placement;

use axio_core::{encode_canonical_jcs, encode_value_jcs};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, ffi::OsString, io::Write, process::ExitCode};

type Check<T> = Result<T, &'static str>;

pub(crate) fn run(args: &[OsString]) -> ExitCode {
    let [a, plan, b, pin, c, bundle] = args else {
        return usage();
    };
    if a != "--plan" || b != "--plan-blake3" || c != "--bundle" {
        return usage();
    }
    match evaluate(plan, pin, bundle) {
        Ok((bytes, status)) => {
            let mut output = std::io::stdout().lock();
            if output
                .write_all(&bytes)
                .and_then(|()| output.flush())
                .is_ok()
            {
                ExitCode::from(status)
            } else {
                ExitCode::from(4)
            }
        }
        Err(message) => {
            eprintln!("filesystem evaluation error: {message}");
            ExitCode::from(2)
        }
    }
}

fn usage() -> ExitCode {
    eprintln!("axio evaluate-filesystem --plan FILE --plan-blake3 HEX --bundle FILE");
    ExitCode::from(3)
}

fn evaluate(plan: &OsString, pin: &OsString, bundle: &OsString) -> Check<(Vec<u8>, u8)> {
    let plan = &input::read(plan, 65536)?;
    let trusted = digest(plan)?;
    if pin.to_str() != Some(&trusted) {
        return Err("plan digest mismatch");
    }
    input::validate_plan(plan)?;
    let packet = &input::read(bundle, axio_core::MAX_INPUT_BYTES)?;
    let mut findings = Findings::default();
    let index = input::index(packet, &mut findings)?;
    let files = &packet["files"];
    let embedded = files.get("plan.json").ok_or("plan")?;
    for field in ["candidate_binary", "candidate_commit", "policy", "profile"] {
        findings.equal("", field, embedded.get(field), &plan[field]);
    }
    findings.equal("", "plan", files.get("plan.json"), plan);
    findings.equal(
        "",
        "plan_blake3",
        packet.get("plan_blake3"),
        &json!(trusted),
    );
    placement::check(packet, plan, &mut findings)?;
    cases::check(packet, plan, &trusted, &index, &mut findings)?;
    let status = if findings.0.is_empty() {
        "ELIGIBLE"
    } else if findings.0.iter().any(|r| r.class == "VIOLATED") {
        "VIOLATED"
    } else {
        "INCOMPLETE"
    };
    // Only contradict an explicit success claim when we have positive evidence of a violation.
    if status == "VIOLATED" && packet["summary"] == "ELIGIBLE" {
        findings.add("", "summary", "false-success");
    }
    let receipt = json!({
        "schema": "axio.filesystem.receipt/1",
        "evaluator": "axio.filesystem/1",
        "subject": {"commit": plan["candidate_commit"], "binary": plan["candidate_binary"]},
        "plan": trusted,
        "policy": plan["policy"],
        "index": digest(&packet["index"])?,
        "bundle": digest(packet)?,
        "run": packet["run"],
        "status": status,
        "reasons": findings.0
    });
    Ok((
        encode_canonical_jcs(&receipt).map_err(|_| "receipt encoding")?,
        u8::from(status != "ELIGIBLE"),
    ))
}

fn digest(value: &Value) -> Check<String> {
    let bytes = encode_value_jcs(value).map_err(|_| "canonical encoding")?;
    Ok(blake3::hash(bytes.as_bytes()).to_hex().to_string())
}

#[derive(Serialize, PartialEq, Eq, PartialOrd, Ord)]
struct Reason {
    case: String,
    field: String,
    code: &'static str,
    class: &'static str,
}
#[derive(Default)]
struct Findings(BTreeSet<Reason>);
impl Findings {
    fn add(&mut self, case: &str, field: &str, code: &'static str) {
        self.0.insert(Reason {
            case: case.into(),
            field: field.into(),
            code,
            class: if code == "missing" {
                "INCOMPLETE"
            } else {
                "VIOLATED"
            },
        });
    }
    fn equal(&mut self, case: &str, field: &str, actual: Option<&Value>, expected: &Value) {
        match actual {
            None => self.add(case, field, "missing"),
            Some(v) if v != expected => self.add(case, field, "mismatch"),
            _ => {}
        }
    }
}
