---
title: CodeRabbit counterfactual policy experiment — methodological amendment 1
summary: Methodological amendment separating pre-termination and post-termination waiting, defining distinct historical versus hypothetical baseline policy IDs, and preregistering four prospective shadow hypotheses.
type: reference
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T20:20:00Z
updated: 2026-12-15T01:25:00-08:00
related: [flyingrobots/axio#58, PROTOCOL.md, FEASIBILITY_REPORT.md]
---

# CodeRabbit counterfactual policy experiment — methodological amendment 1

This document records **Methodological Amendment 1** to [the preregistered CodeRabbit experiment protocol](PROTOCOL.md) following [the initial 12-PR retrospective feasibility report](FEASIBILITY_REPORT.md) and [its machine-readable metrics output](feasibility-metrics.json). The original [experiment preregistration](PROTOCOL.md) is preserved intact without silent revision; this amendment adds stricter waiting-time accounting, distinct baseline policy identities, and preregistered prospective hypotheses for the 30-day shadow pilot.

> [!IMPORTANT]
> **Research-only boundary.** This amendment authorizes **zero production admission, branch-protection, GitHub ruleset, or merge-gate changes**. All evaluations remain strictly offline/shadow via unmodified `axio-core` (`axio.merge.eval/1`) with no expansion of the v1 predicate algebra.

## 1. Separation of pre-termination and post-termination waiting (item 5.1)

In the initial feasibility sample, the modeled strict-wait counterfactual `w_p0 = max(0, t_coderabbit_completed - t_other_obligations_ready)` summed to **3,329 s** across `n = 7` uncensored completed candidates. Inspection of candidate termination timestamps (`t_merged_or_superseded`) showed that **798 s** of that modeled total occurred *strictly after* actual candidate termination (merge or supersession) because CodeRabbit completed post-merge on three candidates.

To prevent counterfactual post-termination waiting from ever being conflated with historically incurred delay, [the deterministic feasibility analysis script](analyze.py) and [the feasibility metrics summary](feasibility-metrics.json) preserve the modeled strict-wait counterfactual (`3,329 s`) while decomposing and reporting five distinct quantities:

| Accounting component | Formula / definition | Initial sample value | Epistemic label |
| --- | --- | --- | --- |
| **1. Observed pre-termination opportunity intervals** | `max(0, min(t_coderabbit_completed, t_merged_or_superseded) - t_other_obligations_ready)` | **2,531 s** sum (`n = 7` uncensored candidates) | `derived_measurement` |
| **2. Additional hypothetical post-termination waiting** | `max(0, t_coderabbit_completed - max(t_merged_or_superseded, t_other_obligations_ready))` | **798 s** sum (`3` nonzero candidates; never historically incurred) | `counterfactual_outcome` |
| **Modeled strict-wait counterfactual (`p0-strict-completion`)** | `max(0, t_coderabbit_completed - t_other_obligations_ready)` (sum of 1 + 2) | **3,329 s** sum (`n = 7` uncensored candidates) | `counterfactual_outcome` |
| **3. Right-censored durations** | `max(0, t_merged_or_superseded - t_other_obligations_ready)` where `t_coderabbit_completed` is `null` | **1,186 s** lower-bound sum (`n = 5` right-censored candidates) | `unresolved_uncertainty` |
| **4. Actual evidenced blocking (historical policy)** | GitHub ruleset-enforced CodeRabbit blocking vs. operational workflow convention | **0 s** ruleset-enforced (`0 / 12` PRs required CodeRabbit in GitHub rulesets); **2,531 s** operational pre-termination wait | `observed_fact` |
| **5. Indeterminate intervals** | PRs with zero observed completed evaluable candidates (unobserved or fully right-censored) | **5** unobserved/fully-censored PRs (`3` partially censored PRs; `11` candidates missing non-CR readiness) | `unresolved_uncertainty` |

_Table 1.1. Decomposition of modeled strict-wait counterfactual duration into observed pre-termination opportunity intervals, hypothetical post-termination waiting, right-censored bounds, ruleset-enforced blocking, and indeterminate intervals._

### 1.1. Per-candidate post-termination breakdown (`798 s` total)

Only three uncensored candidates contributed nonzero hypothetical post-termination waiting:

| Pull request | Candidate ID | Modeled strict wait (`p0-strict-completion`) | Observed pre-termination interval | Additional hypothetical post-termination wait |
| --- | --- | ---: | ---: | ---: |
| `flyingrobots/axio#17` | `axio-17-77a5a1fd` | `301 s` | `3 s` | `298 s` |
| `flyingrobots/taskalisk#431` | `taskalisk-431-e232e2f0` | `636 s` | `609 s` | `27 s` |
| `flyingrobots/taskalisk#525` | `taskalisk-525-58a8a821` | `666 s` | `193 s` | `473 s` |
| **Subtotal (`3` post-termination candidates)** | — | **`1,603 s`** | **`805 s`** | **`798 s`** |
| **Remaining `4` uncensored candidates** | `axio#6`, `taskalisk#522`, `#534`, `#538` | `1,726 s` | `1,726 s` | `0 s` |
| **Total (`n = 7` uncensored candidates)** | — | **`3,329 s`** | **`2,531 s`** | **`798 s`** |

_Table 1.2. Exact candidate-level decomposition of the `3,329 s` modeled strict-wait counterfactual into `2,531 s` observed pre-termination waiting and `798 s` hypothetical post-termination waiting._

Reports and summaries must **never** describe the `798 s` hypothetical post-termination interval (or the combined `3,329 s` strict-wait total) as historically incurred merge delay.

## 2. Distinct policy identities for historical vs. hypothetical baselines (item 5.2)

The initial preregistration used a single baseline identifier (`coderabbit-exp/p0-historical/v1`) to represent unconditional CodeRabbit completion. Empirical inspection of `flyingrobots/axio` and `flyingrobots/taskalisk` showed that actual GitHub rulesets did not require CodeRabbit (`0 / 12` PRs), while operational workflow conventions used a bounded wait (~10 minutes). Conflating those regimes under one `p0-historical` label blurs observed enforcement with hypothetical strict completion.

Amendment 1 defines distinct, RFC 8785 JCS-pinned policy identities in [policies/manifest.json](policies/manifest.json) while keeping all six original policy files and digests untouched so all 240 retained feasibility receipts remain byte-for-byte verifiable:

| Policy family | Policy ID | File | Role | CodeRabbit obligation | Findings gate |
| --- | --- | --- | --- | --- | --- |
| Historical ruleset | `coderabbit-exp/p0-ruleset-historical/v1` | [p0-ruleset-historical.json](policies/p0-ruleset-historical.json) | Actual historical GitHub branch ruleset enforcement (`0/12` PRs required CodeRabbit) | None | None (ruleset only requires `ci`, `review`, `conversations_resolved`) |
| Operational workflow | `coderabbit-exp/p0-workflow-operational/v1` | [p0-workflow-operational.json](policies/p0-workflow-operational.json) | Actual operational workflow convention (~10m bounded wait) | `coderabbit_opportunity_10m` | `coderabbit_findings_clear` |
| Strict completion | `coderabbit-exp/p0-strict-completion/v1` | [p0-strict-completion.json](policies/p0-strict-completion.json) | Hypothetical unconditional CodeRabbit completion baseline | `coderabbit_review` | `coderabbit_findings_clear` |
| Legacy alias (frozen) | `coderabbit-exp/p0-historical/v1` | [p0-historical.json](policies/p0-historical.json) | Preserved original preregistration baseline (equivalent to `p0-strict-completion`) | `coderabbit_review` | `coderabbit_findings_clear` |
| Advisory | `coderabbit-exp/p1-advisory/v1` | [p1-advisory.json](policies/p1-advisory.json) | Advisory review (no completion wait; known adverse findings still block) | None | `coderabbit_findings_clear` |
| Bounded (`5m`) | `coderabbit-exp/p2-bounded-5m/v1` | [p2-bounded-5m.json](policies/p2-bounded-5m.json) | 5-minute bounded review opportunity | `coderabbit_opportunity_5m` | `coderabbit_findings_clear` |
| Bounded (`10m`) | `coderabbit-exp/p2-bounded-10m/v1` | [p2-bounded-10m.json](policies/p2-bounded-10m.json) | 10-minute bounded review opportunity | `coderabbit_opportunity_10m` | `coderabbit_findings_clear` |
| Bounded (`15m`) | `coderabbit-exp/p2-bounded-15m/v1` | [p2-bounded-15m.json](policies/p2-bounded-15m.json) | 15-minute bounded review opportunity | `coderabbit_opportunity_15m` | `coderabbit_findings_clear` |
| Bounded (`30m`) | `coderabbit-exp/p2-bounded-30m/v1` | [p2-bounded-30m.json](policies/p2-bounded-30m.json) | 30-minute bounded review opportunity | `coderabbit_opportunity_30m` | `coderabbit_findings_clear` |

_Table 2.1. Complete set of nine pinned v1 experimental policies in `policies/manifest.json`. All nine validate against `contracts/v1/merge-input.schema.json` and unmodified `axio-core` without expanding v1 predicate algebra._

Assigning separate policy IDs to historical rulesets, operational conventions, and hypothetical strict waiting prevents counterfactual comparisons from misattributing baseline behavior.

## 3. Preregistered prospective hypotheses (item 5.3)

The initial feasibility sample (`n = 12` PRs, `23` eligible candidates) is a small, retrospective, unblinded dataset suitable for **hypothesis generation only**, not confirmatory policy selection. The following four hypotheses are preregistered for prospective evaluation during the 30-day shadow pilot:

1. **H1 — Greater marginal value on large or complex changes (`assumption` to test prospectively):** CodeRabbit provides greater marginal value (post-deduplication exclusive `genuine_defect` and `correctness_or_reliability_risk` findings) on large or structurally complex changes than on small or routine changes.
2. **H2 — 10-minute opportunity window cliff (`assumption` to test prospectively):** A 10-minute opportunity window (`p2-bounded-10m`) may terminate just before high-value CodeRabbit findings arrive on large or complex changes (observed at `624–655 s` in the initial sample).
3. **H3 — 15-minute opportunity window capture improvement (`assumption` to test prospectively):** A 15-minute opportunity window (`p2-bounded-15m`) may improve capture of exclusive material findings relative to a 10-minute window while still bounding exposure to rate-limit or stalled-review tails relative to unconditional completion (`p0-strict-completion`).
4. **H4 — Footprint vs. raw LOC (`assumption` to test prospectively):** Structural change **Footprint** (blast radius, touched public interfaces, control-flow or state-machine surfaces, and cross-module spread) may predict marginal CodeRabbit reviewer value better than raw lines of code (LOC).

### 3.1. Prospective evaluation safeguards

Table 3.1 defines the three methodological safeguards governing prospective hypothesis testing across the 30-day shadow pilot.

| Safeguard | Requirement |
| --- | --- |
| Shadow-only execution | All four hypotheses are evaluated prospectively in shadow mode without changing production admission, branch protection, or GitHub rulesets. |
| Sample-size discipline | Small-sample retrospective patterns from the `n = 12` feasibility dataset are not treated as established causal effects; prospective evaluation requires pre-specified sample accumulation and explicit uncertainty bounds. |
| Reviewer-blinded adjudication | Wherever practical during the prospective shadow pilot, finding payloads are stripped of bot templates, reviewer handles, and posting timestamps before adjudication so `blind_attribution_preserved: true` can be achieved and audited per finding in [the finding adjudication JSON Schema](adjudication-schema.json). |

_Table 3.1. Methodological safeguards governing prospective shadow evaluation of H1 through H4._

Applying these three safeguards keeps prospective measurements non-invasive and resistant to reviewer attribution bias.

## 4. Appendices

Section 4 records authorship, verification checks, and pending human editorial review for this methodological amendment.

### 4.1. Colophon

Table 4.1 summarizes how Methodological Amendment 1 was authored and verified offline.

| Field | Detail |
| --- | --- |
| Date | 2026-12-15 |
| Authors | Gemini 3.1 Pro (delegated policy-experiment worker for `flyingrobots/axio#58`) |
| Checks applied | `wide-md --check`, `tests/doc_hygiene.rs`, `tests/coderabbit_feasibility.rs`, `python3 experiments/coderabbit/analyze.py --check`, `cargo test --workspace --locked`, and `git diff --check` |
| Human review status | Agent-written and ready for human review (not yet human-reviewed) |

_Table 4.1. Authorship, deterministic verification checks, and pending human review status for Methodological Amendment 1._

All nine policy digests in `policies/manifest.json` and recomputed waiting decompositions in `feasibility-metrics.json` remain deterministically reproducible offline.
