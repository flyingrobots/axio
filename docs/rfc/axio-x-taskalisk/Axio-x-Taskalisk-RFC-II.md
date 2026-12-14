# RFC II: Axio × Taskalisk — Integration Behind HEXAGON

| Field | Value |
| --- | --- |
| Status | Accepted — architecture and staged adoption only |
| Date | 2026-12-11 |
| Supersedes | Axio × Taskalisk behind HEXAGON (initial proposal and first Editor's Edition) |
| Governing design | [Axio revision 0.2 — Ratified Ridition™](<../founding/Ratified Ridition™.md>) |
| Consumer decision | [Taskalisk accepting ADR](../../adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md) |
| Delivery sequence | [ROADMAP](../../../ROADMAP.md) |

## 1. Purpose

Make machine verification a first-class product through Axio while preserving Taskalisk as an independently useful orchestration system. Axio evaluates acceptance eligibility; Taskalisk plans, dispatches, coordinates, executes authorized work, and reports its lifecycle. Neither product requires the other's implementation to fulfill its core purpose.

This RFC applies the founding design's twelve principles and six HEXAGON laws (§§3–4) without replacing, renumbering, or reinterpreting them. Where a conflict exists, the founding design governs. The integration is a concrete application of that design, not a second constitution.

Acceptance of this RFC does not select Axio's implementation backend, freeze its public contract, or authorize changing Taskalisk's production admission path.

## 2. Responsibilities and dependency direction

```mermaid
flowchart LR
    P[Admissible evidence producers] --> A[Evidence adapters]
    T[Taskalisk gate observations] --> A
    A --> I[Subject, evidence, policy, context]
    G[Repository policy authority] --> I
    I --> E[Axio pure evaluation core]
    E --> R[AcceptanceReceipt or evaluation error]
    R --> C[Consumer adapter]
    C --> O[Taskalisk or another orchestrator]
    C --> H[Provider check or human operator]
    U[Independent execution authority] --> X[Execution boundary]
    O --> X
    X --> Y[Observed execution outcome]
```

The diagram illustrates the integration boundaries, not a mandate to introduce a service or separate component for every box. Provider check publication for authoritative enforcement requires separate promotion.

| Responsibility | Owner |
| --- | --- |
| Work graph, frontier, preflight, dispatch, execution and lifecycle | Taskalisk |
| Review, CI, investigation and other observations | Admissible evidence producers |
| Collection, authentication, admission and normalization | Adapters, under the applicable trust model |
| Contract structure, predicate semantics, canonical receipts and evaluation | Axio |
| Authoritative repository policy and permitted exceptions | Adopter's authorized policy authority |
| Eligibility consumption and independent execution authority checks | Consumer and authority holder |
| Current acceptance preconditions and conditional execution | Provider and execution boundary |

Axio's pure core MUST NOT import Taskalisk or encode Taskalisk-specific policies. Taskalisk MUST NOT embed Axio policy semantics or import Axio into `issue-dag-core`. Integration-specific dependencies belong at adapters. Taskalisk's existing standalone admission remains supported; it is not a second implementation of the Axio protocol.

Eligibility is not authority (§§3, 6). An acceptance receipt is not an authorization grant. Taskalisk MUST NOT infer permission to merge from positive eligibility. Where `authorizes_merge` is reported by admission, it remains false. Actual execution requires independent authorization and enforcement of current preconditions.

## 3. Ownership of contracts and documentation

Axio owns the authoritative subject, evidence, policy, context, trust, exception and receipt contracts, including normative semantics. Adopters own the policies governing their repositories. Taskalisk may reference and transport a policy selected under an authorized configuration; it MUST NOT allow a candidate to select or weaken the rules governing its own acceptance (§6.3).

| Repository | Document | Responsibility |
| --- | --- | --- |
| Axio | [`docs/rfc/founding/Ratified Ridition™.md`](<../founding/Ratified Ridition™.md>) | Founding principles, semantics and HEXAGON doctrine |
| Axio | [`docs/rfc/axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md`](Axio-x-Taskalisk-RFC-II.md) | Authoritative integration seam; this RFC, kept current with ratified contracts |
| Axio | [`docs/adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md`](../../adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md) | Staging copy of the consumer decision until Taskalisk publishes a numbered ADR |
| Taskalisk | `docs/adr/<next-free-number>-consume-axio-eligibility.md` | Consumer obligations, adoption limits and local architectural decision (pending publication) |
| Axio | Versioned public contract documents and fixtures | Independent implementation, validation, semantics and conformance |

Cross-link documents in both repositories. Do not create a competing Taskalisk-owned contract tree. Generated copies must be traceable to the ratified contract identity and checked for drift.

## 4. Public contract and Wesley integration

### 4.1 Separate the contract decisions

The founding design (§§5, 8, 20) leaves implementation and representation choices open until the M0 comparison. This RFC records the following candidates rather than overriding that decision:

| Layer | Position |
| --- | --- |
| Schema authoring | GraphQL SDL is preferred; compare with alternatives and ratify explicitly in M0. |
| Normative interpretation | Axio-owned specifications for scalar, predicate, trust, exception and validation semantics. |
| Wire representation | Human-readable JSON is the preferred initial candidate; ratify through independent implementation evidence. |
| Canonical encoding | Select and specify through cross-implementation byte conformance; assess established options such as RFC 8785 and deterministic CBOR. |
| Code generation | Wesley is optional build-time tooling; hand-authored and independently generated documents are first-class. |

GraphQL SDL, if ratified, defines structural types; it does not mandate a GraphQL server, query API, or transport. A derived JSON Schema may be useful, or JSON Schema may win as the primary authoring representation if the spike supports it. A digest of the SDL alone does not identify the full contract. Pin a contract identity covering all normative components necessary to interpret and verify documents, including the applicable evaluation semantics.

Define supported versions, explicit refusal of unsupported semantics, canonical numeric/string/ordering rules, duplicate handling, stable diagnostics, digest algorithms and domain separation. Preserve exact identifiers and values. Validate independent codecs against shared golden vectors.

### 4.2 Optional Wesley track

If SDL is selected, an optional track may lower Axio SDL through Wesley IR and provide `wesley-axio` and `wesley-taskalisk` emitters or equivalent tooling. The precise packaging and emitter interfaces remain implementation decisions. Demonstrate IR/fixture interoperability against an independently implemented path, not solely generated-code self-validation.

Wesley MUST NOT become an adoption or runtime requirement. The Axio quick start MUST work without Wesley, Taskalisk, Baker Street, KEEP or Parley. Taskalisk standalone planning, dispatch, gate and admission MUST remain usable without Wesley or Axio. Wesley tooling may fail or be postponed without blocking the core milestones.

## 5. Evaluation and receipt obligations

Inherit founding design §§6–8 and 11. In particular:

- Evaluation takes explicitly supplied subject, policy, evidence and context; external effects stay outside the pure core.
- Subject identity includes repository, PR, exact head, target ref, relevant base and integration candidate where applicable.
- Receipts bind contract/evaluation semantics, subject, authoritative policy, evidence identity, observation/trust context, obligation results and applicable exceptions.
- Identical canonical inputs under identical semantics MUST yield byte-identical canonical receipts across supported implementations; binary-specific provenance stays separate where necessary.
- Valid negative decisions are distinct from evaluation or operational failures; distinguish failed, unestablished and legitimately inapplicable obligations. Missing or untrusted mandatory evidence cannot establish eligibility. Do not prescribe the exact result algebra before M0 ratification.
- Authorized exceptions preserve original obligation outcomes and separately establish effective eligibility. No exception waives nonwaivable integrity requirements or independently authorizes provider bypass.
- Structural validation, integrity checks, reproducible evaluation, trusted attestation and current eligibility are distinct claims. Complete replay requires the referenced inputs. Reproducing a negative receipt is successful verification.

A consumer MUST NOT accept an untrusted claim merely because it is syntactically valid or accompanied by a digest. The applicable trust and enforcement profile determines required authentication, replay or attestation verification, scope, freshness and execution-time checks. No arbitrary receipt submitted by a candidate may be promoted to an authoritative gate result.

## 6. Taskalisk adapters

### 6.1 Producer: observation assembly

After Axio M1 is demonstrated, inspect Taskalisk's existing observation assembly (the original proposal identifies `crates/taskalisk/src/gate.rs` and `admit.rs`) and expose a thin bundle writer. Confirm actual code and contracts before modifying them. Early M0/M1 fixture extraction or throwaway pilot tooling is permitted without changing Taskalisk production behavior.

Possible interface: `taskalisk gate … --emit-axio-bundle DIR`, or a small dedicated helper. The exact CLI is not ratified here.

Preserve existing human and Parley output. Report observations, original producer semantics, subject, scope, attempt identity, provenance, completeness, observation context and supersession where applicable. Do not map missing observations to favorable results. Do not collapse raw evidence into the existing gate conclusion alone. Record the limits of consistency across provider calls.

Axio MUST evaluate the emitted documents without Taskalisk or Wesley installed. The writer is a contract adapter, not a policy evaluator.

### 6.2 Consumer: eligibility receipt

Initially consume Axio results only as optional shadow observations. Preserve legacy admission's output, decision and operational authority. Axio failures must be observable without turning a shadow result into a production gate or changing the authoritative outcome.

Following separately ratified promotion, the configured enforced profile may use verified Axio eligibility instead of duplicated predicates. Bind the decision to the requested exact subject, effective authoritative policy, trust context and other profile requirements. Keep independent execution preconditions in place; do not move Axio into planning or ordinary work dispatch.

### 6.3 Operating modes

| Mode | Eligibility decision | Axio unavailable, invalid or unsupported |
| --- | --- | --- |
| Standalone | Existing Taskalisk admission | Continue according to existing admission |
| Shadow | Existing Taskalisk admission | Record comparison failure or unavailability; no effect on authoritative outcome |
| Enforced (not yet authorized) | Verified Axio eligibility plus current execution preconditions | Refuse acceptance |

Mode selection MUST come from authorized configuration, not candidate input. An enforced profile MUST NOT silently downgrade. Rollback or transition between authoritative mechanisms requires an explicit authorized operational decision that preserves applicable protections.

Taskalisk completion reporting remains independent of eligibility. A receipt can support a completion claim but is not proof of every lifecycle obligation. Update RFC 0002 and gate/admit documentation accordingly. Skills remain thin recipes and do not define policy or implicitly enable enforcement.

### 6.4 Verified delivery and cross-repository dependencies (Taskalisk PR #449)

[Taskalisk PR #449](https://github.com/flyingrobots/taskalisk/pull/449) proposes RFC 0019 and ADR 0018: release nodes, immutable delivery bindings, per-edge delivery requirements, pure evidence-based satisfaction, and dispatch-time revalidation. At the review snapshot its ADR is still proposed, with outstanding owner decisions. This RFC neither ratifies nor supersedes it.

Taskalisk and issue-dag own release-node and edge semantics, graph structure, the identity of the required producer and delivery target, migration, local holds, frontier computation, scheduling and dispatch. Taskalisk owns the decision to treat a verified delivery as satisfying an edge, including any independently authorized coordination-only dependency. Axio does not acquire knowledge of the DAG or task lifecycle.

Taskalisk MAY implement the pure delivery-satisfaction predicate required by ADR 0018 independently today, following its own ratification and rollout. Keep factual delivery evaluation separable from the graph/dispatch decision, with explicit captured observations and externally authorized policy. Do not introduce a mandatory Axio dependency or require an Axio-shaped API before Axio's contracts exist. Do not turn this local predicate into a second general-purpose acceptance engine. A future optional adapter may supply evidence of delivery eligibility from Axio when a separately ratified profile demonstrably supports the required semantics; Taskalisk still determines which edges are satisfied and revalidates current dispatch preconditions.

Release acceptance (whether identified bytes qualify for publication) and verified delivery (whether the required bytes or deployment are actually available at an identified target) are different claims. A release-acceptance receipt, tag, closed issue or successful publication to another target is not sufficient evidence of delivery to a particular consumer. A delivery profile would need observed publication/availability and applicable identity, provenance, inclusion, revocation, freshness and trust evidence. Historical inclusion is not semantic inclusion. Replay is not present dispatch authorization. These claims MUST NOT be inferred from a receipt for a different subject or profile.

A dispatch adapter must account for evidence expiring between capture and use. A fixed capture-to-dispatch bound alone is insufficient unless the remaining validity of every required item covers that bound. Check effective expiry at the point of use, refuse or recapture when needed, and disclose provider races that cannot be eliminated. The pure replay predicate remains clock-free; the dispatcher supplies explicit time/context and independently enforces applicable execution preconditions. This is architectural guidance, not a ruling on PR #449's open migration or dispatch questions.

Taskalisk's hypothetical-release frontier and release leverage reports remain Taskalisk concerns. Axio's counterfactual policy evaluation remains an Axio concern. Hypothetical results MUST remain labeled and non-authoritative; a composed simulation cannot authorize dispatch or publication.

Neither M0, M1, M2 nor the mere existence of M3 authorizes implementation of a general delivery-verification profile. Preserve Taskalisk's independent ADR 0018 work; revisit a delivery adapter after the required Axio capabilities and provider guarantees are demonstrated and separately ratified. No migration, format allocation, or release profile is authorized by this RFC.

## 7. Shadow comparison and evidence retention

The Axio M1 standalone pilot demonstrates Axio on a real repository with its own reference adapter. `flyingrobots/taskalisk` is the recommended initial pilot repository, subject to owner selection and preservation of existing enforcement. Taskalisk may supply example inputs during M0/M1, but Axio's M1 exit does not depend on a production Taskalisk adapter.

In M2, compare legacy admission and Axio over the same captured observations wherever possible, with explicit policy correspondence. A matching head is not sufficient to establish input equivalence. Capture observation identities, collection context, effective policies and trust inputs, and the two outcomes. If observations or policies are not comparable, classify them accordingly rather than inventing agreement.

Treat legacy admission as a baseline, not an oracle. Independently adjudicate differences against the applicable rules and evidence. Classify Axio defects, Taskalisk defects, collection/translation defects, policy interpretation differences and non-comparable cases. Retain unsuccessful and negative results, unavailable evaluations and operational errors, not only successful comparisons.

Retain replay inputs as ordinary files or CI artifacts; optional storage adapters may supplement them. Protect confidential evidence. A redacted bundle missing required inputs MUST NOT be advertised as fully replayable. Observe founding design §§8.4 and 18 for retention and pilot criteria.

## 8. Freshness and enforcement

Apply founding design §§10.2–10.6, 11 and 17.3. The adapter MUST account for subject changes, superseded attempts, incomplete collection, mutable review/conversation state, changes to policy and trust, delayed or duplicate events and reconciliation. Older observations MUST NOT erase newer invalidations.

An unchanged head does not imply current eligibility. Receipt verification is not a freshness guarantee. Re-observation reduces race exposure but cannot by itself guarantee atomicity. Preserve native provider protections; use conditional execution against the expected candidate when available. Reject a deployment profile requiring an atomic guarantee the provider cannot establish. Never claim a stronger guarantee than the supported provider and evidence permit.

Separate privileged observation/status publication from candidate-controlled code. Pin the evaluator and trusted configuration, use least privilege, refuse recursive acceptance dependencies, and ensure non-positive Axio decisions cannot accidentally produce a satisfying provider status. These are requirements to demonstrate before promotion, not claims that GitHub already provides every necessary primitive.

## 9. Milestones and acceptance gates

The founding design §16 controls milestone names and scope; the [roadmap](../../../ROADMAP.md) provides the actionable sequence.

| Stage | Required result |
| --- | --- |
| Foundation | Publish accepted design and cross-links; no production changes. |
| M0 | Bounded three-way prior-art spike, owner-ratified minimum contract decisions, independent conformance vectors and documented provider assumptions. |
| M1 | Standalone installable CLI, local evaluate/verify/explain, single-bundle counterfactual comparison, reference GitHub adapter, independent quick start and real shadow pilot. |
| M2a | Thin Taskalisk producer and non-authoritative consumer adapters, comparable shadow evidence and updated integration docs. |
| M2b | Provider hardening, adversarial fixtures, demonstrated supported profile guarantees, measured pilot value and promotion decision package. |
| M3 | Release acceptance only after its own milestone authorization; out of current integration scope. |

M0 uses the founding design §5.1 comparison and §18.2 reconsideration criteria. Dedicated Rust is a working hypothesis. Investigate existing evidence and attestation formats, reuse where suitable, and select the simplest passing implementation. If the hypothesis fails, narrow, compose or stop. Do not freeze SDL, a custom evaluator or an arbitrary policy language before that experiment.

The M1 exit is independent utility: an engineer can evaluate, verify, explain and compare a real merge decision without companion products. The first public demo SHOULD showcase one retained evidence bundle, its canonical authoritative receipt, offline verification and a labeled alternative-policy evaluation. No authoritative production enforcement is implied.

The original proposed observation period is thirty days, subject to owner confirmation and representative coverage. A calendar duration alone is not a promotion criterion. Any observed false-positive eligibility blocks promotion until investigated, remediated and the affected guarantees demonstrated again. Require zero unresolved false-positive cases and a new adequate demonstration after remediation. Classify all material discrepancies. Measure replay, diagnostic usefulness, independent adoption, maintenance overhead and concrete advantage over the simpler baseline. Demonstrate at least one meaningful counterfactual informing a real policy decision.

Production promotion requires a separate accepted ADR identifying the exact enforcement profile, demonstrated guarantees, current-precondition checks, trusted publication, fail-closed behavior, operational recovery, rollback and owner authorization. M2 completion does not automatically promote Axio.

## 10. Fitness tests

Inherit all applicable founding design §§4.2 and 17 tests. Integration adds the following acceptance evidence; fixture names are illustrative, not prescribed implementation names.

| Test | Required result |
| --- | --- |
| Independent Axio evaluation | No Taskalisk, Baker Street, Wesley, KEEP or Parley required. |
| Independent Taskalisk execution | Existing standalone plan/dispatch/gate/admit work without Axio or Wesley. |
| Dependency direction | No prohibited core imports or reverse product dependencies. |
| Independent codec/producer | Same normative canonical bytes; valid independently produced evidence evaluates. |
| Independent consumer | A non-Taskalisk tool verifies a conforming receipt. |
| Valid negative receipt | Verification succeeds without implying eligibility. |
| Unsupported contract | Explicit evaluation or verification failure; never positive eligibility. |
| Shadow isolation | Axio errors or disagreements cannot alter authoritative admission. |
| Shared observation comparison | Comparable inputs are recorded; incomparable samples are classified. |
| Subject/policy/trust mismatch | Receipt reuse is refused under the applicable profile. |
| Stale or superseded evidence | Current acceptance cannot rely on invalidated observations. |
| Authorized exception | Original unsatisfied outcome retained; effective eligibility computed separately. |
| Enforced mode outage (pre-promotion test) | Refusal; no silent fallback. |
| Counterfactual | Same retained evidence; separate labeled result; no policy or receipt mutation. |

## 11. Non-goals

No mandatory companion products; no Axio imports in the DAG core; no requirement to migrate Taskalisk verified delivery to Axio; no replacement for Baker Street, native protections or an authority holder; no general-purpose policy language; no speculative Egress backlog, release acceptance implementation, storage product, hook management or package management. No actual changes to provider enforcement or production admission under this decision.

## 12. Ruling

Accepted as a contract-first, standalone-first, shadow-first integration of Axio and Taskalisk. The founding design is authoritative; open decisions remain open until evidence warrants ratification. Proceed with M0. Later implementation proceeds only through its milestone gates and normal project review; promotion remains a separate decision.

**Integration is earned through contracts. Acceptance is earned through evidence. Authority is never implied.**
