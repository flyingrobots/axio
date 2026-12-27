---
title: Recover missing deliveries without changing admission evidence
summary: Replay paired synthetic histories, identify residual gaps and compare dated assessments.
type: reference
visibility: public
authors: [Codex]
created: 2026-12-27T11:25:00Z
updated: 2026-12-27T11:25:00Z
related: [flyingrobots/axio#124, ../../docs/adr/historical-reconstruction.md]
---

# Recover missing deliveries without changing admission evidence

_This page is ready for human editorial review. Target-reader review is pending._

A thread opens at position 1, resolves at 4 and reopens at 8. A second thread stays open. Both snapshots at 8 show open. Drop position 4 and both answers at admission, position 7, become indeterminate. Restoring that position distinguishes resolved from open in a separately dated assessment.

Run the [synthetic controls](../../tests/history_recovery.rs) from the repository root.

```sh
cargo test --locked --test history_recovery
```

_Listing 1. Expect nine passing tests and zero failures._

## Implemented capabilities

The [recovery control](recovery.rs) freezes a custodian's evidence and answer at admission. Each delivery pairs a [timeline event](timeline.md) with a thread observation at the same position and observation time. Position 1 requires an explicit state. Later positions may explicitly report no change.

Recovery takes a new date and checks the attempt, inclusive cut, governing version and digest, and source inventory against the original. A mismatch refuses the request before access. The date must advance. Denial or expiry yields an indeterminate assessment without reading the batch or charging a fee.

A permitted retrieval costs five synthetic cents per batch in this fixture. Only observations available by the assessment date and within the original sequence qualify. A temporary copy exposes those events to the original timeline validator at admission. The retained evidence keeps actual observation times. Policy validity, event times and admission position still use the original cut.

## Demonstrated guarantees

Table 1 follows one repair from inventory revision `r1`, locator `w1`, custodian `audit`. Admission and first detection occur at tick 10. Each row has its own assessment bytes.

| Assessment tick | Positions supplied | Remaining gaps | Answer at position 7 | Retrieval cents |
| --- | --- | --- | --- | --- |
| 10 | 2–6 | 1, 7 | Indeterminate | 0 |
| 12 | 1 | 7 | Indeterminate | 5 |
| 14 | 7 | None | Resolved | 5 |
| 15 | 7 again | None | Resolved | 5 |

_Table 1. Later retrievals preserve the original answer and evidence byte for byte._

The tests drop each position in turn, rotate reversed retries and submit conflicting states, events and delivery identifiers in both orders. Contradictions remain indeterminate after another matching delivery. A row observed at tick 13 cannot support an assessment at tick 12.

## Outstanding evidence

This bounded control assumes a trusted custodian and a single immutable inventory. It accepts at most 256 rows per batch, 256 distinct retained rows and a cut through position 256. Exact retries share storage. It records every missing position and the timeline validator's first reported defect. The byte comparison uses an in-process encoding with debug labels. It establishes no durable wire format, independent source authentication or storage guarantee.

The custodian retains an event history. This exercise does not measure [checkpoint](checkpoint.md) storage, give an observer access to another observer's records or award retrospective credit under the [proposed protocol](../../docs/adr/historical-reconstruction.md). Independent review remains pending.

## Authorized deployment

Only synthetic offline inputs are in scope. The control performs zero network reads and zero persistent evidence writes. No live observation, enrollment, publication, deployment or enforcement is authorized.
