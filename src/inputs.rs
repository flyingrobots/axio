//! Bound file reads and report the exact same bytes to both the checker and the writer.
#![deny(clippy::arithmetic_side_effects)]

use parley_vous::{
    Adapter, AdapterError,
    bridge::{InputAction, InputRequest},
};
use std::{fs::File, io::Read};

pub(super) const PATHS: [&str; 5] = {
    let [(cases, _), (evidence, _), (grants, _), (policies, _)] = super::corpus::FROZEN;
    [cases, evidence, grants, policies, "docs/m0/provider.json"]
};

use super::corpus::Snapshot;

fn read(path: &str) -> Option<Vec<u8>> {
    const LIMIT: usize = 65_536;
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let size = file
        .take(u64::try_from(LIMIT + 1).ok()?)
        .read_to_end(&mut bytes)
        .ok()?;
    (size <= LIMIT).then_some(bytes)
}

pub(super) fn acquire(api: &mut Adapter, run: u32) -> Result<Option<Snapshot>, AdapterError> {
    let files = PATHS.map(read);
    let mut recorded = true;
    // Settle even failed reads explicitly. Otherwise the writer could reopen
    // a replacement file and attribute its digest to this run.
    for (path, content) in PATHS.into_iter().zip(&files) {
        let (action, expected) = if content.is_some() {
            (InputAction::Supply, "input.supplied")
        } else {
            (InputAction::Unreadable, "input.marked_unreadable")
        };
        let request = InputRequest {
            action,
            path: Some(path.to_owned()),
            hex: content.as_ref().map(hex::encode),
            code: None,
        };
        recorded &= api.input(run, &request)?.outcome.code == expected;
    }
    Ok(recorded.then_some(files))
}
