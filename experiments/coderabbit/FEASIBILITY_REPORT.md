# CodeRabbit Counterfactual Policy Experiment — Initial Feasibility Report

This report synthesizes the **initial real-world feasibility sample** (**12 merged pull requests**, **23 eligible non-draft candidates**, **240 retained `axio.merge.input/1` bundles and canonical RFC 8785 JCS receipts**, and **34 adjudicated CodeRabbit findings**) collected read-only from `flyingrobots/axio` and `flyingrobots/taskalisk` under the preregistered [PROTOCOL.md](PROTOCOL.md) and [AMENDMENT-01.md](AMENDMENT-01.md).

> [!IMPORTANT]
> **Scope and authorization boundary.** This document reports an **initial retrospective feasibility sample**, **not** the full 30-day prospective shadow pilot. All evaluations ran strictly offline via unmodified `axio-core` (`axio.merge.eval/1`). Zero production branch-protection, GitHub ruleset, or merge-gate changes are authorized by this report.

## 1. Executive Summary

Every quantitative claim below is derived deterministically by [analyze.py](analyze.py) from [sample/index.json](sample/index.json), [receipts/manifest.json](receipts/manifest.json), and [adjudication.json](adjudication.json), and serialized in [feasibility-metrics.json](feasibility-metrics.json).

1. **Historical enforcement reality (`observed_fact`):** Neither repository required CodeRabbit in GitHub branch rulesets (`0 / 12` PRs; `flyingrobots/axio` ruleset `29502972` and `flyingrobots/taskalisk` ruleset `28614815` both enforce `required_review_thread_resolution: true` without any CodeRabbit status check). Actual GitHub ruleset-enforced CodeRabbit blocking (`p0-ruleset-historical`) was **0 s**. Waiting for CodeRabbit was an operational workflow convention (`p0-workflow-operational`, typically a 10-minute bounded wait) rather than a GitHub-enforced check.
2. **Evidence unfavorable to unconditional waiting (`p0-strict-completion`) (`observed_fact`, `derived_measurement`, `counterfactual_outcome`):**
   - **High availability failure:** CodeRabbit hit rate limits (`completed/neutral`) on **39.13% (`9 / 23`)** of eligible candidates and was skipped on **4.35% (`1 / 23`)**.
   - **Frequent sole-blocker delay:** Among the `12` candidates where non-CodeRabbit obligations (`ci`, `review`, `conversations_resolved`) were observed ready prior to merge/supersession, CodeRabbit was the sole remaining blocker under `p0-strict-completion` in **83.33% (`10 / 12`)** of candidates.
   - **Pre-termination vs. post-termination waiting decomposition:** Across the `7` uncensored completed candidates with observed non-CodeRabbit readiness, the modeled strict-wait counterfactual under mandatory completion (`p0-strict-completion`) totaled **3,329 s (55m29s)** (median **467 s**, p90 **648 s**, max **666 s**). Per [AMENDMENT-01.md](AMENDMENT-01.md), this total decomposes strictly into:
     - **Observed pre-termination opportunity intervals (`derived_measurement`):** **2,531 s (42m11s)** across `n = 7` candidates (operational pre-termination waiting; GitHub ruleset-enforced blocking = **0 s**).
     - **Additional hypothetical post-termination waiting (`counterfactual_outcome`):** **798 s (13m18s)** occurring *strictly after* actual merge/supersession across `3` candidates (`axio#17`: `298 s` of `301 s`; `taskalisk#431`: `27 s` of `636 s`; `taskalisk#525`: `473 s` of `666 s`). This `798 s` is **hypothetical counterfactual wait under mandatory completion**, never historically incurred delay.
     - **Right-censored durations (`unresolved_uncertainty`):** `5` additional candidates bounded below by **1,186 s (19m46s)**.
     - **Indeterminate intervals (`unresolved_uncertainty`):** `5` unobserved or fully right-censored PRs (`3` partially censored PRs).
