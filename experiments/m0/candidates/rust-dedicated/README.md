---
title: Candidate 3 — constrained dedicated Rust evaluator
summary: Pure, effect-free Rust evaluator implementing the smallest typed predicate algebra and independent RFC 8785 JCS serializer for M0.2.
type: reference
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T10:00:00-08:00
updated: 2026-12-15T01:20:00-08:00
related: [flyingrobots/axio#12, ../../README.md, ../../../../docs/m0/README.md]
---

# Candidate 3: constrained dedicated Rust evaluator

This crate (`axio-m0-rust-dedicated`) implements Candidate 3 for the [M0.2 implementation comparison](../../README.md) as a standalone Cargo workspace with zero shared semantic code with `experiments/m0/harness/`. It evaluates `axio.m0.2.input/1` documents using a closed typed predicate algebra and emits independent RFC 8785 (JCS) canonical decision bytes.

## Typed predicate algebra

The evaluation core encodes the exact M0 semantic vocabulary as closed Rust enums rather than a scripting language or expression parser. Table 1 lists every domain enum and its canonical wire values.

| Type | Variants | Role |
| --- | --- | --- |
| `ObligationKind` | `Ci`, `Review` | Closed baseline obligation vocabulary (`ci`, `review`). |
| `ObservationOutcome` | `Success`, `Failure`, `Approved`, `ChangesRequested` | Closed producer outcome tokens mapped per obligation polarity. |
| `ObligationState` | `Met`, `Failed`, `Unknown` | Evaluated state for each required obligation; non-required obligations are omitted (`na`). |
| `ObligationReason` | `EvidenceSatisfied`, `EvidenceFailed`, `EvidenceContradiction`, `EvidenceMissing` | Closed machine-readable explanation code for each obligation. |
| `ErrorCategory` | `UnsupportedSemantics`, `InvalidPolicy`, `DuplicateIdentity` | Closed refusal category for non-receipt evaluation errors. |
| `ErrorReason` | `PolicyUnsupportedSemantics`, `PolicyDependencyCycle`, `EvidenceDuplicateIdentity` | Closed machine-readable error reason code. |

_Table 1. Closed typed predicate algebra in `src/lib.rs` and `src/eval.rs`. Any policy semantics or obligation outside this vocabulary is refused as `unsupported-semantics`._

No dynamic expression parser, macro DSL, or general-purpose rule engine exists anywhere in the crate.

## Purity boundary

The library crate (`src/lib.rs`, `src/eval.rs`, `src/jcs.rs`) enforces `#![forbid(unsafe_code)]` and `#![deny(missing_docs, clippy::print_stdout, clippy::print_stderr, clippy::exit)]`, with `#![deny(clippy::arithmetic_side_effects)]` on `src/eval.rs`. All time ticks, freshness bounds, and trust roots are passed explicitly inside `EvaluationContext`; the evaluation core performs no filesystem I/O, no network I/O, no environment reads, and no wall-clock calls.

All process I/O, exit-code translation, and `Instant` phase measurements live exclusively in the thin CLI wrapper (`src/main.rs`).

## Independent RFC 8785 (JCS) implementation

Canonical decision serialization is implemented directly in `src/jcs.rs` over a minimal `JcsValue` tree without delegating canonicalization to an external JCS crate. Object keys are sorted lexicographically by UTF-16 code units (RFC 8785 §3.2.3), control characters and quotes follow RFC 8785 §3.2.2.2 escaping, obligations are sorted ascending by `id`, evidence identities are sorted ascending, and raw UTF-8 bytes are emitted with no trailing newline.

Provenance metadata (SHA-256 digests, execution timings, and exit codes) remains outside the canonical decision bytes so the decision digest depends only on semantic inputs and `evaluator_semantics`.

## CLI usage

Build and invoke the isolated binary directly or through the M0.2 comparison harness. Listing 1 shows all four subcommands.

```sh
cargo build --manifest-path experiments/m0/candidates/rust-dedicated/Cargo.toml --locked --release
experiments/m0/candidates/rust-dedicated/target/release/axio-m0-rust-dedicated evaluate input.json
experiments/m0/candidates/rust-dedicated/target/release/axio-m0-rust-dedicated verify input.json receipt.json
experiments/m0/candidates/rust-dedicated/target/release/axio-m0-rust-dedicated diff-policy from_input.json to_input.json
experiments/m0/candidates/rust-dedicated/target/release/axio-m0-rust-dedicated bench input.json 100
```

_Listing 1. Standalone CLI entrypoints for evaluation, offline replay verification, counterfactual policy comparison, and warm-loop phase timing._

`evaluate` exits `0` on a decision receipt and `1` on an evaluation error; `verify` exits `0` on exact byte-for-byte reproduction and `1` on mismatch (this reference page is agent-written and ready for human review).
