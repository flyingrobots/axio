//! Offline evidence binding for the AX01 distribution fixtures.
//!
//! The AX01 README and each case's join.json specify the one-based rows.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "fixture corruption should fail loudly at the mismatched field"
)]

use axio_adapters::distribution::{
    BindingError, DistributionFiles, KeyBinding, TrustedCapture, bind_distribution,
};
use axio_core::{InputError, encode_canonical_jcs, sha256_hex};
use serde_json::{Value, json};
use std::collections::BTreeMap;

macro_rules! fixture {
    ($path:literal) => {
        include_bytes!(concat!(
            "../../../docs/rfc/portable-distribution/fixtures/",
            $path
        ))
        .as_slice()
    };
}

const COMPLETE: &[u8] = fixture!("complete/record.json");
const MISSING: &[u8] = fixture!("missing-windows/record.json");
const POLICY_ID: &str =
    "ax-policy/1:1ac2f0ea25ad23151b741743dd55541ec9dea25ce53e6c0cf4ad86888ce1185e";

fn files(record: &[u8]) -> DistributionFiles<'_> {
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
fn capture(record: &[u8]) -> TrustedCapture<'static> {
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
fn replace_once(original: &[u8], from: &str, to: &str) -> Vec<u8> {
    let text = std::str::from_utf8(original).unwrap();
    let replaced = text.replacen(from, to, 1);
    assert_ne!(text, replaced, "missing fixture token {from}");
    replaced.into_bytes()
}

