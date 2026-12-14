//! Standalone M1 merge acceptance CLI subcommands backed by `axio-core`.
//!
//! This module owns argument parsing, bounded file I/O, and canonical JSON or
//! human-readable rendering for `evaluate`, `verify`, `explain`, and `diff-policy`.

use std::{ffi::OsString, process::ExitCode};

/// Dispatch a standalone M1 subcommand (`evaluate`, `verify`, `explain`, or `diff-policy`).
pub(crate) fn run(_args: &[OsString]) -> ExitCode {
    ExitCode::from(2)
}