3. **Evidence unfavorable to immediate-advisory (`P1`) and short bounded windows (`P2-5m`, `P2-10m`) (`derived_measurement`, `counterfactual_outcome`, `assumption`):**
   - **Substantive exclusive defects on large PRs:** Across the `34` adjudicated CodeRabbit findings, `13` were material (`8` `genuine_defect`, `5` `correctness_or_reliability_risk`). After deduplication by `underlying_defect_id` against Codex, Baker Street, and CI (`2` defects in `axio#34` were caught independently by Codex `6m06s` earlier), **11 exclusive material defects** remained across **3 large PRs** (`axio#34`, `taskalisk#431`, `taskalisk#525` — **25.0% of PRs**, **13.04% of candidates**).
   - **The 10-minute cliff:** All `3` candidates with exclusive material findings received their first material finding between **624 s and 655 s (10m24s–10m55s)** after eligibility. Under the immediate-merge upper-bound `assumption`, `P1`, `P2-5m`, and `P2-10m` all suffered **13.04% candidate-level / 25.0% PR-level** exclusive material escape risk (`11` escaped defects), whereas **`P2-15m` and `P2-30m` achieved 0.0% escape risk (`0` escaped defects)** and **100% (`10 / 10`)** completion coverage of non-skipped reviews.
4. **Size stratification signal (`derived_measurement`):** All **11 exclusive material findings** occurred on **large PRs (`> 1,000` LOC)** (`8` PRs, `18` candidates). On **small and medium PRs** (`4` PRs, `5` candidates), CodeRabbit produced **0 exclusive material findings** (only `6` `documentation_improvement` comments) while still acting as sole blocker on `4 / 5` candidates.

## 2. Sample Composition and Historical Policy Reconstruction

Table 2.1 summarizes the initial sample across both repositories (`observed_fact`).

| Dimension | `flyingrobots/axio` | `flyingrobots/taskalisk` | Combined | Epistemic Label |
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

Per [PROTOCOL.md](PROTOCOL.md) Section 2.2 and [AMENDMENT-01.md](AMENDMENT-01.md) Section 2, baseline regimes are separated into distinct pinned policies in [policies/manifest.json](policies/manifest.json): actual GitHub rulesets (`p0-ruleset-historical`, `github_ruleset_coderabbit_required_prs = 0`), actual operational workflow convention (`p0-workflow-operational`, ~10-minute bounded wait), and hypothetical unconditional completion (`p0-strict-completion`, semantically identical to the frozen legacy alias [p0-historical.json](policies/p0-historical.json) used to verify the 240 retained receipts).

### 2.1. PR-Size Stratification

Table 2.2 stratifies the 12 sampled PRs by diff size (`small` `< 200` LOC, `medium` `200–1,000` LOC, `large` `> 1,000` LOC).

| PR Size Stratum | PRs | Eligible Candidates | Completed / Post-Merge | Rate-Limited | Sole-Blocker Candidates | Total Findings | Exclusive Material Findings | Epistemic Label |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `small` (`< 200` LOC) | 1 | 1 | 1 | 0 | 1 | 0 | 0 | `derived_measurement` |
| `medium` (`200–1,000` LOC) | 3 | 4 | 3 | 1 | 3 | 6 | 0 | `derived_measurement` |
| `large` (`> 1,000` LOC) | 8 | 18 | 6 | 8 | 6 | 28 | 11 | `derived_measurement` |

_Table 2.2. Stratification by PR size. Exclusive material findings were concentrated entirely in large PRs in this initial sample, though the small (`n=1`) and medium (`n=3`) strata are too small for generalizable inference._

## 3. Twelve Preregistered Measurements

All twelve metrics required by [PROTOCOL.md](PROTOCOL.md) Table 5.1 are reported below from [feasibility-metrics.json](feasibility-metrics.json).

### 3.1. Availability, Latency, and Blocking (Metrics 1, 6, 7)

| Metric | Value | Scope | Epistemic Label |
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

### 3.2. Wall-Clock Wait, Counterfactual Eligibility Shifts, and Escape Risk (Metrics 2, 3, 10, 11)

Table 3.2 compares all six policies across incremental wall-clock waiting time, counterfactual eligibility shift, and upper-bound missed-material-finding (escape) risk.

