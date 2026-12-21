//! AX03 truth table for the offline portable distribution projection.
//!
//! RFC III §2 supplies the dispositions. The AX01 saved joins, v1 inputs and
//! canonical receipts are independent expectations, never evaluation inputs.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "a malformed synthetic fixture should fail at the mismatched field"
)]

mod distribution_fixtures;

use axio_adapters::distribution::{
    BindingError, DistributionError, DistributionEvaluation, KeyDisposition, bind_distribution,
    evaluate_distribution,
};
use axio_core::{CollectionState, ObligationState, encode_canonical_jcs, sha256_hex};
use distribution_fixtures::{COMPLETE, MISSING, POLICY_ID, capture, files, fixture, replace_once};
use serde_json::{Value, json};

fn evaluate(record: &[u8]) -> DistributionEvaluation {
    evaluate_distribution(&files(record), &capture(record))
        .expect("offline distribution evaluation")
}

// One canonical object per line, as required by the AX01 fixture protocol.
fn edited_record(edit: impl FnOnce(&mut Vec<Value>)) -> Vec<u8> {
    let (header, _) = std::str::from_utf8(COMPLETE)
        .unwrap()
        .split_once("\"observations\": [")
        .unwrap();
    let mut original: Value = serde_json::from_slice(COMPLETE).unwrap();
    let rows = original["observations"].as_array_mut().unwrap();
    edit(rows);
    let lines = rows
        .iter()
        .map(|row| String::from_utf8(encode_canonical_jcs(row).unwrap()).unwrap())
        .collect::<Vec<_>>()
        .join(",\n");
    format!("{header}\"observations\": [\n{lines}\n]}}").into_bytes()
}

fn assert_hold(result: &DistributionEvaluation, family: &str, state: ObligationState) {
    let obligation = result
        .receipt
        .obligations
        .iter()
        .find(|o| o.id == family)
        .unwrap();
    assert_eq!(obligation.state, state);
    assert!(!result.receipt.ordinary_eligibility);
    assert!(!result.receipt.effective_eligibility);
    assert!(result.receipt.exception.is_none());
}

fn assert_fixture(record: &[u8], join: &[u8], bundle: &[u8], receipt: &[u8]) {
    let result = evaluate(record);
    let expected: Value = serde_json::from_slice(join).unwrap();
    assert_eq!(result.record_digest, expected["record_sha256"]);
    assert_eq!(
        json!(result.missing_inventory),
        expected["missing_inventory"]
    );
    assert_eq!(result.rows.len(), 30);
    assert_eq!(expected["rows"].as_array().unwrap().len(), 30);
    for (row, wanted) in result.rows.iter().zip(expected["rows"].as_array().unwrap()) {
        assert_eq!(row.expected_row, wanted[0]);
        assert_eq!(json!(row.observation_rows), wanted[1]);
        let first: Vec<_> = row.observation_rows.iter().take(1).copied().collect();
        assert_eq!(row.current_rows, first);
        let (state, reason) = match &row.disposition {
            KeyDisposition::Met => ("met", "observation.matches"),
            KeyDisposition::Missing => ("unknown", "observation.missing"),
            KeyDisposition::InventoryMismatch => ("failed", "inventory.mismatch"),
            KeyDisposition::Excluded { .. } => ("excluded", "policy.excluded"),
            _ => ("unexpected", "unexpected"),
        };
        assert_eq!(state, wanted[2]);
        assert_eq!(reason, wanted[3]);
    }
    let expected_input: Value = serde_json::from_slice(bundle).unwrap();
    assert_eq!(json!(result.input), expected_input);
    assert_eq!(encode_canonical_jcs(&result.receipt).unwrap(), receipt);
}

#[test]
fn unchanged_refusals_reproduce_the_complete_release_fixture() {
    assert_fixture(
        COMPLETE,
        fixture!("complete/join.json"),
        fixture!("complete/release-input.json"),
        fixture!("complete/release-receipt.json"),
    );
}

#[test]
fn repeated_linux_successes_preserve_the_missing_windows_fixture() {
    assert_fixture(
        MISSING,
        fixture!("missing-windows/join.json"),
        fixture!("missing-windows/release-input.json"),
        fixture!("missing-windows/release-receipt.json"),
    );
}

