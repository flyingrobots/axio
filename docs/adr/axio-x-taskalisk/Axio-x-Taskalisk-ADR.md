# ADR: Consume Axio Eligibility Through Replaceable Adapters

| Field | Value |
| --- | --- |
| Status | Accepted — architecture and staged adoption only |
| Date | 2026-12-11 |
| ADR number | Assign next available number at publication |
| Governing design | [Axio founding design, revision 0.2](<../../rfc/founding/Ratified Ridition™.md>) |
| Associated RFC | [Axio × Taskalisk RFC II](../../rfc/axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md) |
| Delivery sequence | [ROADMAP](../../../ROADMAP.md) |

## Context

Taskalisk combines orchestration with an existing standalone admission mechanism. Axio proposes an independently useful acceptance evaluator, portable canonical receipts and counterfactual policy evaluation. Continuing to grow a reusable verification engine inside Taskalisk would conflate orchestration with eligibility. Conversely, requiring Axio for planning or dispatch would defeat the independent utility of both products.

Axio's accepted founding design establishes the twelve principles, HEXAGON I–VI and its milestone boundaries. This ADR adopts RFC II as their application to Taskalisk; it does not establish competing doctrine. Its acceptance is not evidence of implemented behavior, and does not settle any open M0 decision.

## Decision

**Accept the contract-first, standalone-first, shadow-first architecture.** Taskalisk integrates with Axio through replaceable adapters over independently implementable, versioned contracts. Existing standalone behavior remains supported. Axio earns production authority only through a separately accepted promotion decision; it never grants execution authority.

### D1. Product boundaries

Taskalisk owns the DAG, planning, frontier, dispatch, coordination, authorized execution and lifecycle reporting. Axio owns the representation and semantics of evidence-based acceptance and the evaluation of eligibility. Adopting repositories own their authoritative policies. Evidence producers report observations or attestations; authorized actors and provider enforcement independently control consequential operations.

An eligible receipt does not grant permission to merge, publish, or dispatch. Where admission reports `authorizes_merge`, it remains false.

### D2. Contract ownership and compatibility

Axio owns the authoritative public contracts and all normative semantics needed to interpret them. Taskalisk consumes the ratified contract identity and supported versions; it MUST NOT fork semantics, accept unsupported versions silently, or allow a candidate to select or weaken its governing policy.

GraphQL SDL is a preferred schema-authoring candidate, human-readable JSON a preferred initial interchange candidate. Both remain subject to M0 evidence and explicit ratification, as do canonical encoding and evaluator selection. Pin the complete normative contract identity, not merely an SDL digest. Generated artifacts are derived, traceable and drift-checked.

### D3. HEXAGON and dependency direction

The six HEXAGON laws are inherited from the founding design, not redefined here. Axio's core MUST NOT import Taskalisk. Taskalisk's `issue-dag-core` MUST NOT import Axio or embed its evaluation semantics. Integration-specific code belongs in adapters. Standalone Taskalisk plan, gate, admission and ordinary execution remain usable without Axio or Wesley.

Wesley is optional build-time tooling. Independently authored conforming documents, codecs and participants receive equivalent treatment. No mandatory Baker Street, KEEP, Parley or companion framework is introduced by this decision.

### D4. Evidence production

Taskalisk MAY expose gate/admission observations through a thin contract adapter. Preserve existing human-readable and Parley outputs. Preserve exact subject, provenance, attempt, scope, completeness, collection context and producer semantics. Missing or incomplete observations cannot become favorable evidence. Do not treat the legacy gate conclusion alone as sufficient raw evidence.

Early fixture extraction is permitted for M0/M1; production-facing adapters follow demonstrated standalone Axio M1. An independent Axio installation must evaluate the emitted bundle without Taskalisk or Wesley.

### D5. Receipt consumption

Verify the applicable normative contract and evaluation semantics, exact subject, effective authoritative policy, evidence identity, trust/context, obligation outcomes, and any exceptions according to the ratified profile. Canonical receipt conformance requires byte-identical results for identical canonical inputs under identical semantics. A reproduced negative receipt is successfully verified, not eligible. Distinguish valid negative decisions from failures to evaluate or verify.

A receipt, signature or digest does not automatically establish trustworthy observations or current eligibility. Keep replay, present trust and current execution checks distinct. Preserve original obligation outcomes when authorized exceptions affect eligibility; do not waive integrity requirements.

### D6. Operational modes

| Mode | Authoritative eligibility mechanism | Axio failure or absence |
| --- | --- | --- |
| Standalone | Existing Taskalisk admission | Existing behavior continues |
| Shadow | Existing Taskalisk admission | Record failure or unavailability; do not change authoritative decision |
| Enforced (not authorized here) | Verified Axio eligibility plus current preconditions | Refuse acceptance |

Modes are selected by authorized configuration. No enforced-to-legacy silent fallback. Transitions or rollback of an authoritative mechanism require an explicitly authorized operational decision preserving applicable protections. Axio is not required for ordinary planning or dispatch.

### D7. Shadow-first comparison