| Policy | Uncensored Cand. Wait Median / Max / Sum (`n=7`) | Uncensored Cand. Time Saved Sum vs `p0-strict-completion` | Observed PR Wait Median / Sum (`n=7`) | Eligibility Shift at `other_ready` (`n=12`) | Eligibility Shift at `terminal` (`n=23`) | Evidenced Exclusive Escape (Cand. / PR / Defects) [+Indeterminate] | Epistemic Label |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `p0-strict-completion` (legacy `p0-historical`) | `467 s` / `666 s` / `3,329 s` (`2,531 s` pre-term + `798 s` hypothetical post-term) | — (strict baseline) | `467 s` / `3,329 s` (`2,531 s` pre + `798 s` post) | — (baseline) | — (baseline) | `0` / `0` / `0` [+0] | `counterfactual_outcome` |
| `p1-advisory` | `0 s` / `0 s` / `0 s` | `3,329 s` (55m29s) | `0 s` / `0 s` | **83.33%** (`10/12`) | **26.09%** (`6/23`) | **8.70%** (`2/23`) / **16.67%** (`2/12`) / **9** [+1 cand. / 2 defects indeterminate; optimistic bound 3 / 11] | `counterfactual_outcome` + `assumption` |
| `p2-bounded-5m` (`300 s`) | `300 s` / `300 s` / `1,768 s` | `1,561 s` (26m01s) | `300 s` / `1,768 s` | **16.67%** (`2/12`) | **17.39%** (`4/23`) | **8.70%** (`2/23`) / **16.67%** (`2/12`) / **9** [+1 cand. / 2 defects indeterminate; optimistic bound 3 / 11] | `counterfactual_outcome` + `assumption` |
| `p2-bounded-10m` (`600 s`) | `396 s` / `600 s` / `3,156 s` | `173 s` (2m53s) | `396 s` / `3,156 s` | **0.0%** (`0/12`) | **13.04%** (`3/23`) | **8.70%** (`2/23`) / **16.67%** (`2/12`) / **9** [+1 cand. / 2 defects indeterminate; optimistic bound 3 / 11] | `counterfactual_outcome` + `assumption` |
| `p2-bounded-15m` (`900 s`) | `467 s` / `666 s` / `3,329 s` | `0 s` | `467 s` / `3,329 s` | **0.0%** (`0/12`) | **0.0%** (`0/23`) | **0.0%** (`0/23`) / **0.0%** (`0/12`) / **0** [+0] | `counterfactual_outcome` + `assumption` |
| `p2-bounded-30m` (`1800 s`) | `467 s` / `666 s` / `3,329 s` | `0 s` | `467 s` / `3,329 s` | **0.0%** (`0/12`) | **0.0%** (`0/23`) | **0.0%** (`0/23`) / **0.0%** (`0/12`) / **0** [+0] | `counterfactual_outcome` + `assumption` |

_Table 3.2. Policy comparison across Metrics 2, 3, 10, and 11. The `3,329 s` modeled strict-wait counterfactual total (`p0-strict-completion`) consists of **2,531 s** observed pre-termination opportunity intervals (`derived_measurement`) plus **798 s** additional hypothetical post-termination waiting (`counterfactual_outcome`: `axio#17` `298 s` of `301 s`, `taskalisk#431` `27 s` of `636 s`, `taskalisk#525` `473 s` of `666 s`) that was never historically incurred. Actual GitHub ruleset-enforced blocking (`p0-ruleset-historical`) was **0 s** (`0/12` PRs). PR cumulative wait (`n=7`) includes only PRs with at least one observed completed evaluable candidate (`5` indeterminate unobserved or fully right-censored PRs excluded; `3` of the `7` PRs also contain right-censored candidates). Five additional candidates under `p0-strict-completion` were right-censored due to CodeRabbit rate-limiting or cancellation (`unresolved_uncertainty`, lower-bound wait median `198 s`, max `474 s`, sum `1,186 s`). Evidenced escape counts only candidates with observed non-CodeRabbit readiness (`2` candidates / `9` defects); `axio-34-84d81ade` (`1` candidate / `2` defects) had missing `t_other_reviews_ready` and is reported separately as indeterminate (optimistic upper bound `3` candidates / `11` defects only under the additional assumption that missing non-CodeRabbit obligations were satisfied)._

Notice the exact behavior verified in the retained post-merge receipts (`post_terminal_cr` frames for `axio#34`, `taskalisk#431`, and `taskalisk#525`): once a material CodeRabbit finding is observed at `tick <= t`, `coderabbit_findings_clear` transitions to `Failed` (`unresolved_material_finding`, attempt `2`) and **all six policies (`P0`, `P1`, `P2-5m`, `P2-10m`, `P2-15m`, `P2-30m`) evaluate `ordinary_eligibility == false`**. Thus `P1` and `P2` never waive known adverse findings; escape risk arises *solely* when a PR merges *before* a late material finding arrives.

