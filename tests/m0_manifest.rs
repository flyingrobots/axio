//! Offline verification of the frozen M0.2 experiment manifest and charter.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails loudly"
)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path};
use tempfile::TempDir;

const REQUIRED_FIXTURES: [&str; 5] = [
    "docs/m0/cases.csv",
    "docs/m0/evidence.csv",
    "docs/m0/grants.csv",
    "docs/m0/policies.csv",
    "docs/m0/provider.json",
];

const REQUIRED_DIAGNOSTICS: [&str; 9] = [
    "rename-fixture-identifiers",
    "reorder-observations",
    "freshness-lower-boundary",
    "freshness-upper-boundary",
    "same-attempt-contradiction",
    "grant-subject-mismatch",
    "grant-issuer-unauthorized",
    "integration-candidate-change",
    "repeated-canonical-bytes",
];

fn verify_fixture_digests(root: &Path, manifest: &Value) -> Result<(), String> {
    let fixtures = manifest["fixtures"]
        .as_object()
        .ok_or_else(|| "manifest.fixtures must be an object".to_owned())?;
    if fixtures.len() != REQUIRED_FIXTURES.len() {
        return Err(format!(
            "expected {} pinned fixtures, found {}",
            REQUIRED_FIXTURES.len(),
            fixtures.len()
        ));
    }
    for rel in REQUIRED_FIXTURES {
        let expected = fixtures
            .get(rel)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("missing digest for {rel}"))?;
        let bytes = fs::read(root.join(rel)).map_err(|err| format!("read {rel}: {err}"))?;
        let actual = hex::encode(Sha256::digest(&bytes));
        if actual != expected {
            return Err(format!(
                "digest mismatch for {rel}: expected {expected}, got {actual}"
            ));
        }
    }
    Ok(())
}

#[test]
fn manifest_pins_all_five_m0_fixture_digests_and_charter_rules() {
    let manifest_bytes =
        fs::read("experiments/m0/manifest.json").expect("experiments/m0/manifest.json must exist");
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).expect("manifest.json must be valid JSON");

    assert_eq!(
        manifest["budget_hours"].as_u64(),
        Some(18),
        "M0.2 budget must be pinned to 18 whole hours"
    );
    assert_eq!(
        manifest["encoding"].as_str(),
        Some("rfc8785-jcs"),
        "experimental canonical encoding must be rfc8785-jcs"
    );

    verify_fixture_digests(Path::new("."), &manifest)
        .expect("all five docs/m0 fixture digests must match");

    let diagnostics = manifest["unscored_diagnostics"]
        .as_array()
        .expect("unscored_diagnostics must be an array");
    let ids: BTreeMap<&str, bool> = diagnostics
        .iter()
        .filter_map(|entry| entry["id"].as_str().map(|id| (id, true)))
        .collect();
    for required in REQUIRED_DIAGNOSTICS {
        assert!(
            ids.contains_key(required),
            "missing required unscored diagnostic {required}"
        );
    }

    let charter = fs::read_to_string("experiments/m0/README.md")
        .expect("experiments/m0/README.md must exist");
    for required_phrase in [
        "18 human-hours",
        "Regorus executing Rego",
        "RFC 8785",
        "semantic equivalence",
        "repeatability",
        "cross-implementation",
        "provider.json",
    ] {
        assert!(
            charter.contains(required_phrase),
            "experiments/m0/README.md must document {required_phrase:?}"
        );
    }
}

#[test]
fn mutated_provider_or_csv_fails_manifest_digest_verification() {
    let manifest_bytes =
        fs::read("experiments/m0/manifest.json").expect("experiments/m0/manifest.json must exist");
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).expect("manifest.json must be valid JSON");

    for target in ["docs/m0/provider.json", "docs/m0/cases.csv"] {
        let dir = TempDir::new().expect("tempdir");
        fs::create_dir_all(dir.path().join("docs/m0")).expect("create docs/m0");
        for rel in REQUIRED_FIXTURES {
            fs::copy(rel, dir.path().join(rel)).expect("copy fixture");
        }
        let path = dir.path().join(target);
        let mut bytes = fs::read(&path).expect("read copied fixture");
        bytes.push(b'\n');
        fs::write(&path, bytes).expect("mutate fixture");

        let err = verify_fixture_digests(dir.path(), &manifest)
            .expect_err("mutated fixture must fail manifest verification");
        assert!(
            err.contains(target),
            "error should name {target}, got: {err}"
        );
    }
}