Complete Axio's standalone M1 before adopting the production-facing Taskalisk adapters in M2. Compare against existing admission using the same captured observations and corresponding policy wherever possible. Classify incomparable observations and policy differences; investigate actual disagreements against the evidence rather than presuming the baseline correct. Retain both outcomes and unavailable evaluations. No shadow result can override existing admission.

### D8. Freshness and provider guarantees

Inherit founding design §§10 and 17.3. Exact head identity alone is insufficient to establish present eligibility. Require a demonstrated freshness, supersession, completeness, invalidation, trusted publication and execution-time model appropriate to the supported enforcement profile. Preserve native provider protections and independently enforce current execution preconditions. Do not claim atomic guarantees unavailable from the provider. An enforcement profile requiring such guarantees is unsupported until they can be demonstrated.

### D9. Verified delivery is a Taskalisk capability

[Taskalisk PR #449](https://github.com/flyingrobots/taskalisk/pull/449) proposes RFC 0019 and ADR 0018 on verified cross-repository delivery. Those documents retain their own ratification, issue-dag format and migration process. This ADR does not decide their outstanding questions.

Release nodes, per-consumer edge requirements, graph and frontier semantics, release scheduling, coordination dependencies, dispatch and local holds remain Taskalisk responsibilities. Taskalisk MAY implement a pure, standalone delivery predicate now under its separately ratified design. Separate its captured-observation/policy evaluation from graph and dispatch decisions. Do not require Axio or wait for its release profile. Do not embed a second general-purpose Axio evaluator.

A future Axio delivery-verification adapter is optional and requires separately ratified contracts, provider semantics and conformance. Release eligibility, observed publication, target availability, edge satisfaction and dispatch authorization are distinct. A receipt for one cannot silently establish another. Taskalisk continues to decide the frontier and enforce current dispatch preconditions. Counterfactual planning belongs to Taskalisk; counterfactual policy evaluation belongs to Axio. Hypothetical results cannot authorize execution.

### D10. Promotion is a separate decision

M0 establishes the minimum contract through the bounded comparative experiment. M1 demonstrates standalone utility, canonical replay and counterfactual evaluation on a real repository. M2 introduces the Taskalisk shadow adapters and hardens provider conformance. No stage automatically promotes Axio to production authority.

Any observed false-positive eligibility blocks promotion until investigated, remediated and affected guarantees demonstrated again. Require independently adjudicated discrepancies, representative adversarial fixtures, verified provider and trust assumptions, demonstrated fail-closed behavior, operational recovery and explicit owner authorization in a separate ADR. Preserve the founding design's kill criteria.

## Authorization and limitations

This ADR accepts the architecture and authorizes M0 within normal repository workflows. Later milestones are sequenced, not blanket permission to bypass their gates. The designated owner must confirm the experimental budget, pilot deployment and applicable authoritative choices; no change to production admission, GitHub required checks, or existing protections is authorized here.

Permitted within their respective milestone gates: contract and fixture design, independent implementation comparison, standalone Axio CLI, reference GitHub shadow pilot, Taskalisk observation and shadow consumption adapters, fitness tests, documentation and evidence retention. The Rust backend, schema, encoding, predicates, trust model, CLI, limits and exceptions remain open under founding design §20.

Not authorized: mandatory Axio dependencies, a second policy engine inside Taskalisk, migration of PR #449 to Axio, release-acceptance or general delivery-profile implementation within M0–M2, speculative Egress work, provider protection weakening, or automatic promotion. M3 release acceptance has its own scope and does not implicitly authorize a general delivery profile.

## Alternatives

| Alternative | Disposition |
| --- | --- |
| Continue expanding Taskalisk as the reusable policy engine | Rejected as the long-term product architecture; existing standalone admission and local task-specific predicates remain legitimate. |
| Embed Axio into the DAG core | Rejected; violates independent utility and dependency direction. |
| Require Wesley or other companions | Rejected; violates standalone and substitution requirements. |
| Immediately enforce Axio or block Taskalisk delivery on it | Rejected; unearned provider and contract guarantees, unnecessary coupling. |
| Replaceable adapters, independent products, shadow-first adoption | Accepted. |

## Verification and consequences

Demonstrate independent execution, dependency direction, independently authored evidence and codecs, cross-implementation canonical receipt bytes, successful replay of negative receipts, unsupported-version refusals, exact subject and policy binding, shadow isolation, shared-observation comparisons, provider conformance and enforced-mode refusal before promotion. Apply RFC II §10 and the founding design §§4.2, 17–18. Document unsupported behavior rather than implying support.

The projects may temporarily duplicate evaluations for shadow comparison; that is an experiment, not an objective of permanent semantic duplication. Taskalisk's domain-specific delivery predicates and scheduling decisions remain valid independent responsibilities. Publish the authoritative integration seam in Axio and cross-link this ADR from Taskalisk.

**Accepted. Proceed with M0. No evidence, not done.**

Publication note: this acceptance record is prepared for the owner's requested ratification package. Repository publication, numbering, review and merge are separate actions; no repository has been modified by preparing this document.