### 3.3. Active Engineering Time vs. Wall-Clock Wait and Throughput (Metrics 4, 5)

- **M4 — Active engineering time (`observed_fact`):** Directly evidenced active engineering interactions in GitHub logs totaled **11 review-thread replies** and **3 remediation commits** (`taskalisk#522` commits `257e908` and `2c5e739`; `taskalisk#538` commit `eefc719`), with finding-to-fix intervals of median **427 s**, max **1,953 s**, sum **2,503 s**. Idle wall-clock waiting (`2,531 s` observed pre-termination + `798 s` hypothetical post-termination + `1,186 s` right-censored lower bound) is **never** equated to engineering labor, as agents and maintainers worked on parallel tasks while waiting; off-GitHub context-switch cost remains `unresolved_uncertainty`.
- **M5 — Organizational throughput and rebase cascades (`unresolved_uncertainty`):** A 12-PR retrospective sample without queue-wide arrival logs cannot identify organizational throughput or rebase-cascade causality. Measuring M5 requires prospective shadow instrumentation across concurrent PR queues.

### 3.4. Finding Yield, Deduplication, and Overhead (Metrics 8, 9, 12)

Table 3.3 summarizes all `34` adjudicated CodeRabbit findings in [adjudication.json](adjudication.json).

| Adjudication Category | Material? | Count | Share of Findings | Dispositions | Epistemic Label |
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

_Table 3.3. Finding adjudication breakdown across all 8 preregistered categories (Metric 8). Severity distribution: `critical`: 0, `high`: 3, `medium`: 10, `low`: 20, `none`: 1._

- **M9 — Post-deduplication exclusive material-finding rate (`derived_measurement`):** Of `13` material findings (`13` unique `underlying_defect_id`s), **2** (`cr-axio-34-4918439247` trailing LF in SHA-256 regex; `cr-axio-34-4918439257` omitted `obligation_specs` fallback) were **independently caught earlier by Codex** (`18:46:14Z` vs CodeRabbit `18:52:20Z`). The remaining **11 exclusive material defects** (`7` `genuine_defect`, `4` `correctness_or_reliability_risk`) were not caught by CI, Baker Street, or Codex:
  - `axio#34` (`2` exclusive): mismatched `evidence_manifest_digest` in exception golden vector; `exception.original_state` enum accepting `met`/`na`.
  - `taskalisk#431` (`5` exclusive): `$HOME` path leak in Git store diagnostics; truncated prefix digest reported for oversized manifests; corrupt ref masked as `mission.not_found`; `MAX_PINS` off-by-one self-bricking on pin 10,001; `OWNED_TEMP` write-scope security boundary omission in mission store docs.
  - `taskalisk#525` (`4` exclusive): unvalidated `parameters.trust.policy` in preflight; omitted `metadata_scope` check in preflight; unbounded planned closure expansion against baseline; shell-quoting fragility in test stub when `TMPDIR` contains an apostrophe.
  - Candidate-level exclusive material-finding rate: **13.04% (`3 / 23`)**; PR-level exclusive material-finding rate: **25.0% (`3 / 12`)**.
- **M12 — False-positive and style overhead (`derived_measurement`):** `0` `incorrect_or_inapplicable` and `0` `style_or_preference` findings (`0.0%` overhead rate; `0` overhead-triggered commits).

## 4. Temporal Reconstruction, Collection Limitations, and Prospective Instrumentation

Retrospective collection from the GitHub REST and GraphQL APIs exposed five concrete observability gaps (`unresolved_uncertainty`), tracked quantitatively in `missing_and_censored` of [feasibility-metrics.json](feasibility-metrics.json):

