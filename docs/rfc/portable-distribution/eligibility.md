---
title: RFC III — Portable distribution eligibility under HEXAGON
summary: Evaluate exact distribution bytes against an independent policy and reproduce both positive and negative decisions offline.
type: explanation
visibility: public
created: 2026-12-20T15:39:06-08:00
updated: 2026-12-26T21:36:00Z
---

# RFC III — Portable distribution eligibility under HEXAGON

**Proposed for review, RC-3 AX.** If the policy requires Windows, a report with two Linux successes and one macOS success leaves Windows unestablished. The same gap must remain visible when the submitted inventory also omits Windows. A confirmed Windows operation failure is adverse evidence. An evaluator outage leaves no decision.

Review the [decision request](../../adr/portable-distribution/eligibility.md), [AX01 mapping fixture](mapping.md) and [delivery plan](plan.md#ax) alongside [the matrix](#1-freeze-the-matrix), [evaluation](#2-bind-and-evaluate-observations), [replay](#3-replay-offline), [fitness experiments](#4-exercise-hexagon) and [rollout](#5-compare-in-shadow).

## 1. Freeze the matrix

**AX01.** The adapter MUST derive required keys from independently authorized policy. Review the mapping fixture against the [public contracts](../../../contracts/v1/README.md) before implementation. The [founding design](<../founding/Ratified Ridition™.md>) §§4, 6–8, 10–11 and 13 governs, together with [RFC II](../axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md) and its [integration ADR](../../adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md).

Freeze the expected package, artifacts, platforms, skills, scenarios, controls, allowed origins, approval and supersession rules, explicit exclusions and observation window independently of producer reports. After packaging, bind the repository, exact source commit, version, build, target, inventory and every payload name, size and digest before exercising the candidate. A rebuild, addition or replacement starts a new subject. Keep dependent receipts outside the payload.

| Family | Evidence required for each applicable key |
| --- | --- |
| Inventory | Exact match against the independent manifest and verified bytes after transfer |
| Installation | Exact packaged source installs outside the workspace using declared inputs |
| Runtime | Each OS, binary including the source install, extracted skill and scenario executes its operation with independently observed effects |
| Isolation | Active controls demonstrate that only declared prerequisites are available, including a deliberate forbidden-tool exposure |
| Refusal | Invalid transition, capability mismatch and unavailable-tool cases have the expected diagnostic and unchanged protected state |
| Generation | Wesley verification covers the actual source, recipe and complete generated outputs of this candidate |
| Governance | Applicable source, license and vendor checks, including current external approval for exact content under the selected policy |

_Table 1.1. Each family has an independent expected set. A preflight success alone establishes no runtime operation._

Form a key from subject, family, control, applicable platform and architecture, scenario, executable, skill archive, contract and other input identities, and any mandatory participant. Use explicit absent dimensions for global checks. Expand the authorized combinations before joining evidence. A roster of allowed producers cannot establish required participation.

## 2. Bind and evaluate observations

**AX02.** Every admitted observation MUST match the subject, trust requirements and cut. Retain original bytes, schema, key, producer and authentication basis, attempt, collection state, time, outcome, evidence reference and digest. Verify the contents, issuer authority, applicable approvals, expiry and withdrawals at the selected cut. Preserve rejects, unresolved references and provenance. A matching digest alone establishes content identity.

Adapters handle files, clocks, network, processes, credentials, storage and status channels. Give deterministic evaluation only immutable values. Reject malformed contracts, ambiguous translations, conflicting reuse of one identity, unsupported versions and exceeded limits before deriving a decision. Keep retrieval and execution errors distinct from adverse observations.

**AX03.** The kernel MUST preserve negative, unestablished and operational outcomes independently. Validate every applicable record. Collapse only byte-identical repeats. Compare attempts within one ordered sequence per key. A newer applicable incomplete or unrecognized attempt prevents fallback to an earlier success. Preserve contradictions and hold until an authorized rule resolves them. Unrelated, stale, missing, extra or untrusted records cannot fill a gap.

| Condition at the cut | Profile disposition and projection |
| --- | --- |
| All applicable keys established | Complete family observation with `pass` → `met` |
| Confirmed adverse result, including an unexpected write on refusal | Complete family observation with `fail` → `failed`. Retain any other missing or disputed keys separately |
| Gap or unresolved contradiction without an established failure | An incomplete family observation or a wholly missing report yields `unknown`. Retain the precise key and cause |
| Explicitly authorized inapplicability | Bind the key, policy basis and reason outside v1. Exclude only that key. Never synthesize a receipt state |
| Invalid evaluation or unavailable required input to the evaluator | Operational diagnostic with no invented receipt |

_Table 2.1. Evaluate conflicts within a key before aggregating families. Separate key records preserve information a family summary cannot express._

Use one collection attempt per family over the whole frozen key set. Never compare counters from unrelated jobs. A completely excluded family requires explicit policy justification and remains visible in the external record. Reject an empty applicable set. Retain ordinary and effective eligibility, original outcomes and exception provenance. Subject, policy authority and evidence and receipt integrity remain nonwaivable. Introduce no new exceptions or live issuance. Sort displayed diagnostics by obligation and subject without changing canonical bytes.

## 3. Replay offline

**AX04.** Replay MUST use the retained inputs and preserve both eligibility results. Retain the policy and its authority snapshot, contract versions, cut, candidate and payload, original observations, approvals, referenced evidence, mapping, projected bundle and canonical decision together. Protect confidential inputs. Any required input removed through redaction or loss makes full replay incomplete.

Recompute every binding, expected key, disposition and projected field before comparing canonical bytes and the artifact, policy, evidence, evaluation input and receipt digests. The [M3 walkthrough](../../../examples/release-acceptance/README.md) uses `evaluate-release` with a bundle and `verify-release` with the bundle, receipt and artifact directory. For a negative decision the [Python verifier](../../../contracts/v1/verify_release_independent.py) requires `--allow-ineligible` as well as `--bundle`, `--receipt` and `--artifacts-dir`.

Successful negative replay verifies reproducibility. The existing verifier checks only the projected v1 decision and payload. Complete profile replay also reconstructs the projection from original evidence. Changes to trust, approvals or time require a new evaluation while the historical decision remains intact.

## 4. Exercise HEXAGON

**AX05.** Record all six fitness experiments. **AX06.** Equivalent trusted observations MUST receive equivalent treatment regardless of product origin.

| Law | Observation to retain |
| --- | --- |
| I. Standalone first | Run the [quickstart](../../quickstart.md) and offline evaluation and verification in clean CI without a forge, Taskalisk, Wesley or other companion products |
| II. Contracts over products | Produce a fixture from published wire documents without internal bindings and compare canonical bytes with an independent consumer |
| III. Replaceable adapters | Swap file and CI adapters over equivalent evidence and compare dispositions and reasons |
| IV. Inward dependencies | Inspect actual dependency edges, reject shared decision code as independent confirmation and run pure evaluation without provider access |
| V. Independent evolution | Exercise the supported wire version before and after a compatible producer upgrade and explicitly refuse an unsupported version |
| VI. Conformance over allegiance | Compare independent and first-party origins under equal trust, then withdraw authority and check both lose establishment |

_Table 4.1. Record dependency inventories and raw transcripts. Equal facts under different provenance may have different evidence digests._

Wesley owns first-party SDL compilation. Ship the generated artifacts and wire descriptions for consumers to use directly. Independent evidence does not require another compiler, a production evaluator quorum or coordinated upgrades.

## 5. Compare in shadow

The [roadmap](../../../ROADMAP.md) reports implemented M3 offline evaluation and exact-byte verification. The [frozen Linux comparison](../../../experiments/distribution-shadow/README.md) exercised the proposed profile in rehearsal. Axio withheld eligibility. An authoritative comparison remains outstanding because no matching controller decision accompanied the candidate. Only offline evaluation and authorized read-only shadow activity are in scope. Maintainers may require development conformance tests. No change to production admission, required checks or live publication follows.

After fixtures, compare an explicitly selected frozen candidate with an existing controller record for the same subject, observations, policy and cut. A merge gate alone is incomparable. Record agreement, disagreement, incomparable inputs or unavailable evaluation. Keep the isolated job free of publisher credentials and authoritative status access. Demonstrate unchanged controller behavior on refusal, timeout, malformed output and disabling the job. Preserve both records for independent adjudication.

Any false-positive eligibility blocks promotion pending remediation and fresh demonstrations. Stop at a separate owner decision identifying the profile, evidence, limitations, enforcement status, execution-time checks, failure and exception rules, recovery owner and exercised rollback. Eligibility, execution authorization, observed publication, delivery to a particular consumer and Taskalisk dispatch remain separate.

### Colophon

Drafted by Codex (GPT-6) on 2026-12-20 against Axio `4a25629fdd0156458fc057b17f17b48935da8e77`. Human review and ratification remain pending.
