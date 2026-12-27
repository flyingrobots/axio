---
title: Check justification after erasure
summary: Compare a structured record, a permitted text witness and no witness for the same deferred finding.
type: reference
visibility: public
authors: [Codex]
created: 2026-12-27T12:04:00Z
updated: 2026-12-27T12:04:00Z
related: [flyingrobots/axio#130, ../../docs/adr/historical-reconstruction.md]
---

# Check justification after erasure

“Later” records a reason. It fails the synthetic policy requiring both a named dependency and a retry trigger. A structured flag can establish that someone recorded a reason. Only the trusted text witness settles adequacy across this population.

_This page is ready for human editorial review. Independent and target-reader review are pending._

## Implemented capabilities

Run the [six controls](../../tests/history_justification.rs) from the repository root.

```sh
cargo test --locked --test history_justification
```

_Listing 1. Expect six passing tests and zero failures._

All four [synthetic histories](justification.rs) defer the same finding under the same policy. Table 1 fixes the answers before the [amendment classifier](amendments.md) compares views.

| Case | Permitted reason | Erased word | Recorded | Adequate |
| --- | --- | --- | --- | --- |
| 0 | Witnessed absence | None | No | No |
| 1 | later | None | Yes | No |
| 2 | retry when build B completes | red | Yes | Yes |
| 3 | retry when build B completes | blue | Yes | Yes |

_Table 1. Fixed policy answers for the four deferrals._

Case numbers, erased words and policy answers belong to the test harness. The observer receives none of these fields.

## Demonstrated guarantees

Under the [proposed protocol](../../docs/adr/historical-reconstruction.md#amendments-and-erasure), the auditor uses a closed inventory at time 14 within [10, 20). Each comparison fixes one inventory and access scenario across all four histories.

- With only the disposition, cases 0 and 1 disagree on recording. Cases 0 and 2 disagree on adequacy. Both claims are irrecoverable in this inventory. Missing evidence leaves the answer unknown.
- With the structured presence flag, recording is direct. Cases 1 and 2 share that flag and disagree on adequacy.
- With the permitted text store, a trusted read recovers both answers. It can explicitly attest that no reason was recorded. A denied or expired grant prevents a read at zero cost. An unverified read leaves both claims indeterminate. Each fetched record costs five synthetic cents per history, shared by the two claims.

The fixed relation `erase-word/1` requires cases 2 and 3 to remain indistinguishable. The tests compare the entire varying view, including the supplement and its disclosure state, across three projections and four access scenarios. Cost is constant within each comparison. Equal inputs prevent a decoder from reliably selecting the erased word. The fault control retains a single bit identifying blue. The classifier stops both claims with a retention violation before issuing a decoder.

## Outstanding evidence

The fixture supplies the permitted field separately from the erased word. It assumes correct separation, access decisions and trust in the named store. It does not test redaction, authentication, actual deletion, free-text interpretation, outside knowledge or other channels. The conclusion covers only these histories and views. Independent review must check those assumptions before extending the finding.

## Authorized deployment

The controls use public synthetic data in memory. They perform no live collection or persistent evidence writes and authorize no enrollment, deployment or enforcement.