| Missing / Censored Artifact | Observed Count | Impact on Retrospective Replay | Prospective Shadow Instrumentation Needed |
| --- | ---: | --- | --- |
| `t_coderabbit_completed` absent | `12 / 23` candidates | Rate-limited (`9`) and cancelled (`3`) candidates are right-censored under `P0`. | Capture live webhook events (`check_run`, `pull_request_review`) and provider rate-limit reset headers at decision time. |
| `t_other_reviews_ready` absent | `10 / 23` candidates | Candidates without a head-bound Baker Street receipt evaluate fail-closed (`Unknown`) under all policies. | Emit head-bound `taskalisk.review_receipt` observations automatically on every candidate push. |
| `integration_sha_observed == false` | `11 / 23` candidates | GitHub does not retain historical merge-preview integration SHAs for superseded intermediate commits after merge. | Record GitHub's live `merge_commit_sha` preview at each push/check webhook during the 30-day shadow pilot. |
| GraphQL `resolvedAt` unavailable | `100%` of threads | GitHub GraphQL `PullRequestReviewThread` exposes `isResolved` without a resolution timestamp, forcing conservative reply-timestamp approximation. | Log thread-resolution webhook events (`pull_request_review_thread.resolved`) in real time. |
| Unblinded adjudication (`blind_attribution_preserved: false`) | `34 / 34` findings | Reviewer identity and CodeRabbit markdown templates were visible during retrospective adjudication. | Strip bot formatting and reviewer logins into a blinded adjudication queue before scoring in the 30-day pilot. |

_Table 4.1. Retrospective observability gaps and required instrumentation for the prospective 30-day shadow pilot._

## 5. Axio v1 Expressiveness Gaps Encountered

Replaying all 240 real-world frames through unmodified `axio-core` (`axio.merge.eval/1`) confirmed the two preregistered expressiveness gaps from [PROTOCOL.md](PROTOCOL.md) Section 7.2 without expanding `axio-core` or v1 schemas:

1. **Gap 1 — Absence-of-adverse-evidence (`coderabbit_findings_clear`):** Because v1 is strictly fail-closed, the replay adapter had to emit a synthetic frame-local `no_adverse_findings_observed` observation (attempt `1`) at every frame and supersede it with `unresolved_material_finding` (attempt `2`) when a material finding arrived at `tick <= t`.
2. **Gap 2 — Bounded temporal disjunction (`coderabbit_opportunity_{5,10,15,30}m`):** Because v1 has no duration/timer predicate or disjunctive `any_of` combinator, each `P2` window required a separate policy file and adapter-computed `opportunity_elapsed` observations.

No third expressiveness gap was encountered during real-world replay; exact subject binding `(base, head, integration)`, freshness windowing `[window_start_tick, window_end_tick]`, and deterministic RFC 8785 JCS verification worked natively across all 240 frames.

## 6. Feasibility Conclusion and Prospective Hypotheses

This initial 12-PR sample demonstrates that the offline counterfactual pipeline ([PROTOCOL.md](PROTOCOL.md), [AMENDMENT-01.md](AMENDMENT-01.md), [policies/manifest.json](policies/manifest.json), [analyze.py](analyze.py), and `axio-core`) is **mechanically feasible and empirically informative**, while motivating four preregistered prospective hypotheses ([AMENDMENT-01.md](AMENDMENT-01.md) Section 3) for the **30-day prospective shadow pilot**:

1. **H1 — Greater marginal value on large or complex changes (`assumption`):** CodeRabbit provides greater marginal value (exclusive material findings post-deduplication) on large or complex changes than on small or routine changes.
2. **H2 — 10-minute opportunity window cliff (`assumption`):** A 10-minute opportunity window (`p2-bounded-10m`) may terminate just before high-value CodeRabbit findings arrive.
3. **H3 — 15-minute opportunity window capture (`assumption`):** A 15-minute opportunity window (`p2-bounded-15m`) may improve capture of exclusive material findings relative to 10 minutes while bounding tail stall risk relative to `p0-strict-completion`.
4. **H4 — Footprint vs. raw LOC (`assumption`):** Structural change **Footprint** (blast radius, touched surfaces, and cross-module spread) may predict marginal reviewer value better than raw lines of code (LOC).

- **Prospective evaluation safeguards (`observed_fact`, `unresolved_uncertainty`):** All four hypotheses will be evaluated **prospectively in shadow mode without changing production admission**, branch protection, or GitHub rulesets. Because `n = 12` PRs (`23` candidates) is a small, retrospective, unblinded feasibility sample, these patterns are strictly hypothesis-generating; the prospective 30-day pilot will apply **reviewer-blinded adjudication** wherever practical (`blind_attribution_preserved: true`) and live webhook capture to close the observability gaps in Table 4.1.
