//! Thin CLI entrypoint for Candidate 3 (`axio-m0-rust-dedicated`).
//!
//! All filesystem I/O, process exit codes, and wall-clock timing live in this binary;
//! the library evaluation core remains strictly pure and effect-free.
#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(2)
}