#[test]
fn excluded_vendor_approval_leaves_vendor_coverage_required() {
    let record = edited_record(|rows| rows[1]["evidence"]["vendors"] = json!(1));
    let result = evaluate(&record);
    let policy: Value = serde_json::from_slice(fixture!("snapshot.json")).unwrap();
    assert_eq!(result.input.policy.id, POLICY_ID);
    assert_eq!(
        result.rows[3].disposition,
        KeyDisposition::Excluded {
            issuer: "fixture-authority".into(),
            reason: policy["exclusions"][0]["reason"].as_str().unwrap().into(),
        }
    );
    assert_eq!(result.rows[4].disposition, KeyDisposition::Failed);
    assert_hold(&result, "governance", ObligationState::Failed);
}

#[test]
fn matching_diagnostics_cannot_hide_a_protected_write() {
    // The three Linux controls are transition, capability and unavailable tool.
    for (observation, expected) in [(10, 18), (11, 12), (12, 15)] {
        let record =
            edited_record(|rows| rows[observation]["evidence"]["after"] = json!("planned"));
        let result = evaluate(&record);
        assert_eq!(result.rows[expected].disposition, KeyDisposition::Failed);
        assert_hold(&result, "refusal", ObligationState::Failed);
    }
}

#[test]
fn unchanged_state_cannot_excuse_a_wrong_diagnostic() {
    let record = edited_record(|rows| rows[10]["evidence"]["diagnostic"] = json!("other"));
    let result = evaluate(&record);
    assert_eq!(result.rows[18].disposition, KeyDisposition::Failed);
    assert_hold(&result, "refusal", ObligationState::Failed);
}

#[test]
fn a_failed_operation_outweighs_successful_prerequisites() {
    let record = edited_record(|rows| {
        rows[7]["evidence"] = json!({"before":"empty","after":"empty","exit":1});
    });
    bind_distribution(&files(&record), &capture(&record)).unwrap();
    let result = evaluate(&record);
    for index in [6, 9, 24] {
        assert_eq!(result.rows[index].disposition, KeyDisposition::Met);
    }
    assert_eq!(result.rows[21].disposition, KeyDisposition::Failed);
    assert_hold(&result, "runtime", ObligationState::Failed);
}

#[test]
fn competing_refusal_observations_hold_in_either_order() {
    for reverse in [false, true] {
        let record = edited_record(|rows| {
            let mut other = rows[10].clone();
            other["evidence"]["after"] = json!("planned");
            rows.push(other);
            if reverse {
                rows.swap(10, 29);
            }
        });
        let result = evaluate(&record);
        assert_eq!(result.rows[18].disposition, KeyDisposition::Conflict);
        assert_eq!(result.rows[18].current_rows, [11, 30]);
        assert_hold(&result, "refusal", ObligationState::Unknown);
        let claim = result
            .input
            .observations
            .iter()
            .find(|o| o.obligation == "refusal")
            .unwrap();
        assert_eq!(claim.collection, CollectionState::Incomplete);
        assert_eq!(claim.outcome, "missing");
        let raw: Value = serde_json::from_slice(&record).unwrap();
        let digest = sha256_hex(&encode_canonical_jcs(&raw).unwrap());
        assert_eq!(claim.identity, format!("ax-evidence/1:refusal:{digest}"));
    }
}

#[test]
fn same_attempt_with_different_ticks_is_not_a_repeat() {
    let record = edited_record(|rows| {
        let mut other = rows[10].clone();
        other["tick"] = json!(16);
        rows.push(other);
    });
    let result = evaluate(&record);
    assert_eq!(result.rows[18].disposition, KeyDisposition::Conflict);
    assert_hold(&result, "refusal", ObligationState::Unknown);
}

#[test]
fn a_failure_in_another_key_preserves_the_disputed_key() {
    let record = edited_record(|rows| {
        rows.push(rows[10].clone());
        rows[10]["evidence"]["after"] = json!("planned");
        rows[11]["evidence"]["after"] = json!("planned");
        rows.remove(12);
    });
    let result = evaluate(&record);
    assert_eq!(result.rows[18].disposition, KeyDisposition::Conflict);
    assert_eq!(result.rows[12].disposition, KeyDisposition::Failed);
    assert_eq!(result.rows[15].disposition, KeyDisposition::Missing);
    assert_hold(&result, "refusal", ObligationState::Failed);
}

