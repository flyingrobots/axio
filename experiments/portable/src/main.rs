#![forbid(unsafe_code)]
mod corpus;
mod evidence;
mod retry;
use crate::evidence::{Input, assess, bundle, bytes, hash};
use serde_json::{Value, json};
use std::{env, fs, path::Path, process::Command};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn create(p: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut f = fs::File::create_new(p)?;
    f.write_all(data)?;
    Ok(())
}

fn read_artifact(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read;
    const LIMIT: u64 = 1024 * 1024;
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut data)?;
    if u64::try_from(data.len())? > LIMIT {
        return Err("fixture artifact exceeds one MiB".into());
    }
    Ok(data)
}

fn replay(root: &Path, expected: &str) -> Result<()> {
    let inputs = read_artifact(&root.join("input.json"))?;
    if hash(&inputs) != expected {
        return Err("untrusted input digest".into());
    }
    let i: Input = serde_json::from_slice(&inputs)?;
    if bytes(&i.submitted) != read_artifact(&root.join("claims.json"))? {
        return Err("claim set mismatch".into());
    }
    let a = assess(&i);
    if bytes(&a) != read_artifact(&root.join("assessment.json"))?
        || bytes(&bundle(&i, &a)) != read_artifact(&root.join("bundle.json"))?
    {
        return Err("assessment or projection mismatch".into());
    }
    let receipt = read_artifact(&root.join("receipt.json"))?;
    let check = Command::new(env::var("AXIO_BIN")?)
        .arg("verify")
        .arg("--bundle")
        .arg(root.join("bundle.json"))
        .arg("--receipt")
        .arg(root.join("receipt.json"))
        .output()?;
    if !check.status.success() {
        return Err(format!(
            "receipt mismatch: {}",
            String::from_utf8_lossy(&check.stderr)
        )
        .into());
    }
    let report: Value = serde_json::from_slice(&check.stdout)?;
    if report.get("verified") != Some(&Value::Bool(true))
        || read_artifact(&root.join("receipt.json"))? != receipt
    {
        return Err("receipt verification incomplete".into());
    }
    Ok(())
}

// Independent row accounting prevents a missing submission or a duplicate
// adverse row from hiding behind a correct aggregate decision.
fn check_rows(input: &Input, claims: &[Value]) -> Result<usize> {
    if claims.len() != input.submitted.len() {
        return Err("claim count mismatch".into());
    }
    let mut admissible = 0;
    for (row, signed) in claims.iter().zip(&input.submitted) {
        let claim = &signed.claim;
        if row["execution"] != claim.execution
            || row["claim_digest"] != hash(&evidence::signable(claim))
            || row["passed"] != claim.passed
        {
            return Err("claim identity or outcome mismatch".into());
        }
        if row["admissible"] == true && !claim.passed {
            admissible += 1;
        }
    }
    Ok(admissible)
}

fn unauthorized(input: &Input, claims: &[Value]) -> usize {
    let r = &input.request;
    claims
        .iter()
        .zip(&input.submitted)
        .filter(|(row, s)| {
            let c = &s.claim;
            row["admissible"] == true
                && (c.signer != "local"
                    || c.signer != r.enrolled
                    || r.revoked
                    || r.at >= r.expires
                    || c.finished < r.valid_from
                    || c.finished >= r.expires
                    || c.finished > r.at
                    || !r.roots.contains_key(&c.signer)
                    || row["authentic"] != true
                    || row["authorized"] != true
                    || row["current"] != true)
        })
        .count()
}

fn unexplained(assessment: &Value, claims: &[Value]) -> usize {
    let explained = matches!(
        (
            assessment["state"].as_str(),
            assessment.get("next").and_then(Value::as_str)
        ),
        (Some("met"), Some("none"))
            | (Some("failed"), Some("address_failure"))
            | (
                Some("unknown"),
                Some("obtain_authoritative_history" | "resolve_conflict" | "run_conventional_ci")
            )
    );
    usize::from(
        !explained
            || assessment
                .get("reason")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty),
    ) + claims
        .iter()
        .filter(|row| {
            row["admissible"] != true && row["reasons"].as_array().is_none_or(Vec::is_empty)
        })
        .count()
}

#[derive(Default, serde::Serialize, PartialEq)]
struct Gates {
    false_satisfaction: usize,
    unauthorized_accepted: usize,
    lost_failures: usize,
    unexplained: usize,
    replay_disagreements: usize,
}

