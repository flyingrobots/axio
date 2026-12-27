---
title: Compare ordinary records at admission and day 30
summary: Run the offline Arm C controls and interpret missing, conflicting and corrected evidence.
type: reference
visibility: public
authors: [Codex]
created: 2026-12-27T04:52:00Z
updated: 2026-12-27T04:52:00Z
related: [flyingrobots/axio#111, ../../docs/adr/historical-reconstruction.md]
---

# Compare ordinary records at admission and day 30

_This page is ready for human editorial review._

A correction on day 30 can change the later score. It cannot establish what an auditor could retrieve at admission. Run the [synthetic controls](../../tests/history_ordinary.rs) from the repository root to check this distinction.

```sh
cargo test --locked --test history_ordinary
```

_Listing 1. Run the ordinary-record comparison for Arm C._

## Implemented capabilities

The [offline scorer](ordinary.rs) freezes one inventory at a time. Supply the same trusted request to both assessments. Each snapshot must answer the [original question](../../docs/adr/historical-reconstruction.md) for the exact subject, instant, inclusive sequence and governing policy. Only the retrieval deadline changes.

- `Original` requires an inventory dated at the attempt.
- `Day30` requires a separate inventory dated exactly 2,592,000 seconds later.

Each inventory lists the required witnesses for that assessment. Each entry records its source revision, access, retrieval time in UTC seconds when known and synthetic cost in cents. The scorer keeps a snapshot only for permitted retrievals at or before the matching deadline. A missing or excluded witness leaves a gap. Never supply a later inventory as a substitute for a missing original.

## Demonstrated guarantees

In `correction_changes_only_the_later_score`, the first archive revision reports an open thread. The later inventory initially agrees. Replacing that inventory with a corrected revision yields resolved on day 30. The frozen original still reports open and retains the first revision and its seven-cent cost.

The scorer returns an answer only when the complete witnesses agree. Absence needs an explicit witness. Count `Missing` (no inventory), `Unavailable` (empty inventory or a gap) and `Conflict` (disagreement among complete witnesses) as indeterminate. Keep invalid requests separate. `WrongInventory` flags a mismatched date, `Overflow` an unrepresentable deadline and `Refused` a failed [snapshot binding](protocol.rs).

## Outstanding evidence

The caller establishes inventory completeness, permissions, provenance and which revisions a correction supersedes. If both conflicting revisions remain required, neither wins by retrieval order. These in-memory fixtures cannot authenticate a date, establish real retrieval costs, recover missing attempts or adjudicate eligibility.

## Authorized deployment

These controls use synthetic data only. They authorize no live collection, enrollment, publication or enforcement.
