---
title: Ratify the causal kernel boundary
summary: Decide the internal causal kernel scope, scoped maxima, typed keys, adapter trust boundary, approved initial offline limit defaults, and frozen baseline preservation for causal evidence evaluation.
type: decision
visibility: public
status: accepted
created: 2026-12-30T16:15:00Z
updated: 2026-12-30T18:40:00Z
related: [flyingrobots/axio#134, flyingrobots/axio#135, flyingrobots/axio#136, ../../rfc/causal-evidence/README.md, ../../../ROADMAP.md]
---

# Ratify the causal kernel boundary

**Accepted (2026-12-30) — architecture boundary and initial offline limit defaults ratified.** Adopt the architectural boundary specified in the [causal evidence evaluation RFC](../../rfc/causal-evidence/README.md) for `flyingrobots/axio#134`: build the causal kernel as an internal pure Rust module behind an explicit profile, separate structural graph validity from source writer completeness via an admission manifest, ratify initial offline engineering limit defaults (subject to empirical benchmarking in `flyingrobots/axio#135` [`A03`]), and keep existing merge and release evaluators byte-for-byte unchanged.

## Context and decision

Desk RFC 0020 introduced interactive patch review and challenge histories where reviewers act concurrently across offline devices. Axio owns deterministic policy evaluation while Desk owns evidence capture and presentation, so the two systems need a narrow, replayable contract (`axio.evidence.causal/1` for the embedded graph format and `axio.evidence.eval/1` for semantics) that neither leaks Git state into Axio nor collapses partial orders into linear timestamps.

We adopt five binding boundary rules for this workstream.

- Keep the causal kernel internal to Axio until a second profile demonstrates which operations generalize; expose a new public evaluator only for the [interactive patch profile](https://github.com/flyingrobots/axio/issues/136).
- Represent statement histories as typed-key causal graphs evaluated via transitive-reduction projection, scoped maxima, and explicit adverse witness sets (`candidates`, `clean`, `contested`, `unseen`) rather than scalar attempt numbers.
- Enforce an explicit adapter trust boundary requiring recipient-supplied anchors and a complete admission manifest reconciled against recipient-selected tips before issuing any positive decision.
- Reject invalid, cyclic, cross-key, redundant-edge, or over-budget inputs deterministically with typed errors rather than repairing graphs or emitting negative decision receipts.
- Keep the [existing merge evaluator](../../../crates/axio-core/src/eval.rs), the [existing release evaluator](../../../crates/axio-core/src/release.rs), and the [M0 comparison charter](../../m0/README.md) corpus untouched with zero migration or shape-based dispatch.

These rules constrain downstream implementation issues without authorizing production enforcement, live publication, or changes to existing merge or release decisions.

## Options and trade-offs

The [founding design](<../../rfc/founding/Ratified Ridition™.md>) and [accepted integration decision](../axio-x-taskalisk/Axio-x-Taskalisk-ADR.md) require standalone deterministic evaluation and replaceable adapters.

| Option | Benefit | Cost or limit |
| --- | --- | --- |
| Internal causal kernel behind an explicit profile (`axio.evidence.causal/1`) | Preserves pure deterministic evaluation, exact concurrent witnesses, and frozen v1 evaluators | Adapters must supply transitive-reduced graphs and a reconciled admission manifest |
| Scalar attempt numbers over existing merge inputs | Reuses existing scalar fields without a graph contract | Fails on the `(2+1)` poset (`a < b` with concurrent `c`), forcing `a = c = b` if concurrency implies equality |
| Desk-authored verdict summary passed to Axio | Shrinks wire payload size | Hides original causal witnesses needed for independent offline replay and conflict auditing |
| Direct Git access inside `axio-core` | Lets Axio inspect branches directly | Breaks determinism, couples evaluation to mutable checkouts, and violates HEXAGON inward dependencies |

_Table 1. Architectural alternatives evaluated for causal statement histories._

Choose the first option. Only the partial-order graph boundary preserves hidden-intermediate ancestry (`A objects -> B comments -> A approves`), distinguishes concurrent offline objections from supersession, and keeps Axio free of ambient repository state.

## Adapter trust boundary and writer completeness

A structurally valid graph cannot prove writer completeness on its own. If Alice approves on one device (`tip-laptop-1`) and records an offline objection on another device (`tip-laptop-2`), a projected graph containing only `tip-laptop-1` satisfies every syntax, unique-key, acyclicity, and transitive-reduction check and would falsely evaluate to `Met` if accepted without source reconciliation.

To close this gap, the history adapter MUST produce a complete admission manifest binding the source law, schema, subject, selected tips, scope inventory, coverage status, projection digest, and adapter identity. Recipient configuration independently supplies the trusted policy identity, evaluation instant, admission authorities, and expected tips. Any omitted recipient-selected tip or `Partial` coverage status blocks complete evaluation of the affected scope and MUST fail admission as a complete evaluation with a typed missing-tip or partial-coverage error rather than yielding a positive decision receipt. An invalid, mismatched-subject, or substituted admission manifest MUST likewise fail admission with a typed error. Canonical wire error codes will be pinned with the profile schema in `flyingrobots/axio#136`.

## Approved initial engineering limit defaults

Stage 1 admission bounds raw bytes and structural counts before building indexes and rejects overages without truncation. Owner ratification on `2026-12-30` approves the initial offline engineering limit defaults in Table 2 for `flyingrobots/axio#134` (unblocking downstream drafting in `flyingrobots/axio#136`), while empirical benchmarking across deep chains, broad antichains, and dense joins remains a required implementation gate in `flyingrobots/axio#135` (`A03`) before profile ratification.

Raw causal input starts at `8 MiB` (`8,388,608` bytes) rather than Axio v1's `16 MiB` `MAX_INPUT_BYTES` ([normative v1 contracts](../../../contracts/v1/README.md)), while canonical output allows `16 MiB`. Causal evaluation builds `O(n^2)` ancestor reachability and scoped witness structures over projected edges, so a tighter `8 MiB` pre-decode input ceiling bounds in-memory expansion conservatively while leaving `16 MiB` headroom for canonical serialized outputs and witness sets until empirical benchmarks in `flyingrobots/axio#135` (`A03`) establish measured bounds.

| Limit | Approved initial default | Enforcement boundary | Approval status |
| --- | --- | --- | --- |
| Raw input bytes (UTF-8) | `8 MiB` (`8,388,608` bytes) | Stage 1 pre-decode byte bound | Approved initial offline default (2026-12-30); pending benchmark in `flyingrobots/axio#135` |
| JSON nesting depth | `32` levels | Stage 1 decode bound | Approved initial offline default (2026-12-30); pending benchmark in `flyingrobots/axio#135` |
| Graphs per input | `1,024` | Stage 1 pre-index bound | Approved initial offline default (2026-12-30); pending benchmark in `flyingrobots/axio#135` |
| Total events | `4,096` | Stage 1 pre-index bound | Approved initial offline default (2026-12-30); pending benchmark in `flyingrobots/axio#135` |
| Total edges | `16,384` | Stage 1 pre-index bound | Approved initial offline default (2026-12-30); pending benchmark in `flyingrobots/axio#135` |
| Canonical output bytes (UTF-8) | `16 MiB` (`16,777,216` bytes) | Deterministic output overflow refusal | Approved initial offline default (2026-12-30); pending benchmark in `flyingrobots/axio#135` |

_Table 2. Approved initial offline engineering limit defaults (ratified 2026-12-30), with empirical benchmarking tracked in `flyingrobots/axio#135`._

Replacing any approved initial default requires retained benchmark evidence across deep chains, broad antichains, and dense joins together with an explicit dated update to this table.

## Frozen merge and release baselines

Existing merge and release baselines remain byte-for-byte frozen during causal kernel ratification and rollout, and the new profile MUST NEVER dispatch by guessed input shape or fall back to the merge evaluator.

| Baseline path | Git blob SHA-1 | File SHA-256 | Freeze status |
| --- | --- | --- | --- |
| `crates/axio-core/src/eval.rs` | `41b5dca598d7ab3d130e4eb7c1f383e4459adf85` | `004f5ab65e3939116202cad387e1adaa5a54d3d11d6c87ecc77efe06cb7a6948` | Verified unchanged |
| `crates/axio-core/src/release.rs` | `0531bf165508a80b1b7df05060639cab7f35973f` | `f58ec6997108a245ca906205f7d3d8e9c209566094481ef8f8d05671352fba36` | Verified unchanged |
| `docs/m0/` frozen corpus | Tracked by `tests/m0_manifest.rs` | Verified by `cargo test --workspace --locked` | Verified unchanged |

_Table 3. Frozen merge, release, and M0 corpus baselines preserved across causal boundary ratification._

Any future modification to existing merge or release evaluation requires its own explicitly scoped decision and separate baseline ratification. Note for maintainers: [the causal kernel boundary integration suite](../../../tests/causal_kernel_boundary.rs) pins the exact SHA-256 digests of `crates/axio-core/src/eval.rs` and `crates/axio-core/src/release.rs` together with the literal limit strings in this ADR and the linked RFC, so any separately ratified baseline or limit change must update those constants in the same reviewed change.

## Offline verification controls

Run these offline commands from the repository root to reproduce the synthetic boundary controls, documentation hygiene checks, frozen M0 corpus checks, and CLI baseline regression verification for `flyingrobots/axio#134`.

```sh
cargo test --locked --test causal_kernel_boundary
cargo test --locked --test doc_hygiene
cargo test --locked --test m0_manifest
cargo run --locked -- check --human
```

_Listing 1. Reproduce the offline causal kernel boundary controls, documentation hygiene checks, and frozen M0/merge/release baseline verification._

The [boundary control module](../../../experiments/causal-evidence/control.rs) and [integration test suite](../../../tests/causal_kernel_boundary.rs) verify hidden-comment transitive reduction and concurrent witnesses, a bounded exhaustive check over `0..8` for the `(2+1)` scalar counterexample (with the general algebraic proof in the linked RFC) and exact `(2+1)` evaluation witnesses, Stage 2 omitted writer-lane, partial-coverage, subject-mismatch, and projection-digest-mismatch refusals against recipient-selected tips, Stage 3-before-Stage-4 deterministic error ordering, threshold comparisons at `limit - 1`, `limit`, and `limit + 1` for all six approved initial defaults on synthetic `InputMetrics` (without parsing raw JSON or measuring real payload bytes), baseline SHA-256 preservation, and all 24 single-key illustrative profile cases across 946 serialization checks (`821` distinct event/parent orderings plus `125` no-op parent-list reversals on single-parent or root cases, asserting `Disposition`). These controls use symbolic in-memory identifiers only and do not exercise wire encoding, RFC 8785 JCS serialization, multi-graph cross-key refusal, cryptographic authentication, aggregate quorum, or production enforcement.

## Ratification and recovery

On `2026-12-30`, James Ross ratified this causal kernel boundary and approved the initial offline engineering limit defaults in Table 2 for `flyingrobots/axio#134`, with empirical benchmarking across deep chains, broad antichains, and dense joins tracked as an implementation gate in `flyingrobots/axio#135` (`A03`). Assign the next available ADR number if published into a numbered series. Ratification adopts the linked [causal evidence evaluation RFC](../../rfc/causal-evidence/README.md) boundary while leaving [ADR 0001](../0001-m0-3-minimum-contract.md), the [delivery roadmap](../../../ROADMAP.md) gates, and the sibling [interactive patch profile](https://github.com/flyingrobots/axio/issues/136) subject to their own evidence and sign-off, with production enforcement and live publication still unauthorized.

Roll out the causal kernel offline and advisory behind the explicit profile entry point. If a conformance defect appears, disable that entry point, preserve original evidence and receipts, and mark unsupported revisions unavailable while keeping the frozen merge and release evaluators undisturbed.