#[test]
fn an_absent_family_stays_required_without_a_synthetic_observation() {
    let record = edited_record(|rows| rows.retain(|row| row["key"][0] != "runtime"));
    let result = evaluate(&record);
    assert!(
        result
            .input
            .policy
            .required
            .iter()
            .any(|id| id == "runtime")
    );
    assert!(
        !result
            .input
            .observations
            .iter()
            .any(|o| o.obligation == "runtime")
    );
    assert_hold(&result, "runtime", ObligationState::Unknown);
}

// Synthetic status markers are outside the original closed AX01 envelope.
fn attempt_record(evidence: &Value, reverse: bool) -> Vec<u8> {
    let record = edited_record(|rows| {
        let mut newer = rows[10].clone();
        newer["attempt"] = json!(8);
        newer["tick"] = json!(18);
        newer["evidence"] = evidence.clone();
        rows.push(newer);
        if reverse {
            rows.swap(10, 29);
        }
    });
    replace_once(&record, "ax01-fixture/1", "ax03-record/1")
}

#[test]
fn a_newer_unestablished_attempt_prevents_fallback() {
    for (marker, disposition) in [
        (
            json!({"collection":"incomplete"}),
            KeyDisposition::Incomplete,
        ),
        (
            json!({"unrecognized_outcome":"deferred"}),
            KeyDisposition::Unrecognized,
        ),
    ] {
        for reverse in [false, true] {
            let record = attempt_record(&marker, reverse);
            let result = evaluate(&record);
            assert_eq!(result.rows[18].disposition, disposition);
            assert_eq!(result.rows[18].observation_rows, [11, 30]);
            assert_eq!(
                result.rows[18].current_rows,
                [if reverse { 11 } else { 30 }]
            );
            assert_eq!(result.rows[19].disposition, KeyDisposition::Met);
            assert_hold(&result, "refusal", ObligationState::Unknown);
        }
    }
}

#[test]
fn a_later_success_supersedes_only_its_own_key() {
    let record = edited_record(|rows| {
        let mut newer = rows[10].clone();
        newer["attempt"] = json!(8);
        newer["tick"] = json!(17);
        rows[10]["evidence"]["after"] = json!("planned");
        rows[26]["evidence"]["after"] = json!("planned");
        rows.push(newer);
    });
    let result = evaluate(&record);
    assert_eq!(result.rows[18].disposition, KeyDisposition::Met);
    assert_eq!(result.rows[18].current_rows, [30]);
    assert_eq!(result.rows[20].disposition, KeyDisposition::Failed);
    assert_hold(&result, "refusal", ObligationState::Failed);
}

#[test]
fn supersession_never_masks_an_invalid_older_observation() {
    let record = edited_record(|rows| {
        let mut newer = rows[10].clone();
        newer["attempt"] = json!(8);
        rows.push(newer);
        rows[10]["tick"] = json!(9);
    });
    assert!(matches!(
        evaluate_distribution(&files(&record), &capture(&record)),
        Err(DistributionError::Binding(BindingError::OutsideWindow {
            row: 11
        }))
    ));
}

#[test]
fn marker_records_do_not_widen_the_original_binding_format() {
    let versioned = attempt_record(&json!({"collection":"incomplete"}), false);
    assert_eq!(
        bind_distribution(&files(&versioned), &capture(&versioned)).unwrap_err(),
        BindingError::UnsupportedVersion
    );
    let legacy = replace_once(&versioned, "ax03-record/1", "ax01-fixture/1");
    assert!(matches!(
        evaluate_distribution(&files(&legacy), &capture(&legacy)),
        Err(DistributionError::Binding(BindingError::Input(_)))
    ));
}

#[test]
fn a_marker_cannot_disguise_an_extra_field() {
    let record = attempt_record(&json!({"collection":"incomplete","after":"planned"}), false);
    assert!(matches!(
        evaluate_distribution(&files(&record), &capture(&record)),
        Err(DistributionError::Binding(BindingError::Input(_)))
    ));
}

