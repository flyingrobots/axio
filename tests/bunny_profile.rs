//! Offline binding of Axio v1 admission and receipt bytes to Bunny's exact policy.

use std::process::Command;

use axio_core::{encode_value_jcs, parse_strict_json_value, sha256_hex};
use serde::Deserialize;
use serde_json::Value;

// flyingrobots/bunny@b95c4fbd7ffabe95e44bd60cde8021b780ba0879
// crates/bunny-num/corpus/binary64_finite_v1.jsonl, unmodified Apache-2.0 data.
const CORPUS: &str = "tests/fixtures/bunny/binary64_finite_v1.jsonl";
const SHA256: &str = "acd9e2988e66048aab5f1aa5d616d68ea4b5089bf0c01361407ec90785ea7559";

#[derive(Deserialize)]
struct Vector {
    profile: String,
    literal: String,
    policy: String,
    outcome: String,
    canonical: Option<String>,
}

type Case = (String, Option<String>);

fn project(vector: Vector) -> Case {
    // Only an exact integer token in the *v1* range may cross this boundary.
    // The constants here are independent of either implementation under test.
    let admitted = vector.outcome == "exact"
        && vector
            .literal
            .parse::<i64>()
            .is_ok_and(|number| (-9_007_199_254_740_991..=9_007_199_254_740_991).contains(&number));
    let expected = admitted.then(|| {
        let text = vector.canonical.as_deref().expect("Bunny exact text");
        match text
            .strip_suffix(".0")
            .expect("Bunny integral canonical text")
        {
            "-0" => "0".to_owned(),
            integer => integer.to_owned(),
        }
    });
    (vector.literal, expected)
}

fn cases() -> Vec<Case> {
    let source = std::fs::read_to_string(CORPUS).expect("pinned Bunny corpus");
    assert_eq!(sha256_hex(source.as_bytes()), SHA256, "Bunny corpus drift");
    let mut cases: Vec<_> = source
        .lines()
        .map(|line| serde_json::from_str::<Vector>(line).expect("Bunny conformance row"))
        .filter(|vector| vector.policy == "exact")
        .map(|vector| {
            assert_eq!(vector.profile, "bunny.binary64.finite/v1");
            project(vector)
        })
        .collect();
    assert_eq!(cases.len(), 48, "exact policy coverage");
    // Axio-specific boundary cases missing from Bunny's shared corpus.
    cases.extend([
        ("9007199254740991".into(), Some("9007199254740991".into())),
        ("-9007199254740991".into(), Some("-9007199254740991".into())),
        ("-9007199254740992".into(), None),
        ("-9007199254740994".into(), None),
    ]);
    cases
}

#[test]
fn rust_v1_admission_and_canonical_bytes_match_the_profile() {
    for (literal, expected) in cases() {
        let parsed = parse_strict_json_value(literal.as_bytes())
            .ok()
            .map(|value| encode_value_jcs(&value).expect("admitted v1 number must encode"));
        assert_eq!(parsed, expected, "v1 admission of {literal:?}");
        // Also reach the encoder directly when strict admission refused the token.
        let bytes = serde_json::from_str::<Value>(&literal)
            .ok()
            .and_then(|value| encode_value_jcs(&value).ok());
        assert_eq!(bytes, expected, "Rust canonical bytes for {literal:?}");
    }
}

#[test]
fn independent_v1_verifiers_match_the_profile() {
    let cases = cases();
    let result = Command::new("python3")
        .args(["-I", "-B", "tests/bunny_verifiers.py"])
        .args(cases.iter().map(|(token, _)| token))
        .output()
        .expect("run Python 3 stdlib verifiers");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let actual: Vec<[Option<String>; 2]> =
        serde_json::from_slice(&result.stdout).expect("two verifier results per case");
    assert_eq!(actual.len(), cases.len());
    for ((literal, expected), [merge, release]) in cases.into_iter().zip(actual) {
        assert_eq!(merge, expected, "merge canonical bytes for {literal:?}");
        assert_eq!(release, expected, "release canonical bytes for {literal:?}");
    }
}
