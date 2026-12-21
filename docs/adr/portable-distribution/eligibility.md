---
title: Evaluate portable distributions offline
summary: Decide whether to adopt the proposed RFC III profile over the existing release contracts.
type: decision
visibility: public
created: 2026-12-20T15:39:06-08:00
status: draft
---

# Evaluate portable distributions offline

**Proposed, awaiting review.** Adopt [RFC III](../../rfc/portable-distribution/eligibility.md) as an offline profile over release v1. A green packaging job can refer to another binary or omit an entire platform. Require an independently frozen inventory, the original evidence and a reproducible decision for the exact candidate.

## Options and consequences

The [founding design](<../../rfc/founding/Ratified Ridition™.md>) and [accepted integration decision](../axio-x-taskalisk/Axio-x-Taskalisk-ADR.md) preserve standalone use and replaceable adapters.

| Option | Benefit | Cost or limit |
| --- | --- | --- |
| Project admitted facts onto the existing release contract | Preserves offline consumers and the pure kernel | Adapters must retain and replay the evidence behind every projection |
| Add product-specific rules to the kernel | Places application checks in one executable | Couples core evolution to a particular distributor |
| Require two production evaluators | Can expose discrepancies | Adds a permanent operational dependency and still requires an independent source of evidence |

_Table 1. The proposed projection keeps interoperability measurable through independent fixtures and replay._

Choose the first option. Maintainers can require development and CI conformance tests while installed products remain useful independently. A shadow result cannot alter an authoritative status.

## Amendments to the distribution proposal

RFC III separates the proposed profile revision from the closed v1 wire versions. Its [mapping fixture](../../rfc/portable-distribution/mapping.md) commits to a separate evidence record. A family summary has one collection attempt because unrelated platform attempts cannot supersede each other. Explicit inapplicability remains in the policy record because the current evaluator does not derive that state. Any native change requires separate version review.

Wesley compiles all first-party GraphQL SDL. The optional tooling language in [RFC II](../../rfc/axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md) §4 still protects external adopters. They can write public files directly. Requiring Axio in development does not grant runtime or operational authority.

## Ratification and recovery

Assign the next available number at publication. Record the deciding authority, date, reviewed revision, amendments, disposition and superseded decisions if accepted. Ratification would adopt the linked RFC as a whole. It would leave [ADR 0001](../0001-m0-3-minimum-contract.md), the [roadmap](../../../ROADMAP.md) gates and the [AX controls](../../rfc/portable-distribution/plan.md#ax) subject to their own decisions and evidence.

Begin with offline fixtures. Compare a frozen candidate in read-only shadow within authorized scope. Disable the isolated comparison to recover, retain the records and demonstrate unchanged controller behavior. Require independent discrepancy review and a separate promotion decision. This draft grants no enforcement, publishing or dispatch authority.