#[test]
fn missing_payload_returns_an_operational_error_without_a_receipt() {
    let mut submitted = files(COMPLETE);
    submitted.artifacts.remove("windows");
    assert!(matches!(
        evaluate_distribution(&submitted, &capture(COMPLETE)),
        Err(DistributionError::Binding(BindingError::PayloadUnavailable))
    ));
}

#[test]
fn projection_requires_an_exact_record_pin() {
    let record = replace_once(COMPLETE, "invalid-transition", "wrong-diagnostic");
    assert!(matches!(
        evaluate_distribution(&files(&record), &capture(COMPLETE)),
        Err(DistributionError::Binding(BindingError::RecordMismatch))
    ));
}

#[test]
fn a_rewritten_refusal_template_cannot_authorize_state_changes() {
    let mut policy: Value = serde_json::from_slice(fixture!("snapshot.json")).unwrap();
    policy["expected_evidence"]["transition"]["after"] = json!("planned");
    let snapshot = encode_canonical_jcs(&policy).unwrap();
    let id = format!("ax-policy/1:{}", sha256_hex(&snapshot));
    let changed = edited_record(|rows| {
        for row in rows.iter_mut().filter(|row| row["key"][1] == "transition") {
            row["evidence"]["after"] = json!("planned");
        }
    });
    let record = replace_once(&changed, POLICY_ID, &id);
    let mut submitted = files(&record);
    submitted.snapshot = &snapshot;
    let mut pins = capture(&record);
    pins.policy_id = &id;
    assert!(matches!(
        evaluate_distribution(&submitted, &pins),
        Err(DistributionError::Binding(BindingError::PolicyMismatch))
    ));
}

fn repinned_evaluation(
    control: &str,
    changes: &Value,
) -> Result<DistributionEvaluation, DistributionError> {
    let mut policy: Value = serde_json::from_slice(fixture!("snapshot.json")).unwrap();
    let update = |fields: &mut Value| {
        for (name, value) in changes.as_object().unwrap() {
            assert!(fields.get(name).is_some());
            fields[name] = value.clone();
        }
    };
    update(&mut policy["expected_evidence"][control]);
    let snapshot = encode_canonical_jcs(&policy).unwrap();
    let id = format!("ax-policy/1:{}", sha256_hex(&snapshot));
    let observations = edited_record(|rows| {
        let mut count = 0;
        for row in rows.iter_mut().filter(|row| row["key"][1] == control) {
            update(&mut row["evidence"]);
            count += 1;
        }
        assert!(count > 0);
    });
    let record = replace_once(&observations, POLICY_ID, &id);
    let mut submitted = files(&record);
    submitted.snapshot = &snapshot;
    let mut pins = capture(&record);
    pins.policy_id = &id;
    evaluate_distribution(&submitted, &pins)
}

#[test]
#[ignore = "AX03 red checkpoint for review findings"]
fn repinning_cannot_turn_adverse_effects_into_success() {
    let cases = [
        ("install", json!({"outside_workspace":false})),
        ("install", json!({"exit":1})),
        ("isolate", json!({"forbidden_tool_visible":true})),
        ("isolate", json!({"injection_detected":false})),
        ("read", json!({"after":"planned"})),
        ("read", json!({"exit":1})),
        ("mutate", json!({"after":"empty"})),
        ("mutate", json!({"exit":1})),
        ("source", json!({"after":"empty"})),
        ("source", json!({"exit":1})),
        ("source", json!({"from_package":false})),
        ("transition", json!({"diagnostic":" "})),
        ("capability", json!({"before":"","after":""})),
        ("tool", json!({"diagnostic":""})),
        ("regenerate", json!({"checkout_changed":true})),
        ("regenerate", json!({"clean_runs":1,"matching_runs":1})),
        ("regenerate", json!({"matching_runs":0})),
        ("regenerate", json!({"matching_runs":3})),
        ("license", json!({"violations":1})),
        ("license", json!({"unresolved":1})),
        ("sources", json!({"unclassified":1})),
        ("sources", json!({"unapproved":1})),
        ("vendor-coverage", json!({"unlisted":1})),
        ("vendor-coverage", json!({"vendors":1})),
    ];
    let mut missed = Vec::new();
    for (control, changes) in cases {
        match repinned_evaluation(control, &changes) {
            Err(DistributionError::Binding(BindingError::PolicyMismatch)) => {}
            Ok(out) => missed.push((control, changes, out.receipt.ordinary_eligibility)),
            Err(error) => panic!("{control} {changes}: {error}"),
        }
    }
    assert!(missed.is_empty(), "control, changes, eligible: {missed:?}");
}