fn refusal(record: &[u8]) -> BindingError {
    bind_distribution(&files(record), &capture(record)).unwrap_err()
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn current_capture_binds_every_required_key() {
    let join: Value = serde_json::from_slice(fixture!("complete/join.json")).unwrap();
    let report = bind_distribution(&files(COMPLETE), &capture(COMPLETE)).unwrap();
    assert_eq!(report.rows.len(), 30);
    assert_eq!(report.subject.id, capture(COMPLETE).subject_id);
    assert_eq!(report.record, COMPLETE);
    assert_eq!(join["record_sha256"], report.record_digest);
    assert_eq!(report.missing_inventory, Vec::<String>::new());
    assert!(matches!(report.rows[3], KeyBinding::Excluded));
    assert_eq!(
        report
            .rows
            .iter()
            .filter(|row| matches!(row, KeyBinding::Bound(_)))
            .count(),
        29
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn producer_attempt_is_independent_of_collection_attempt() {
    let report = bind_distribution(&files(COMPLETE), &capture(COMPLETE)).unwrap();
    assert_eq!(report.collector_attempt, 1);
    // Expected rows 7–9 are the three installations.
    for (expected, row, attempt, tick) in [(7, 6, 7, 14), (8, 14, 2, 17), (9, 22, 1, 19)] {
        assert!(
            matches!(&report.rows[expected - 1], KeyBinding::Bound(observation)
            if observation.row == row && observation.producer == "fixture-runner"
            && observation.attempt == attempt && observation.tick == tick
            && observation.repeats.is_empty())
        );
    }
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn repeated_linux_observations_leave_every_windows_key_unknown() {
    let join: Value = serde_json::from_slice(fixture!("missing-windows/join.json")).unwrap();
    let report = bind_distribution(&files(MISSING), &capture(MISSING)).unwrap();
    assert_eq!(report.missing_inventory, ["windows"]);
    let unknown: Vec<_> = report
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| matches!(row, KeyBinding::Unknown))
        .map(|(index, _)| index + 1)
        .collect();
    assert_eq!(unknown, [9, 12, 15, 18, 21, 24, 27, 30]);
    assert!(matches!(&report.rows[6], KeyBinding::Bound(observation)
        if observation.row == 6 && observation.repeats == [22]));
    assert_eq!(join["record_sha256"], report.record_digest);
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn binding_preserves_adverse_evidence_for_later_evaluation() {
    let record = replace_once(COMPLETE, r#""after":"planned""#, r#""after":"empty""#);
    let report = bind_distribution(&files(&record), &capture(&record)).unwrap();
    assert!(matches!(&report.rows[21], KeyBinding::Bound(observation)
        if observation.evidence == json!({"before":"empty","after":"empty","exit":0})));
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn a_different_build_cannot_reuse_the_subject() {
    let mut submitted = files(COMPLETE);
    let changed = replace_once(submitted.candidate, r#""b1""#, r#""b2""#);
    submitted.candidate = &changed;
    assert_eq!(
        bind_distribution(&submitted, &capture(COMPLETE)).unwrap_err(),
        BindingError::SubjectMismatch
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn a_record_for_another_subject_is_refused() {
    let changed = replace_once(COMPLETE, "ax-subject/1:83", "ax-subject/1:73");
    assert_eq!(refusal(&changed), BindingError::SubjectMismatch);
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn the_producer_cannot_edit_the_policy() {
    let mut submitted = files(COMPLETE);
    let changed = replace_once(submitted.snapshot, "fixture-auditor", "fixture-other");
    submitted.snapshot = &changed;
    assert_eq!(
        bind_distribution(&submitted, &capture(COMPLETE)).unwrap_err(),
        BindingError::PolicyMismatch
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn expected_keys_are_pinned_outside_the_report() {
    let mut submitted = files(COMPLETE);
    let changed = replace_once(submitted.expected_keys, "installed-create", "preview");
    submitted.expected_keys = &changed;
    assert_eq!(
        bind_distribution(&submitted, &capture(COMPLETE)).unwrap_err(),
        BindingError::ExpectedKeysMismatch
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn changing_only_the_external_expected_keys_pin_blocks_binding() {
    let mut trusted = capture(COMPLETE);
    trusted.expected_keys_sha256 =
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    assert_eq!(
        bind_distribution(&files(COMPLETE), &trusted).unwrap_err(),
        BindingError::ExpectedKeysMismatch
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn a_substituted_same_size_binary_fails_byte_verification() {
    let mut submitted = files(COMPLETE);
    submitted.artifacts.insert("windows", b"WINDOWS");
    assert_eq!(
        bind_distribution(&submitted, &capture(COMPLETE)).unwrap_err(),
        BindingError::PayloadMismatch
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn missing_payload_is_distinct_from_an_adverse_observation() {
    let mut submitted = files(COMPLETE);
    submitted.artifacts.remove("windows");
    assert_eq!(
        bind_distribution(&submitted, &capture(COMPLETE)).unwrap_err(),
        BindingError::PayloadUnavailable
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn an_extra_payload_cannot_extend_the_release() {
    let mut submitted = files(COMPLETE);
    submitted.artifacts.insert("unlisted", b"unlisted");
    assert_eq!(
        bind_distribution(&submitted, &capture(COMPLETE)).unwrap_err(),
        BindingError::PayloadMismatch
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn exact_record_pin_detects_even_json_whitespace_changes() {
    let changed = replace_once(COMPLETE, r#""format": "#, r#""format":  "#);
    assert_eq!(
        bind_distribution(&files(&changed), &capture(COMPLETE)).unwrap_err(),
        BindingError::RecordMismatch
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn inventory_claim_references_the_actual_submitted_names() {
    let changed = replace_once(COMPLETE, r#""linux", "macos""#, r#""linux", "osx""#);
    assert_eq!(refusal(&changed), BindingError::InventoryDigestMismatch);
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn the_evaluation_cut_cannot_be_moved_by_replay() {
    let mut trusted = capture(COMPLETE);
    trusted.cut = 21;
    assert_eq!(
        bind_distribution(&files(COMPLETE), &trusted).unwrap_err(),
        BindingError::CutMismatch
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn a_current_policy_digest_does_not_extend_expired_approval() {
    let mut policy: Value = serde_json::from_slice(fixture!("snapshot.json")).unwrap();
    policy["authority"]["valid_ticks"] = json!([10, 19]);
    let snapshot = encode_canonical_jcs(&policy).unwrap();
    let policy_id = format!("ax-policy/1:{}", sha256_hex(&snapshot));
    let record = replace_once(COMPLETE, capture(COMPLETE).policy_id, &policy_id);
    let mut submitted = files(&record);
    submitted.snapshot = &snapshot;
    let trusted = TrustedCapture {
        policy_id: &policy_id,
        ..capture(&record)
    };
    assert_eq!(
        bind_distribution(&submitted, &trusted).unwrap_err(),
        BindingError::ExpiredAuthority
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn the_snapshot_issuer_must_match_external_authority() {
    let mut trusted = capture(COMPLETE);
    trusted.issuer = "other-authority";
    assert_eq!(
        bind_distribution(&files(COMPLETE), &trusted).unwrap_err(),
        BindingError::IssuerMismatch
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn withdrawal_overrides_historical_producer_membership() {
    let mut trusted = capture(COMPLETE);
    trusted.withdrawn = &["fixture-runner"];
    assert_eq!(
        bind_distribution(&files(COMPLETE), &trusted).unwrap_err(),
        BindingError::Withdrawn
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn only_the_authorized_collector_can_supply_a_record() {
    let changed = replace_once(COMPLETE, "fixture-collector", "fixture-auditor");
    assert_eq!(refusal(&changed), BindingError::CollectorMismatch);
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn the_collection_attempt_must_match_the_capture() {
    let mut trusted = capture(COMPLETE);
    trusted.collector_attempt = 2;
    assert_eq!(
        bind_distribution(&files(COMPLETE), &trusted).unwrap_err(),
        BindingError::CollectionAttemptMismatch
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn roster_membership_does_not_replace_the_required_participant() {
    let changed = replace_once(COMPLETE, "fixture-auditor", "fixture-runner");
    assert_eq!(
        refusal(&changed),
        BindingError::ParticipantMismatch { row: 2 }
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn a_different_scenario_cannot_fill_a_required_key() {
    let changed = replace_once(COMPLETE, "installed-create", "preview");
    assert_eq!(refusal(&changed), BindingError::UnknownKey { row: 10 });
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn a_global_null_dimension_is_not_a_wildcard() {
    let changed = replace_once(COMPLETE, r#""license",null"#, r#""license","linux""#);
    assert_eq!(refusal(&changed), BindingError::UnknownKey { row: 3 });
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn stale_observations_are_not_admitted() {
    let changed = replace_once(COMPLETE, r#""tick":14"#, r#""tick":9"#);
    assert_eq!(refusal(&changed), BindingError::OutsideWindow { row: 6 });
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn observations_after_collection_are_refused() {
    let changed = replace_once(COMPLETE, r#""tick": 20"#, r#""tick": 18"#);
    assert_eq!(refusal(&changed), BindingError::OutsideWindow { row: 1 });
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn attempts_cannot_be_negative() {
    let changed = replace_once(COMPLETE, r#""attempt":7"#, r#""attempt":-1"#);
    assert_eq!(refusal(&changed), BindingError::InvalidAttempt { row: 6 });
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn distinct_attempts_for_one_key_are_not_repeats() {
    let changed = replace_once(MISSING, r#""attempt":7"#, r#""attempt":8"#);
    assert_eq!(
        refusal(&changed),
        BindingError::AmbiguousObservation { row: 22 }
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn a_reserialized_repeat_cannot_claim_byte_identity() {
    let changed = replace_once(MISSING, r#""attempt":7"#, r#""attempt": 7"#);
    assert_eq!(
        refusal(&changed),
        BindingError::NonCanonicalObservation { row: 6 }
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn a_record_cannot_name_another_policy() {
    let changed = replace_once(
        COMPLETE,
        POLICY_ID,
        &format!("ax-policy/1:{}", "0".repeat(64)),
    );
    assert_eq!(refusal(&changed), BindingError::PolicyMismatch);
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn undeclared_record_fields_are_refused() {
    let changed = replace_once(COMPLETE, r#""format":"#, r#""approved":true,"format":"#);
    let error = refusal(&changed);
    assert!(
        matches!(error, BindingError::Input(InputError::Validation { .. })),
        "{error:?}"
    );
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn unsupported_record_versions_are_refused_explicitly() {
    let changed = replace_once(COMPLETE, "ax01-fixture/1", "ax01-fixture/2");
    assert_eq!(refusal(&changed), BindingError::UnsupportedVersion);
}

#[test]
#[ignore = "AX02 red until distribution binding is implemented"]
fn duplicate_evidence_members_fail_strict_decoding() {
    let changed = replace_once(COMPLETE, r#""exit":0"#, r#""exit":0,"exit":0"#);
    assert_eq!(
        refusal(&changed),
        BindingError::Input(InputError::DuplicateKey {
            key: "exit".to_owned()
        })
    );
}
