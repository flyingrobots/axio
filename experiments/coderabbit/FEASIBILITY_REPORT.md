---
title: CodeRabbit counterfactual policy experiment — initial feasibility report
summary: Retrospective 12-PR feasibility measurements, pre-termination versus post-termination waiting decomposition, deduplicated finding yield, observability gaps, and prospective hypotheses.
type: explanation
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T20:10:00Z
updated: 2026-12-15T01:25:00-08:00
related: [flyingrobots/axio#48, flyingrobots/axio#58, PROTOCOL.md, AMENDMENT-01.md, feasibility-metrics.json]
---

# CodeRabbit counterfactual policy experiment — initial feasibility report

This report synthesizes the **initial real-world feasibility sample** (**12 merged pull requests**, **23 eligible non-draft candidates**, **240 retained `axio.merge.input/1` bundles and canonical RFC 8785 JCS receipts**, and **34 adjudicated CodeRabbit findings**) collected read-only from `flyingrobots/axio` and `flyingrobots/taskalisk` under [the preregistered CodeRabbit experiment protocol](PROTOCOL.md) and [Methodological Amendment 1](AMENDMENT-01.md).

> [!IMPORTANT]
> **Scope and authorization boundary.** This document reports an **initial retrospective feasibility sample**, **not** the full 30-day prospective shadow pilot. All evaluations ran strictly offline via unmodified `axio-core` (`axio.merge.eval/1`). Zero production branch-protection, GitHub ruleset, or merge-gate changes are authorized by this report.

## 1. Executive summary

Every quantitative claim below is derived deterministically by [the deterministic feasibility analysis script](analyze.py) from [sample/index.json](sample/index.json), [receipts/manifest.json](receipts/manifest.json), and [the adjudicated findings ledger](adjudication.json), and serialized in [the machine-readable feasibility metrics report](feasibility-metrics.json):

1. **Historical enforcement reality (`observed_fact`):** Neither repository required CodeRabbit in GitHub branch rulesets (`0 / 12` PRs; `flyingrobots/axio` ruleset `29502972` and `flyingrobots/taskalisk` ruleset `28614815` both enforce `required_review_thread_resolution: true` without any CodeRabbit status check), so GitHub ruleset-enforced CodeRabbit blocking (`p0-ruleset-historical`) was **0 s** while waiting for CodeRabbit operated as a workflow convention (`p0-workflow-operational`, typically a 10-minute bounded wait).
2. **Availability and sole-blocker cost under strict completion (`observed_fact`, `derived_measurement`, `counterfactual_outcome`):** CodeRabbit hit rate limits (`completed/neutral`) on **39.13% (`9 / 23`)** of eligible candidates and was skipped on **4.35% (`1 / 23`)**, while acting as the sole remaining blocker under `p0-strict-completion` in **83.33% (`10 / 12`)** of candidates with observed non-CodeRabbit readiness.
3. **Pre-termination vs. post-termination waiting decomposition (`derived_measurement`, `counterfactual_outcome`, `unresolved_uncertainty`):** Across the `7` uncensored completed candidates with observed non-CodeRabbit readiness, modeled strict-wait counterfactual duration under `p0-strict-completion` totaled **3,329 s (55m29s)** (median **467 s**, p90 **648 s**, max **666 s**), which per [Methodological Amendment 1](AMENDMENT-01.md) sums **2,531 s (42m11s)** observed pre-termination opportunity intervals (`derived_measurement`) plus **798 s (13m18s)** additional hypothetical post-termination waiting after actual merge/supersession across `3` candidates (`axio#17` `298 s` of `301 s`, `taskalisk#431` `27 s` of `636 s`, `taskalisk#525` `473 s` of `666 s`; `counterfactual_outcome`, never historically incurred delay); reported separately alongside `3,329 s` are **1,186 s (19m46s)** of lower-bound right-censored duration across `5` additional candidates (`unresolved_uncertainty`) and `5` indeterminate unobserved or fully right-censored PRs (`unresolved_uncertainty`).
4. **Exclusive defect yield and the 10-minute cliff (`derived_measurement`, `counterfactual_outcome`, `assumption`):** Of `34` adjudicated CodeRabbit findings, `13` were material (`8` `genuine_defect`, `5` `correctness_or_reliability_risk`), leaving **11 exclusive material defects** across **3 large PRs** (`axio#34`, `taskalisk#431`, `taskalisk#525` — **25.0% of PRs**, **13.04% of candidates**) after deduplicating `2` `axio#34` defects caught `6m06s` earlier by Codex; all `3` candidates received their first material finding at **624–655 s (10m24s–10m55s)**, yielding an optimistic upper bound of `11` potentially missed defects (`9` evidenced on `taskalisk#431` and `taskalisk#525` plus `2` indeterminate on `axio#34`, where `t_other_reviews_ready` was absent) under `P1`, `P2-5m`, and `P2-10m` versus **0 escaped defects (`0.0%`)** and **100% (`10 / 10`)** non-skipped completion under `P2-15m` and `P2-30m`.
5. **Size stratification signal (`derived_measurement`):** All **11 exclusive material findings** occurred on **large PRs (`> 1,000` LOC)** (`8` PRs, `18` candidates), whereas **small and medium PRs** (`4` PRs, `5` candidates) produced **0 exclusive material findings** (only `6` `documentation_improvement` comments) while still acting as sole blocker on `4 / 5` candidates.

Together, these results show that replayable Axio receipts can quantify both reviewer value and incremental waiting cost without conflating post-merge bot completion with historical delay.

## 2. Sample composition and historical policy reconstruction

Table 2.1 summarizes the initial sample across both repositories (`observed_fact`).

| Dimension | `flyingrobots/axio` | `flyingrobots/taskalisk` | Combined | Epistemic label |
| --- | ---: | ---: | ---: | --- |
| Sampled merged PRs | 6 | 6 | 12 | `observed_fact` |
| Eligible non-draft candidates | 13 | 10 | 23 | `observed_fact` |
| Retained `axio.merge.input/1` bundles | 126 | 114 | 240 | `observed_fact` |
| Verified canonical JCS receipts | 126 | 114 | 240 | `observed_fact` |
| PRs with CodeRabbit required in GitHub ruleset | 0 | 0 | 0 | `observed_fact` |
| Rate-limited candidates | 6 | 3 | 9 | `observed_fact` |
| Skipped candidates | 0 | 1 | 1 | `observed_fact` |
| Completed or post-merge reviewed candidates | 4 | 6 | 10 | `observed_fact` |
| Total adjudicated CodeRabbit findings | 9 | 25 | 34 | `derived_measurement` |
| Exclusive material findings (post-dedup) | 2 | 9 | 11 | `derived_measurement` |

_Table 2.1. Initial real-world sample breakdown by repository. All 240 retained receipts verify byte-for-byte offline via `axio_core::verify_receipt`._

Per [the experiment protocol](PROTOCOL.md) Section 2.2 and [Methodological Amendment 1](AMENDMENT-01.md) Section 2, baseline regimes are separated into distinct pinned policies in [policies/manifest.json](policies/manifest.json): actual GitHub rulesets (`p0-ruleset-historical`, `github_ruleset_coderabbit_required_prs = 0`), actual operational workflow convention (`p0-workflow-operational`, ~10-minute bounded wait), and hypothetical unconditional completion (`p0-strict-completion`, semantically identical to [the frozen legacy P0 baseline policy](policies/p0-historical.json) used to verify the 240 retained receipts).

### 2.1. PR-size stratification

Table 2.2 stratifies the 12 sampled PRs by diff size (`small` `< 200` LOC, `medium` `200–1,000` LOC, `large` `> 1,000` LOC).

| PR size stratum | PRs | Eligible candidates | Completed / post-merge | Rate-limited | Sole-blocker candidates | Total findings | Exclusive material findings | Epistemic label |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `small` (`< 200` LOC) | 1 | 1 | 1 | 0 | 1 | 0 | 0 | `derived_measurement` |
| `medium` (`200–1,000` LOC) | 3 | 4 | 3 | 1 | 3 | 6 | 0 | `derived_measurement` |
| `large` (`> 1,000` LOC) | 8 | 18 | 6 | 8 | 6 | 28 | 11 | `derived_measurement` |

_Table 2.2. Stratification by PR size. Exclusive material findings were concentrated entirely in large PRs in this initial sample, though the small (`n=1`) and medium (`n=3`) strata are too small for generalizable inference._

Prospective collection across larger small- and medium-PR counts is required before adopting any size-conditioned policy threshold.

## 3. Twelve preregistered measurements

All twelve metrics required by [the experiment protocol](PROTOCOL.md) Table 5.1 are reported below from [the feasibility metrics summary](feasibility-metrics.json).

### 3.1. Availability, latency, and blocking (metrics 1, 6, 7)

Table 3.1 reports candidate-level sole-blocker rates, reviewer availability outcomes, and review completion latency distributions.

| Metric | Value | Scope | Epistemic label |
| --- | --- | --- | --- |
| **M1.** Candidate-level sole-blocker rate | **83.33%** (`10 / 12` evaluable candidates) | Candidate | `derived_measurement` |
| **M6.** CodeRabbit `rate_limited` rate | **39.13%** (`9 / 23` eligible candidates) | Candidate | `observed_fact` |
| **M6.** CodeRabbit `skipped` rate | **4.35%** (`1 / 23`) | Candidate | `observed_fact` |
| **M6.** CodeRabbit `cancelled_by_supersession` rate | **13.04%** (`3 / 23`) | Candidate | `observed_fact` |
| **M6.** CodeRabbit completed before merge (`clean` + `with_findings`) | **21.74%** (`5 / 23`: `2` clean, `3` with findings) | Candidate | `observed_fact` |
| **M6.** CodeRabbit completed/posted post-merge (`completed_post_merge` + `in_progress_at_merge`) | **21.74%** (`5 / 23`: `3` + `2`) | Candidate | `observed_fact` |
| **M7.** Review completion latency (`t_completed - t_eligible`, `n=10`) | Median **499 s (8m19s)**, p75 **656.25 s**, p90 **666.5 s**, max **671 s (11m11s)** | Candidate | `derived_measurement` |
| **M7.** First material finding latency (`t_first_finding - t_eligible`, `n=3`) | Median **628 s (10m28s)**, p75 **641.5 s**, max **655 s (10m55s)** | Candidate | `derived_measurement` |

_Table 3.1. Availability, sole-blocker frequency, and review latency distributions. Window completion coverage for non-skipped completed reviews (`n=10`): `P2-5m` = 10% (`1/10`), `P2-10m` = 60% (`6/10`), `P2-15m` = 100% (`10/10`), `P2-30m` = 100% (`10/10`)._

Because rate limiting affected nearly two-fifths of eligible candidates while completed reviews finished within `671 s`, an unbounded completion requirement exposes merges to availability tails without capturing additional completed reviews beyond 15 minutes in this sample.

### 3.2. Wall-clock wait, counterfactual eligibility shifts, and escape risk (metrics 2, 3, 10, 11)

Table 3.2 compares all six policies across incremental wall-clock waiting time, counterfactual eligibility shift, and upper-bound missed-material-finding (escape) risk.

| Policy | Uncensored cand. wait median / max / sum (`n=7`) | Uncensored cand. time saved sum vs `p0-strict-completion` | Observed PR wait median / sum (`n=7`) | Eligibility shift at `other_ready` (`n=12`) | Eligibility shift at `terminal` (`n=23`) | Evidenced exclusive escape (cand. / PR / defects) [+indeterminate] | Epistemic label |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `p0-strict-completion` (legacy `p0-historical`) | `467 s` / `666 s` / `3,329 s` (`2,531 s` pre-term + `798 s` hypothetical post-term) | — (strict baseline) | `467 s` / `3,329 s` (`2,531 s` pre + `798 s` post) | — (baseline) | — (baseline) | `0` / `0` / `0` [+0] | `counterfactual_outcome` |
| `p1-advisory` | `0 s` / `0 s` / `0 s` | `3,329 s` (55m29s) | `0 s` / `0 s` | **83.33%** (`10/12`) | **26.09%** (`6/23`) | **8.70%** (`2/23`) / **16.67%** (`2/12`) / **9** [+1 cand. / 2 defects indeterminate; optimistic bound 3 / 11] | `counterfactual_outcome` + `assumption` |
| `p2-bounded-5m` (`300 s`) | `300 s` / `300 s` / `1,768 s` | `1,561 s` (26m01s) | `300 s` / `1,768 s` | **16.67%** (`2/12`) | **17.39%** (`4/23`) | **8.70%** (`2/23`) / **16.67%** (`2/12`) / **9** [+1 cand. / 2 defects indeterminate; optimistic bound 3 / 11] | `counterfactual_outcome` + `assumption` |
| `p2-bounded-10m` (`600 s`) | `396 s` / `600 s` / `3,156 s` | `173 s` (2m53s) | `396 s` / `3,156 s` | **0.0%** (`0/12`) | **13.04%** (`3/23`) | **8.70%** (`2/23`) / **16.67%** (`2/12`) / **9** [+1 cand. / 2 defects indeterminate; optimistic bound 3 / 11] | `counterfactual_outcome` + `assumption` |
| `p2-bounded-15m` (`900 s`) | `467 s` / `666 s` / `3,329 s` | `0 s` | `467 s` / `3,329 s` | **0.0%** (`0/12`) | **0.0%** (`0/23`) | **0.0%** (`0/23`) / **0.0%** (`0/12`) / **0** [+0] | `counterfactual_outcome` + `assumption` |
| `p2-bounded-30m` (`1800 s`) | `467 s` / `666 s` / `3,329 s` | `0 s` | `467 s` / `3,329 s` | **0.0%** (`0/12`) | **0.0%** (`0/23`) | **0.0%** (`0/23`) / **0.0%** (`0/12`) / **0** [+0] | `counterfactual_outcome` + `assumption` |

_Table 3.2. Policy comparison across Metrics 2, 3, 10, and 11. The `3,329 s` modeled strict-wait counterfactual total (`p0-strict-completion`) consists of **2,531 s** observed pre-termination opportunity intervals (`derived_measurement`) plus **798 s** additional hypothetical post-termination waiting (`counterfactual_outcome`: `axio#17` `298 s` of `301 s`, `taskalisk#431` `27 s` of `636 s`, `taskalisk#525` `473 s` of `666 s`) that was never historically incurred._

Notice the exact behavior verified in the retained post-merge receipts (`post_terminal_cr` frames for `axio#34`, `taskalisk#431`, and `taskalisk#525`): once a material CodeRabbit finding is observed at `tick <= t`, `coderabbit_findings_clear` transitions to `Failed` (`unresolved_material_finding`, attempt `2`) and **all six policies (`P0`, `P1`, `P2-5m`, `P2-10m`, `P2-15m`, `P2-30m`) evaluate `ordinary_eligibility == false`**. Thus `P1` and `P2` never waive known adverse findings; escape risk arises *solely* when a PR merges *before* a late material finding arrives.

### 3.3. Active engineering time vs. wall-clock wait and throughput (metrics 4, 5)

Directly evidenced active engineering labor and queue-level throughput remain distinct from passive bot waiting, as summarized in Table 3.3.

| Metric | Observed evidence and boundary | Epistemic label |
| --- | --- | --- |
| **M4.** Active engineering time | GitHub logs record **11 review-thread replies** and **3 remediation commits** (`taskalisk#522` commits `257e908` and `2c5e739`; `taskalisk#538` commit `eefc719`), with finding-to-fix intervals of median **427 s**, max **1,953 s**, sum **2,503 s**. Idle wall-clock waiting (`2,531 s` observed pre-termination + `798 s` hypothetical post-termination + `1,186 s` right-censored lower bound) is never equated to engineering labor, while off-GitHub context-switch cost remains unmeasured. | `observed_fact` + `unresolved_uncertainty` |
| **M5.** Organizational throughput and rebase cascades | A 12-PR retrospective sample without queue-wide arrival logs cannot identify organizational throughput or rebase-cascade causality; measuring M5 requires prospective shadow instrumentation across concurrent PR queues. | `unresolved_uncertainty` |

_Table 3.3. Active engineering remediation evidence versus unmeasured organizational queue throughput._

Keeping M4 and M5 separate from M2 and M3 prevents passive wall-clock elapsed seconds from being misstated as human engineering hours.

### 3.4. Finding yield, deduplication, and overhead (metrics 8, 9, 12)

Table 3.4 summarizes all `34` adjudicated CodeRabbit findings in [the adjudicated findings ledger](adjudication.json), and Table 3.5 details the deduplicated exclusive material defects (Metric 9) and false-positive overhead (Metric 12).

| Adjudication category | Material? | Count | Share of findings | Dispositions | Epistemic label |
| --- | --- | ---: | ---: | --- | --- |
| `genuine_defect` | Yes | 8 | 23.5% | `8` `unresolved` (all arrived post-merge) | `derived_measurement` |
| `correctness_or_reliability_risk` | Yes | 5 | 14.7% | `5` `unresolved` (all arrived post-merge) | `derived_measurement` |
| `maintainability_improvement` | No | 2 | 5.9% | `2` `unresolved` | `derived_measurement` |
| `documentation_improvement` | No | 17 | 50.0% | `6` `fixed_before_merge`, `1` `superseded`, `10` `unresolved` | `derived_measurement` |
| `style_or_preference` | No | 0 | 0.0% | — | `derived_measurement` |
| `duplicate_finding` | No | 1 | 2.9% | `1` `superseded` (`taskalisk#522` reply) | `derived_measurement` |
| `incorrect_or_inapplicable` | No | 0 | 0.0% | — | `derived_measurement` |
| `indeterminate` | Unresolved | 1 | 2.9% | `1` `unresolved` (`taskalisk#431` poll window) | `unresolved_uncertainty` |
| **Total** | — | **34** | **100.0%** | `6` fixed, `2` superseded, `26` unresolved | `derived_measurement` |

_Table 3.4. Finding adjudication breakdown across all 8 preregistered categories (Metric 8). Severity distribution: `critical`: 0, `high`: 3, `medium`: 10, `low`: 20, `none`: 1._

| Pull request / metric | Exclusive / shared count | Concrete underlying defects and overhead summary |
| --- | --- | --- |
| `flyingrobots/axio#34` (`M9`) | `2` exclusive (`+2` caught `6m06s` earlier by Codex) | Exclusive: mismatched `evidence_manifest_digest` in exception golden vector; `exception.original_state` enum accepting `met`/`na`. Shared with Codex: trailing LF in SHA-256 regex (`cr-axio-34-4918439247`); omitted `obligation_specs` fallback (`cr-axio-34-4918439257`). |
| `flyingrobots/taskalisk#431` (`M9`) | `5` exclusive | `$HOME` path leak in Git store diagnostics; truncated prefix digest reported for oversized manifests; corrupt ref masked as `mission.not_found`; `MAX_PINS` off-by-one self-bricking on pin 10,001; `OWNED_TEMP` write-scope security boundary omission in mission store docs. |
| `flyingrobots/taskalisk#525` (`M9`) | `4` exclusive | Unvalidated `parameters.trust.policy` in preflight; omitted `metadata_scope` check in preflight; unbounded planned closure expansion against baseline; shell-quoting fragility in test stub when `TMPDIR` contains an apostrophe. |
| Aggregate exclusive material rate (`M9`) | `11` exclusive (`7` `genuine_defect`, `4` `correctness_or_reliability_risk`) | Candidate-level exclusive material-finding rate: **13.04% (`3 / 23`)**; PR-level exclusive material-finding rate: **25.0% (`3 / 12`)**. |
| False-positive and style overhead (`M12`) | `0` (`0.0%`) | `0` `incorrect_or_inapplicable` and `0` `style_or_preference` findings (`0` overhead-triggered commits). |

_Table 3.5. Post-deduplication exclusive material-finding breakdown (Metric 9) and false-positive/style overhead (Metric 12)._

Deduplicating by `underlying_defect_id` confirms that 11 of the 13 material CodeRabbit findings were missed by CI, Baker Street, and Codex prior to merge.

## 4. Temporal reconstruction, collection limitations, and prospective instrumentation

Retrospective collection from the GitHub REST and GraphQL APIs exposed five concrete observability gaps (`unresolved_uncertainty`), tracked quantitatively in `missing_and_censored` of [the feasibility metrics summary](feasibility-metrics.json):

| Missing / censored artifact | Observed count | Impact on retrospective replay | Prospective shadow instrumentation needed |
| --- | ---: | --- | --- |
| `t_coderabbit_completed` absent | `12 / 23` candidates | Rate-limited (`9`) and cancelled (`3`) candidates are right-censored under `P0`. | Capture live webhook events (`check_run`, `pull_request_review`) and provider rate-limit reset headers at decision time. |
| `t_other_reviews_ready` absent | `10 / 23` candidates | Candidates without a head-bound Baker Street receipt evaluate fail-closed (`Unknown`) under all policies. | Emit head-bound `taskalisk.review_receipt` observations automatically on every candidate push. |
| `integration_sha_observed == false` | `11 / 23` candidates | GitHub does not retain historical merge-preview integration SHAs for superseded intermediate commits after merge. | Record GitHub's live `merge_commit_sha` preview at each push/check webhook during the 30-day shadow pilot. |
| GraphQL `resolvedAt` unavailable | `100%` of threads | GitHub GraphQL `PullRequestReviewThread` exposes `isResolved` without a resolution timestamp, forcing conservative reply-timestamp approximation. | Log thread-resolution webhook events (`pull_request_review_thread.resolved`) in real time. |
| Unblinded adjudication (`blind_attribution_preserved: false`) | `34 / 34` findings | Reviewer identity and CodeRabbit markdown templates were visible during retrospective adjudication. | Strip bot formatting and reviewer logins into a blinded adjudication queue before scoring in the 30-day pilot. |

_Table 4.1. Retrospective observability gaps and required instrumentation for the prospective 30-day shadow pilot._

Combining live webhook capture, automated head-bound `taskalisk.review_receipt` emission, and reviewer-blinded adjudication queues addresses each Table 4.1 retrospective gap during the 30-day shadow pilot (while candidates cancelled or rate-limited without a later completion event remain right-censored) without modifying repository merge protections.

## 5. Axio v1 expressiveness gaps encountered

Replaying all 240 real-world frames through unmodified `axio-core` (`axio.merge.eval/1`) confirmed the two preregistered expressiveness gaps from [the experiment protocol](PROTOCOL.md) Section 7.2 without expanding `axio-core` or v1 schemas:

1. **Gap 1 — Absence-of-adverse-evidence (`coderabbit_findings_clear`):** Because v1 is strictly fail-closed, the replay adapter had to emit a synthetic frame-local `no_adverse_findings_observed` observation (attempt `1`) at every frame and supersede it with `unresolved_material_finding` (attempt `2`) when a material finding arrived at `tick <= t`.
2. **Gap 2 — Bounded temporal disjunction (`coderabbit_opportunity_{5,10,15,30}m`):** Because v1 has no duration/timer predicate or disjunctive `any_of` combinator, each `P2` window required a separate policy file and adapter-computed `opportunity_elapsed` observations.

No third expressiveness gap was encountered during real-world replay; exact subject binding `(base, head, integration)`, freshness windowing `[window_start_tick, window_end_tick]`, and deterministic RFC 8785 JCS verification worked natively across all 240 frames.

## 6. Feasibility conclusion and prospective hypotheses

This initial 12-PR sample demonstrates that the offline counterfactual pipeline ([the experiment protocol](PROTOCOL.md), [Methodological Amendment 1](AMENDMENT-01.md), [policies/manifest.json](policies/manifest.json), [the deterministic analysis script](analyze.py), and `axio-core`) is **mechanically feasible and empirically informative**, while motivating four preregistered prospective hypotheses ([Methodological Amendment 1](AMENDMENT-01.md) Section 3) for the **30-day prospective shadow pilot**:

1. **H1 — Greater marginal value on large or complex changes (`assumption`):** CodeRabbit provides greater marginal value (exclusive material findings post-deduplication) on large or complex changes than on small or routine changes.
2. **H2 — 10-minute opportunity window cliff (`assumption`):** A 10-minute opportunity window (`p2-bounded-10m`) may terminate just before high-value CodeRabbit findings arrive.
3. **H3 — 15-minute opportunity window capture (`assumption`):** A 15-minute opportunity window (`p2-bounded-15m`) may improve capture of exclusive material findings relative to 10 minutes while bounding tail stall risk relative to `p0-strict-completion`.
4. **H4 — Footprint vs. raw LOC (`assumption`):** Structural change **Footprint** (blast radius, touched surfaces, and cross-module spread) may predict marginal reviewer value better than raw lines of code (LOC).

All four hypotheses will be evaluated **prospectively in shadow mode without changing production admission**, branch protection, or GitHub rulesets, applying **reviewer-blinded adjudication** wherever practical (`blind_attribution_preserved: true`) and live webhook capture to close the observability gaps in Table 4.1.

## 7. Appendices

Section 7 records authorship, deterministic checks, and pending human editorial review for this feasibility report.

### 7.1. Colophon

Table 7.1 summarizes the authorship, verification checks, and review status of this initial feasibility report.

| Field | Detail |
| --- | --- |
| Date | 2026-12-15 |
| Authors | Gemini 3.1 Pro (delegated policy-experiment worker for `flyingrobots/axio#48` and `flyingrobots/axio#58`) |
| Checks applied | `wide-md --check`, `tests/doc_hygiene.rs`, `tests/coderabbit_feasibility.rs`, `python3 experiments/coderabbit/analyze.py --check`, `cargo test --workspace --locked`, and `git diff --check` |
| Human review status | Agent-written and ready for human review (not yet human-reviewed) |

_Table 7.1. Authorship, deterministic verification checks, and pending human editorial review status for the initial CodeRabbit feasibility report._

All 240 retained bundles and receipts under `experiments/coderabbit/` remain verifiable offline without network access.