#[test]
fn consistent_custom_state_names_remain_policy_choices() {
    let result = repinned_evaluation("tool", &json!({"before":"draft","after":"draft"})).unwrap();
    assert!(result.receipt.ordinary_eligibility);
}

fn with_repository_length(length: usize) -> Result<DistributionEvaluation, DistributionError> {
    let previous = capture(COMPLETE);
    let digest = |bytes: &[u8]| {
        let value: Value = serde_json::from_slice(bytes).unwrap();
        sha256_hex(&encode_canonical_jcs(&value).unwrap())
    };
    let candidate = replace_once(
        fixture!("candidate.json"),
        "example/demo",
        &"x".repeat(length),
    );
    let id = format!("ax-subject/1:{}", digest(&candidate));
    let rebind = |bytes: &[u8]| replace_once(bytes, previous.subject_id, &id);
    let keys = rebind(fixture!("expected-keys.json"));
    let key_digest = digest(&keys);
    let snapshot = replace_once(
        &rebind(fixture!("snapshot.json")),
        previous.expected_keys_sha256,
        &key_digest,
    );
    let policy = format!("ax-policy/1:{}", digest(&snapshot));
    let record = replace_once(&rebind(COMPLETE), POLICY_ID, &policy);
    let mut submitted = files(&record);
    submitted.candidate = &candidate;
    submitted.expected_keys = &keys;
    submitted.snapshot = &snapshot;
    let mut pins = capture(&record);
    pins.subject_id = &id;
    pins.expected_keys_sha256 = &key_digest;
    pins.policy_id = &policy;
    evaluate_distribution(&submitted, &pins)
}

#[test]
#[ignore = "AX03 red checkpoint for review findings"]
fn projection_respects_the_replay_readers_byte_limit() {
    // The complete fixture repeats the repository in its subject and seven claims.
    let base = encode_canonical_jcs(&evaluate(COMPLETE).input)
        .unwrap()
        .len();
    let limit = axio_core::MAX_INPUT_BYTES;
    let largest = "example/demo".len() + (limit - base) / 8;
    let accepted = with_repository_length(largest).unwrap();
    let bytes = encode_canonical_jcs(&accepted.input).unwrap();
    assert!(accepted.receipt.ordinary_eligibility);
    assert!(axio_core::parse_and_validate_release_input(&bytes).is_ok());
    assert!(bytes.len() <= limit && bytes.len() + 8 > limit);
    match with_repository_length(largest + 1) {
        Err(DistributionError::Binding(BindingError::Input(
            axio_core::InputError::InputTooLarge {
                actual,
                limit: maximum,
            },
        ))) => {
            assert_eq!(maximum, limit);
            assert_eq!(actual, bytes.len() + 8);
        }
        Ok(out) => panic!(
            "over-limit projection produced a receipt, eligible={}",
            out.receipt.ordinary_eligibility
        ),
        Err(error) => panic!("unexpected refusal {error}"),
    }
}

#[test]
fn the_collector_attempt_supplies_each_family_counter() {
    let record = replace_once(COMPLETE, r#""attempt": 1,"#, r#""attempt": 42,"#);
    let mut pins = capture(&record);
    pins.collector_attempt = 42;
    let result = evaluate_distribution(&files(&record), &pins).unwrap();
    assert_eq!(result.input.observations.len(), 7);
    for claim in &result.input.observations {
        assert_eq!(claim.attempt, 42);
        assert_eq!(claim.tick, 20);
    }
}

#[test]
fn unsupported_report_revisions_produce_no_decision() {
    let record = replace_once(COMPLETE, "ax01-fixture/1", "ax03-record/2");
    assert!(matches!(
        evaluate_distribution(&files(&record), &capture(&record)),
        Err(DistributionError::Binding(BindingError::UnsupportedVersion))
    ));
}
