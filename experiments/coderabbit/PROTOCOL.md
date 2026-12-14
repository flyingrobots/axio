# CodeRabbit Counterfactual Policy Experiment Protocol

This document preregisters the offline experimental protocol, versioned v1 Axio policy definitions, temporal reconstruction rules, finding adjudication rubric, required measurements, causal limitations, and v1 expressiveness gap analysis for evaluating CodeRabbit merge-gating policies before analyzing real-world pull request outcomes.

> [!NOTE]
> **Preserved original preregistration.** The body of this document is preserved intact as originally preregistered. Subsequent methodological refinements—separating observed pre-termination opportunity intervals from hypothetical post-termination waiting, distinguishing historical ruleset and operational workflow baselines from hypothetical strict completion, and recording prospective hypotheses—are documented transparently in [AMENDMENT-01.md](AMENDMENT-01.md).

## Table of Contents

- [1. Research Question and Conceptual Separation](#1-research-question-and-conceptual-separation)
- [2. Experimental Policies (Research-Only)](#2-experimental-policies-research-only)
- [3. Temporal Reconstruction Rules](#3-temporal-reconstruction-rules)
- [4. Finding Adjudication Rubric](#4-finding-adjudication-rubric)
- [5. Required Measurements](#5-required-measurements)
- [6. Causal Limitations and Epistemic Labeling](#6-causal-limitations-and-epistemic-labeling)
- [7. Axio v1 Expressiveness Gap Analysis](#7-axio-v1-expressiveness-gap-analysis)
- [8. Appendices](#8-appendices)

## 1. Research Question and Conceptual Separation

This experiment asks a single empirical question and enforces a strict conceptual separation across five distinct stages of automated code review so that availability failures, review latency, finding quality, remediation, and merge eligibility are never conflated.

### 1.1. Research Question

The preregistered research question is:

> *"How frequently does waiting for CodeRabbit materially improve merge decisions, and what incremental delay does that requirement impose?"*

Every policy definition, timestamp rule, adjudication label, and summary metric in this protocol exists to answer this question with auditable, offline counterfactual replay rather than anecdote.

### 1.2. Five Separated Concepts

Any analysis that collapses bot availability, review completion, findings, resolution, and eligibility produces distorted delay and defect-escape estimates. Figure 1.1 shows the causal flow between the five concepts, and Table 1.1 defines their exact boundaries.

```mermaid
flowchart LR
    A["1. Reviewer Availability"] --> B["2. Review Completion"]
    B --> C["3. Review Findings"]
    C --> D["4. Finding Resolution"]
    B --> E["5. Acceptance Eligibility"]
    D --> E
```

_Figure 1.1. Separation of the five review concepts. Availability and completion govern whether CodeRabbit ran; findings and resolution govern what it surfaced; acceptance eligibility is evaluated deterministically by Axio under a declared policy._

| Concept | Definition | Primary Observable Artifacts | Conflation Risk Avoided |
| --- | --- | --- | --- |
| Reviewer availability | Whether CodeRabbit was installed, enabled, triggered, reachable, and not rate-limited or errored for the repository and candidate. | GitHub App installation state, check-run/status creation events, rate-limit or error comments. | Prevents blaming policy design for vendor outages or counting unconfigured repositories as CodeRabbit passes. |
| Review completion | Whether CodeRabbit produced a terminal review event or check completion for the exact candidate `head` and `integration` commits. | Terminal check-run conclusion or review submission event bound to the candidate SHA. | Separates waiting for a bot to finish from whether the bot found anything wrong. |
| Review findings | Individual diagnostic comments, inline threads, or summary issues emitted by CodeRabbit on the exact candidate. | Review comments, inline thread payloads, and adjudication ledger entries ([adjudication-schema.json](adjudication-schema.json)). | Prevents treating noisy style comments as equivalent to genuine defects. |
| Finding resolution | Whether an observed material finding was addressed by a subsequent commit, resolved in conversation, or adjudicated as dismissed/unresolved. | Follow-up commits, thread resolution timestamps, and adjudicated `disposition` values. | Prevents counting an unresolved finding as cleared merely because a wait timer expired. |
| Acceptance eligibility | Whether the candidate satisfied all required obligations under a specific policy (`P0`, `P1`, or `P2`) at evaluation frame `t`. | Deterministic `axio-core` `MergeReceipt` (`ordinary_eligibility`) produced by [eval.rs](../../crates/axio-core/src/eval.rs). | Separates policy eligibility from actual human merge timing. |

_Table 1.1. Exact boundaries between the five review concepts tracked in the experiment. Keeping these five axes independent lets the same historical timeline be replayed across P0, P1, and P2 without re-interpreting raw events._

Keeping these five concepts separate ensures that removing a wait-for-completion gate (`P1`) or bounding the wait window (`P2`) never discards observed adverse findings.

## 2. Experimental Policies (Research-Only)

All six policies in [manifest.json](policies/manifest.json) are strictly **research-only** definitions for offline counterfactual replay against historical pull request timelines; this experiment authorizes **zero production branch-protection, ruleset, or merge-gate changes**.

### 2.1. Policy Matrix

Every policy uses the normative v1 evaluator semantics (`axio.merge.eval/1`), disables exception grants (`exception_allowed: false`), and validates against [merge-input.schema.json](../../contracts/v1/merge-input.schema.json). Table 2.1 summarizes the six pinned policy files.

| Policy Family | Policy ID | File | CodeRabbit Wait Obligation | Adverse Findings Gate | Notes |
| --- | --- | --- | --- | --- | --- |
| `P0` | `coderabbit-exp/p0-historical/v1` | [p0-historical.json](policies/p0-historical.json) | `coderabbit_review` required | `coderabbit_findings_clear` required | Representative baseline for repos/PRs where historical protection required CodeRabbit. |
| `P1` | `coderabbit-exp/p1-advisory/v1` | [p1-advisory.json](policies/p1-advisory.json) | Removed from `required` | `coderabbit_findings_clear` required | Removes only the obligation to wait for completion; preserves all known unresolved material findings. |
| `P2` (5m) | `coderabbit-exp/p2-bounded-5m/v1` | [p2-bounded-5m.json](policies/p2-bounded-5m.json) | `coderabbit_opportunity_5m` required | `coderabbit_findings_clear` required | Satisfied by completion or 5-minute elapsed window from `t_coderabbit_eligible`; findings still block. |
| `P2` (10m) | `coderabbit-exp/p2-bounded-10m/v1` | [p2-bounded-10m.json](policies/p2-bounded-10m.json) | `coderabbit_opportunity_10m` required | `coderabbit_findings_clear` required | Satisfied by completion or 10-minute elapsed window from `t_coderabbit_eligible`; findings still block. |
| `P2` (15m) | `coderabbit-exp/p2-bounded-15m/v1` | [p2-bounded-15m.json](policies/p2-bounded-15m.json) | `coderabbit_opportunity_15m` required | `coderabbit_findings_clear` required | Satisfied by completion or 15-minute elapsed window from `t_coderabbit_eligible`; findings still block. |
| `P2` (30m) | `coderabbit-exp/p2-bounded-30m/v1` | [p2-bounded-30m.json](policies/p2-bounded-30m.json) | `coderabbit_opportunity_30m` required | `coderabbit_findings_clear` required | Satisfied by completion or 30-minute elapsed window from `t_coderabbit_eligible`; findings still block. |

_Table 2.1. Versioned research-only counterfactual policies pinned by RFC 8785 JCS SHA-256 digest in manifest.json. All six policies preserve `coderabbit_findings_clear` so observed unresolved material findings block acceptance under every policy._

### 2.2. Per-Repository Historical Reconstruction Rule for P0

Historical enforcement is never assumed to be uniform across repositories or pull requests. Before applying `P0` to any repository or pull request, the replay pipeline must reconstruct the actual historical policy from branch-protection settings, repository rulesets, required status checks, and observed merge-gate state at the time of that pull request; repositories or pull requests where CodeRabbit was not historically required must be stratified separately rather than silently evaluated against [p0-historical.json](policies/p0-historical.json).

### 2.3. Preservation of Observed Adverse Findings Under P1 and P2

Under `P1` (advisory) and every `P2` bounded window (`5`, `10`, `15`, and `30` minutes), `coderabbit_findings_clear` remains a non-waivable required obligation. If CodeRabbit posts an unresolved material finding at or before evaluation frame `t`, the candidate is **not eligible** under `P0`, `P1`, or any `P2` window—even if the `5`, `10`, `15`, or `30` minute opportunity window has already elapsed.

All six policies are frozen by canonical digest in [manifest.json](policies/manifest.json) before real-world pull request data is scored.

## 3. Temporal Reconstruction Rules

Counterfactual replay is valid only if every evaluation frame `t` sees the exact candidate identity and strictly causal prefix of observations that existed at time `t`.

### 3.1. Exact Candidate Head and Integration Boundaries

Each push, rebase, or base-branch update that changes `(base, head, integration)` defines a distinct merge candidate (`Subject`). Observations bound to an earlier candidate `head` or `integration` SHA never carry forward to satisfy obligations on a later candidate, matching the exact subject-binding rule in [eval.rs](../../crates/axio-core/src/eval.rs).

### 3.2. No Future Leakage Into Earlier Frames

When reconstructing an evaluation frame at timestamp `t`, the replay adapter may include only observations with `tick <= t` (and `occurrence_tick <= t` when present), with `context.evaluation_tick = t` and `context.window_end_tick = t`. Later CodeRabbit findings, later finding resolutions, later CI reruns, and later commits must never leak backward into frames before they occurred.

### 3.3. Nine Required Event Timestamps

Every candidate timeline record must extract or explicitly mark as unobserved the nine event timestamps defined in Table 3.1.

| # | Timestamp Key | Definition | Handling When Absent or Unobservable |
| --- | --- | --- | --- |
| 1 | `t_candidate_created` | Timestamp when the candidate head/integration commit was pushed or the PR was opened on that head. | Required anchor; candidate excluded if commit/event timestamp cannot be established. |
| 2 | `t_coderabbit_eligible` | Timestamp when the candidate became eligible for CodeRabbit review (e.g., PR opened as non-draft, converted from draft to ready, or new head pushed on an eligible PR). | Anchor for `P2` windows (`5`, `10`, `15`, `30` minutes); if unobservable, mark `unresolved_uncertainty`. |
| 3 | `t_coderabbit_started` | Timestamp when CodeRabbit acknowledged or started reviewing the candidate (check-run `started_at` or equivalent). | Record as `null` when provider logs do not emit a distinct start event. |
| 4 | `t_coderabbit_first_finding` | Timestamp when CodeRabbit posted its first material finding on the candidate. | `null` if CodeRabbit produced zero material findings on the candidate. |
| 5 | `t_coderabbit_completed` | Timestamp when CodeRabbit emitted its terminal review completion event for the candidate. | `null` if CodeRabbit timed out, errored, was rate-limited, or was superseded before completion. |
| 6 | `t_ci_completed` | Timestamp when all required non-CodeRabbit CI obligations reached `Met` for the candidate. | `null` if CI never passed on the candidate. |
| 7 | `t_other_reviews_ready` | Timestamp when all required non-CodeRabbit human/agent reviews and non-CodeRabbit conversation resolutions reached `Met`. | `null` if other reviews or conversations remained unsatisfied on the candidate. |
| 8 | `t_findings_resolved` | Timestamp when all observed material CodeRabbit findings on the candidate were resolved (by fix commit or adjudicated resolution). | `null` if no material findings occurred or if any remained unresolved at merge/supersession. |
| 9 | `t_merged_or_superseded` | Timestamp when the candidate was actually merged, closed, or superseded by a newer candidate head. | Required terminal boundary for historical accounting. |

_Table 3.1. The nine preregistered event timestamps required for candidate-level temporal reconstruction. Any missing timestamp must be preserved as explicitly unobserved rather than imputed silently._

### 3.4. Overlapping CI, Review, and Remediation Accounting

CodeRabbit must **never** be charged for wall-clock time during which another required obligation independently blocked acceptance. Define the non-CodeRabbit readiness boundary for a candidate as:

```text
t_other_obligations_ready = max(t_ci_completed, t_other_reviews_ready, ...)
incremental_coderabbit_wait(policy) = max(0, t_eligible(policy) - t_other_obligations_ready)
```

_Listing 3.1. Critical-path incremental waiting time formula. If CI finishes at +12m and CodeRabbit finishes at +8m, incremental CodeRabbit waiting time is 0 minutes because CI independently blocked acceptance._

If a candidate triggers remediation commits after a material CodeRabbit finding, the remediation time is attributed to the finding-remediation phase rather than to passive bot-waiting latency, and each follow-up commit starts a new candidate boundary with its own independent accounting.

Strict temporal reconstruction and critical-path attribution guarantee that delay estimates reflect only the marginal time CodeRabbit was the sole remaining blocker.

## 4. Finding Adjudication Rubric

Raw comment counts cannot answer whether waiting for CodeRabbit materially improved merge decisions; every CodeRabbit finding in the evaluated sample must be adjudicated using the preregistered taxonomy in [adjudication-schema.json](adjudication-schema.json).

### 4.1. Eight Preregistered Adjudication Categories

Each finding must be assigned exactly one of the eight mutually exclusive categories in Table 4.1.

| Category Slug | Material? | Definition |
| --- | --- | --- |
| `genuine_defect` | Yes | A confirmed bug, security vulnerability, data-loss path, contract violation, or broken invariant in the candidate diff. |
| `correctness_or_reliability_risk` | Yes | A plausible edge-case failure, race condition, resource leak, error-handling gap, or fragility that materially threatens correctness or reliability even without an immediately triggered crash. |
| `maintainability_improvement` | No | A valid readability, modularity, or simplification suggestion that does not alter correctness or reliability. |
| `documentation_improvement` | No | A valid comment, docstring, README, or specification clarity improvement without runtime behavior impact. |
| `style_or_preference` | No | Formatting, naming taste, or idiomatic preference with no defect or maintainability risk. |
| `duplicate_finding` | No | A finding that repeats an earlier CodeRabbit finding on the same underlying defect within the same PR. |
| `incorrect_or_inapplicable` | No | A false positive, hallucinated API/behavior, or suggestion that violates repository invariants or context. |
| `indeterminate` | Unresolved | Insufficient evidence exists to classify the finding confidently; must not be guessed into another bucket. |

_Table 4.1. The eight preregistered adjudication categories. Only `genuine_defect` and `correctness_or_reliability_risk` count as material findings for defect-catch and escape-risk metrics._

### 4.2. Required Per-Finding Adjudication Fields

Every ledger entry in [adjudication-schema.json](adjudication-schema.json) must record:

| Field | Requirement |
| --- | --- |
| `category` | One of the eight category slugs in Table 4.1. |
| `severity` | Impact severity (`critical`, `high`, `medium`, `low`, or `none`). |
| `evidence` | Concrete file path, line/symbol reference, test output, or diff evidence justifying the classification. |
| `disposition` | Historical outcome (`fixed_before_merge`, `fixed_after_merge`, `accepted_risk`, `rejected_false_positive`, `superseded`, or `unresolved`). |
| `resulting_correction` | Commit SHA, PR reference, or concise diff identifier of the resulting fix, or `none` if no change was made. |
| `underlying_defect_id` | Canonical defect identifier shared across all findings (from CodeRabbit or any other detector) that point to the same root defect. |
| `independent_detectors` | Set of independent detectors that also caught the same `underlying_defect_id`: `baker_street`, `blind_pass`, `codex`, `human_reviewer`, `ci`, or `other_reviewer`. |
| `blind_attribution_preserved` | Boolean indicating whether reviewer identity was masked during adjudication. |
| `epistemic_label` | Provenance tag from Section 6.2 (`observed_fact`, `derived_measurement`, `counterfactual_outcome`, `assumption`, or `unresolved_uncertainty`). |

_Table 4.2. Required fields for every entry in the finding adjudication ledger. Recording `underlying_defect_id` and `independent_detectors` enables deduplicated exclusive-catch accounting._

### 4.3. Underlying-Defect Deduplication and Blind Attribution

To measure the *marginal* value of waiting for CodeRabbit, findings are deduplicated by `underlying_defect_id` against all other review and verification layers active on the pull request: **Baker Street**, **Blind Pass**, **Codex**, human or other automated reviewers, and **CI**. A defect caught independently by any of those detectors is still recorded in total finding yield, but is excluded from CodeRabbit's *exclusive* material-finding rate. Where practical, adjudicators score finding category and severity with reviewer attribution stripped or masked, and record `blind_attribution_preserved: true` (or `false` whenever bot-specific phrasing or context makes blinding impossible).

Explicit deduplication and blinding prevent double-counting shared catches and reduce attribution bias during post-hoc review.

## 5. Required Measurements

All results must be reported across twelve preregistered metrics that separate **candidate-level** observations from **PR-level** rollups and never conflate **wall-clock waiting** with **active engineering time** or **organizational throughput**.

| # | Metric | Unit / Scope | Time / Outcome Dimension | Definition |
| --- | --- | --- | --- | --- |
| 1 | Candidate-level sole-blocker rate | Candidate | Blocking frequency | Fraction of eligible candidates where CodeRabbit completion was the sole remaining unsatisfied obligation after `t_other_obligations_ready`. |
| 2 | Candidate-level incremental wall-clock waiting time | Candidate | Wall-clock waiting | Distribution (median, p75, p90, p95, max, sum) of `incremental_coderabbit_wait(P0)` and counterfactual time saved under `P1` and `P2(5/10/15/30m)`. |
| 3 | PR-level cumulative incremental wall-clock waiting time | Pull Request | Wall-clock waiting | Sum of candidate-level incremental CodeRabbit waiting times across all candidates belonging to a pull request. |
| 4 | Active engineering time vs. wall-clock waiting time | Candidate / PR | Active engineering time | Separately reports directly evidenced active engineering or context-switch time (remediation commits, reruns, manual re-triggers) without equating idle wall-clock duration to engineering labor. |
| 5 | Organizational throughput and rebase-cascade impact | Repository / Org | Organizational throughput | Merge-rate and base-branch drift / rebase-cascade frequency observed while candidates waited solely on CodeRabbit, labeled as derived/bounded where org concurrency is unobserved. |
| 6 | CodeRabbit completion and availability failure rate | Candidate | Reviewer availability | Fraction of eligible candidates where CodeRabbit completed, errored, timed out, hit rate limits, or produced no terminal event. |
| 7 | CodeRabbit review latency distribution | Candidate | Review completion latency | Distribution of `t_coderabbit_completed - t_coderabbit_eligible` and `t_coderabbit_first_finding - t_coderabbit_eligible`, anchoring comparison against the `5`, `10`, `15`, and `30` minute `P2` windows. |
| 8 | Finding yield by category and severity | Candidate & PR | Finding quality | Counts and rates across all eight adjudication categories and five severity levels. |
| 9 | Exclusive material-finding rate (post-deduplication) | Candidate & PR | Marginal decision quality | Fraction of candidates and PRs with at least one `genuine_defect` or `correctness_or_reliability_risk` whose `independent_detectors` set is empty (not caught by CI, Baker Street, Blind Pass, Codex, or other reviewers). |
| 10 | Counterfactual eligibility shift rate | Candidate & PR | Counterfactual outcome | Fraction of candidates that become eligible strictly earlier under `P1` or `P2(5/10/15/30m)` than under `P0`, alongside incremental time saved. |
| 11 | Counterfactual missed-material-finding (escape) risk | Candidate & PR | Counterfactual outcome | Fraction of candidates and PRs where an exclusive material CodeRabbit finding arrived *after* the candidate would already have been eligible under `P1` or `P2(5/10/15/30m)` (upper-bounded under immediate-merge assumption). |
| 12 | Remediation and false-positive overhead | Candidate & PR | Active engineering time | Count and rate of `incorrect_or_inapplicable` and `style_or_preference` findings that triggered extra commits, CI reruns, or reviewer churn without improving correctness. |

_Table 5.1. The twelve preregistered measurements required in the final experiment report. Candidate-level and PR-level metrics must be reported side by side so multi-push PRs do not distort per-candidate rates._

Reporting all twelve metrics together prevents cherry-picking either delay savings or defect catches in isolation.

## 6. Causal Limitations and Epistemic Labeling

Offline counterfactual replay provides deterministic, auditable bounds on historical timelines, but it cannot observe behavioral responses or unobserved human actions; every report must state these five causal limitations and tag every claim with its epistemic provenance.

### 6.1. Five Explicit Causal Limitations

Table 6.1 lists the five structural causal limitations that constrain interpretation of the experimental results.

| # | Limitation | Why It Matters | Required Protocol Mitigation |
| --- | --- | --- | --- |
| 1 | Selection and deployment bias | CodeRabbit was not uniformly required across all repositories, PR sizes, or time periods; historical `P0` differs by repository and era. | Reconstruct `P0` per repo/PR and stratify results by repository and historical gate requirement. |
| 2 | Behavioral adaptation (policy reactivity) | Under `P1` or `P2`, authors and reviewers might alter commit cadence, PR sizing, or self-review rigor; offline replay holds historical commits fixed. | Label all `P1`/`P2` results as `counterfactual_outcome` under fixed-behavior `assumption`. |
| 3 | Unobserved merge-timing gap | Reaching `ordinary_eligibility == true` at frame `t` does not guarantee a human or merge queue would have merged immediately at `t`. | Treat counterfactual time saved and escape risk as upper bounds rather than exact realized outcomes. |
| 4 | Incomplete observability of external state | Provider rate limits, dropped webhooks, silent skips, offline discussions, and true active engineering time are only partially visible in GitHub logs. | Preserve missing timestamps as `null` and tag incomplete intervals as `unresolved_uncertainty`. |
| 5 | Attribution and hindsight bias in adjudication | Post-hoc classification of whether a finding would have caused a production failure carries judgment uncertainty even with blinding. | Preserve `blind_attribution_preserved` status, require concrete `evidence`, and use `indeterminate` rather than guessing. |

_Table 6.1. The five causal limitations of offline counterfactual policy replay. Each limitation maps to a concrete reporting safeguard._

### 6.2. Strict Epistemic Labeling Vocabulary

Every quantitative claim, table cell, and qualitative conclusion in experiment reports must carry one of five explicit epistemic labels:

| Epistemic Label | Meaning |
| --- | --- |
| `observed_fact` | Directly recorded in immutable repository, GitHub API, check-run, or commit history without modeling. |
| `derived_measurement` | Deterministically computed from `observed_fact` inputs using a documented formula (for example, `incremental_coderabbit_wait` or post-deduplication counts). |
| `counterfactual_outcome` | Output of deterministic `axio-core` replay under an alternative policy (`P1` or `P2`) holding historical evidence fixed. |
| `assumption` | Explicit modeling premise not directly verified in logs (for example, immediate merge upon eligibility for upper-bound escape risk). |
| `unresolved_uncertainty` | Missing timestamp, incomplete webhook history, or `indeterminate` finding adjudication that cannot be resolved from available evidence. |

_Table 6.2. The five-value epistemic labeling vocabulary required across all experiment outputs and adjudication entries._

Enforcing these five labels prevents counterfactual bounds and modeling assumptions from being misread as observed causal facts.

## 7. Axio v1 Expressiveness Gap Analysis

A core goal of this protocol is to test how cleanly real-world counterfactual policies map onto the existing v1 `axio-core` contract (`obligation_specs` + `required` + `dependencies` + fail-closed evaluation) **without silently expanding the v1 predicate algebra**.

### 7.1. Mapping P0, P1, and P2 onto v1 Semantics

In [eval.rs](../../crates/axio-core/src/eval.rs), `axio-core` evaluates a policy by computing the transitive acyclic closure of `policy.required` over `policy.dependencies`, classifying complete, fresh, trusted observations for each required obligation via `ObligationRegistry`, selecting `max_attempt`, and requiring every obligation to evaluate to `Met` (or `Na`). Table 7.1 summarizes how each experimental policy maps onto this v1 model.

| Policy | v1 Representation | Fits v1 Natively? | Adapter Responsibility Required |
| --- | --- | --- | --- |
| `P0` | `required` includes `coderabbit_review` and `coderabbit_findings_clear` with custom `obligation_specs`. | Mostly (findings gate needs Gap 1 adapter emission). | Emit `coderabbit_findings_clear` per frame (`no_adverse_findings_observed` vs. `unresolved_material_finding`). |
| `P1` | Removes `coderabbit_review` from `required`; retains `coderabbit_findings_clear`. | Partially (Gap 1). | Adapter must explicitly materialize `no_adverse_findings_observed` when no unresolved material findings exist at frame `t`, and supersede with `unresolved_material_finding` at a higher `attempt` when a finding arrives. |
| `P2` (`5`/`10`/`15`/`30`m) | Replaces `coderabbit_review` with window-scoped `coderabbit_opportunity_{5,10,15,30}m` whose `positive_outcomes` include `completed`, `skipped_not_applicable`, and `opportunity_elapsed`; retains `coderabbit_findings_clear`. | Partially (Gap 1 + Gap 2). | Adapter computes `t - t_coderabbit_eligible >= W` offline and emits `opportunity_elapsed` (or `completed` if CodeRabbit finished earlier) for each window obligation; leaves obligation absent or `window_open` while `t - t_coderabbit_eligible < W`. |

_Table 7.1. Mapping of P0, P1, and P2 onto Axio v1 policy semantics. All six policies execute deterministically in unmodified `axio-core`, with two explicit adapter-boundary encodings._

### 7.2. Documented Expressiveness Gaps (No v1 Expansion)

This mapping exposes two exact expressiveness gaps in the v1 policy language:

1. **Gap 1 — Absence-of-adverse-evidence (default-clear) obligations (`coderabbit_findings_clear`):** Axio v1 is strictly fail-closed: an obligation with zero applicable observations evaluates to `Unknown` (`evidence.missing`) and blocks acceptance. v1 has no declarative polarity meaning "satisfied unless an adverse observation exists." To preserve known adverse findings under `P1` and `P2` without modifying `axio-core`, the offline replay adapter materializes a frame-local `no_adverse_findings_observed` observation when zero unresolved material findings exist at frame `t`, and supersedes it with `unresolved_material_finding` at a higher `attempt` whenever an unresolved material finding is present.
2. **Gap 2 — Elapsed time-window disjunction (`P2` bounded review opportunity):** Axio v1 has no policy-level duration/timer predicate (`completed OR (evaluation_tick - t_eligible >= W)`) and no disjunctive `any_of` combinator across obligations; its only time primitive is the observation freshness interval `[window_start_tick, window_end_tick]`. To evaluate `P2` at `5`, `10`, `15`, and `30` minutes without expanding v1, each window is modeled as a distinct obligation (`coderabbit_opportunity_5m`, `coderabbit_opportunity_10m`, `coderabbit_opportunity_15m`, `coderabbit_opportunity_30m`) satisfied by adapter-emitted `completed` or `opportunity_elapsed` observations.

No v1 `axio-core` code, schema, or predicate algebra is expanded for this experiment. Whether future v2 policy semantics should add native default-clear obligations or bounded temporal disjunctions is a separate architectural decision to be informed by the empirical results of this experiment.

## 8. Appendices

This appendix indexes the frozen protocol artifacts and records production metadata for traceability.

### 8.1. Artifact Index

| Artifact | Purpose |
| --- | --- |
| [policies/manifest.json](policies/manifest.json) | Pinned RFC 8785 JCS SHA-256 digests for all six experimental policies. |
| [policies/p0-historical.json](policies/p0-historical.json) | Representative historical baseline policy (`P0`). |
| [policies/p1-advisory.json](policies/p1-advisory.json) | CodeRabbit advisory policy (`P1`). |
| [policies/p2-bounded-5m.json](policies/p2-bounded-5m.json) | 5-minute bounded review opportunity policy (`P2-5m`). |
| [policies/p2-bounded-10m.json](policies/p2-bounded-10m.json) | 10-minute bounded review opportunity policy (`P2-10m`). |
| [policies/p2-bounded-15m.json](policies/p2-bounded-15m.json) | 15-minute bounded review opportunity policy (`P2-15m`). |
| [policies/p2-bounded-30m.json](policies/p2-bounded-30m.json) | 30-minute bounded review opportunity policy (`P2-30m`). |
| [adjudication-schema.json](adjudication-schema.json) | JSON Schema (draft 2020-12) for the finding adjudication ledger. |
| [tests/coderabbit_protocol.rs](../../tests/coderabbit_protocol.rs) | Offline validation suite for schemas, JCS digests, counterfactual smoke cases, links, and path hygiene. |

_Table 8.1. Complete index of preregistered experiment artifacts validated by the offline test suite._

### 8.2. Colophon

Preregistered for `flyingrobots/axio#45` on 2026-12-14. Validated offline via `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, and `git diff --check`. Human review and independent Baker Street review remain required before merge.
