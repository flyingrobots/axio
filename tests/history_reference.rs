//! Offline Observer A controls for axio-history/1.
#![forbid(unsafe_code)]

#[path = "../experiments/history/protocol.rs"]
#[expect(dead_code, reason = "Only share the timeline request types")]
mod protocol;
#[path = "../experiments/history/reference.rs"]
mod reference;
#[path = "../experiments/history/timeline.rs"]
#[expect(dead_code, reason = "The reference format has no proposal source")]
mod timeline;

use protocol::{Attempt, Cut, Policy, State};
use reference::{Error, retain};
use serde_json::{Value, json};
use timeline::{Admission, Check, Problem, Queue, Replay, Request, Review};

const REQUEST: Request = Request {
    subject: Attempt {
        repository: "sample/project",
        proposal: 7,
        thread: "t1",
        head: "h",
        base: "b",
        integration: "integration",
        ordinal: 1,
    },
    boundary: Some(Cut {
        time: 10,
        sequence: 7,
    }),
    governing: Policy {
        version: "v1",
        digest: "p1",
    },
};

fn stream() -> Value {
    let mut rows = vec![];
    for (sequence, source, payload) in [
        (1_u64, "custodian", json!({"policy":{"start":10,"end":11}})),
        (2, "reviewer", json!("approved")),
        (3, "runner", json!("passed")),
        (4, "reviewer", json!("dismissed")),
        (5, "queue", json!("entered")),
        (6, "reviewer", json!("approved")),
        (7, "gate", json!("admitted_via_queue")),
    ] {
        rows.push(json!({"id":!sequence,"observed":10,"payload":payload,"sequence":sequence,"source":source,"time":10}));
    }
    let mut fixture = json!({
        "schema":"axio-history/1/reference/1",
        "subject":{"repository":"sample/project","proposal":7,"thread":"t1","head":"h","base":"b","integration":"integration","ordinal":1},
        "boundary":{"time":10,"sequence":7},
        "governing":{"version":"v1","digest":"p1"},
        "inventory":{"revision":"r1","custodian":"audit","expires":20,"cents":5,"locator":"w1"},
        "deliveries":rows,
        "changes":(1..=8).map(|sequence| json!({"sequence":sequence,"observed":10,"state": match sequence {1|8=>"open",4=>"resolved",_=>"unchanged"}})).collect::<Vec<_>>()
    });
    fixture.sort_all_objects();
    fixture
}

const COMPLETE: Replay = Replay::Observed {
    review: Review::Approved,
    check: Check::Passed,
    queue: Queue::Entered,
    admission: Admission::AdmittedViaQueue,
};

fn round_trip(input: &Value, expected: Replay) -> Result<(), Error> {
    let bytes = input.to_string();
    let inventory = blake3::hash(bytes.as_bytes());
    let record = retain(REQUEST, inventory, bytes.as_bytes())?;
    assert_eq!(record.bytes, bytes.as_bytes());
    assert_eq!(record.verdict, expected);
    if matches!(expected, Replay::Indeterminate(_)) {
        assert_eq!(record.thread, State::Indeterminate);
    }
    assert_eq!(retain(REQUEST, inventory, &record.bytes)?, record);
    Ok(())
}

#[test]
fn equal_times_follow_sequence_through_dismissal_and_reapproval() -> Result<(), Error> {
    let mut input = stream();
    round_trip(&input, COMPLETE)?;
    input["deliveries"][5]["payload"] = json!("dismissed");
    round_trip(
        &input,
        Replay::Observed {
            review: Review::Dismissed,
            check: Check::Passed,
            queue: Queue::Entered,
            admission: Admission::AdmittedViaQueue,
        },
    )
}

#[test]
fn duplicate_deliveries_survive_in_arrival_order() -> Result<(), Error> {
    let mut input = stream();
    let rows = input["deliveries"].as_array_mut().ok_or(Error::Schema)?;
    rows.reverse();
    let original = rows.clone();
    for row in original {
        rows.push(row);
    }
    round_trip(&input, COMPLETE)
}

#[test]
fn each_missing_or_late_position_leaves_its_gap() -> Result<(), Error> {
    for position in 0..7 {
        let mut input = stream();
        let expected = Replay::Indeterminate(Problem::Gap(position + 1));
        let index = usize::try_from(position).map_err(|_| Error::Schema)?;
        input["deliveries"][index]["observed"] = json!(11);
        round_trip(&input, expected)?;
        input["deliveries"]
            .as_array_mut()
            .ok_or(Error::Schema)?
            .remove(index);
        round_trip(&input, expected)?;
    }
    Ok(())
}

#[test]
fn same_head_different_attempt_is_refused() {
    let input = stream().to_string();
    let request = Request {
        subject: Attempt {
            ordinal: 2,
            ..REQUEST.subject
        },
        ..REQUEST
    };
    assert_eq!(
        retain(request, blake3::hash(input.as_bytes()), input.as_bytes()),
        Err(Error::Binding)
    );
}

#[test]
fn changing_the_inclusive_position_is_refused() {
    let input = stream().to_string();
    let request = Request {
        boundary: Some(Cut {
            time: 10,
            sequence: 8,
        }),
        ..REQUEST
    };
    assert_eq!(
        retain(request, blake3::hash(input.as_bytes()), input.as_bytes()),
        Err(Error::Binding)
    );
}

