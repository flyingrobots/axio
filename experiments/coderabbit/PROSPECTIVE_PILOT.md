---
title: Proposed read-only pilot
summary: How to measure independent adoption, decision quality, policy impact and operating cost on a prospective Taskalisk cohort.
type: reference
visibility: public
authors: [Codex]
created: 2026-12-26T08:38:00-08:00
updated: 2026-12-26T08:43:10-08:00
related: [flyingrobots/axio#101, PROTOCOL.md, AMENDMENT-01.md, FEASIBILITY_REPORT.md]
---

# Proposed read-only pilot

Would maintainers gain enough from replay, explanations and policy comparison to justify operating Axio alongside native protections and a small script? This design is ready for human review. It starts no collection and grants no authority to change admission, protections, checks or publication. Legacy admission remains authoritative.

The [feasibility report](FEASIBILITY_REPORT.md) covers 12 retrospective PRs and 23 eligible candidates. Keep those observations, synthetic controls and any earlier exports out of every prospective denominator. Preserve the [original protocol](PROTOCOL.md) and apply [Amendment 1](AMENDMENT-01.md) to the new cohort.

## Freeze the cohort before observation

Before starting, obtain owner confirmation of the repository identity (`taskalisk/taskalisk`, historically `flyingrobots/taskalisk`), default target branch, UTC start S, read-only sources, retention period, access list and cost ceilings. Pin the adapter, evaluator, native rules, comparison script, policy digests and trusted producers. Record any change as a new stratum with its effective time. Suspend comparisons where correspondence is unknown.

Enroll every open non-draft PR targeting that branch at S and every PR entering that state during [S, S + 30 days). Include bot PRs, failures and never-merged work. Reconcile event IDs against an independent PR and push inventory. Count drafts, other targets and unknown coverage separately. Deduplicate deliveries by source and event ID, retaining contradictory payloads for investigation.

For each PR, start an episode on entry and whenever base, head or integration commit changes. End it on replacement, draft conversion, retargeting, close, merge or cutoff. Re-entry starts a fresh episode. Count each episode once as a candidate and each PR once across episodes. Record the actual creation and review eligibility times even for work already open. Flag incomplete histories and exclude them from measures requiring the missing prefix.

Use the entry snapshot for the primary Taskalisk comparison. Account for one expected pair per episode, including missing exports as gaps outside the comparison records. Keep subsequent decision snapshots separately for safety review and policy replay. Retain every adverse observation through cutoff, even after a candidate ends. Freeze at cutoff and log later corrections separately.

## Bind observations and adjudicate decisions

Keep a restricted directory per frame with raw input and receipt bytes, legacy result, policy and trust snapshots, source event IDs, attempt IDs, occurrence and observation times, collection completeness and provider outcome. Bind each frame to repository, PR, target, base, head and integration SHA. Capture the preview contemporaneously. Never substitute the eventual merge commit or copy an earlier approval across subjects. Preserve missing coordinates as unknown. Without a creation anchor keep an inventory gap and exclude the episode from protocol replay. Mark incomplete redactions unreplayable.

Use the [eight shadow classes](../../docs/integration/taskalisk-shadow.md) with their evidence, trust, policy and replay checks. Report counts for every class. Reconcile expected pairs to gaps plus comparable, non-comparable and operational failure counts. Divide agreements and each disagreement direction by comparable pairs only. Report byte-identical replays over complete retained pairs and separately count missing or malformed artifacts.

Two reviewers independently reconstruct the applicable rules and evidence at each decision, including agreements. Record expected eligibility, reasons, source IDs, observed merge or closure and any later correction separately. A merge alone cannot establish correctness. A third reviewer resolves disputes with cited evidence or marks them unresolved. Classify causes as Axio, Taskalisk, collection or translation, policy interpretation or incomparable evidence.

Count false eligibility over adjudicated Axio positives and incorrect refusals over adjudicated negatives. Report unknown judgments separately, along with stale evidence used as current over inspected decisions. Retain each defect and disposition. Investigate every incorrect refusal and fix it or record the accepted limitation.

## Measure adoption and cost

Use separate logs for participant sessions and candidate decisions. Table 1 gives the evidence needed for each conclusion.

| Question | Observation and calculation |
| --- | --- |
| Can a newcomer work independently? | For every consenting first-time participant, retain a de-identified clean-environment [quickstart](../../docs/quickstart.md) transcript, version, elapsed minutes, assistance and failure point. Count unassisted successful evaluation and verification over starts, including abandoned attempts. |
| Do operators use the tools? | From voluntary session records count distinct operators and PRs using verification, explanation and policy diff separately. Report repeat use on another day and missing logs. Exclude scripted pilot runs. |
| Are diagnoses accurate? | Compare the agent’s first stated blockers with independently adjudicated obligations on refused frames. Count exact sets without invented reasons over assigned tasks, including no answers. |
| Does replay affect a decision? | Retain paired outputs on identical evidence for native protections plus the pinned script and for Axio. Link a dated maintainer decision to specific replay results, alternatives, prior intent and what changed or was retained and why. Count documented decisions and concrete advantages or ties. |
| What does it cost? | Per approach log setup, adapter and policy upkeep, triage and replay person-minutes, API requests, compute seconds, retained bytes and billed charges from timers, request logs, artifact sizes and invoices. Report totals and per enrolled PR, separating one-time setup. Flag missing prices or logs. |

_Table 1. Independent use, comparative value and operating cost._

An automated export shows coverage only. Without participant evidence or a decision record, independent adoption or policy utility remains unproven.

## Replay policy alternatives

Restrict CodeRabbit analysis to enrolled candidates eligible for that review. Report ineligible and unknown eligibility counts. Preserve all nine protocol timestamps (Table 3.1) with null reasons. Use push and preview records, check starts and conclusions, rate-limit signals, head-bound review receipts, thread resolutions and merge or supersession events. At time t include only evidence observed by t and occurring by t. Preserve superseded attempts and never let a late event undo a newer invalidation.

Evaluate identical prefixes at each event and window boundary using the [pinned policies](policies/manifest.json). Distinguish historical ruleset, operational workflow and hypothetical strict completion. Check actual rules and workflow logs before attributing blocking. Compare strict completion with advisory and 5, 10, 15 and 30 minute opportunities from review eligibility. For each wait, use the first applicable outcome that satisfies the policy’s review obligation. Strict and bounded policies accept trusted, subject-bound `completed` or `skipped_not_applicable` evidence for the current attempt. Bounded policies also accept `opportunity_elapsed` at their deadline. An unsupported skip label alone cannot end a wait. Known unresolved material findings still block each alternative. Keep hypothetical policy differences outside the primary agreement calculation.

Mask reviewer, template and time before two independent reviewers score findings. Apply the same dispute procedure and record any failed blinding. Use the [finding ledger schema](adjudication-schema.json) and a separate finding-ID link to the exact episode. Deduplicate by underlying defect across all detectors on the PR. Only genuine defects and correctness or reliability risks with no independent detector qualify as exclusive material findings. Missing detector coverage leaves exclusivity unknown. Label facts, derived measurements, counterfactual outcomes, assumptions and unresolved uncertainty per protocol section 6.2.

Table 2 maps protocol measurements to observations. For each rate give the numerator, measurable denominator and unknown count. Report the range obtained by assigning all unknowns first to failure and then to success over the full applicable cohort. Mark empty denominators unavailable. Report exact counts alongside these missing-data bounds, which describe this cohort only. For PR incidence count any qualifying candidate once, marking a PR with no known positive and incomplete coverage unknown.

| Metric | Observation and calculation |
| --- | --- |
| M1–M3 | From CI, reviews and remaining obligations identify intervals when only the review obligation blocks. Report candidate incidence, strict wait and paired savings for each alternative in seconds, then sum by PR. Exclude overlapping blockers and remediation. Report sum, median, p75, p90, p95 and maximum on complete durations. Flag partial PR totals. |
| M4–M5 | Join active work logs to fixes, reruns and retriggers. Report minutes by candidate and PR separately from elapsed time. From queue arrivals, merges, base changes and rebases report merges per day and fraction of sole waits overlapping drift or rebases. Missing queue history leaves throughput unknown. |
| M6–M7 | Count completion, explicit skip, timeout, error, rate limit, cancellation or no terminal event by candidate using the last applicable attempt at cutoff. Keep skips separate in M6. Without actual completion, leave `t_coderabbit_completed` and M7 completion latency null even if a skip satisfies the policy. Separate conflicting or missing coverage. Measure completion and first material finding seconds from eligibility and proportions by each window. |
| M8–M9 | From adjudication count findings and shares by category and severity, and candidate and PR incidence of exclusive material findings. Retain shared catches in gross yield. |
| M10–M11 | Compare first eligible frames by policy. Count candidates and PRs eligible strictly earlier than strict completion and report paired time shifts. Count exclusive material findings first observed strictly after alternative eligibility as potential escapes under immediate merge. Report affected candidate and PR fractions. |
| M12 | Link incorrect or style findings to extra commits, reruns or review churn without correctness benefit. Count affected findings over those categories and affected candidates and PRs over measurable units. |

_Table 2. Prospective observations for the twelve protocol measures._

For continuous sole waiting from readiness R to the first policy-satisfying outcome E with termination T, split strict wait into pre-termination opportunity `max(0, min(E,T) − R)` and hypothetical tail `max(0, E − max(T,R))`. Separate documented actual blocking from both. Without a satisfying outcome, report a lower bound through termination or cutoff while observed. Report incomplete PR totals separately from fully censored or unobserved PRs. Missing readiness leaves duration unknown. Never invent an eligibility time for an unresolved policy.

For H1–H4, record additions plus deletions at entry (small below 200, medium 200–1,000, large above 1,000) and independently flag structural complexity before outcomes (public interface change, state transition change or multiple modules touched). Compare exclusive incidence by size and complexity, count first exclusive arrivals in (600, 900] seconds among large or complex changes and compare 10-minute and 15-minute capture and wait on paired candidates. Window capture counts exclusive defects observed by the window boundary over all exclusive defects with known timing. Report incomplete follow-up separately. Compare complexity and large-size flags as predictors of exclusive incidence by their error counts on the same candidates. Treat these as descriptive comparisons with missing-data bounds. Timing alone cannot establish causal savings or prevented defects.

## Check synthetic outcomes

Use these illustrative independent cases before interpreting any real data. Times are seconds from eligibility. Assume complete matching entry evidence and no other blockers unless specified.

1. Missing control. With no integration SHA, two negative answers yield `IncompleteOrIncomparable` and zero comparable pairs. With no export at all record a gap instead. Missing review readiness gives no wait estimate.
2. Late control. Other obligations clear at 400, merge occurs at 650 and review completes at 800. Strict opportunity is 250 seconds before merge plus 150 hypothetical seconds afterward. A 10-minute window gives first eligibility at 600. In a separate variant with the same readiness, an unresolved exclusive defect observed at 630 counts as a potential escape at 600 and blocks the 630 frame. If still unresolved at 900, it blocks even after the 15-minute window expires.
3. Conflict control. On complete matching evidence, legacy refuses and Axio allows. Count one `ComparableDisagreement` in that direction. If adjudicators establish a required check failed, count one false eligibility and stop. With unresolved contradictory source records, withhold a correctness judgment. Never choose the favorable record.
4. Replacement control. An integration change at the same head starts a new episode. Pairing its legacy result with the old receipt yields `SubjectMismatch`. A later completion for the prior integration cannot satisfy the replacement.
5. Censoring control. Readiness at 400 and supersession at 650 without any strict policy satisfaction give a 250-second lower bound. Exclude it from completed durations. With no eligible candidates report unavailable rates.
6. Skip control. With readiness at 400, a trusted applicable `skipped_not_applicable` at 500 and termination at 650, strict wait is 100 seconds with no hypothetical tail. M6 records one skip and M7 completion latency remains null. The 10-minute policy also waits 100 seconds. The 5-minute window expired at 300, so it adds zero wait. Replacing the accepted skip with an unsupported label leaves the strict wait censored at 250 seconds if observation remains complete.

These controls exercise accounting only. Keep a separate representative adversarial fixture run with the eventual evidence package.

## Stop and review

Stop observation immediately on loss of read-only isolation, unauthorized disclosure, exhausted agreed budget, stale evidence accepted as current or suspected false eligibility. Preserve permitted evidence, record the cutoff and gaps, and require owner review before resuming. Any observed false eligibility blocks promotion pending investigation, remediation and a fresh demonstration of affected guarantees.

Otherwise close at day 30 without extending to obtain favorable results. Retain unfavorable cases, uncertainty bounds, exposure by stratum and unresolved limitations. If coverage is incomplete, report the affected conclusions as inconclusive. Reconsider investment if no newcomer succeeds independently, no meaningful policy decision uses replay, or maintenance costs outweigh a documented advantage over the simpler baseline. Even zero observed errors cannot establish safety. Any promotion requires a separate decision under the [provider profile](../../docs/profiles/github-merge-v1.md).
