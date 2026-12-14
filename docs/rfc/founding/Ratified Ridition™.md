# Axio

Axio proposes a reproducible answer to a merge question. Given the exact change, the rules that govern it, and the observations those rules admit as evidence, Axio records whether the change qualifies and why.

| Design record | Value |
|---|---|
| Document | Founding design |
| Revision | 0.2 — HEXAGON Edition (Ratified Ridition™) |
| Date | 2026-12-10 |
| Status | Accepted — founding design; implementation decisions remain open |
| Ratification date | 2026-12-11 |
| Repository | `flyingrobots/axio` |
| Supersedes | Revision 0.1 |
| Architecture | Hexagonal; pure evaluation core |
| First deliverable | Standalone merge acceptance and counterfactual policy evaluation |

_Table 0.1. Revision 0.2 establishes standalone merge acceptance as the first deliverable._

Revision 0.2 establishes the founding scope, semantics, architectural constraints, and milestone boundaries. Ratification authorizes M0 contract discovery and the bounded evaluator comparison. It does not select an evaluator, freeze a schema or wire format, establish provider guarantees, or authorize production enforcement. The decisions in §20 remain open until supported by evidence and separately recorded. The companion [integration RFC](../axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md) applies this design to Taskalisk; the [roadmap](../../../ROADMAP.md) sequences the work. This founding design governs in case of conflict.

**Ratification record:** This edition changes the status of revision 0.2, clarifies the scope of acceptance, and records the schema-authoring candidate in §8 and §20. The original founding principles, HEXAGON laws, acceptance semantics, conformance requirements, and kill criteria remain intact. No implementation claim is established by this record.

## Contents

Follow the decision from the merge problem through the proposed contract, pilot, and ratification criteria.

