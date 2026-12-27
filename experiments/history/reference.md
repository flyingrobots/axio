---
title: Replay the Observer A reference stream
summary: Reconstruct the review and thread at admission from an independently inventoried synthetic history.
type: explanation
visibility: public
authors: [Codex]
created: 2026-12-27T05:43:00Z
updated: 2026-12-27T05:43:00Z
related: [flyingrobots/axio#117, timeline.md, ../../docs/adr/historical-reconstruction.md]
---

# Replay the Observer A reference stream

Was the thread resolved at admission? Two histories can end with an open thread and an approved review. In the [public controls](../../tests/history_reference.rs), the first history starts open, resolves at position 4 and reopens at 8. The second stays open through position 7. At that cutoff the answers are **resolved** and **open**. Both reviews were dismissed at 4 and approved again at 6. Review status alone cannot answer the thread question.

Run the controls from the repository root.

```sh
cargo test --locked --test history_reference
```

_Listing 1. Replay the reference stream. Expect 15 passed and zero failed._

## What the auditor supplies

The [reference control](reference.rs) needs the original bytes, an independent [timeline request](timeline.md) and the custodian's 32-byte BLAKE3 digest of the entire stream. The request fixes one attempt, governing policy and inclusive cutoff for all rows. A different attempt on the same head fails. The digest binds the order, coverage and metadata even if a change would leave the answer intact. The synthetic test pins a fixture digest. Real provenance and independent custody remain assumptions.

The compact JSON record uses schema `axio-history/1/reference/1` and the field order in the Rust declarations. The allowlist includes only these fields.

- The subject supplies repository, proposal, thread, head, base, integration revision and ordinal. The governing record supplies version and digest. The boundary holds time and sequence, or explicit null for an unknown cutoff.
- The synthetic inventory supplies custodian `audit`, revision `r1`, locator `w1`, expiry and retrieval cost in cents. These describe the fixture. Observer A makes no retrieval.
- Each delivery supplies id, observation time, payload, sequence, source and event time. The custodian supplies the policy interval. Review, check, queue and admission states each require their designated source.
- Each thread observation supplies observation time, sequence and state. The subject and inventory revision apply throughout. Event time comes from the corresponding timeline position when available. The initial position requires a state witness. Later positions can explicitly report no change.

The control rejects extra fields, including nested payload fields, before exporting any bytes. Diagnostics contain only a fixed refusal category. The byte comparison rejects alternate encodings. Keep the exported deliveries in arrival order, including retries and late observations. The timeline uses source sequence to break time ties. Late evidence cannot repair an earlier gap. Missing, conflicting or indeterminate thread evidence keeps the thread answer indeterminate. Absence requires an explicit witness.

## Cost and limits

The seven deliveries and eight thread observations occupy **1,509 bytes** including metadata in the pinned fixture. This count excludes the independent request, digest, temporary memory and returned answers. Each stream has a 65,536-byte input limit and allows up to 256 deliveries and 256 thread observations. The control uses no network requests or persistent evidence writes.

This offline experiment implements part of the [historical reconstruction proposal](../../docs/adr/historical-reconstruction.md). It assumes authorized synthetic inputs. It cannot authenticate providers, adjudicate eligibility, enforce retention deadlines or establish migration compatibility. It authorizes no live observation, enrollment, deployment or enforcement.

This explanation is ready for human review.
