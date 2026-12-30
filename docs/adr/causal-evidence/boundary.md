---
title: Ratify the causal kernel boundary
summary: Decide the internal causal kernel scope, scoped maxima, typed keys, adapter trust boundary, proposed limit defaults, and frozen baseline preservation for causal evidence evaluation.
type: decision
visibility: public
status: draft
created: 2026-12-30T16:15:00Z
updated: 2026-12-30T16:15:00Z
related: [flyingrobots/axio#134, flyingrobots/axio#136, ../../rfc/causal-evidence/README.md, ../../../ROADMAP.md]
---

# Ratify the causal kernel boundary

**Proposed, ready for human review.** Adopt the architectural boundary specified in the [causal evidence evaluation RFC](../../rfc/causal-evidence/README.md) for `flyingrobots/axio#134`: build the causal kernel as an internal pure Rust module behind an explicit profile, separate structural graph validity from source writer completeness via an admission manifest, pin proposed engineering limit defaults pending measurement, and keep existing merge and release evaluators byte-for-byte unchanged.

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

To close this gap, the history adapter MUST produce a complete admission manifest binding the source law, schema, subject, selected tips, scope inventory, coverage status, projection digest, and adapter identity. Recipient configuration independently supplies the trusted policy identity, evaluation instant, admission authorities, and expected tips. Any omitted recipient-selected tip or `Partial` coverage status MUST fail admission with a typed error (`MissingSelectedTip` or `PartialCoverage`) rather than yielding a positive decision receipt.

## Proposed engineering limit defaults

Stage 1 admission bounds raw bytes and structural counts before building indexes and rejects overages without truncation. The table below records the proposed offline reference defaults pending empirical measurement across deep chains, broad antichains, and dense joins.

| Limit | Proposed default | Enforcement boundary | Approval status |
| --- | --- | --- | --- |
| Raw input bytes (UTF-8) | `8 MiB` (`8,388,608` bytes) | Stage 1 pre-decode byte bound | Proposed default — awaiting measurement or owner approval |
| JSON nesting depth | `32` levels | Stage 1 decode bound | Proposed default — awaiting measurement or owner approval |
| Graphs per input | `1,024` | Stage 1 pre-index bound | Proposed default — awaiting measurement or owner approval |
| Total events | `4,096` | Stage 1 pre-index bound | Proposed default — awaiting measurement or owner approval |
| Total edges | `16,384` | Stage 1 pre-index bound | Proposed default — awaiting measurement or owner approval |
| Canonical output bytes (UTF-8) | `16 MiB` (`16,777,216` bytes) | Deterministic output overflow refusal | Proposed default — awaiting measurement or owner approval |

_Table 2. Proposed engineering limit defaults pending benchmark measurement and owner ratification._

Replacing any default requires retained benchmark evidence across deep chains, broad antichains, and dense joins together with an explicit dated update to this table.

## Frozen merge and release baselines

Existing merge and release baselines remain byte-for-byte frozen during causal kernel ratification and rollout, and the new profile MUST NEVER dispatch by guessed input shape or fall back to the merge evaluator.

| Baseline path | Git blob SHA-1 | File SHA-256 | Freeze status |
| --- | --- | --- | --- |
| `crates/axio-core/src/eval.rs` | `41b5dca598d7ab3d130e4eb7c1f383e4459adf85` | `004f5ab65e3939116202cad387e1adaa5a54d3d11d6c87ecc77efe06cb7a6948` | Verified unchanged |
| `crates/axio-core/src/release.rs` | `0531bf165508a80b1b7df05060639cab7f35973f` | `f58ec6997108a245ca906205f7d3d8e9c209566094481ef8f8d05671352fba36` | Verified unchanged |
| `docs/m0/` frozen corpus | Tracked by `tests/m0_manifest.rs` | Verified by `cargo test --workspace --locked` | Verified unchanged |

_Table 3. Frozen merge, release, and M0 corpus baselines preserved across causal boundary ratification._

Any future modification to existing merge or release evaluation requires its own explicitly scoped decision and separate baseline ratification.

## Offline verification controls

Run the offline boundary verification suite from the repository root to reproduce every acceptance check in `flyingrobots/axio#134`.

```sh
cargo test --locked --test causal_kernel_boundary
```

_Listing 1. Reproduce the offline causal kernel boundary controls._

The [boundary control module](../../../experiments/causal-evidence/control.rs) and [integration test suite](../../../tests/causal_kernel_boundary.rs) verify the hidden-comment transitive reduction and concurrent witnesses, the `(2+1)` scalar impossibility proof, the omitted writer-lane refusal against recipient-selected tips, all six limit boundaries, baseline SHA-256 preservation, and all 24 single-key semantic cases across 946 serialization permutations. These controls use symbolic in-memory identifiers only and do not exercise wire encoding, cryptographic authentication, aggregate quorum, or production enforcement.

## Ratification and recovery

Assign the next available ADR number if published into a numbered series, recording the deciding authority, date, reviewed revision, approved limits, and disposition. Ratification adopts the linked [causal evidence evaluation RFC](../../rfc/causal-evidence/README.md) boundary while leaving [ADR 0001](../0001-m0-3-minimum-contract.md), the [delivery roadmap](../../../ROADMAP.md) gates, and the sibling [interactive patch profile](https://github.com/flyingrobots/axio/issues/136) subject to their own evidence and sign-off.

Roll out the causal kernel offline and advisory behind the explicit profile entry point. If a conformance defect appears, disable that entry point, preserve original evidence and receipts, and mark unsupported revisions unavailable while keeping the frozen merge and release evaluators undisturbed.
