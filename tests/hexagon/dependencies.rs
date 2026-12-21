//! Observe the locked host Cargo graph and direct Python import statements.

use serde_json::json;
use std::{collections::BTreeSet, fs, process::Command};
use tempfile::TempDir;

pub(crate) fn dependencies(package: &str) -> BTreeSet<String> {
    let output = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--offline",
            "--locked",
            "--package",
            package,
            "--edges",
            "normal,build",
            "--prefix",
            "none",
            "--format",
            "{p}",
            "--color",
            "never",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let names: BTreeSet<_> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| line.split_whitespace().next().unwrap().to_owned())
        .collect();
    assert!(names.contains(package));
    println!(
        "{}",
        json!({"probe": "cargo-tree", "package": package, "dependencies": names})
    );
    names
}

pub(crate) fn checker_imports(source: &str) -> BTreeSet<String> {
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("checker.py"), source).unwrap();
    let output = super::files::python(root.path())
        .args(["-c", include_str!("imports.py")])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let names = serde_json::from_slice(&output.stdout).unwrap();
    println!(
        "{}",
        json!({
            "probe": "python-imports", "source_sha256": super::digest(source.as_bytes()), "imports": names,
        })
    );
    names
}
