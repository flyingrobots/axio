//! RFC III §3 requires the original evidence even when release v1 verifies.
//! AX01's independently saved examples supply both decisions and receipt digests.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "incorrect synthetic inputs should fail at the exact fixture field"
)]

mod distribution_fixtures;

use axio_adapters::distribution::{
    BindingError, DistributionError, ReplayBundle, ReplayError, TrustedCapture,
    evaluate_distribution, replay_distribution,
};
use axio_core::{encode_canonical_jcs, verify_release_bytes};
use distribution_fixtures::{COMPLETE, MISSING, capture, files, fixture, replace_once};
use std::collections::BTreeMap;

const POSITIVE_INPUT: &[u8] = fixture!("complete/release-input.json");
const POSITIVE_RECEIPT: &[u8] = fixture!("complete/release-receipt.json");
const NEGATIVE_INPUT: &[u8] = fixture!("missing-windows/release-input.json");
const NEGATIVE_RECEIPT: &[u8] = fixture!("missing-windows/release-receipt.json");

// Pins are fixed independently of the documents handed to the replay function.
fn historical_capture() -> TrustedCapture<'static> {
    let pins = capture(COMPLETE);
    assert_eq!(
        pins.record_sha256,
        "eb877ea292e0d179996db0c97259e100adf9e79bda3847de94b0195c8fdac422"
    );
    pins
}

fn negative_capture() -> TrustedCapture<'static> {
    let pins = capture(MISSING);
    assert_eq!(
        pins.record_sha256,
        "6d479bbbdf950d8c46b720864c71dfc998dbdc9867d4ce46477d7eba41e651a0"
    );
    pins
}

macro_rules! contract {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../../../", $name)).as_slice(),
        )
    };
}

fn retained<'a>(record: &'a [u8], input: &'a [u8], receipt: &'a [u8]) -> ReplayBundle<'a> {
    let source = files(record);
    ReplayBundle {
        documents: BTreeMap::from([
            ("candidate.json", source.candidate),
            ("snapshot.json", source.snapshot),
            ("expected-keys.json", source.expected_keys),
            ("record.json", source.record),
            ("release-input.json", input),
            ("release-receipt.json", receipt),
            contract!("contracts/v1/README.md"),
            contract!("contracts/v1/obligation-registry.json"),
            contract!("contracts/v1/release-input.schema.json"),
            contract!("contracts/v1/release-receipt.schema.json"),
            contract!("docs/rfc/portable-distribution/eligibility.md"),
            contract!("docs/rfc/portable-distribution/mapping.md"),
        ]),
        artifacts: source.artifacts,
    }
}