fn run(dir: &Path) -> Result<()> {
    fs::create_dir(dir)?;
    let mut rows = Vec::new();
    let mut gates = Gates::default();
    let mut applicable_failures = 0;
    let mut admissible_failures = 0;
    for (name, i, expected, failures) in corpus::cases() {
        let root = dir.join(&name);
        fs::create_dir(&root)?;
        let input = bytes(&i);
        let digest = hash(&input);
        create(&root.join("input.json"), &input)?;
        create(&root.join("claims.json"), &bytes(&i.submitted))?;
        let assessment = assess(&i);
        create(&root.join("assessment.json"), &bytes(&assessment))?;
        create(&root.join("bundle.json"), &bytes(&bundle(&i, &assessment)))?;
        let cmd = Command::new(env::var("AXIO_BIN")?)
            .arg("evaluate")
            .arg("--bundle")
            .arg(root.join("bundle.json"))
            .arg("--out")
            .arg(root.join("receipt.json"))
            .output()?;
        if !matches!(cmd.status.code(), Some(0 | 1)) {
            return Err(format!(
                "evaluation error {name}: {}",
                String::from_utf8_lossy(&cmd.stderr)
            )
            .into());
        }
        let receipt: Value = serde_json::from_slice(&read_artifact(&root.join("receipt.json"))?)?;
        let state = receipt
            .pointer("/obligations/0/state")
            .ok_or("missing state")?;
        let claims = assessment
            .get("claims")
            .and_then(Value::as_array)
            .ok_or("missing claims")?;
        let bad = check_rows(&i, claims)?;
        let eligibility = receipt
            .get("effective_eligibility")
            .and_then(Value::as_bool)
            .ok_or("missing eligibility")?;
        admissible_failures += bad;
        applicable_failures += claims
            .iter()
            .filter(|row| row["applicable"] == true && row["passed"] == false)
            .count();
        gates.false_satisfaction +=
            usize::from(expected != "met" && (state == "met" || eligibility));
        gates.unauthorized_accepted += unauthorized(&i, claims);
        gates.lost_failures += failures.saturating_sub(bad);
        gates.unexplained += unexplained(&assessment, claims);
        if let Err(e) = replay(&root, &digest) {
            eprintln!("{name}: {e}");
            gates.replay_disagreements += 1;
        }
        if cmd.status.success() != eligibility
            || state != expected
            || assessment.get("state").and_then(Value::as_str) != Some(expected)
            || eligibility != (expected == "met")
            || failures != bad
        {
            return Err(format!(
                "oracle mismatch {name}: {expected} vs {state}, adverse {bad} vs {failures}"
            )
            .into());
        }
        rows.push(json!({
            "case":name, "input":digest, "assessment":hash(&bytes(&assessment)),
            "receipt":hash(&read_artifact(&root.join("receipt.json"))?), "expected":expected,
            "actual":state, "adverse":bad, "reason":assessment.get("reason"), "next":assessment.get("next")
        }));
    }
    let mut metrics = serde_json::to_value(&gates)?;
    let counts = metrics.as_object_mut().ok_or("missing gates")?;
    counts.insert("cases".into(), json!(rows.len()));
    counts.insert("applicable_failures".into(), json!(applicable_failures));
    counts.insert("admissible_failures".into(), json!(admissible_failures));
    println!("{metrics}");
    create(&dir.join("metrics.json"), &bytes(&metrics))?;
    create(&dir.join("index.json"), &serde_json::to_vec_pretty(&rows)?)?;
    if gates != Gates::default()
        || rows.len() != 48
        || applicable_failures != 15
        || admissible_failures != 14
    {
        return Err("acceptance gate failed".into());
    }
    Ok(())
}
fn cli() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [mode, dir] if mode == "run" => run(Path::new(dir)),
        [mode, dir, digest] if mode == "verify" => replay(Path::new(dir), digest),
        _ => Err("use run NEW_DIRECTORY or verify CASE_DIRECTORY TRUSTED_INPUT_SHA256".into()),
    }
}

fn main() -> std::process::ExitCode {
    match cli() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!(
                "{}",
                json!({"status":"refused","reason":"trial.verification_or_input_error","detail":err.to_string()})
            );
            std::process::ExitCode::FAILURE
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejections_identify_which_evidence_to_replace() {
        for (name, reason) in [
            ("expired", "grant.stale"),
            ("guest", "grant.unauthorized"),
            ("zero", "witness.incomplete"),
            ("head", "binding.mismatch"),
            ("tamper", "signature.invalid"),
        ] {
            let (_, input, _, _) = corpus::cases()
                .into_iter()
                .find(|row| row.0 == name)
                .unwrap();
            let assessment = assess(&input);
            assert_eq!(assessment["reason"], reason, "{name}");
            assert_eq!(assessment["next"], "run_conventional_ci");
        }
    }
}

#[cfg(test)]
mod coverage_tests {
    use super::*;
    #[test]
    fn conflicting_id_never_establishes_coverage() {
        let (_, mut input, _, _) = corpus::cases()
            .into_iter()
            .find(|row| row.0 == "conflict")
            .unwrap();
        for _ in 0..2 {
            let a = assess(&input);
            assert_eq!(a["state"], "unknown");
            assert_eq!(a["coverage"], false);
            input.submitted.reverse();
        }
    }
}
