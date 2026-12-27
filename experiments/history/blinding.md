---
title: Blinded resolution study
summary: Preregister the sampling frame, masking procedure and uncertainty bounds for comparing thread resolution with technical repair.
type: reference
visibility: public
authors: [Codex]
created: 2026-12-27T04:52:00Z
updated: 2026-12-27T04:52:00Z
related: [flyingrobots/axio#112, ../../docs/adr/historical-reconstruction.md]
---

# Blinded resolution study

**Preregistration `axio-blind/1`, ready for human review.** At the admission cut, is technical repair more common among administratively resolved threads than open threads? Estimate the difference in repair proportions, resolved minus open. Even a positive contrast cannot establish causation or justify treating a resolution flag as proof of repair.

## Freeze the frame before sampling

Apply the [historical reconstruction protocol](../../docs/adr/historical-reconstruction.md) to its entire proposed 30-day cohort, including refusals and carry-ins. Count each distinct review thread at each admission attempt once. Repeated attempts stay distinct even on the same head. Bind the original technical concern and review target to the attempt subject, inclusive cut and governing authority. Use evidence available through that cut. Preserve subsequent corrections separately.

An independent custodian freezes the census, inventory, prior-exposure register and exclusion counts with versioned digests. Reconcile missing attempts, missing boundaries and rejected bindings separately. Never invent a row for a missing cut. Exclude previously disclosed examples and their repeats, including feasibility cases, training examples and public controls. Exclude explicitly witnessed absent threads. Retain incomplete status evidence as unknown and incomplete technical evidence for adjudication. No exclusions based on repair, author, admission or merger.

## Select and mask

Separate selection order from delivery order so that packet position does not encode a stratum.

1. Before scoring, the custodian assigns a uniformly random permutation of unique unsigned 64-bit study IDs to the frozen rows and seals the mapping for replay. Refuse duplicate IDs. Never redraw. Synthetic fixtures supply the mapping directly.
2. Within each of resolved, open and unknown, sort ascending by SHA-256 bytes of the UTF-8 string `axio-blind/1/select/ID` with decimal ID, no leading zeros or newline. The prefix is the fixed selection seed. Break ties by ascending numeric ID.
3. Select the first `n = min(N, 20)` without replacement from each eligible population of size N. This caps workload at 60 packets. Under random assignment the inclusion probability is n/N and the analysis weight is N/n. Keep empty strata as (0, 0) with no weight or estimate. Never transfer unused slots.
4. Pool and sort again with prefix `axio-blind/1/present/` and the same encoding and tie rule. Assign consecutive zero-based slots. Keep IDs, status, counts, weights and the slot mapping with the custodian. Release only masked packets to reviewers.

The custodian takes no part in technical adjudication.

## Judge independently

For a separately authorized study, prepare a neutral statement of the original defect, minimal deidentified before-and-at-cut code and relevant test evidence. Remove resolution events, thread text and disposition, reviewer and bot signatures, timestamps, links, revision identifiers, admission result and arm labels. A second preparer checks for residual clues, including filenames and ordering. If removing clues destroys the evidence, retain the slot as unknown. Stop on isolation failure.

Two reviewers independently record scope, evidence of repair by the cut, earliest supported repair interval and any recognition or status clue before seeing each other's answers. A repair requires evidence that the original failure no longer holds across the affected scope. A reproduced failure or demonstrated partial repair counts as unrepaired. A passing test alone, missing context or ambiguous timing leaves repair unknown. A third blinded reviewer examines disagreements. Keep unresolved cases unknown. Freeze all assessments and leakage reports before the custodian joins by slot. Report recognized cases as unknown without replacement. On confirmed leakage withhold the comparison and revise the design before further use.

## Report uncertainty

For each known status let R be weighted repaired mass, U weighted unknown repair mass and T total sampled weight including unrepaired cases. Report the interval [R/T, (R+U)/T]. Subtract the open upper endpoint from the resolved lower endpoint for the lower contrast and reverse endpoints for the upper contrast. If either T is zero the contrast is unavailable. Report unknown status separately with its own repair bounds. For sensitivity, range over all assignments of those rows to resolved, open or absent, retaining original weights and reporting undefined contrasts separately.

These bounds address missing outcomes within the draw. They do not cover sampling error or missing census rows. Report proposal counts and recompute bounds leaving out one proposal at a time, keeping repeated attempts together and flagging unavailable estimates. Treat this as a sensitivity check. Make no population precision claim.

## Reproduce the synthetic control

Run from the repository root.

```sh
cargo test --locked --test history_blinding
```

_Listing 1. Exercise the in-memory draw and packet projection._

**Implemented capabilities.** The [control](blinding.rs) accepts synthetic rows only by convention. It models technical evidence with one nullable regression indicator. It performs no collection or adjudication.

**Demonstrated guarantees.** The [six tests](../../tests/history_blinding.rs) check reordered input, fixed selection, empty strata, exclusions, duplicate refusal and the complete packet schema. For resolved IDs 1 through 21, ID 4 drops out and the weight is 21/20. Changing status with membership fixed must leave packet contents and order unchanged.

**Outstanding evidence.** Passing controls cannot establish reviewer independence, resistance to recognition in real code, or predictive value. A failed control blocks a study proposal.

**Authorized deployment.** None. [Issue 112](https://github.com/flyingrobots/axio/issues/112) covers synthetic design only. Live read, storage and publication budgets remain zero. Require separate witnessed approval under the historical protocol before enrollment or study execution.
