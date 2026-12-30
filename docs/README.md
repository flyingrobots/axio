---
title: Documentation
summary: Repository documentation spine routing to Axio charters, quickstarts, v1 contracts, profiles, integration guides, workflows, examples, and experimental reports.
type: reference
visibility: public
authors: [James Ross, Gemini 3.1 Pro]
created: 2026-12-11T23:00:00-08:00
updated: 2026-12-30T19:00:00Z
related: [flyingrobots/axio#4, ../README.md, ../ROADMAP.md]
---

# Documentation

Start with the experiment charter, standalone quickstart, and decision records to understand what Axio implements today and what remains unauthorized. Every page in this tree distinguishes **Implemented capabilities**, **Demonstrated guarantees**, **Outstanding evidence**, and **Authorized deployment**: only offline evaluation and read-only shadow pilot use are authorized, with **no production enforcement** and **no live publication** authorized.

## Documentation index

Table 1 routes to every durable guide, contract reference, provider profile, integration handoff, operational workflow, executable walkthrough, and experimental report in this repository.

| Page | Job |
| --- | --- |
| [M0 comparison charter](m0/README.md) | Frozen 18-case synthetic fixtures, expected decisions, and comparison rubric |
| [Standalone quickstart](quickstart.md) | Offline walkthrough for merge evaluation, verification, explanation, policy diff, and M3 release commands |
| [Normative v1 contracts](../contracts/v1/README.md) | GraphQL SDL, Draft 2020-12 JSON Schemas, RFC 8785 rules, default obligation registry, and Python 3 verifiers |
| [ADR 0001 — M0.3 minimum contract](adr/0001-m0-3-minimum-contract.md) | Proposed eleven M0.3 contract decisions (awaiting owner sign-off) |
| [Offline filesystem conformance](profiles/filesystem-v1.md) | Evaluate Keep retention evidence against a pinned plan |
| [GitHub merge profile (`github-merge-v1`)](profiles/github-merge-v1.md) | M2b provider operations, non-atomic TOCTOU disclosures, fail-closed guard, rollback rules, and promotion gate |
| [Taskalisk shadow integration](integration/taskalisk-shadow.md) | Read-only Taskalisk `gate`/`admit` inventory, M2a shadow adapter mapping, and 8-category comparison contract |
| [Wesley CLI upstream handoff](integration/wesley-cli-handoff.md) | Six upstream `wesley-cli-rust` parity requirements before retiring handwritten CLI dispatch |
| [Post-merge finding feedback loop](workflow/post-merge-findings.md) | Outside-`axio-core` operational triage workflow and remediation ledger for material post-merge review findings |
| [Real-world Taskalisk standalone demo](../examples/taskalisk-standalone-demo/README.md) | Eight-step offline evaluation and counterfactual replay over retained `flyingrobots/taskalisk` pull requests |
| [Release acceptance walkthrough](../examples/release-acceptance/README.md) | Exact-byte M3 release evaluation, verification, and three-fact publication reconciliation example |
| [Blinded resolution study](../experiments/history/blinding.md) | Synthetic selection, masked adjudication and bounds for unknown repair outcomes |
| [Checkpoint amendments](../experiments/history/amendments.md) | Seven public controls for erasure, recovery and loss under a declared inventory |
| [M0.2 experiment harness charter](../experiments/m0/README.md) | Blind input assembly, three-candidate isolation, and operational benchmark reproduction |
| [M0.2 comparative evaluation report](../experiments/m0/REPORT.md) | Unweighted ten-criterion results across Python, Regorus/Rego, and constrained Rust candidates |
| [Portable execution evidence](../experiments/portable/README.md) | Replay signed synthetic claims and compare four retry rules through the offline merge evaluator |
| [Cross-architecture canonical conformance](../experiments/cross-arch/README.md) | Offline Docker parity (`linux/arm64` plus locally emulated `linux/amd64`) paired with native `arm64`/`x86_64` GitHub Actions CI |
| [CodeRabbit policy experiment protocol](../experiments/coderabbit/PROTOCOL.md) | Preregistered counterfactual research protocol, adjudication rubric, and causal boundaries |
| [CodeRabbit initial feasibility report](../experiments/coderabbit/FEASIBILITY_REPORT.md) | Twelve-PR retrospective feasibility measurements, pre-/post-termination waiting split, and prospective hypotheses |
| [Ordinary records at admission and day 30](../experiments/history/ordinary.md) | Offline comparison of original availability and later corroboration |
| [Score historical reconstructions](../experiments/history/scoring.md) | Compare decisions, explanations and remediation independently at admission and track later recoveries |
| [Thread checkpoint at admission](../experiments/history/checkpoint.md) | Offline Observer B replay, coverage gaps and metered witness access |
| [Proposed read-only pilot](../experiments/coderabbit/PROSPECTIVE_PILOT.md) | Thirty-day cohort, adoption evidence, policy comparisons, costs and stop criteria |
| [RFC index](rfc/README.md) | Founding design, Taskalisk integration and distribution proposals |
| [Causal evidence evaluation RFC](rfc/causal-evidence/README.md) | Accepted (2026-12-30) pure Rust causal kernel boundary for scoped maxima, typed keys, adapter trust boundaries and offline controls |
| [Causal kernel boundary decision](adr/causal-evidence/boundary.md) | Accepted (2026-12-30) internal kernel scope, writer completeness boundary, approved initial offline limit defaults and baseline freeze |
| [Interactive patch acceptance profile RFC](rfc/causal-evidence/patch-acceptance.md) | Accepted (2026-12-30) offline patch profile (`axio.patch.eval/1`), six mandatory obligations, disposition table, grant authority, aggregation ladders and Gate G3 reconciliation |
| [Interactive patch profile decision](adr/causal-evidence/patch-profile.md) | Accepted (2026-12-30) six-obligation patch profile rulings, disposition/grant isolation, precedence ladders and frozen baseline preservation for #136 |
| [RFC III — Portable distribution eligibility](rfc/portable-distribution/eligibility.md) | Proposed AX profile for offline release evidence and read-only comparison |
| [Distribution eligibility decision](adr/portable-distribution/eligibility.md) | Proposed adoption boundary and amendments to RC-3 |
| [AX01 mapping fixture](rfc/portable-distribution/mapping.md) | Illustrative projection of a missing platform onto release v1 for review |
| [AX01 offline fixtures](rfc/portable-distribution/fixtures/README.md) | Reconstruct the synthetic three-platform matrix, identify duplicate coverage and replay both release v1 receipts |
| [AX02 evidence binding](rfc/portable-distribution/binding.md) | Run the offline adapter checks and interpret bound observations, missing keys and refused inputs |
| [AX03 outcome projection](rfc/portable-distribution/projection.md) | Trace each synthetic observation to a release decision and distinguish a hold from an operational error |
| [AX05 HEXAGON experiments](rfc/portable-distribution/fitness.md) | Reproduce an independently authored release input and compare six offline fitness checks with their controls |
| [Frozen distribution comparison](../experiments/distribution-shadow/README.md) | Replay the Taskalisk Linux decision, check unchanged rehearsal controls and review the missing evidence |
| [AX delivery plan](rfc/portable-distribution/plan.md) | Proposed controls, dependencies and evidence for AX01–AX06 |
| [ADR index](adr/README.md) | Index of architecture decision records |
| [Historical reconstruction protocol](adr/historical-reconstruction.md) | Proposed independent authority, attempt boundaries and offline controls for thread state |
| [Offline admission timeline](../experiments/history/timeline.md) | Replay synthetic review changes and identify gaps at one admission attempt |
| [Recovery after missing deliveries](../experiments/history/recovery.md) | Compare a frozen admission assessment with dated repairs and residual gaps |
| [Observer A reference stream](../experiments/history/reference.md) | Replay every permitted synthetic observation and measure retained bytes |
| [Delivery roadmap](../ROADMAP.md) | Staged delivery gates and four-state status separation from foundation through M3 |

_Table 1. Repository documentation spine. Start with the quickstart for hands-on use, the v1 contracts for wire conformance, and the RFC and ADR indexes for architectural boundaries._

New durable pages are added to Table 1 in the same change that introduces them so readers and agents have a single entry point.

## Status boundaries

When a conflict appears, the ratified founding design in `rfc/founding/` governs. Implementation claims belong only under **Implemented capabilities** until retained empirical evidence moves them to **Demonstrated guarantees**, and no capability enters enforced or published production use without closing **Outstanding evidence** and receiving explicit owner authorization under **Authorized deployment** (agent-written pages in this tree remain ready for human editorial review).
