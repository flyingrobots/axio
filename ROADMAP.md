---
title: Axio — Roadmap
summary: Staged delivery gates and four-state status separation for Axio from foundation through M3 release acceptance.
type: reference
visibility: public
authors: [James Ross, Gemini 3.1 Pro, Codex]
created: 2026-12-11T23:00:00-08:00
updated: 2026-12-26T21:36:00Z
related: [flyingrobots/axio#4, docs/README.md]
---

# Axio — Roadmap

**Date:** 2026-12-26

**State:** Founding architecture accepted; M0–M3 offline capabilities implemented; **no production enforcement authorized**; **no live publication authorized**

**Authority:** [Founding design](<docs/rfc/founding/Ratified Ridition™.md>), [RFC II](docs/rfc/axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md), [Taskalisk ADR](docs/adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md)

## Status separation (M0–M3)

This roadmap separates code that exists and passes offline tests from guarantees demonstrated with retained evidence, evidence still outstanding, and deployment actually authorized. Table 1 records all four states across M0 through M3 so no reader mistakes implemented offline tests for ratified enforcement or live release authorization.

| Milestone | Implemented capabilities | Demonstrated guarantees | Outstanding evidence | Authorized deployment |
| --- | --- | --- | --- | --- |
| **M0** | Frozen 18-case corpus, three evaluators and [v1 contracts](contracts/v1/README.md) | All 18 cases agreed across implementations. Four exact replays passed and four mutations were refused. [Native parity](experiments/cross-arch/README.md) covers three inputs. | Human ratification of [ADR 0001](docs/adr/0001-m0-3-minimum-contract.md) | Offline evaluation only |
| **M1** | [Standalone CLI](docs/quickstart.md), reference adapter, policy comparisons and in-toto statements | [Stage A](examples/taskalisk-standalone-demo/README.md) retained two Taskalisk PRs. The [CodeRabbit feasibility study](experiments/coderabbit/FEASIBILITY_REPORT.md) replayed 240 receipts. | Independent adoption, prospective outcomes and a real policy decision informed by comparison | Offline evaluation and read-only shadow work |
| **M2a / M2b** | [Shadow adapter](docs/integration/taskalisk-shadow.md), [GitHub profile](docs/profiles/github-merge-v1.md) and rollback controls | Stage B checks subject and policy identity. [Stage C](https://github.com/taskalisk/taskalisk/pull/676) binds the target and base in opt-in shadow comparisons. | Confirm the proposed 30-day window, measure errors and cost, adjudicate discrepancies and review promotion separately | Read-only shadow work |
| **M3** | Evaluate, verify and reconcile exact release bytes | The [native release rehearsal](experiments/cross-arch/README.md) verified compiled artifacts on Linux x86_64 and macOS arm64 without publishing. | Separate authorization for a real release and evidence of the exact bytes consumers receive | Offline rehearsal only |

_Table 1. Four-state status separation across M0–M3. Only offline evaluation and read-only shadow pilot are currently authorized; no production enforcement and no live publication are authorized._

Nothing moves from **Outstanding evidence** to **Authorized deployment** without retained real-world artifacts and an explicit owner decision.

## Delivery and next decisions

[Milestone #32](https://github.com/flyingrobots/axio/issues/32) delivered its 12 implementation tasks. [Milestone #33](https://github.com/flyingrobots/axio/issues/33) delivered its ten. Those closures record shipped work. The [roadmap tracker](https://github.com/flyingrobots/axio/issues/4) remains open for the evidence and human decisions in Table 1.

1. Review ADR 0001 against the three-way comparison. Axio now uses [Bunny's exact conversion policy](contracts/v1/README.md) under `bunny.binary64.finite/v1` for safe JSON integer tokens. Axio retains RFC 8785 receipt encoding.
2. Review [the proposed pilot design](https://github.com/flyingrobots/axio/issues/101) before collecting observations. Taskalisk is the selected repository. The retrospective study covered 12 merged pull requests, 23 candidate heads and 34 adjudicated findings. Prospective evidence must account for missing observations, false eligibility, incorrect refusals, replay, cost and actual adoption. Keep the existing authority unchanged.
3. Review the [frozen distribution comparison](experiments/distribution-shadow/README.md) for [#79](https://github.com/flyingrobots/axio/issues/79) and [#80](https://github.com/flyingrobots/axio/issues/80). [AX06](docs/rfc/portable-distribution/fitness.md) demonstrated substitution on fixtures. On the Linux candidate, Axio withheld eligibility because all seven obligations were unknown. The rehearsal preserved both simulated decisions. A matching authoritative distribution decision, full payload replay and [rollback evidence](https://github.com/taskalisk/taskalisk/issues/630) remain outstanding. The [project read scope](.taskalisk/scope.toml) lets Taskalisk follow the [comparison task](https://github.com/flyingrobots/axio/issues/102) across repositories. Keep promotion blocked.

[Native run 51970651512](https://github.com/flyingrobots/axio/actions/runs/51970651512) covers the tree merged in [#99](https://github.com/flyingrobots/axio/pull/99). The [offline filesystem profile](docs/profiles/filesystem-v1.md) also shipped. It evaluates a retained Keep ext4 packet and diagnoses falsifications. Its historical ext2 control reconstructs a recorded admission defect. This evidence grants no runtime permission.

## Operating rule

Start with one real merge decision. Earn each subsequent milestone through retained evidence. These are staged delivery gates, not a commitment to implement every future feature. No production enforcement is authorized. Proposed work items below are candidates for Taskalisk decomposition after the applicable milestone is authorized. [Issue 1](https://github.com/flyingrobots/axio/issues/1) covers only M0.1.

```mermaid
flowchart TD
    F[Foundation: publish accepted decisions] --> M0[M0: compare and ratify minimum contract]
    M0 --> Q{Evidence supports a useful Axio?}
    Q -->|No| N[Narrow, reuse or stop]
    Q -->|Yes| M1[M1: standalone real merge and counterfactual pilot]
    M1 --> M2A[M2a: Taskalisk shadow adapters]
    M1 --> M2B[M2b: provider hardening]
    M2A --> P[Promotion evidence package]
    M2B --> P
    P --> R{Separate owner ratification}
    R -->|No| S[Remain in shadow]
    R -->|Yes| E[Authorized enforcement profile]
    P --> M3[M3: separately authorized release acceptance]
```

_Figure 1. Staged milestone gates from foundation through shadow evaluation, separate promotion ratification, and release acceptance._

The diagram describes decision gates. Offline implementations can precede ratification. Both M2 tracks supply evidence for promotion. The M3 rehearsal grants no permission to publish.

## Foundation — Publish the decision

**Outcome:** Establish the authoritative, cross-linked design records without modifying production behavior.

| Candidate work | Verification evidence |
| --- | --- |
| Establish `flyingrobots/axio` under the existing repository workflow. | Repository identity, required licensing and workflow docs verified; existing repo state checked before creation. |
| Publish founding design and integration RFC. | `docs/rfc/founding/Ratified Ridition™.md` and `docs/rfc/axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md` reviewed and linked. |
| Publish Taskalisk accepting ADR. | `docs/adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md` published; Taskalisk-repo numbered ADR still pending; cross-references resolve; no production code or gate behavior changes. |
| Prepare the M0 experiment charter. | Owner-approved scope, fixture corpus, comparison criteria, engineering budget and expected evidence. |

_Table 2. Foundation work items and required verification evidence._

**Gate:** Accepted records are published and M0 budget/charter confirmed. Do not file the entire roadmap as a backlog.

## M0 — Establish the minimum contract

**Outcome:** Select and ratify the smallest independently implementable contract that supports a real merge decision.

### M0.1 — Design the common experiment

The [experiment charter](docs/m0/README.md) fixes the initial comparison inputs and the six-hour preparation budget.

Build a fixed representative fixture corpus before choosing the evaluator. Include success, CI failure, missing review, wrong head, wrong integration candidate, incomplete pagination/collection, contradictory or untrusted evidence, unsupported semantics, duplicate identity, malformed policy, stale or superseded observations, and exception/refusal cases. Separate evaluator fixtures from provider-only guarantees. Each case states its authoritative policy, expected obligation results and whether a valid receipt or evaluation error is expected.

Freeze a comparison rubric and budget with the owner. Compare correctness, deterministic canonical bytes, explainability, replay, counterfactuals, boundedness, independent portability, maintenance and integration effort. Measure candidate implementation footprint and dependencies. Do not preselect weights or numerical limits without ratification.

### M0.2 — Compare implementations

Evaluate three independent candidate implementations against identical blind semantic inputs from the frozen M0 corpus before choosing an evaluator backend.

| Candidate | Required demonstration |
| --- | --- |
| Native protection plus a small conventional script | Same fixtures, reproducible explanations and retained evidence; document enforcement/replay gaps. |
| Existing policy engine (e.g. OPA or CEL) | Same fixture obligations, deterministic execution constraints and receipt construction; assess reuse of standard attestations. |
| Constrained dedicated Rust evaluator | Same observable outcomes, bounded predicate semantics and portable receipts; measure incremental complexity. |

_Table 3. M0.2 candidate implementations and required comparative demonstrations._

Investigate in-toto and established provenance/attestation formats as reuse candidates. The existing-engine option may use a narrowly scoped wrapper. Do not compare an intentionally impoverished baseline against a feature-rich custom implementation. Record the working artifacts and known limitations, not just a preference. If a simpler option satisfies the requirements, use it. If the product hypothesis fails, narrow or stop per founding design §18.2.

### M0.3 — Ratify contract decisions

Record each minimum-contract choice individually with retained comparative evidence and explicit failure boundaries before freezing v1.

| Decision | Evidence required | Current status |
| --- | --- | --- |
| Evaluator backend | Comparative working implementations | Proposed in ADR 0001 (`axio-core`); awaiting owner sign-off |
| Schema authoring | Independent representation/validation experiment | Proposed in ADR 0001 (GraphQL SDL + JSON Schema 2020-12 + drift detection); awaiting owner sign-off |
| Wire representation | Independent implementation and validation | Proposed in ADR 0001 (UTF-8 JSON); awaiting owner sign-off |
| Canonical encoding | Cross-implementation golden byte/digest vectors | Proposed in ADR 0001 (RFC 8785 JCS + safe integers); awaiting owner sign-off |
| Subject/evidence/predicate semantics | Representative merge requirements; explicit invalid/unestablished outcomes | Proposed in ADR 0001 (`obligation-registry.json` + 4-valued states); awaiting owner sign-off |
| Trust and admission | Threat model, producer identity, authenticity and policy authority assumptions | Proposed in ADR 0001 (injected context + in-toto v1); awaiting owner sign-off |
| Resource limits | Representative and adversarial workloads | Proposed in ADR 0001 (`16 MiB`, `64`, `4096`, `32`); awaiting owner sign-off |
| CLI contracts | Machine-readable success, negative decision, failure, replay and compare behavior | Proposed in ADR 0001 (JSON Lines + `--human`, exit `0`–`4`); awaiting owner sign-off |
| Exception model | Scope, nonwaivable integrity, negative fixtures and applicable authority | Core semantics proposed in ADR 0001; disabled in live pilot; issuance remains open |
| Provider profile | Documented observations and enforcement limitations | Offline M2b adversarial conformance implemented; live enforcement unauthorized |
| Pilot repository | Owner confirmation and preservation of existing enforcement | `taskalisk/taskalisk` **selected** (settled decision); existing protections preserved |

_Table 4. Eleven M0.3 minimum-contract decisions, required evidence, and ratification status._

Record decisions individually. Canonical identity binds normative semantics as well as schemas. Include exact numerics, duplicate handling, string rules, ordering, domain separation, stable diagnostics and version refusal. Do not accidentally make an error a valid negative receipt or vice versa. Retain the distinction between original obligation outcomes and exception-adjusted eligibility.

### M0.4 — Publish the minimum contract

Deliver normative subject, evidence, policy, context, trust/exception and receipt definitions, fixture corpus and canonical encoding vectors. Demonstrate at least one independent encoding and validation path, with no mandatory ecosystem tooling. Scope predicates to actual merge requirements; no arbitrary general-purpose policy language. Optional Wesley experiments may proceed in parallel and cannot block core M0.

**Exit gate:** The owner ratifies the comparison result and minimum decisions needed for the vertical slice; independent implementers can interpret the contract and reproduce fixture expectations. Record unresolved issues and stop if the minimum contract or product hypothesis is not supported. No production claims.

## M1 — Standalone merge acceptance

**Outcome:** An unfamiliar adopter can evaluate, verify, explain and compare a real merge decision without companion products.

| Candidate work | Verification evidence |
| --- | --- |
| Implement the selected pure evaluator. | Same canonical inputs yield byte-identical receipts across supported implementations; core has no ambient effects. |
| Implement independent receipt verification. | Valid positive and negative receipts reproduce; mismatch and missing-input cases refuse complete verification. |
| Implement structured diagnostics and CLI. | Stable reasons, explicit evidence references and distinct decision/failure outcomes. |
| Implement single-bundle counterfactual policy evaluation. | Same evidence, explicitly labeled alternate policy, no mutation of authoritative receipt. |
| Retain bundles as ordinary files. | Offline replay with policy, evidence, subject, context and semantics; incomplete/redacted bundles do not claim full replay. |
| Build a minimal GitHub reference adapter. | Real exact-subject observations, provenance, scope, attempt, completeness and known limitations; no provider-specific core semantics. |
| Run clean-environment quick start. | New user completes evaluate/verify/explain/compare without Taskalisk, Wesley, Baker Street, KEEP or Parley. |
| Conduct a real-repository shadow pilot. | Existing protections unchanged; real bundles and outcomes retained and adjudicated. |

_Table 5. M1 standalone merge acceptance deliverables and verification evidence._

Taskalisk is the pilot repository. The standalone evaluator remains usable without a Taskalisk installation.

### First public demo — CI for your CI policy

Use one retained real merge evidence bundle. Show exact subject and authoritative policy, produce the canonical receipt, verify it offline, change one policy obligation, compare the alternate result and explain the difference. No rerun of CI or reviews. No claim that the alternate policy is active. Publish a reproducible fixture if confidentiality permits. This is the first product demonstration, not an enforcement launch.

**Exit gate:** Standalone CLI, reference integration and real shadow pilot demonstrate the founding design M1 criteria. Retain evidence of independent adoption and actual comparative value. No required check changes.

## M2a — Taskalisk shadow integration

**Outcome:** Taskalisk produces conforming bundles and consumes Axio outcomes without altering authoritative admission.

| Candidate work | Verification evidence |
| --- | --- |
| Inventory current gate/admit observation boundaries. | Real code paths and semantics recorded; no guessed paths or duplicated schema. |
| Implement evidence bundle adapter. | Independent Axio evaluates output without Taskalisk/Wesley; provenance and completeness preserved. |
| Implement optional shadow consumer. | Legacy admission remains authoritative under Axio refusal, outage, malformed receipt and disagreement. |
| Run shared-observation comparisons. | Both policies/inputs identified; comparable cases retained; differences independently adjudicated. |
| Update integration docs and skills. | RFC 0002 and gate/admit docs distinguish lifecycle from eligibility; recipes introduce no policy or hidden dependencies. |

_Table 6. M2a Taskalisk shadow integration deliverables and verification evidence._

**Exit gate:** Cross-product conformance and substitution are demonstrated; classified comparisons and retained evidence are available for M2b/promotion. No required production dependency.

## M2b — Provider conformance and production hardening

**Outcome:** Demonstrate the guarantees of one explicitly supported enforcement profile under changing provider state.

| Candidate work | Verification evidence |
| --- | --- |
| Define exact provider profile and enforcement assumptions. | Provider operations, current preconditions, supported events and unsupported guarantees documented. |
| Harden collection and event reconciliation. | Pagination, consistency, supersession, duplicates, reordered events and missed-event recovery adversarial tests. |
| Test current-use correctness. | Head/base/integration changes, withdrawn reviews, reopened threads and policy/trust changes invalidate relevant eligibility; provider races and unsupported atomicity disclosed. |
| Isolate privileges and trusted policy. | Candidate cannot choose policy/evaluator/status publisher; no recursive required check or accidentally favorable failure status. |
| Harden receipt trust and exception handling. | Authentication, replay, historical/current trust and nonwaivable obligations tested; refuse unsupported exceptions. |
| Demonstrate explicit enforced-mode refusal and recovery. | Unavailable, invalid, stale, negative, unsupported or mismatched eligibility fails closed; no silent fallback; authorized rollback procedure tested. |
| Measure real pilot outcomes. | False positives, incorrect refusals, unavailable/indeterminate observations, replay, adoption, diagnostic usefulness and operational cost recorded. |
| Produce a policy impact comparison. | At least one meaningful real acceptance-policy decision informed by retained evidence. |

_Table 7. M2b provider conformance and production-hardening deliverables._

The proposed pilot observation period is thirty days, subject to owner confirmation. It is not a deadline or proof of correctness. Any observed false-positive eligibility blocks promotion until investigated, remediated and affected guarantees demonstrated again. Classify material disagreements, retain unfavorable results and measure comparison with the simpler baseline.

### Promotion gate — separate owner decision

Promotion is **not** authorized by this roadmap. Submit a separate ADR with the exact enforcement profile and policy authority, supported guarantees and known limitations, adversarial conformance evidence, resolved material discrepancies, evidence of no unresolved false-positive eligibility and successful re-demonstration after any remediation, concrete comparative value, provider enforcement, authorization boundary, fail-closed tests, operational recovery and rollback. If a required atomic guarantee cannot be established, refuse the profile or explicitly ratify a narrower one. If evidence does not support promotion, remain in shadow or narrow the product.

## M3 — Verifiable release acceptance (offline rehearsal delivered)

**Outcome:** A real release carries a reproducible acceptance receipt for the exact accepted artifact bytes, with separately observed publication outcome.

Scope: identified release and artifact subjects, standard provenance and attestation reuse, exact-byte publication acceptance, portable receipts, independent downstream verification, actual publication reconciliation. Avoid receipt/manifest digest cycles; distinguish eligibility, authorization and observed outcome.

**Exit gate:** An identified real artifact set is independently verifiable and tied to the bytes consumers actually receive, under the stated policy and trust assumptions. This does not establish universal correctness or current availability on every distribution target.

## Parallel Taskalisk work — PR #449

[PR #449](https://github.com/taskalisk/taskalisk/pull/449) merged the delivery decision as [ADR 0019](https://github.com/taskalisk/taskalisk/blob/276a357175c4e1666a6aa3a032510c7564745954/docs/decisions/0019-release-availability.md). Taskalisk owns dispatch, per-edge satisfaction and verified delivery. This work remains independent of Axio promotion.

A future optional Axio delivery profile may evaluate exact-target availability evidence, provided that the profile is independently useful, has ratified semantics and demonstrated provider guarantees. Release acceptance alone cannot satisfy a delivery edge. Require observed publication, applicable provenance/inclusion, target identity, freshness, withdrawal/revocation semantics and scope. Current dispatch remains Taskalisk's responsibility. Do not schedule this adapter until separate evidence warrants it; M3 does not automatically authorize it. Axio counterfactual policy evaluation and Taskalisk hypothetical frontier analysis may compose only as labeled non-authoritative simulations.

## Backlog discipline

Taskalisk issue decomposition follows five rules so speculative work never outruns retained milestone evidence.

- Decompose only the next authorized milestone into bounded tasks with one verifiable outcome each.
- Encode actual precedence, not arbitrary delivery waves or speculative work.
- Retain artifacts and verification evidence before closing tasks; use existing draft-PR and review gates.
- Record rejected alternatives and negative results; do not promote architecture claims to implementation facts.
- Reassess the kill criteria at M0, M1 and before enforcement.

Review the outstanding evidence in Table 1 before opening another delivery gate. This agent-updated roadmap is ready for human review.

**Nothing advances without evidence. That includes Axio itself.**
