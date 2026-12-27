---
title: Replay an admission timeline offline
summary: Interpret synthetic evidence of review, policy, check, queue and admission at one attempt.
type: explanation
visibility: public
authors: [Codex]
created: 2026-12-27T04:51:00Z
updated: 2026-12-27T04:51:00Z
related: [flyingrobots/axio#110, ../../docs/adr/historical-reconstruction.md]
---

# Replay an admission timeline offline

Can an unchanged head hide a dismissed review? In the [synthetic history](../../tests/history_timeline.rs), approval at position 2 lapses at 4 and returns at 6. All three share a timestamp. A gate records admission through the queue at 7. If a check failure replaces the reapproval, the review remains dismissed even though the gate still records admission.

Run the controls from the repository root.

```sh
cargo test --locked --test history_timeline
```

_Listing 1. Run the offline timeline controls. Expect 25 passed and zero failed._

## What the observer can establish

The [replay experiment](timeline.rs) uses the [original contract](../../docs/adr/historical-reconstruction.md#original-contract) from `axio-history/1`. An independent request fixes the subject, governing revision and digest, admission time and inclusive sequence. The synthetic log begins at one. Its positions span all five kinds of evidence for this attempt. This assumes a common ordering witness across sources.

The observer uses deliveries seen by the admission instant through the requested position. Event time records when the change occurred. Observation time records when the evidence arrived. A reapproval delivered late leaves a gap at 6. A dismissal at 8 cannot affect the earlier result. Exact retries add no new event, even with a fresh delivery identifier.

Each visible event must match the repository, proposal, thread, head, base, integration revision and attempt number. Each role can supply only its own facts. The independent custodian supplies a policy effective from its start through the instant before its end. A proposal cannot supply policy. The gate must witness the exact admission time and position.

## How to interpret a result

Keep the result with its request and input log. Three outcomes are possible.

- `Observed` reports the last review, check and queue states with a witnessed admission through the queue or a witnessed refusal. A refusal by the gate is a valid observation.
- `Indeterminate` identifies a missing boundary, gap, conflicting sequence or delivery, time regression or missing witness. Even a contiguous log ending in a queue exit cannot establish admission. The control stops at a defect and does not enumerate every problem.
- `Err` rejects invalid subject, provenance, policy, clock or boundary bindings. The fixture also rejects batches above 256 deliveries before filtering to bound memory.

An empty admission record therefore leaves the historical result indeterminate even when every check passed.

## Limits

The control uses symbolic source identities and assumes verified provenance. It retains the request and evidence as test inputs. It does not authenticate provider events, adjudicate eligibility, verify delegation, classify migration or reconstruct an actual provider log. It performs no live collection or persistent evidence writes. This offline experiment grants no enrollment, deployment or enforcement authority.

This explanation is ready for human review.
