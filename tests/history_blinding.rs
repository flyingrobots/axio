//! Offline controls for axio-blind/1.
#[path = "../experiments/history/blinding.rs"]
mod blinding;

use blinding::{
    Case,
    State::{self, Absent, Open, Resolved, Unknown},
    draw,
};
use serde_json::json;

fn case(id: u64, state: State) -> Case {
    Case {
        id,
        state,
        known: false,
        regression: None,
    }
}

#[test]
fn selection_is_invariant_under_reordering() -> Result<(), u64> {
    let mut frame: Vec<_> = (1..=21).map(|id| case(id, Resolved)).collect();
    frame.push(case(22, Open));
    let reference = draw(&frame)?;
    for _ in 0..frame.len() {
        frame.rotate_left(1);
        assert_eq!(draw(&frame)?, reference, "rotation changed the draw");
        frame.reverse();
        assert_eq!(draw(&frame)?, reference, "reflection changed the draw");
        frame.reverse();
    }
    Ok(())
}

#[test]
fn capped_stratum_uses_frozen_rank_and_exact_weight() -> Result<(), u64> {
    let sample = draw(&(1..=21).map(|id| case(id, Resolved)).collect::<Vec<_>>())?;
    // Independent shasum -a 256 over the specified strings puts 4 last (ff1d5447…).
    let mut ids: Vec<_> = sample.key.iter().map(|row| row.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, (1..=21).filter(|id| *id != 4).collect::<Vec<_>>());
    assert_eq!(sample.counts.get(&Resolved), Some(&(21, 20)));
    Ok(())
}

#[test]
fn empty_and_unknown_strata_remain_visible() -> Result<(), u64> {
    let sample = draw(&[case(1, Unknown)])?;
    assert_eq!(
        sample.counts,
        [(Open, (0, 0)), (Resolved, (0, 0)), (Unknown, (1, 1))].into()
    );
    assert_eq!(sample.key, [case(1, Unknown)]);
    Ok(())
}

#[test]
fn known_examples_and_absences_never_enter_the_draw() -> Result<(), u64> {
    let frame = [
        Case {
            known: true,
            ..case(1, Open)
        },
        case(2, Absent),
        case(3, Open),
    ];
    assert_eq!(draw(&frame)?, draw(&[case(3, Open)])?);
    Ok(())
}

#[test]
fn conflicting_attempt_ids_refuse_the_frame() {
    assert_eq!(draw(&[case(7, Open), case(7, Resolved)]), Err(7));
}

#[test]
fn only_technical_fields_reach_reviewers() -> Result<(), u64> {
    let mut frame = [
        Case {
            regression: Some(true),
            ..case(1, Resolved)
        },
        case(2, Open),
        Case {
            regression: Some(false),
            ..case(3, Unknown)
        },
    ];
    // Independent presentation ranks for 2, 1, 3 begin 2c1f, 3875, 9035.
    let sample = draw(&frame)?;
    assert_eq!(
        json!(sample.packets),
        json!([
            {"slot":0,"regression":null},{"slot":1,"regression":true},{"slot":2,"regression":false}
        ])
    );
    assert_eq!(
        sample.key.iter().map(|row| row.id).collect::<Vec<_>>(),
        [2, 1, 3]
    );
    for state in [Resolved, Unknown, Open] {
        for row in &mut frame {
            row.state = state;
        }
        assert_eq!(
            draw(&frame)?.packets,
            sample.packets,
            "status leaked via content or order"
        );
    }
    Ok(())
}
