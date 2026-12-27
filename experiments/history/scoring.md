---
title: Score historical reconstructions
summary: Compare decisions, explanations and remediation independently at admission and track later recoveries.
type: reference
visibility: public
authors: [Codex]
created: 2026-12-27T11:25:00Z
updated: 2026-12-27T11:25:00Z
related: [flyingrobots/axio#126, ../../docs/adr/historical-reconstruction.md]
---

# Score historical reconstructions

Run the [synthetic cases](../../tests/history_scoring.rs) from the repository root with the locked Rust dependencies.

```sh
cargo test --locked --test history_scoring
```

_Listing 1. Expect nine passing tests. A failure names the case and shows the unequal values._

## Implemented capabilities

The [scorer](scoring.rs) takes one census row per attempt. Supply three frozen outputs in order from the [reference stream](reference.md), [checkpoint](checkpoint.md) and [ordinary records](ordinary.md). Each has its own answer and costs. Use a missing answer when no output exists. The controls supply synthetic summaries directly and assume the caller has checked evidence availability at each date.

Two synthetic reviewers assess the same attempt without arm labels. On each disputed field a third vote must agree with a determinate vote to settle it. Unknown fields stay outside their respective denominators. Each arm retains counts in census order, by repository and proposal, and overall.

- **Decision** requires the exact thread state and eligibility. The fixture assumes an expired grant makes the attempt ineligible even if admitted. Admission supplies no eligibility evidence.
- **Explanation** requires identical sets of reason codes and verified witness identifiers. Order and repeats have no weight.
- **Remediation** requires identical technical scope and repair tick.

A different subject or cut refuses the output across all three dimensions. A missing or refused answer earns zero matches against known fields. A rate is the exact pair of matches and known cases, unavailable for an empty denominator. Each proposal also has lower and upper counts over all its attempts. Count all unknown judgments as misses, then as matches. These bounds describe missing information within the cluster. They do not estimate sampling error.

## Demonstrated guarantees

Omitting the grant witness loses only explanation credit. Moving the repair by one tick loses only remediation credit. The decision counters distinguish a claim on unknown truth, an eligible prediction against known ineligibility and a lost determinate answer. The last includes refusals. Disagreements count once per attempt even when the third vote resolves them.

An originally missing or incomplete decision with known truth can recover through an exact day-30 decision. Refusals and determinate errors cannot earn recovery credit. The later summary includes supplied reassessments only. A missing reassessment earns no recovery. Later changes leave admission counts and costs untouched.

The checkpoint example charges 147 local bytes plus 68 external bytes even on denial. A late fetch costs five cents despite the missing answer. Missing size measurements make the aggregate size unavailable. Supply measured attempts, denials, fetches and cents, including failures, for each assessment.

## Outstanding evidence

The [proposed comparison](../../docs/adr/historical-reconstruction.md#proposed-comparison) still needs human review. This page is ready for human editorial review. Target-reader review is pending. The fixtures assume unique attempts, independent votes, verified identifiers and a frozen inventory. They neither run the three collectors nor establish human agreement. Compression, backups, latency, reviewer effort, missing-event detection and recovery duration remain unmeasured.

## Authorized deployment

Offline synthetic controls only. No live observation, enrollment, publication, deployment or enforcement is authorized.