- [Design map](#design-map)
- [1. Executive summary](#1-executive-summary)
- [2. The problem](#2-the-problem)
- [3. Founding principles](#3-founding-principles)
- [4. HEXAGON](#4-hexagon)
- [5. Prior art and reuse](#5-prior-art-and-reuse)
- [6. Acceptance semantics](#6-acceptance-semantics)
- [7. Hexagonal architecture](#7-hexagonal-architecture)
- [8. Contracts and receipts](#8-contracts-and-receipts)
- [9. Counterfactual acceptance](#9-counterfactual-acceptance)
- [10. GitHub and CI integration](#10-github-and-ci-integration)
- [11. Exceptions and operational recovery](#11-exceptions-and-operational-recovery)
- [12. Developer experience](#12-developer-experience)
- [13. Release acceptance](#13-release-acceptance)
- [14. Egress: long-term architectural direction](#14-egress-long-term-architectural-direction)
- [15. Ecosystem integration](#15-ecosystem-integration)
- [16. Implementation roadmap](#16-implementation-roadmap)
- [17. Conformance requirements](#17-conformance-requirements)
- [18. Pilot and success criteria](#18-pilot-and-success-criteria)
- [19. Explicit non-goals](#19-explicit-non-goals)
- [20. Decisions pending ratification](#20-decisions-pending-ratification)
- [21. Closing statement](#21-closing-statement)
- [22. Glossary](#22-glossary)
- [23. Prior art](#23-prior-art)
- [24. References](#24-references)

The appendices collect the terminology and sources used in that decision.

## Design map

The proposal connects four questions about the same change.

```mermaid
mindmap
  root((Axio))
    Decision inputs
      Subject
      Policy
      Evidence and context
    Decision record
      Eligibility
      Replay
      Policy comparison
    Integration
      Provider checks
      Execution authority
    Validation
      Conformance fixtures
      Shadow pilot
```

_Figure 0.1. The design starts with a candidate change and ends with tests of the guarantees its receipt can support._

The first pilot exercises these branches for a merge before extending the contract to releases.

## 1. Executive summary

Start with one standalone merge evaluator. It should produce a receipt that another engineer can reproduce and show how the same evidence fares under a proposed policy. Choose an implementation only after testing the three options below.

| Option | Advantage to test | Limitation to test |
| --- | --- | --- |
| Native protection and a small script | Reuses the repository’s enforcement settings | Can an independent consumer replay the decision? |
| Existing policy engine | Reuses an evaluator and its policy language | Can it reproduce the required receipt within the resource budget? |
| Dedicated Rust evaluator | Gives Axio direct control over predicate semantics | Does that control justify maintaining an evaluator? |

_Table 1.1. The three candidates face the same merge fixtures. Their advantages are hypotheses for the comparison._

Select the simplest candidate that passes the comparison in section 5.1.

Can this change merge? Can this artifact ship? Does the available evidence satisfy the applicable requirements? What would happen if those requirements changed?

In existing delivery workflows, the answers are scattered across continuous integration (CI) results, review systems, repository protection, security scanners, release scripts, and human judgment.

A green checkmark communicates a conclusion, but rarely preserves a complete, independently reproducible explanation of that conclusion.

This becomes particularly problematic when autonomous software engineering agents consume these signals and are authorized to perform consequential operations. A successful review may be mistaken for merge eligibility. A successful build may be mistaken for release acceptance. A previously valid decision may be mistaken for current permission.

Axio makes acceptance an explicit computation.

Given an identified subject, authoritative policy, and admissible evidence, Axio deterministically evaluates the applicable obligations and produces a canonical, replayable acceptance receipt.

That receipt identifies what was evaluated, which rules applied, what evidence supported each obligation, and why the subject was or was not eligible to proceed.

**Evidence in. Eligibility out.**

Axio does not perform the work being evaluated, grant execution authority, or execute the accepted operation.

Its first application is software merge acceptance, followed by verifiable release acceptance.

Its distinguishing product hypothesis is that acceptance receipts and counterfactual policy evaluation can make automated software delivery more explainable, auditable, and predictable than conventional status checks alone.

That hypothesis must be demonstrated in working software.

## 2. The problem

A pull request (a proposal to merge a change) can pass review and tests while its dependency check fails. The reviewed commit and unresolved conversations also matter to the merge decision.

| Observation | Result |
|---|---|
| Code review | READY |
| Unit tests | Passed |
| Integration tests | Passed |
| Dependency policy | Failed |
| Review conversations | One unresolved |
| Reviewed commit | Previous head |

_Table 2.1. Passing tests coexist with a failed dependency check and a review of an older commit._

Every producer may be accurately reporting its own result. None establishes overall merge eligibility.

Native repository protections can enforce many of these conditions. Axio does not replace them.

Instead, Axio establishes a portable, machine-readable explanation of the combined acceptance decision.

An agent should not need to infer eligibility from prose, UI badges, or independently scoped tool verdicts.

A maintainer should not need to reconstruct a historical decision from screenshots, expired CI logs, and remembered repository settings.

A policy author should be able to evaluate the consequences of a proposed rule before activating it.

These are Axio's motivating problems.

### 2.1 Target users

Axio initially targets:

- Maintainers operating autonomous or semi-autonomous software engineering agents.
- Engineering teams with multiple independent evidence producers.
- Platform engineers responsible for shared delivery policies.
- Projects requiring reproducible release acceptance.
- Organizations requiring auditable explanations of consequential software delivery decisions.

Operational complexity, not organizational headcount, determines potential value.

A solo maintainer coordinating twenty agents may have greater acceptance requirements than a conventional engineering team of twenty people.

Axio is not intended to impose additional ceremony on repositories adequately served by their existing native protections.

### 2.2 The product hypothesis

Axio must demonstrate value beyond a small merge-gate script and native repository protection.

Specifically:

1. Acceptance decisions can be independently reproduced from retained evidence.
2. Agents can identify precisely which obligations remain unsatisfied without interpreting natural-language instructions.
3. Proposed policies can be evaluated against historical evidence before adoption.
4. Acceptance decisions can be transported across tools without introducing product-specific dependencies.
5. Release artifacts can carry independently verifiable explanations of their acceptance.

If existing technologies satisfy these requirements more effectively, Axio should compose them rather than replace them.

## 3. Founding principles

The founding principles govern which evidence counts, which decisions can be reproduced, and where enforcement belongs.

1. **Evidence precedes conclusions.** An obligation is established by admissible evidence, not by assertion.
2. **Identity precedes reuse.** Evidence must be bound to the subject and scope it establishes.
3. **Acceptance is deterministic.** Identical canonical inputs under identical evaluation semantics produce identical canonical receipts.
4. **Policy is authoritative.** A candidate cannot select or weaken the rules governing its own acceptance.
5. **Eligibility is not authority.** A positive acceptance receipt does not independently authorize execution.
6. **Absence is not satisfaction.** Missing, contradictory, untrusted, or incomplete mandatory evidence cannot establish eligibility.
7. **History is immutable.** New observations produce new decisions rather than modifying historical receipts.
8. **Purity has boundaries.** Deterministic computation does not make external observations trustworthy.
9. **Enforcement belongs at the boundary.** Use provider-native protections rather than claiming guarantees Axio cannot enforce.
10. **Conformance precedes confidence.** Architecture and implementation claims must be supported by observable evidence.
11. **Interoperability is contractual.** Participation must not require membership in a particular software ecosystem.
12. **Generality must be earned.** Expand the architecture through demonstrated requirements, not speculative symmetry.

Apply these principles when selecting the evaluator and defining what its receipts can establish.

## 4. HEXAGON

*Independent by design. Interoperable by contract.*

HEXAGON is Axio's architectural doctrine for preventing accidental ecosystem coupling.

Axio uses hexagonal architecture: domain semantics occupy the center, while delivery mechanisms, evidence producers, storage systems, and consumers interact through explicit boundaries.

The hexagon is a metaphor, not a prescribed number of interfaces, services, crates, or architectural layers.

### 4.1 The six laws

The six laws define independence in terms an adopter can test, from running Axio alone to replacing an integration with another implementation.

#### I. Standalone first

Axio MUST provide meaningful value without requiring any companion product.

A user MUST be able to install Axio, supply conforming files, evaluate a candidate, and verify its receipt without adopting another framework, service, schema compiler, orchestrator, or storage engine.

Ordinary implementation dependencies and build-time tooling are permitted. Mandatory ecosystem adoption is not.

#### II. Contracts over products

Interoperability MUST occur through published, versioned, independently implementable contracts.

A consumer should need to understand Axio's receipt format, not its repository structure or implementation internals.

Wire contracts MUST be documented independently of generated language bindings.

#### III. Replaceable adapters

Product-specific integrations MUST be replaceable by conforming alternatives.

The core understands evidence, not particular review tools.

It understands subject identities, not a particular forge.

It understands evidence references, not a particular storage system.

An integration is replaceable when another implementation can satisfy its documented contract and conformance requirements.

#### IV. Inward dependencies

Domain semantics MUST NOT depend on effectful provider implementations.

Network clients, credential handling, clocks, filesystem access, process execution, status publication, and storage implementations belong outside the deterministic evaluation boundary.

Do not introduce abstract interfaces merely to satisfy architectural aesthetics. Add ports where an actual boundary requires them.

#### V. Independent evolution

Axio MUST be independently installable, testable, releasable, and upgradeable.

Integrations MUST identify supported contract versions and refuse unsupported versions explicitly.

No synchronized ecosystem-wide release is required for an ordinary compatible upgrade.

#### VI. Conformance over allegiance

An independently developed implementation satisfying the published contract is a first-class participant.

No privileged treatment is granted to an evidence producer merely because it belongs to the same organization or ecosystem.

Equivalent guarantees receive equivalent treatment.

### 4.2 Architectural fitness

HEXAGON is enforced through observable architectural tests.

| Fitness property | Required evidence |
|---|---|
| Standalone operation | Evaluate and verify fixtures in an isolated environment without companion tools installed. |
| Dependency direction | Establish that the pure core has no dependency on provider adapters. |
| Open contracts | Validate representative documents using independently available tooling. |
| Independent interoperability | Accept evidence generated without Axio-specific SDKs. |
| Adapter substitution | Exercise equivalent domain behavior through alternative adapters. |
| Version independence | Exercise supported historical contract versions. |
| Adoption | Execute the public quick-start instructions in a clean environment. |

_Table 4.2.1. Each architectural guarantee has an observable test._

The first milestone MUST include standalone, dependency-direction, open-contract, and independent-interoperability tests.

Additional fitness tests become mandatory as the corresponding integrations are introduced.

HEXAGON is a doctrine and a set of engineering constraints. It is not a mandatory runtime, framework, service, or package dependency.

## 5. Prior art and reuse

Axio's individual mechanisms are not unprecedented.

Software supply-chain verification, structured policy evaluation, signed attestations, merge queues, and decision logging are established disciplines.

Axio MUST engage with these disciplines before introducing competing mechanisms.

The [prior-art comparison](#23-prior-art) identifies which existing mechanisms each candidate could reuse.

Axio does not claim to invent policy evaluation, deterministic verification, content-addressing, attestations, or historical replay.

Its proposed contribution is an opinionated acceptance model and practical tooling that combine these capabilities for software delivery.

### 5.1 Mandatory implementation spike

Before selecting the evaluator backend and freezing the wire contract, conduct a bounded comparative spike.

Use the same representative merge evidence fixtures across:

- Native repository protection plus a small conventional evaluator script.
- An existing policy engine, such as OPA or CEL, with standard attestation inputs.
- A small dedicated evaluator using a constrained Rust predicate implementation.

Investigate in-toto both as an evidence representation and as an existing verification architecture. Do not assume its complete verification workflow satisfies Axio's pure evaluation requirements without examining its effectful operations.

Compare:

| Criterion | Question |
|---|---|
| Correctness | Does the approach produce the required decisions? |
| Determinism | Can decisions and canonical receipt bytes be reproduced? |
| Explainability | Are unsatisfied obligations and evidence references explicit? |
| Replay | Can historical inputs be evaluated without contacting providers? |
| Counterfactuals | Can alternative policies be compared without rerunning evidence producers? |
| Boundedness | Can resource consumption and evaluation behavior be constrained? |
| Portability | Can independent implementations consume the contracts? |
| Maintenance | What additional runtime, dependencies, and expertise are required? |
| Integration | What genuinely needs to be built by Axio? |

_Table 5.1.1. Use identical fixtures to compare correctness, operating cost, and portability._

Record working artifacts, observed limitations, implementation footprint, and the resulting decision.

The spike is not an invitation to spend months surveying policy languages.

Use a small, fixed fixture corpus and a predetermined engineering budget. Select the simplest approach that satisfies the requirements.

### 5.2 Reuse policy

Prefer established evidence, attestation, signing, and provenance formats.

Introduce an Axio-specific representation only when an existing contract cannot adequately express the required semantics.

A dedicated evaluator is acceptable if justified by the spike.

An embedded existing evaluator is equally acceptable if it satisfies Axio's determinism, boundedness, and interoperability requirements.

Do not invent a general-purpose policy language.

Do not assume that unfamiliar technology is unsuitable, or that familiar technology is suitable.

## 6. Acceptance semantics

Axio separates four concepts.

| Concept | Meaning |
|---|---|
| Evidence | What has been established about a subject. |
| Eligibility | Whether that evidence satisfies the applicable policy. |
| Authorization | Whether an identified principal may perform the operation. |
| Execution | The operation and its observed consequences. |

_Table 6.1. Evidence, eligibility, authorization, and execution answer four different questions._

These concepts MUST NOT be interchangeable.

A review verdict is evidence.

An acceptance receipt is a computed conclusion.

An authorization grant is an independent source of authority.

A merge, publication, or installation is a consequential operation.

### 6.1 Evaluation

Evaluation takes four explicit inputs and yields either a decision record or an error.

```mermaid
flowchart LR
    I["Subject, policy, evidence, context"] --> E["evaluate"]
    E --> R["AcceptanceReceipt"]
    E --> X["EvaluationError"]
```

_Figure 6.1.1. Evaluation can return an error before a receipt exists._

The precise programming interface remains subject to contract ratification.

The evaluator consumes explicit inputs and produces a deterministic result.

It does not:

- Retrieve external evidence.
- Select its own authoritative policy.
- Consult ambient time.
- Invoke external programs.
- Request credentials.
- Perform the accepted operation.

The surrounding application may collect and authenticate evidence, resolve immutable references, and supply the evaluation context.

These are explicit effects outside the pure boundary.

### 6.2 Subject

A subject is the canonical identity of the candidate being evaluated.

For merge acceptance, subject identity MUST distinguish:

- Repository and pull request identity.
- Exact candidate head.
- Target ref.
- Relevant base identity.
- Integration candidate identity, when applicable.

A mutable branch name or pull request number is not a sufficient subject identity.

Evidence about a previous head MUST NOT establish an exact-head obligation.

Evidence about a PR head MUST NOT be silently treated as evidence about a different integration candidate.

Future release subjects will identify the artifact set and publication intent.

### 6.3 Policy

A policy is an immutable, versioned description of acceptance obligations.

Its identity MUST include a digest of its canonical content and the semantic versions required to interpret it.

Policy selection is governed outside the candidate.

For example, a protected target branch or independently governed policy source may supply the applicable policy.

A pull request proposing a policy change is evaluated under the currently authoritative policy. The proposed policy may additionally be evaluated in a clearly labeled counterfactual operation.

Axio owns policy representation and evaluation semantics.

Adopting repositories own their policies.

### 6.4 Evidence

Evidence is a typed observation, attestation, or independently verifiable record.

An evidence record MUST identify, as applicable:

- Evidence schema.
- Producer and trust basis.
- Subject and scope.
- Observation or attempt identity.
- Relevant inputs.
- Outcome.
- Provenance.
- Observation context.
- Supporting immutable references.

Axio MUST NOT accept an untrusted `verified: true` assertion as proof of verification.

A digest establishes content identity, not the truth of a claim.

A valid signature establishes a relationship to a signing identity, not that the signer was authorized or that the signed claim is correct.

Evidence admission and evaluation MUST account for those distinctions.

Producer-specific statuses are translated through adapters without losing their original semantics. Axio does not require every producer to adopt a single investigation or review vocabulary.

### 6.5 Obligations

An obligation is a named requirement established by the applicable policy.

The initial predicate catalog SHOULD remain small enough to implement and explain directly.

Candidate predicates include:

| Predicate | Meaning |
|---|---|
| `check_succeeded` | An identified required check succeeded for the applicable subject and attempt. |
| `review_satisfied` | An authorized review producer established the required review obligation. |
| `conversations_resolved` | The applicable provider observation establishes required conversation resolution. |
| `attestation_present` | A required admissible attestation exists for the subject and scope. |

_Table 6.5.1. A bounded predicate vocabulary makes each obligation independently checkable._

Exact predicate names and semantics are not ratified by this document.

Subject identity, producer authority, applicability, completeness, and freshness are evaluation constraints rather than optional assertions.

Mandatory obligations are conjunctive unless the ratified policy explicitly defines an alternative satisfaction rule.

The initial implementation MUST NOT grow an ad hoc expression language through incremental predicate additions.

When additional requirements arise, first determine whether they can be represented as typed evidence from an existing producer.

### 6.6 Negative decisions and evaluation failures

A valid negative decision is not an evaluation failure.

For example:

- A required test failed.
- Required review evidence is missing.
- An otherwise valid observation refers to the wrong candidate.

These conditions may produce a valid negative receipt with appropriate reasons.

Malformed contracts, invalid policy graphs, unsupported semantic versions, and violated evaluation limits may prevent a valid evaluation entirely.

Neither outcome establishes positive eligibility.

Gate explanations MUST distinguish failed, unestablished, and legitimately inapplicable obligations without pretending those conditions mean the same thing.

## 7. Hexagonal architecture

The ports-and-adapters model[^14] separates deterministic semantics from external observation and enforcement.

```mermaid
flowchart TD
    P["CI providers, review tools, Git, artifact builders"] -->|Collection and admission| C["Subject, policy, evidence, context"]
    C --> A{{"Axio core: evaluate, verify, explain"}} --> R["Canonical acceptance receipt"]
    R --> U["CI checks, orchestrators, auditors, command-line tools"]
```

_Figure 7.1. External systems supply observations through contracts. Only the core evaluates them._

Adapters own collection and enforcement. The receipt carries the core’s decision across that boundary.

### 7.1 Domain boundary

The pure domain boundary contains:

- Contract validation.
- Evaluation semantics.
- Obligation resolution.
- Canonical receipt construction.
- Deterministic receipt verification.
- Counterfactual evaluation.
- Stable machine-readable diagnostics.

A policy backend, if selected, MUST conform to the same externally observable semantics and purity constraints.

### 7.2 Adapters

Adapters may perform:

- File and stream I/O.
- External observation collection.
- Authentication and evidence admission.
- Immutable reference resolution.
- Provider-specific subject normalization.
- Status publication.
- Receipt retention.
- Presentation and CLI interaction.

An adapter may live in the Axio repository without belonging to the pure core.

Separate repositories are not a substitute for meaningful dependency boundaries.

### 7.3 The trusted computing base

The pure evaluator is only one component of the system's trustworthiness.

The trusted computing base may also include:

- Policy authorities.
- Evidence producers.
- Observation collectors.
- Authentication and admission mechanisms.
- Canonicalization implementations.
- Execution environments.
- Provider enforcement.

A collector bug can produce a deterministic false conclusion.

Therefore, provider adapters MUST be treated as first-class conformance subjects rather than incidental infrastructure.

An adapter MUST document which facts it can establish, how it binds those facts to subjects, which consistency guarantees are available, and which conditions it cannot safely establish.

Axio MUST NOT claim a stronger guarantee than its admitted evidence and enforcement environment support.

## 8. Contracts and receipts

Axio publishes independently implementable, versioned contracts for its inputs and outputs.

Human-readable JSON is the preferred initial interchange candidate because it minimizes adoption friction.

The exact schema, wire representation, and canonical representation are selected through the implementation spike. GraphQL SDL is the preferred schema-authoring candidate, with Wesley as optional tooling, not a ratified wire contract or a prerequisite. Compare its expressiveness, independent validation, and interoperability against simpler alternatives. Authoring notation, normative semantics, wire representation, and canonical encoding are distinct decisions. Contract identity MUST bind the normative components necessary to interpret a document, not merely the bytes of a structural schema.

JSON Schema, RFC 8785, deterministic CBOR, and in-toto-compatible attestation representations should be evaluated according to actual requirements.

If RFC 8785 is selected, its numeric restrictions MUST be reflected in the schema. Large identifiers and integers requiring exact representation MUST NOT be silently rounded through floating-point conversion.

Internal code generation may use any suitable tool.

Consumers MUST NOT require that tool to construct or validate conforming documents.

### 8.1 Acceptance receipt

A receipt is the immutable result of evaluation.

The following is conceptual, not a ratified wire format:

<details>
<summary>Illustrative merge receipt</summary>

```yaml
schema: acceptance-receipt/1
profile: merge/1

subject:
  repository: example/project
  pull_request: "42"
  head: git-sha:...
  target: refs/heads/main
  base: git-sha:...

policy:
  digest: sha256:...
  semantics: merge-policy/1

evaluator:
  semantics: axio-evaluation/1

evidence:
  manifest_digest: sha256:...

context:
  observation_window: ...
  trust_configuration_digest: sha256:...

obligations:
  - id: required-tests
    satisfied: true
    evidence: [attempt-123]

  - id: independent-review
    satisfied: false
    reason: REQUIRED_EVIDENCE_MISSING

eligible: false
```

_Listing 8.1.1. The missing independent review produces a negative merge receipt._

</details>

A receipt MUST identify:

- Contract and evaluation semantics.
- Exact evaluated subject.
- Authoritative policy identity.
- Relevant evidence identity and references.
- Explicit observation and trust context.
- Computed obligation results.
- Overall eligibility.
- Applicable exceptions, if any.

The receipt MUST contain sufficient information to reproduce the decision when its referenced inputs are available.

A reviewer, agent, or external application MUST NOT manually manufacture a computed gate result.

### 8.2 Canonicalization

Identical canonical inputs under identical semantics MUST produce byte-identical canonical receipts across supported implementations.

Canonicalization MUST define:

- Allowed representations.
- Duplicate handling.
- Numeric and string semantics.
- Ordering rules.
- Stable reason codes.
- Digest algorithms and domain separation.
- Schema and semantic identity.

Ambient timestamps, random identifiers, platform-specific paths, and nondeterministic diagnostics MUST NOT enter the canonical receipt.

Observation times explicitly supplied as input may enter the canonical receipt.

Platform-specific evaluator binary digests belong in provenance or an outer attestation when including them would break cross-platform semantic conformance.

The semantic identity of the evaluator remains part of the canonical decision.

### 8.3 Verification and replay

Verification MUST establish whether the receipt can be reproduced from its identified inputs under the stated semantics.

It MUST NOT silently substitute today's policy, today's trust configuration, or today's observation time.

Missing replay inputs prevent complete replay.

Checking a digest alone is not full decision verification.

A fully reproduced negative receipt is a successfully verified receipt.

Historical reproducibility and present-day trust are separate questions. For example, an old receipt may reproduce accurately even though a signing identity has subsequently been revoked.

Reevaluation under current trust assumptions is a new assessment, not a modification of history.

### 8.4 Retention

The initial implementation MUST support ordinary files.

A user can retain the policy, evidence, receipt, and necessary semantic metadata together in a local directory or CI artifact.

Content-addressed stores and other retention mechanisms may be supported through adapters.

No database, network storage service, or proprietary evidence store is required.

Public distribution MUST account for confidential evidence. A redacted evidence bundle MUST NOT be represented as supporting complete replay if required inputs were removed.

## 9. Counterfactual acceptance

Counterfactual evaluation is a first-class product feature.

Given an existing evidence bundle, Axio evaluates that bundle under a proposed alternative policy.

No tests, builds, reviews, or external observations are rerun.

Evaluation takes four explicit inputs and yields either a decision record or an error.

```bash
axio diff-policy \
  --from policy-v1.json \
  --to policy-v2.json \
  --evidence evidence.json
```

_Listing 9.1. Both policies are evaluated against one evidence file._

The result identifies:

- Previous eligibility.
- Proposed eligibility.
- Added and removed obligations.
- Newly satisfied or unsatisfied obligations.
- Missing evidence.
- Applicable semantic or compatibility limitations.

The initial milestone requires comparison of two policies against a single evidence bundle.

Batch comparison across retained evidence bundles is a subsequent extension.

### 9.1 Governance regression testing

Organizations routinely test application changes before deployment.

Acceptance policies should receive the same treatment.

A proposed policy change may be evaluated against previously retained merge and release evidence to discover unintended consequences before adoption.

For example:

```text
Candidates evaluated:             128
Unchanged eligibility:            119
Previously eligible, now blocked:   9

Newly unsatisfied obligations:
  Independent review evidence       6
  Artifact provenance               3
```

_Listing 9.1.1. Nine illustrative candidates lose eligibility under the proposed policy._

This is illustrative output, not a measured result.

A historical candidate lacking newly required evidence is not necessarily defective. The evidence simply does not establish the proposed obligation.

Counterfactual results MUST be explicitly distinguished from authoritative historical receipts and current eligibility.

### 9.2 Policy impact reports

A later CI integration may publish a policy impact report on pull requests modifying acceptance policy.

This allows maintainers to inspect the operational consequences of a proposed rule alongside its source changes.

The proposed policy remains non-authoritative until its authorized adoption.

This feature must emerge from the ordinary counterfactual evaluator, not from a separate policy simulation service.

**CI for your CI policy.**

### 9.3 Incident analysis

Retained evidence may also support analysis following:

- Discovery of an incorrectly configured check.
- Discovery of a compromised evidence producer.
- Revocation of an issuer.
- Identification of a flawed acceptance predicate.
- Changes to release requirements.

Reevaluate affected historical evidence with explicitly changed assumptions.

Such analysis can identify decisions no longer supported under the revised assumptions. It does not establish that every affected artifact was defective or compromised.

## 10. GitHub and CI integration

Axio MUST ship a practical reference integration.

A library without a working adoption path is insufficient.

GitHub is the first supported provider. Its semantics MUST NOT be embedded into the pure domain model.

### 10.1 Evidence-oriented CI

Each producer supplies observations about the same candidate. Axio applies trusted policy before the integration publishes a status check.

```mermaid
flowchart TD
    C[Candidate] --> T[Tests] & S[Security checks] & V[Review evidence] & O[Other obligations]
    T & S & V & O --> B[Evidence bundle]
    B --> A[Axio]
    P[Trusted policy] --> A
    A --> R[Acceptance receipt] --> G[Provider status check]
```

_Figure 10.1.1. Independent producers feed one decision, which the provider exposes as a check._

CI remains responsible for executing tests, builds, scans, and other checks.

Axio evaluates their resulting evidence.

The resulting status check is a projection of the acceptance receipt.

The receipt is the richer underlying record.

### 10.2 Triggering

Evaluation SHOULD occur when relevant inputs change.

Examples include:

- A candidate is created or updated.
- A required check completes or is superseded.
- Required review evidence changes.
- Relevant conversation state changes.
- An authoritative policy changes.
- An integration candidate changes.
- A consequential operation is requested.

The initial adapter MUST explicitly document which events it supports.

Native merge queues require their own integration-candidate handling.

A workflow completion event is not automatically sufficient to establish a required check against the correct subject.

Do not claim comprehensive event coverage until demonstrated.

Axio MUST NOT depend on an indefinite polling loop.

Explicit one-shot reconciliation and bounded operational retries are permitted.

### 10.3 Observation correctness

Provider observations MUST retain sufficient information to establish:

- Subject identity.
- Source identity.
- Relevant attempt identity.
- Observation completeness.
- Observation context.
- Supersession, when applicable.

A sequence of API requests is not automatically an atomic snapshot.

Incomplete pagination, inconsistent observations, unavailable endpoints, and unsupported provider behavior MUST NOT silently produce positive eligibility.

Older observations MUST NOT overwrite newer invalidations.

Event duplication, delayed delivery, reordered events, and missed-event recovery are adapter conformance requirements.

### 10.4 Avoid recursive acceptance

An Axio acceptance check MUST NOT require its own successful result as evidence.

Policies explicitly identify their upstream obligations.

Reject cyclic evaluation dependencies.

Do not allow skipped or neutral Axio publication results to accidentally satisfy a provider's required-check semantics when eligibility was not established.

### 10.5 Privilege isolation

The trusted acceptance integration MUST use authoritative policy and a pinned evaluator.

Candidate-controlled code MUST NOT execute in a privileged evidence collection or status publication environment.

Candidate-produced records are untrusted inputs until appropriately admitted.

Use least-privilege credentials and trusted status sources where supported.

Do not introduce a path through which a candidate can select its own policy, evidence authority, evaluator, or acceptance status publisher.

### 10.6 Execution-time correctness

A positive receipt can become stale without a change to the candidate head.

For example:

- A review is withdrawn.
- A conversation is reopened.
- A required check is superseded.
- An applicable policy changes.

Execution tooling MUST enforce current preconditions.

Native repository protection remains authoritative for the conditions it supports.

Use conditional execution against the expected candidate identity when available.

Re-observation reduces race exposure but does not eliminate it.

If an operation requires an atomic guarantee unavailable from the provider, the integration MUST disclose that limitation and refuse to claim the guarantee.

A deployment profile requiring an unsupported guarantee is not eligible for authoritative enforcement.

### 10.7 Shadow deployment

The first repository pilot operates in shadow mode.

Axio observes and evaluates candidates without granting permission, weakening existing protections, or becoming the sole authority for a merge.

Retain decisions and compare them with observed repository state.

Investigate discrepancies rather than dismissing them as integration noise.

Promotion to a required acceptance check requires a separately reviewed decision establishing that the adapter's supported guarantees have been demonstrated.

A simple successful demonstration is not sufficient evidence of production reliability.

## 11. Exceptions and operational recovery

High-assurance systems must account for infrastructure failure, urgent changes, and human intervention.

Ignoring these circumstances encourages undocumented bypasses.

Axio MUST distinguish an obligation being satisfied from an authorized exception to that obligation.

An exception grant MUST identify:

- Authorized issuing principal.
- Applicable policy and subject.
- Explicitly named obligations.
- Reason.
- Scope.
- Validity period, when applicable.
- Required compensating controls or remediation.

The authoritative policy determines which obligations may be excepted and which principals may issue an exception.

Core integrity requirements, including subject binding, policy authority, receipt integrity, and exception authenticity, MUST NOT be waived through an exception grant.

An exception does not change the original evidence.

For example:

| Fact | Result |
|---|---|
| Integration test obligation | Unsatisfied |
| Exception authorized by policy | Yes |
| Exception applicable to subject | Yes |
| Ordinary eligibility | False |
| Effective eligibility under exception | Computed separately |

_Table 11.1. An exception can affect eligibility while preserving the original finding._

The receipt MUST retain the distinction between ordinary satisfaction and effective eligibility.

Exception grants do not independently authorize provider bypasses.

If native enforcement cannot support the requested operation without an unauthorized bypass, Axio MUST NOT represent it as executable.

### 11.1 Break-glass experience

The operational path must be understandable during an incident.

An operator should be able to identify the blocked obligations, determine whether an exception is permitted, obtain an authorized grant, and reevaluate the candidate.

No undocumented administrator flag or silent policy mutation is part of this design.

The initial implementation defines exception semantics and negative conformance fixtures.

If safe exception issuance and enforcement are not implemented for a deployment, that deployment refuses exceptions rather than simulating support.

## 12. Developer experience

Axio's first public interface consists of a CLI, published contracts, conformance fixtures, and a reference GitHub integration.

Proposed commands:

```bash
axio evaluate --policy policy.json --evidence evidence.json

axio verify receipt.json \
  --policy policy.json \
  --evidence evidence.json

axio explain receipt.json

axio diff-policy \
  --from old-policy.json \
  --to new-policy.json \
  --evidence evidence.json
```

_Listing 12.1. The proposed CLI evaluates, verifies, explains, and compares decisions._

Subject and explicit context are supplied through the ratified input contracts.

A separate `replay` command may be introduced if replaying retained bundles requires distinct resolution behavior. Do not duplicate commands merely to expand the CLI.

### 12.1 Machine-oriented behavior

Machine-readable output MUST:

- Identify its schema.
- Distinguish valid decisions from operational failures.
- Use stable diagnostic codes.
- Identify unsatisfied obligations.
- Reference relevant evidence and expected evidence.
- Avoid requiring agents to interpret natural-language prose.

Proposed evaluation exit behavior:

| Exit code | Meaning |
|---|---|
| `0` | Valid positive evaluation. |
| `1` | Valid negative evaluation. |
| `2` | Evaluation or operational failure. |

_Table 12.1.1. Exit codes let callers distinguish a decision from a failed evaluation._

Exact exit codes remain subject to CLI contract ratification.

Verification of a valid negative receipt is successful verification and should not inherit the negative decision's exit status.

Likewise, discovering changed eligibility through a successful counterfactual comparison is not inherently an operational error.

Human-readable explanations are projections of the structured decision.

### 12.2 Standalone adoption

The public quick start MUST demonstrate an offline acceptance decision using ordinary files and a distributed executable.

It MUST NOT require:

- A companion schema compiler.
- A proprietary review system.
- An orchestration framework.
- An external storage service.
- An account with Axio's maintainers.

An engineer unfamiliar with Axio's originating ecosystem should be able to complete the local quick start within approximately five minutes.

Trusted provider integration has additional configuration requirements. Measure and document those requirements separately rather than hiding them behind the quick-start target.

### 12.3 Explainability

A negative decision should answer:

- What is blocked?
- Which obligation is responsible?
- Which evidence was considered?
- Why was that evidence insufficient?
- What additional evidence would establish the obligation?

Axio may describe the missing evidence without prescribing how an external producer must obtain it.

An agent should be able to act on the explanation without inventing a new authority or weakening the governing policy.

## 13. Release acceptance

Release acceptance is Axio's next major application after merge acceptance and provider hardening.

It is not required for the initial merge vertical slice.

A release decision must connect:

```mermaid
flowchart TD
    S[Accepted source] --> B[Build provenance] --> A[Identified artifact set] --> P[Applicable release policy] --> R[Publication acceptance receipt] --> U[Authorized publication] --> O[Observed publication outcome]
```

_Figure 13.1. Publication requires authorization and an observation of what actually shipped._

A publisher must reconcile the accepted artifact set with the bytes the registry actually serves.

### 13.1 Build once; publish the accepted bytes

The artifact manifest identifies the exact bytes proposed for publication.

Release obligations may include:

- Accepted source identity.
- Build provenance.
- Version and compatibility requirements.
- Artifact integrity.
- Required tests.
- SBOM evidence.
- Signing requirements.
- Reproducibility, when required by policy.

Reuse established provenance and attestation formats where appropriate.

Once an artifact set has been accepted, the publisher MUST publish those exact accepted bytes.

Rebuilding, replacing, or adding artifacts changes the subject and requires reevaluation.

Axio does not build or publish artifacts.

### 13.2 Portable release receipts

A release may include:

```mermaid
flowchart LR
    D["example-v1.0.0/"]
    D --> F0["example-linux-x86_64.tar.gz"]
    D --> F1["example-darwin-aarch64.tar.gz"]
    D --> F2["SHA256SUMS"]
    D --> F3["sbom.json"]
    D --> F4["provenance.json"]
    D --> F5["artifact-manifest.json"]
    D --> F6["acceptance.axio.json"]
    D --> F7["evidence.manifest.json"]
```

_Figure 13.2.1. A release bundle carries evidence and a receipt alongside the artifacts._

A downstream consumer should be able to verify the artifact identity and reproduce the acceptance decision when the necessary evidence is available.

The acceptance receipt covers a defined payload manifest.

That manifest MUST NOT contain the digest of the receipt that depends upon it. Use an outer distribution envelope or detached attestation when required to bind these records together.

### 13.3 Publication outcome

Eligibility for publication does not establish that publication succeeded.

The actual publication is observed separately and compared against the accepted subject.

A failed or mismatched publication creates an execution discrepancy. It does not retrospectively modify the original acceptance receipt.

### 13.4 Assurance limitations

A verified release receipt establishes satisfaction of its declared acceptance policy under its stated evidence and trust assumptions.

It is not a proof that the software is universally correct, secure, or appropriate for every consumer.

## 14. Egress: long-term architectural direction

Egress describes the potential application of Axio across the software delivery lifecycle.

It is not a second product or mandatory workflow engine.

The long-term model accommodates acceptance at multiple boundaries:

| Boundary | Subject |
|---|---|
| Pre-commit | Staged tree. |
| Commit | Proposed or actual commit. |
| Pre-push | Proposed ref update. |
| Pull request | Exact candidate. |
| Integration | Tested integration candidate. |
| Release | Identified release candidate. |
| Artifact acceptance | Immutable artifact set. |
| Publication | Publication intent. |
| Post-publication | Observed published artifact identity. |

_Table 14.1. Each delivery boundary identifies a different subject._

These are potential profiles, not committed implementation tasks.

Each boundary may have different evidence and acceptance requirements.

The model does not require every adopting repository to implement every profile.

### 14.1 Git hooks

Local Git hooks may eventually provide early feedback and acceptance evaluation.

They are not authoritative remote enforcement and can be bypassed.

Do not implement a comprehensive hook-management system during the initial milestones.

### 14.2 Progressive acceptance

Earlier evidence may be reused when its applicability to a later subject can be independently established.

An upstream receipt is not automatically valid evidence for a different subject.

The initial implementation may require exact subject matches.

Fine-grained dependency tracking, generalized evidence invalidation, and build caching are not initial Axio responsibilities.

Do not rebuild a build system.

### 14.3 Receipt lineage

Future acceptance receipts may reference earlier receipts and their supporting evidence.

These references can establish relationships between source acceptance, build provenance, artifact acceptance, and publication outcomes.

A digest reference alone does not establish the semantic relationship between different subjects.

Lineage should emerge from explicit contracts rather than require a dedicated graph runtime.

### 14.4 Distribution and installation

Acceptance principles may eventually inform trusted software installation and toolchain upgrades.

Release discovery, package management, installation, rollback, and ecosystem-wide update conventions are separate responsibilities.

Those concerns belong in a separate distribution RFC.

Axio MUST NOT become a package manager or self-updater framework.

## 15. Ecosystem integration

Axio originates in an ecosystem of independently useful software engineering tools.

That ecosystem may serve as Axio's first customer and proving ground. It MUST NOT define the minimum requirements for adoption.

The integrations below are non-normative examples. Detailed integration plans belong in separate documents.

| Project | Responsibility | Axio relationship |
|---|---|---|
| Wesley | Schema and codec tooling. | May generate Axio contracts and bindings when independently implementable public formats are preserved. |
| Baker Street | Code review and investigation. | Produces review evidence with existing case and attempt identities. |
| KEEP | Content-addressed artifact retention. | Optional storage of policies, evidence, receipts, and replay inputs. |
| Taskalisk | Work orchestration and execution. | Consumes acceptance receipts and independently enforces authority and execution preconditions. |
| Parley-vous | Structured machine communication. | Optional integration with Axio's CLI contracts. |
| Git Locks / git-stunts | Coordination and Git operations. | Potential support for appropriately enforced conditional operations. |
| Ambyte | Explicit computational authority and bounds. | Complementary design philosophy; possible future evidence or policy integration. |
| Echo | Deterministic execution. | Potential producer of execution evidence. |
| Continuum | Protocol and runtime contracts. | Potential future interoperability. |
| git-warp | Graph history and traversal. | Potential future evidence-lineage integration. |

_Table 15.1. Companion projects contribute through contracts an adopter can replace._

Each integration therefore needs a documented boundary that an independent tool can implement.

### 15.1 Ecosystem independence

Axio's core MUST NOT contain special cases for these products.

Adapters map their outputs into public Axio contracts.

External alternatives receive equivalent treatment when they establish equivalent facts.

For example:

| Ecosystem integration | Independent alternative |
|---|---|
| Wesley-generated types | Manually or independently generated conforming documents. |
| Baker Street | Any admissible review evidence producer. |
| KEEP | Ordinary filesystem or another conforming retention mechanism. |
| Taskalisk | Native CI/CD, human operators, or another orchestrator. |
| Parley-vous | Direct CLI or documented library invocation. |

_Table 15.1.1. Independent implementations can supply each ecosystem capability._

Build-time conveniences are not adoption requirements.

### 15.2 Ecosystem substitution test

For every proposed integration, ask:

*If every other FlyingRobots project disappeared tomorrow, would Axio remain useful to a new adopter?*

The answer MUST remain yes.

This does not prohibit reusable libraries, shared tooling, or integration efficiencies.

It prohibits architectural decisions that turn independent product adoption into mandatory ecosystem adoption.

**Stronger together. Useful alone.**

## 16. Implementation roadmap

The roadmap is intentionally narrower than the original founding design.

The full Egress lifecycle remains a direction, not a commitment to implement every possible stage.

### M0 — Establish the minimum contract

Define the smallest contract needed to evaluate one merge.

- A bounded prior-art comparison with working artifacts.
- Evaluator backend decision.
- Public wire format and canonicalization decision.
- Minimal merge subject and evidence contracts.
- Minimal predicate catalog.
- Receipt semantics.
- Trust and exception model.
- Representative conformance fixtures.
- Documented provider guarantee assumptions.

Exit criterion:

The core contract is sufficiently specified to implement a small vertical slice without speculative infrastructure.

Do not extend M0 to encompass release policy, Git hooks, distributed storage, or toolchain installation.

### M1 — Standalone merge acceptance

Demonstrate the full decision on a real repository in shadow mode.

- Installable executable.
- Pure acceptance evaluation.
- Receipt verification.
- Structured explanations.
- Single-bundle counterfactual policy evaluation.
- Published contracts.
- Standalone conformance fixtures.
- Minimal GitHub reference integration.
- Real repository shadow pilot.
- Independently executable quick start.

Exit criterion:

An engineer can evaluate, verify, explain, and compare a real merge acceptance decision without adopting any companion product.

The pilot produces retained real-world evidence for the next milestone.

No production-enforcement claim is implied by M1.

### M2 — Provider conformance and production hardening

Test the guarantees of the deployment profile under changing provider state.

- Demonstrated event coverage for the supported provider profile.
- Correct handling of relevant supersession and invalidation.
- Missed-event reconciliation.
- Observation completeness and consistency tests.
- Privilege isolation.
- Execution-time protection.
- Operational recovery documentation.
- Supported exception handling, if justified.
- Optional integrations with external review and orchestration tools.
- Batch policy comparison, if warranted by pilot usage.

Exit criterion:

The supported deployment profile has demonstrated its documented guarantees in a real repository.

Promotion to an authoritative required acceptance check is separately ratified.

### M3 — Verifiable release acceptance

Bind a release receipt to the bytes that reach consumers.

- Release and artifact subject contracts.
- Standard attestation and provenance integration.
- Exact-byte publication acceptance.
- Portable release receipts.
- Independent downstream verification.
- Publication outcome reconciliation.

Exit criterion:

A real release carries an independently verifiable acceptance receipt connected to the actual published artifacts.

### Future exploration

Subject to demonstrated demand:

- Policy impact reports on pull requests.
- Git hook integrations.
- Additional CI and forge providers.
- Evidence reuse.
- Receipt lineage.
- Historical audit tooling.
- Installation eligibility.
- Additional lifecycle profiles.

Do not file the entire future architecture as an implementation backlog.

## 17. Conformance requirements

Conformance evidence must precede claims of correctness.

### 17.1 Core evaluation

Core fixtures exercise evaluation, replay, and refusal when the inputs cannot support a decision.

| Fixture | Required behavior |
|---|---|
| All applicable obligations established | Positive receipt. |
| Required check failed | Negative receipt. |
| Required check missing | Negative receipt identifying missing evidence. |
| Review positive but CI failed | Negative receipt. |
| Reviewed head differs from subject | No positive eligibility. |
| Wrong integration candidate tested | No positive eligibility. |
| Untrusted producer | Refusal or unsatisfied obligation according to contract. |
| Contradictory observations | No positive eligibility. |
| Unjustified inapplicability | No positive eligibility. |
| Duplicate conflicting identities | Invalid input. |
| Unsupported semantics | Evaluation failure. |
| Cyclic policy dependencies | Invalid policy. |
| Evaluation resource limit exceeded | Evaluation failure. |
| Receipt or input digest mismatch | Verification refusal. |
| Complete historical inputs | Reproducible receipt. |
| Identical inputs on supported platforms | Identical canonical bytes. |
| Negative receipt reproduced | Successful verification. |
| Missing replay input | No claim of complete verification. |

_Table 17.1.1. The evaluator must reproduce both positive and negative decisions._

A reproduced negative decision is a successful verification.

### 17.2 Counterfactual evaluation

Comparison fixtures change one policy while holding the evidence fixed.

| Fixture | Required behavior |
|---|---|
| Same policy and evidence | No semantic decision difference. |
| Added unsatisfied obligation | Correctly differentiated eligibility. |
| Removed blocking obligation | Correctly differentiated eligibility. |
| New evidence requirement absent historically | Report unestablished evidence, not proven historical defect. |
| Unsupported policy semantics | Explicit comparison failure. |
| Proposed policy evaluation | No mutation of the authoritative policy or historical receipt. |

_Table 17.2.1. A policy comparison preserves the historical receipt._

Keep the historical decision intact when reporting a policy difference.

### 17.3 Provider conformance

Provider fixtures exercise stale observations, candidate changes, and limits on enforcement.

| Fixture | Required behavior |
|---|---|
| Observation refers to stale candidate | Cannot establish current acceptance. |
| Required check is superseded | Old attempt cannot establish current eligibility. |
| Incomplete observation collection | No positive eligibility. |
| Delayed older event | Cannot supersede newer invalidation. |
| Candidate-controlled policy | Refused by authority boundary. |
| Candidate-controlled status publisher | No trusted acceptance status established. |
| Acceptance check recursively required | Invalid integration configuration. |
| Blocking conversation appears after receipt | Current execution protection applies; unsupported guarantees are disclosed. |
| Candidate changes before execution | Conditional execution refuses changed subject. |
| Required atomic guarantee unavailable | Unsupported execution profile. |

_Table 17.3.1. Provider guarantees depend on current, complete observations and trusted publication._

Only fixtures applicable to the supported provider profile are required for its initial demonstration. Unsupported behavior must remain explicit.

### 17.4 Exception conformance

Exception fixtures vary the issuer, scope, expiry, and enforcement capabilities.

| Fixture | Required behavior |
|---|---|
| Authorized applicable exception | Effective eligibility computed without rewriting original gate outcome. |
| Expired exception | Refused. |
| Wrong issuing principal | Refused. |
| Different candidate | Refused. |
| Exception targets nonwaivable integrity requirement | Refused. |
| Exception mechanism not permitted | Refused. |
| Provider enforcement cannot support the operation | No claim of executable authorization. |

_Table 17.4.1. Only an applicable and authorized exception can affect effective eligibility._

The original gate outcome remains available even when an exception applies.

### 17.5 HEXAGON conformance

Exercise the architectural fitness properties specified in section 4.

At least one evidence fixture MUST originate from an independent implementation that does not use Axio's internal bindings.

The standalone quick start MUST be exercised in CI.

Integration conveniences must not weaken the product's independence.

## 18. Pilot and success criteria

The first pilot must answer whether Axio deserves its operational cost.

Run the merge acceptance integration in shadow mode on a real, active repository.

A proposed initial observation period is thirty days, supplemented by a representative adversarial fixture corpus.

Do not promote the integration merely because the observation period elapsed.

### 18.1 Measure

Measure how often the pilot reaches the wrong conclusion and what it costs maintainers to operate.

| Property | Desired evidence |
|---|---|
| False positive eligibility | Zero observed; any occurrence blocks enforcement promotion. |
| Incorrect refusals | Recorded, explained, and remediated or explicitly accepted as a documented limitation. |
| Stale observations | Never represented as current authoritative evidence when known to be stale. |
| Replay | Complete retained inputs reproduce the expected decisions. |
| Counterfactual utility | At least one meaningful policy decision informed by replay. |
| Agent diagnostics | Agents can identify unsatisfied obligations without inventing reasons. |
| Adoption | An unfamiliar user completes the standalone quick start. |
| Maintenance | Adapter and policy overhead are measured. |
| Comparative value | A concrete benefit beyond the simpler native-protection baseline is demonstrated. |

_Table 18.1.1. The pilot measures incorrect decisions as well as the operational cost of obtaining them._

Zero observed failures is not proof that future failures are impossible.

The pilot provides evidence about the observed deployment and its tested conditions.

### 18.2 Reasons to narrow or reconsider

Reassess further investment if:

- Existing policy and attestation tooling satisfies all requirements with substantially less implementation burden.
- The dedicated acceptance layer provides no meaningful benefit beyond native repository protection and a small script.
- Users never exercise receipt verification, explanation, or counterfactual evaluation.
- Adapter maintenance outweighs demonstrated operational value.
- The predicate catalog repeatedly demands arbitrary scripting.
- Standalone adoption requires an increasingly large companion ecosystem.
- The supported provider cannot establish the guarantees necessary for the intended enforcement profile.

An unsuccessful experiment is a useful result.

The architecture must be permitted to become smaller, change implementation, or stop expanding.

## 19. Explicit non-goals

Axio is not:

- A code reviewer or AI investigator.
- A build system or dependency tracker.
- A workflow engine or agent scheduler.
- A merge queue.
- A release publisher.
- A package manager or update daemon.
- A general-purpose policy language.
- A new cryptographic signing framework.
- A mandatory schema compiler.
- A database or hosted governance service.
- A replacement for native provider enforcement.
- A proof that accepted software is universally correct.
- A mandatory component of any software ecosystem.

Do not introduce one of these responsibilities merely because it would be convenient for an integration.

## 20. Decisions pending ratification

This document ratifies no implementation merely by describing it.

The following decisions require explicit evidence and subsequent ratification:

| Decision | Required basis |
|---|---|
| Evaluator backend | Prior-art implementation spike. |
| Schema-authoring notation | Compare the preferred GraphQL SDL candidate and appropriate alternatives against the same contract requirements; demonstrate independent validation. |
| Wire format | Independent implementation and validation evidence. |
| Canonical encoding | Cross-implementation byte conformance. |
| Predicate catalog | Representative merge requirements. |
| Trust configuration | Explicit threat model and admission semantics. |
| Provider guarantees | Documented capabilities and demonstrated behavior. |
| Resource limits | Representative workloads and adversarial fixtures. |
| CLI contract | Standalone developer and machine-oriented usage. |
| Exception issuance | Authorized, auditable operational design. |
| Pilot repository | Owner selection and existing enforcement preservation. |
| Production promotion | Demonstrated conformance and owner authorization. |

_Table 20.1. Each open decision requires evidence before ratification._

Do not defer these foundational decisions while implementing speculative later profiles.

Resolve the minimum necessary contract and exercise it against real software delivery.

## 21. Closing statement

Traditional CI asks whether its jobs passed.

Axio asks whether the available evidence satisfies the authoritative obligations for an exact subject.

Traditional policy changes are often validated through their consequences after deployment.

Axio makes those consequences examinable against retained evidence before adoption.

Traditional ecosystem integration can gradually make independent tools inseparable.

HEXAGON requires that Axio remain independently useful, openly interoperable, and replaceable by contract.

The long-term vision is evidence-oriented software delivery, from development through distribution.

The immediate objective is smaller:

Build one useful acceptance engine.

Make its decisions reproducible.

Make its contracts open.

Make its integrations trustworthy.

Demonstrate its value in reality.

**Nothing advances without evidence.**

That includes Axio itself.

## 22. Glossary

These terms identify what Axio evaluates and what another system must do to act on the result.

| Term | Meaning |
| --- | --- |
| Subject | The exact candidate being evaluated, such as a proposed merge at a particular commit. |
| Policy | Authoritative rules specifying which obligations apply. |
| Obligation | A named requirement that evidence must establish. |
| Receipt | The immutable record of a particular evaluation and its result. |
| Canonical | Encoded according to shared rules so equivalent inputs have the same representation. |
| Counterfactual | An evaluation asking what a different policy would conclude from the same evidence. |
| Adapter | Code that translates between an external system and Axio’s contracts. |
| Shadow mode | Operation in which Axio records decisions while the existing system continues to govern merges. |

_Table 22.1. The vocabulary distinguishes the candidate, the rule, the observations, and the resulting decision._

A receipt records eligibility. Execution still requires its own authority.

## 23. Prior art

The comparison below maps each part of the proposed design to an existing mechanism. Section 5 describes how to decide whether to reuse it.

| Technology | Existing capability relevant to Axio |
|---|---|
| GitHub Rulesets and branch protection[^13] | Provider-native enforcement of repository acceptance conditions. |
| in-toto[^1][^2][^3] | Supply-chain layouts, evidence binding, attestation formats, and verification. |
| OPA / Conftest[^4][^5] | Structured policy evaluation and decision logging. |
| CEL[^6] | Embedded policy expression evaluation. |
| CUE[^7] | Constraint-based validation and configuration. |
| SLSA[^8] | Supply-chain assurance and provenance. |
| Sigstore[^9] | Artifact signing and verification infrastructure. |
| JSON Schema[^10] | Independently implementable structural validation contracts. |
| RFC 8785[^11] | A standardized JSON canonicalization scheme. |
| Deterministic CBOR[^12] | A candidate binary representation with deterministic encoding requirements. |

_Table 23.1. Existing tools already supply mechanisms that Axio needs to evaluate._

The implementation spike must demonstrate which mechanisms can produce and replay the same merge decision.

## 24. References

Section 5 compares the prior art. The sources below document mechanisms that the implementation spike should examine.

[^1]: [1] in-toto, “in-toto,” *in-toto*, n.d.. [Online]. Available: <https://in-toto.io/>. Supports the discussion of supply-chain verification.

[^2]: [2] in-toto, “in-toto Attestation Framework,” *in-toto*, n.d.. [Online]. Available: <https://github.com/in-toto/attestation>. Supports the discussion of attestation envelopes and predicates.

[^3]: [3] in-toto, “in-toto specification,” *in-toto*, n.d.. [Online]. Available: <https://github.com/in-toto/specification>. Supports the discussion of supply-chain layout and verification contracts.

[^4]: [4] Open Policy Agent, “Open Policy Agent,” *Open Policy Agent*, n.d.. [Online]. Available: <https://www.openpolicyagent.org/>. Supports the discussion of structured policy evaluation.

[^5]: [5] Open Policy Agent, “OPA decision logs,” *Open Policy Agent*, n.d.. [Online]. Available: <https://www.openpolicyagent.org/docs/management-decision-logs>. Supports the discussion of recording policy decisions.

[^6]: [6] CEL Project, “CEL,” *CEL Project*, n.d.. [Online]. Available: <https://cel.dev/>. Supports the discussion of embedded expression evaluation.

[^7]: [7] CUE Project, “CUE,” *CUE Project*, n.d.. [Online]. Available: <https://cuelang.org/>. Supports the discussion of constraint-based validation.

[^8]: [8] SLSA, “SLSA,” *SLSA*, n.d.. [Online]. Available: <https://slsa.dev/>. Supports the discussion of artifact provenance.

[^9]: [9] Sigstore, “Sigstore,” *Sigstore*, n.d.. [Online]. Available: <https://www.sigstore.dev/>. Supports the discussion of signing and verification.

[^10]: [10] JSON Schema, “JSON Schema,” *JSON Schema*, n.d.. [Online]. Available: <https://json-schema.org/>. Supports the discussion of structural validation.

[^11]: [11] A. Rundgren, B. Jordan, and S. Erdtman, “RFC 8785,” *RFC Editor*, 2020. [Online]. Available: <https://www.rfc-editor.org/rfc/rfc8785>. Supports the discussion of canonical JSON encoding.

[^12]: [12] C. Bormann and P. Hoffman, “RFC 8949,” *RFC Editor*, 2020. [Online]. Available: <https://www.rfc-editor.org/rfc/rfc8949>. Supports the discussion of deterministic CBOR encoding.

[^13]: [13] GitHub, “GitHub repository protection and required status check documentation,” *GitHub*, n.d.. [Online]. Available: <https://docs.github.com/>. Supports the discussion of repository-native enforcement.

[^14]: [14] A. Cockburn, “Hexagonal architecture,” *A. Cockburn*, 2005. [Online]. Available: <https://alistair.cockburn.us/hexagonal-architecture/>. Supports the discussion of the separation of application logic from adapters.

These references identify candidates for comparison. Selection depends on the working evidence required in section 5.
