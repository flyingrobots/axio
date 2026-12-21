//! Supply only public files to separate, environment-cleared evaluation and verification processes.

use super::digest;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::LazyLock,
};
use tempfile::TempDir;

pub(crate) struct Evaluation {
    pub(crate) status: Option<i32>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) receipt: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Verifier {
    Axio,
    Python,
}

fn isolated(executable: &Path, dir: &Path) -> Command {
    let empty = dir.join("empty-bin");
    fs::create_dir(&empty).unwrap();
    let mut cmd = Command::new(executable);
    cmd.current_dir(dir).env_clear().env("PATH", empty);
    cmd
}

fn axio(dir: &Path) -> Command {
    isolated(Path::new(env!("CARGO_BIN_EXE_axio")), dir)
}

// Resolve platform launchers once before removing PATH. Only the interpreter sees the test inputs.
pub(super) fn python(dir: &Path) -> Command {
    static INTERPRETER: LazyLock<PathBuf> = LazyLock::new(|| {
        let output = Command::new("python3")
            .args(["-I", "-S", "-B", "-c", "import sys; print(sys.executable)"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let path = PathBuf::from(String::from_utf8(output.stdout).unwrap().trim());
        assert!(path.is_absolute());
        path
    });
    let mut cmd = isolated(&INTERPRETER, dir);
    cmd.args(["-I", "-S", "-B"]);
    cmd
}

pub(crate) fn isolated_evaluation(wire: &[u8]) -> Evaluation {
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("input.json"), wire).unwrap();
    let output = axio(root.path())
        .args([
            "evaluate-release",
            "--bundle",
            "input.json",
            "--out",
            "receipt.json",
        ])
        .output()
        .unwrap();
    let path = root.path().join("receipt.json");
    let receipt = path.try_exists().unwrap().then(|| fs::read(path).unwrap());
    let status = output.status.code();
    println!(
        "{}",
        json!({
            "probe": "evaluate-release", "input_sha256": digest(wire), "exit": status,
            "receipt_sha256": receipt.as_deref().map(digest),
            "result": serde_json::from_slice::<Value>(receipt.as_deref().unwrap_or(&output.stderr)).unwrap(),
        })
    );
    Evaluation {
        status,
        stdout: output.stdout,
        stderr: output.stderr,
        receipt,
    }
}

fn stage_payloads(dir: &Path) {
    let artifacts = dir.join("artifacts");
    fs::create_dir(&artifacts).unwrap();
    for file in fs::read_dir("docs/rfc/portable-distribution/fixtures/artifacts").unwrap() {
        let file = file.unwrap();
        assert!(file.file_type().unwrap().is_file());
        fs::copy(file.path(), artifacts.join(file.file_name())).unwrap();
    }
}

fn independent_verifier(dir: &Path) -> Command {
    fs::write(dir.join("verify.py"), crate::PYTHON).unwrap();
    fs::write(
        dir.join("obligation-registry.json"),
        include_bytes!("../../contracts/v1/obligation-registry.json"),
    )
    .unwrap();
    let mut cmd = python(dir);
    cmd.args(["verify.py", "--json", "--allow-ineligible"]);
    cmd
}

pub(crate) fn verify(checker: Verifier, wire: &[u8], receipt: &[u8]) -> (Option<i32>, Value) {
    let root = TempDir::new().unwrap();
    let dir = root.path();
    fs::write(dir.join("input.json"), wire).unwrap();
    fs::write(dir.join("receipt.json"), receipt).unwrap();
    stage_payloads(dir);
    let mut cmd = match checker {
        Verifier::Axio => {
            let mut cmd = axio(dir);
            cmd.arg("verify-release");
            cmd
        }
        Verifier::Python => independent_verifier(dir),
    };
    let output = cmd
        .args([
            "--bundle",
            "input.json",
            "--receipt",
            "receipt.json",
            "--artifacts-dir",
            "artifacts",
        ])
        .output()
        .unwrap();
    let status = output.status.code();
    let bytes = if output.stdout.is_empty() {
        &output.stderr
    } else {
        &output.stdout
    };
    let report = serde_json::from_slice(bytes).unwrap();
    println!(
        "{}",
        json!({
            "probe": format!("{checker:?}"), "input_sha256": digest(wire),
            "receipt_sha256": digest(receipt), "exit": status, "report": report,
        })
    );
    (status, report)
}
