---
title: Replay a thread checkpoint at admission
summary: Check Observer B against two synthetic histories and interpret witness costs, refusals and gaps.
type: reference
visibility: public
authors: [Codex]
created: 2026-12-27T05:43:00Z
updated: 2026-12-27T05:50:03Z
related: [flyingrobots/axio#118, ../../docs/adr/historical-reconstruction.md]
---

# Replay a thread checkpoint at admission

_This page is ready for human editorial review._

Both [synthetic histories](../../tests/history_checkpoint.rs) show an open thread at position 8. At admission, position 7, only the thread resolved at position 4 was resolved. Run the paired control and its failure cases from the repository root.

```sh
cargo test --locked --test history_checkpoint
```

_Listing 1. Run the offline Observer B controls. Expect 23 passed and zero failed._

## Implemented capabilities

The [checkpoint experiment](checkpoint.rs) answers one [historical question](../../docs/adr/historical-reconstruction.md#original-contract) about one named thread. The in-memory projection has a single version, `axio-history/1/checkpoint/1`.

1. At capture, `project` checks the [admission timeline](timeline.md). Use at most 256 deliveries and 256 thread rows per attempt. A thread row shares the event time and source position of its timeline event. It has its own observation time. Approval and dismissal alone say nothing about resolution.
2. Supply an explicit state or unchanged row for every position from 2 through the inclusive cut. Only rows observed by admission count. Out-of-order rows are sorted by position. Identical retries agree. A gap, conflicting state, indeterminate state or incomplete timeline yields an incomplete projection. A complete projection retains the initial event time and ordered state changes.
3. At replay, supply the independent request, inventory and a single witness store. The request fixes repository, proposal, thread, head, base, integration revision, attempt, instant, sequence and governing policy revision and digest. The inventory names the source revision, permitted locator, acquiring custodian, exclusive expiry and synthetic retrieval cost. Replay takes neither the timeline nor a reference observer.
4. The initial witness must identify the same subject, source revision and position 1. Its observation must fall between the initial event and admission, inclusive. The last explicit state wins, or the witnessed initial state if unchanged. Absence requires an explicit observation.

Keep the result and access counts with the projection and request. `Initial` reports the witnessed state at position 1. `Changed` reports the deciding position and state. `Indeterminate` identifies a coverage defect or a denied, expired, missing, late or indeterminate initial witness.

After binding checks, an incomplete projection records one reason. A timeline problem takes precedence. The projector orders deliveries by source position and delivery identifier before checking the timeline. For a complete timeline, the earliest defective thread position wins. Distinct rows at that position yield a conflict even if one row explicitly reports an unknown state. The stored reason includes the affected position or delivery identifier when available.

## Demonstrated guarantees

A mismatched request or inventory (`Binding`) or undeclared store (`Locator`) causes refusal before lookup. Invalid timeline bindings fail during capture. A mismatched witness (`Witness`) fails after a charged read.

- An incomplete projection, including a missing boundary, returns indeterminate with zero attempts.
- A denied or expired read returns indeterminate with one attempt, one denial and zero fetches. A missing witness produces one attempt and zero denials or fetches. Neither incurs a charge.
- A fetched witness costs five cents in the fixture, even when late. A late or indeterminate initial state leaves the answer indeterminate. Each replay allows at most one attempt and has no fallback.

For the resolved history, `retained_bytes_include_initial_witness` checks 147 projection bytes and 68 witness bytes against separate compact JSON vectors. The missing position 2 fixture retains 142 projection bytes including its gap reason. Custodian accounting includes the stored witness even when replay lacks permission. It measures uncompressed payloads. External request copies, runtime memory, storage overhead and backups remain unmeasured.

## Outstanding evidence

The caller must establish provenance, custodian authority, the access decision at admission and immutable revision identity. The auditor trusts the checkpoint issuer to check coverage and retain the correct deltas. There is no independent authentication of that derivation or decoder for external bytes. An operator's admission record cannot establish eligibility, delegation, the cause of a resolution or compliance with an erasure agreement.

## Authorized deployment

The controls use only synthetic in-memory inputs, with zero network reads and zero persistent evidence writes. They authorize no live observation, enrollment, publication, deployment or enforcement.
