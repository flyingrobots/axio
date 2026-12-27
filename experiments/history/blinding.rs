//! Synthetic axio-blind/1 control. Only Packet crosses the review boundary.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum State {
    Resolved,
    Open,
    Unknown,
    Absent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Case {
    pub id: u64,
    pub state: State,
    pub known: bool,
    pub regression: Option<bool>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Packet {
    slot: usize,
    regression: Option<bool>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Sample {
    pub key: Vec<Case>,
    pub counts: BTreeMap<State, (usize, usize)>,
    pub packets: Vec<Packet>,
}

/// Rank without relying on either the caller's order or a platform RNG.
fn rank(domain: &str, id: u64) -> ([u8; 32], u64) {
    (
        Sha256::digest(format!("axio-blind/1/{domain}/{id}")).into(),
        id,
    )
}

/// The custodian has already bound each synthetic id to one thread at one
/// attempt and checked it against the prior-exposure register.
pub(super) fn draw(frame: &[Case]) -> Result<Sample, u64> {
    let mut ids = BTreeSet::new();
    for row in frame {
        if !ids.insert(row.id) {
            return Err(row.id);
        }
    }
    let mut counts = BTreeMap::new();
    let mut key = Vec::new();
    for state in [State::Open, State::Resolved, State::Unknown] {
        let mut pool: Vec<_> = frame
            .iter()
            .copied()
            .filter(|row| !row.known && row.state == state)
            .collect();
        let population = pool.len();
        pool.sort_by_cached_key(|row| rank("select", row.id));
        pool.truncate(20);
        counts.insert(state, (population, pool.len()));
        key.extend(pool);
    }
    // Grouped delivery would disclose strata even without status fields.
    key.sort_by_cached_key(|row| rank("present", row.id));
    let packets = key
        .iter()
        .enumerate()
        .map(|(slot, row)| Packet {
            slot,
            regression: row.regression,
        })
        .collect();
    Ok(Sample {
        key,
        counts,
        packets,
    })
}