#[test]
fn independent_inventory_catches_changed_retry_or_metadata() {
    let inventory = blake3::hash(stream().to_string().as_bytes());
    for pointer in ["/deliveries/1/id", "/inventory/expires"] {
        let mut input = stream();
        if let Some(value) = input.pointer_mut(pointer) {
            *value = json!(44);
        }
        assert_eq!(
            retain(REQUEST, inventory, input.to_string().as_bytes()),
            Err(Error::Inventory)
        );
    }
}

#[test]
fn excluded_fields_get_only_a_fixed_diagnostic_even_with_matching_digest() -> Result<(), Error> {
    for pointer in [
        "",
        "/subject",
        "/inventory",
        "/changes/0",
        "/boundary",
        "/governing",
        "/deliveries/0",
        "/deliveries/0/payload/policy",
    ] {
        let mut input = stream();
        input.pointer_mut(pointer).ok_or(Error::Schema)?["excluded"] = json!("synthetic-marker");
        let bytes = input.to_string();
        let error = retain(REQUEST, blake3::hash(bytes.as_bytes()), bytes.as_bytes()).err();
        assert_eq!(format!("{error:?}"), "Some(Schema)");
    }
    Ok(())
}

#[test]
fn late_rows_still_require_correct_provenance() {
    let mut input = stream();
    input["deliveries"][1]["observed"] = json!(11);
    input["deliveries"][1]["source"] = json!("runner");
    let bytes = input.to_string();
    assert_eq!(
        retain(REQUEST, blake3::hash(bytes.as_bytes()), bytes.as_bytes()),
        Err(Error::Binding)
    );
}

#[test]
fn oversize_input_is_refused_before_decode() {
    let bytes = vec![0; 65537];
    assert_eq!(
        retain(REQUEST, blake3::hash(&bytes), &bytes),
        Err(Error::Capacity)
    );
}

#[test]
fn unknown_version_and_duplicate_keys_fail_schema_validation() {
    let input = stream().to_string();
    for bad in [
        input.replace("reference/1", "reference/2"),
        input.replace(
            "\"id\":18446744073709551614",
            "\"id\":1,\"id\":18446744073709551614",
        ),
    ] {
        assert_eq!(
            retain(REQUEST, blake3::hash(bad.as_bytes()), bad.as_bytes()),
            Err(Error::Schema)
        );
    }
}

#[test]
fn every_fact_kind_including_negative_states_replays() -> Result<(), Error> {
    let mut input = stream();
    for (index, payload) in [(2, "failed"), (4, "left"), (6, "refused")] {
        input["deliveries"][index]["payload"] = json!(payload);
    }
    round_trip(
        &input,
        Replay::Observed {
            review: Review::Approved,
            check: Check::Failed,
            queue: Queue::Left,
            admission: Admission::Refused,
        },
    )
}

#[test]
fn duplicate_rows_count_toward_capacity() -> Result<(), Error> {
    let mut input = stream();
    let duplicate = input["deliveries"][0].clone();
    input["deliveries"]
        .as_array_mut()
        .ok_or(Error::Schema)?
        .resize(256, duplicate.clone());
    round_trip(&input, COMPLETE)?;
    input["deliveries"]
        .as_array_mut()
        .ok_or(Error::Schema)?
        .push(duplicate);
    let bytes = input.to_string();
    assert_eq!(
        retain(REQUEST, blake3::hash(bytes.as_bytes()), bytes.as_bytes()),
        Err(Error::Capacity)
    );
    Ok(())
}

fn thread_result(input: &Value) -> Result<State, Error> {
    let bytes = input.to_string();
    let inventory = blake3::hash(bytes.as_bytes());
    let record = retain(REQUEST, inventory, bytes.as_bytes())?;
    assert_eq!(record.bytes, bytes.as_bytes());
    assert_eq!(record, retain(REQUEST, inventory, &record.bytes)?);
    Ok(record.thread)
}

#[test]
fn reopen_after_admission_cannot_overwrite_the_original_thread_state() {
    let mut input = stream();
    assert_eq!(thread_result(&input), Ok(State::Resolved));
    input["changes"][3]["state"] = json!("unchanged");
    assert_eq!(thread_result(&input), Ok(State::Open));
    input["changes"][3]["state"] = json!("absent");
    assert_eq!(thread_result(&input), Ok(State::Absent));
}

#[test]
fn incomplete_or_ambiguous_thread_observations_stay_indeterminate() -> Result<(), Error> {
    for index in 0..7 {
        let mut input = stream();
        input["changes"][index]["observed"] = json!(11);
        assert_eq!(thread_result(&input), Ok(State::Indeterminate));
        input["changes"]
            .as_array_mut()
            .ok_or(Error::Schema)?
            .remove(index);
        assert_eq!(thread_result(&input), Ok(State::Indeterminate));
    }
    let mut input = stream();
    input["changes"][7]["sequence"] = json!(4);
    assert_eq!(thread_result(&input), Ok(State::Indeterminate));
    let mut input = stream();
    input["changes"][2]["state"] = json!("indeterminate");
    assert_eq!(thread_result(&input), Ok(State::Indeterminate));
    Ok(())
}

#[test]
fn independent_reference_inventory_pins_the_seven_delivery_fixture() -> Result<(), Error> {
    let bytes = stream().to_string();
    let inventory =
        blake3::Hash::from_hex("c4a52a59efcdec13576870c73d39a61bb79ec9b14f8c063635014b8bf940e894")
            .map_err(|_| Error::Inventory)?;
    let record = retain(REQUEST, inventory, bytes.as_bytes())?;
    assert_eq!(record.bytes.len(), 1509);
    assert_eq!(record.thread, State::Resolved);
    assert_eq!(record.verdict, COMPLETE);
    Ok(())
}