fn positive<'a>() -> ReplayBundle<'a> {
    retained(COMPLETE, POSITIVE_INPUT, POSITIVE_RECEIPT)
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn complete_original_evidence_reproduces_both_positive_decisions() {
    let replay = replay_distribution(&positive(), &historical_capture()).unwrap();
    let receipt = replay.evaluation.receipt;
    assert!(receipt.ordinary_eligibility);
    assert!(receipt.effective_eligibility);
    assert_eq!(encode_canonical_jcs(&receipt).unwrap(), POSITIVE_RECEIPT);
    assert_eq!(replay.evaluation.rows.len(), 30);
    assert!(replay.verification.verified);
    assert_eq!(replay.verification.verified_artifacts.len(), 6);
    assert_eq!(
        replay.verification.actual_receipt_digest,
        "c31a0fd00ef4479e166b7c81a26324a77e10a8ab56b83a4db45ab87a837d36b4"
    );
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn missing_windows_report_replays_as_verified_but_ineligible() {
    let bundle = retained(MISSING, NEGATIVE_INPUT, NEGATIVE_RECEIPT);
    let replay = replay_distribution(&bundle, &negative_capture()).unwrap();
    let receipt = replay.evaluation.receipt;
    assert!(!receipt.ordinary_eligibility);
    assert!(!receipt.effective_eligibility);
    assert_eq!(encode_canonical_jcs(&receipt).unwrap(), NEGATIVE_RECEIPT);
    assert_eq!(replay.evaluation.missing_inventory, ["windows"]);
    assert!(replay.verification.verified);
    assert_eq!(replay.verification.verified_artifacts.len(), 6);
    assert_eq!(
        replay.verification.actual_receipt_digest,
        "5664a50539567de0dfbfb1fe5fa01cd8d03ea44acca448d0582d7d7b3c15f2c2"
    );
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn removing_any_required_document_identifies_the_incomplete_replay() {
    let documents = positive().documents;
    assert_eq!(documents.len(), 12);
    let mut unidentified = Vec::new();
    for missing in documents.keys() {
        let mut bundle = positive();
        bundle.documents.remove(missing).unwrap();
        if !matches!(
            replay_distribution(&bundle, &historical_capture()),
            Err(ReplayError::Incomplete { name }) if name == *missing
        ) {
            unidentified.push(*missing);
        }
    }
    assert!(
        unidentified.is_empty(),
        "unidentified missing documents {unidentified:?}"
    );
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn a_negative_decision_still_needs_the_original_report() {
    let mut bundle = retained(MISSING, NEGATIVE_INPUT, NEGATIVE_RECEIPT);
    bundle.documents.remove("record.json").unwrap();
    assert!(matches!(
        replay_distribution(&bundle, &negative_capture()),
        Err(ReplayError::Incomplete {
            name: "record.json"
        })
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn missing_payload_prevents_replay_even_for_the_negative_report() {
    let mut bundle = retained(MISSING, NEGATIVE_INPUT, NEGATIVE_RECEIPT);
    bundle.artifacts.remove("windows").unwrap();
    assert!(matches!(
        replay_distribution(&bundle, &negative_capture()),
        Err(ReplayError::Incomplete { name: "payload" })
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn equal_length_payload_replacement_breaks_the_candidate_binding() {
    let mut bundle = positive();
    bundle.artifacts.insert("windows", b"Windows");
    assert!(matches!(
        replay_distribution(&bundle, &historical_capture()),
        Err(ReplayError::Reconstruction(DistributionError::Binding(
            BindingError::PayloadMismatch
        )))
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn mapping_bytes_must_match_the_historical_contract_pin() {
    const MAPPING: &str = "docs/rfc/portable-distribution/mapping.md";
    let mut bundle = positive();
    bundle.documents.insert(MAPPING, b"newer mapping");
    assert!(matches!(
        replay_distribution(&bundle, &historical_capture()),
        Err(ReplayError::ContractMismatch { name: MAPPING })
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn redacted_inline_evidence_cannot_be_recovered_from_the_projection() {
    let redacted = replace_once(
        COMPLETE,
        r#""evidence":{"unresolved":0,"violations":0},"#,
        "",
    );
    let bundle = retained(&redacted, POSITIVE_INPUT, POSITIVE_RECEIPT);
    assert!(matches!(
        replay_distribution(&bundle, &historical_capture()),
        Err(ReplayError::Reconstruction(DistributionError::Binding(
            BindingError::RecordMismatch
        )))
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn equivalent_json_cannot_replace_the_original_observation_bytes() {
    let changed = [COMPLETE, b"\n"].concat();
    let bundle = retained(&changed, POSITIVE_INPUT, POSITIVE_RECEIPT);
    assert!(matches!(
        replay_distribution(&bundle, &historical_capture()),
        Err(ReplayError::Reconstruction(DistributionError::Binding(
            BindingError::RecordMismatch
        )))
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn another_receipt_for_the_same_subject_cannot_replace_the_decision() {
    let bundle = retained(MISSING, NEGATIVE_INPUT, POSITIVE_RECEIPT);
    assert!(matches!(
        replay_distribution(&bundle, &negative_capture()),
        Err(ReplayError::ReceiptMismatch)
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn noncanonical_receipt_bytes_do_not_reproduce() {
    let padded = [POSITIVE_RECEIPT, b"\n"].concat();
    let bundle = retained(COMPLETE, POSITIVE_INPUT, &padded);
    assert!(matches!(
        replay_distribution(&bundle, &historical_capture()),
        Err(ReplayError::ReceiptMismatch)
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn changing_either_eligibility_field_invalidates_the_historical_receipt() {
    for field in ["ordinary_eligibility", "effective_eligibility"] {
        let changed = replace_once(
            NEGATIVE_RECEIPT,
            &format!("\"{field}\":false"),
            &format!("\"{field}\":true"),
        );
        let bundle = retained(MISSING, NEGATIVE_INPUT, &changed);
        assert!(
            matches!(
                replay_distribution(&bundle, &negative_capture()),
                Err(ReplayError::ReceiptMismatch)
            ),
            "replaced {field}"
        );
    }
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn a_valid_release_pair_does_not_substitute_for_the_original_projection() {
    let bundle = retained(MISSING, POSITIVE_INPUT, POSITIVE_RECEIPT);
    let artifacts = bundle
        .artifacts
        .iter()
        .map(|(name, bytes)| ((*name).to_owned(), bytes.to_vec()))
        .collect();
    assert!(
        verify_release_bytes(POSITIVE_INPUT, POSITIVE_RECEIPT, &artifacts)
            .unwrap()
            .verified
    );
    assert!(matches!(
        replay_distribution(&bundle, &negative_capture()),
        Err(ReplayError::ProjectionMismatch)
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn omitted_null_is_a_change_to_the_projected_fields() {
    let changed = replace_once(POSITIVE_INPUT, ",\n  \"grant\": null", "");
    let bundle = retained(COMPLETE, &changed, POSITIVE_RECEIPT);
    assert!(matches!(
        replay_distribution(&bundle, &historical_capture()),
        Err(ReplayError::ProjectionMismatch)
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn duplicate_projected_fields_fail_strict_wire_validation() {
    let changed = replace_once(
        POSITIVE_INPUT,
        "\"grant\": null",
        "\"grant\":null,\"grant\":null",
    );
    let bundle = retained(COMPLETE, &changed, POSITIVE_RECEIPT);
    assert!(matches!(
        replay_distribution(&bundle, &historical_capture()),
        Err(ReplayError::InvalidProjection(_))
    ));
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn later_withdrawal_refuses_a_fresh_evaluation_without_changing_history() {
    let history = historical_capture();
    let mut later = historical_capture();
    later.withdrawn = &["fixture-collector"];
    assert!(matches!(
        evaluate_distribution(&files(COMPLETE), &later),
        Err(DistributionError::Binding(BindingError::Withdrawn))
    ));
    let replay = replay_distribution(&positive(), &history).unwrap();
    assert_eq!(
        encode_canonical_jcs(&replay.evaluation.receipt).unwrap(),
        POSITIVE_RECEIPT
    );
}

#[test]
#[ignore = "AX04 red checkpoint pending offline replay"]
fn a_different_trusted_cut_cannot_be_silently_replaced_by_the_bundle() {
    let mut pins = historical_capture();
    pins.cut = 19;
    assert!(matches!(
        replay_distribution(&positive(), &pins),
        Err(ReplayError::Reconstruction(DistributionError::Binding(
            BindingError::CutMismatch
        )))
    ));
}
