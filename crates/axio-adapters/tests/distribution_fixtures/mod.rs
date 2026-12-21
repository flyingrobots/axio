//! Independent AX01 inputs shared by the binding and projection suites.

use axio_adapters::distribution::{DistributionFiles, TrustedCapture};
use axio_core::sha256_hex;
use std::collections::BTreeMap;

macro_rules! fixture {
    ($path:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/rfc/portable-distribution/fixtures/",
            $path
        ))
        .as_slice()
    };
}
pub(super) use fixture;

pub(super) const COMPLETE: &[u8] = fixture!("complete/record.json");
pub(super) const MISSING: &[u8] = fixture!("missing-windows/record.json");
pub(super) const POLICY_ID: &str =
    "ax-policy/1:1ac2f0ea25ad23151b741743dd55541ec9dea25ce53e6c0cf4ad86888ce1185e";

pub(super) fn files(record: &[u8]) -> DistributionFiles<'_> {
    DistributionFiles {
        candidate: fixture!("candidate.json"),
        expected_keys: fixture!("expected-keys.json"),
        snapshot: fixture!("snapshot.json"),
        record,
        artifacts: BTreeMap::from([
            ("archive", fixture!("artifacts/archive")),
            ("contract", fixture!("artifacts/contract")),
            ("linux", fixture!("artifacts/linux")),
            ("macos", fixture!("artifacts/macos")),
            ("package", fixture!("artifacts/package")),
            ("windows", fixture!("artifacts/windows")),
        ]),
    }
}

// AX01 Table 3.2 pins the subject and policy independently of the producer.
// Tests supply the digest of the exact capture they intend to admit.
pub(super) fn capture(record: &[u8]) -> TrustedCapture<'static> {
    TrustedCapture {
        subject_id: "ax-subject/1:83c63488d49420626f9f7600d2761ecb2cb9494d95e1382fb24a1ec2ebf4a70a",
        policy_id: POLICY_ID,
        expected_keys_sha256: "2ca76d7d61f43dc3e0caee4b47fb74899f3a15d5ce7e42348cf55c673297be8f",
        record_sha256: sha256_hex(record),
        issuer: "fixture-authority",
        collector: "fixture-collector",
        collector_attempt: 1,
        cut: 20,
        withdrawn: &[],
    }
}

// Preserve the bytes of every untouched observation, including repeat rows.
pub(super) fn replace_once(original: &[u8], from: &str, to: &str) -> Vec<u8> {
    let text = std::str::from_utf8(original).unwrap();
    let replaced = text.replacen(from, to, 1);
    assert_ne!(text, replaced, "missing fixture token {from}");
    replaced.into_bytes()
}
