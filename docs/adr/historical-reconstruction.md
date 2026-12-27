---
title: Reconstruct thread state at admission
summary: Proposed offline question, independent policy source, evidence limits and scoring for historical admission attempts.
type: decision
visibility: public
status: draft
authors: [Codex]
created: 2026-12-27T02:49:00Z
updated: 2026-12-27T02:49:00Z
related: [flyingrobots/axio#108, ../../ROADMAP.md, ../../experiments/coderabbit/PROSPECTIVE_PILOT.md]
---

# Reconstruct thread state at admission

**Proposed protocol `axio-history/1`, ready for human review.** Decide whether an independent auditor can establish the state of one named review thread at a specified admission attempt. This decision proposes offline controls for [#108](https://github.com/flyingrobots/axio/issues/108). It authorizes no observation, enrollment, publication, deletion or enforcement.

## Decision and alternatives

Adopt a separately governed attempt record and a bounded evidence inventory. A current provider snapshot is cheaper but can hide an intervening reopen. A full event history supports more questions and costs more to retain and erase. Compare both against a compact checkpoint before choosing a production representation.

An operator can rely on the gate to decide the next action. An auditor testing that gate needs evidence that could contradict it. A truthful receipt can record an accepted action whose required grant had already expired. An investigator may additionally need ordered changes, configuration and evidence of the cause.

## Original contract

An independent custodian fixes the following inputs before replay.

- **Subject.** Repository, proposal, thread, head, base, integration revision and attempt identity. A new attempt on the same head is distinct.
- **Boundary.** The admission instant and the inclusive source sequence at that instant. A merge time alone cannot substitute for either. Preserve event time and observation time separately. When the boundary itself is missing, record an indeterminate case without synthesizing an attempt.
- **Authority.** Use the trusted governing revision and policy digest effective at that instant. The interval includes the start and excludes the end. Bind each grant to principal, action, subject and effective interval including revocations. Require independent evidence of delegation. A proposed change cannot supply its own policy, even with identical bytes.
- **Inventory.** Admit a verified contemporaneous snapshot or a witnessed initial state and ordered changes through the boundary. Record source revision, acquisition authority, coverage, gaps, retention deadline and retrieval cost. Keep provider delivery identifiers distinct from source order. A locator alone supplies no evidence.
- **Erasure equivalence.** Before replay, freeze the versioned relation identifying histories the observer must not distinguish, together with observer capabilities, allowed views, supplementary stores and access intervals. Bind the relation and inventory digests to the protocol revision. If either is missing or changed, withhold migration classification. Never choose the relation after seeing candidate results.
- **Result.** Return open, resolved, absent or indeterminate with subject, boundary, source and reason. Absence requires an explicit witness with complete coverage. A gap, ambiguous order or unavailable witness leaves the answer indeterminate. Reject mismatched bindings before evaluation. Record those refusals separately from valid negative answers.

For every attempt, retain two independently supported results. Record **adjudicated eligibility** as eligible, ineligible or indeterminate under the governing policy, with each obligation, grant and witness. Record **observed admission** as admitted, refused or unknown, with the witnessed route or an explicit unknown route. A merge cannot prove eligibility or identify the admission route. Keep disagreements and missing results in the census. An admitted attempt with an expired required grant can be ineligible even when the admission record is accurate. A thread snapshot alone settles neither result.

For example, a thread resolved at sequence 18 and reopened at 20 was resolved at inclusive sequence 19. A current open flag cannot establish this. Replacing 19 with 20 on the supplied snapshot must fail even if the timestamp is unchanged. A later recovery can support a new dated assessment but cannot silently rewrite an earlier score.

## Offline control

Run the public synthetic checks from the repository root.

```sh
cargo test --locked --test history_protocol
```

_Listing 1. Check the independent request against a synthetic snapshot._

The [control](../../experiments/history/protocol.rs) and [tests](../../tests/history_protocol.rs) exercise the snapshot path. The caller provides trusted identity, authority and coverage inputs. This fixture assumes provenance and uses symbolic identifiers. It does not authenticate a real source, reconstruct an event stream or issue an admission receipt. Its budget is one in-memory snapshot and one governing record per attempt, zero network requests and zero persistent evidence writes. Missing evidence cannot trigger a fallback lookup.

## Proposed comparison

Subject to a separate witnessed decision, use all non-draft proposals targeting the confirmed default branch of taskalisk/taskalisk during 30 consecutive UTC days. Include bots, carry-ins, superseded proposals, refusals and closures. Reconcile attempts against an independent census. Report missing prefixes, missing attempts and incomplete tails. Preserve the actual historical policy separately from each simulated amendment. The [earlier pilot plan](../../experiments/coderabbit/PROSPECTIVE_PILOT.md) provides comparison context.

1. A retains all authorized observations. B sees the same ingress and keeps only its declared checkpoint, deltas and permitted witnesses. B cannot query A. Count any durable supporting store used for replay.
2. C reconstructs from ordinary records independently. Score availability at the attempt separately from corroboration 30 days later. Use indeterminate when earlier availability cannot be established. Give no arm retrospective credit for a later correction.
3. Freeze outputs before two independent reviewers adjudicate without arm labels. A third reviews disagreements. Preserve unresolved disagreement. Report false certainty, false eligibility, lost determinate answers and recoveries among originally unknown cases. An empty denominator is unavailable.
4. Score decisions by exact subject and outcome, explanations by complete normalized reasons and verified witnesses, and remediation by technical scope and repair time. Report per-attempt counts and uncertainty clustered by proposal. Measure raw and compressed bytes, backups, retrievals, latency, reviewer time, detection of missing events, recovery time and residual gaps.

Live read, storage and publication budgets are zero until separately authorized. A witnessed affirmative enrollment ruling must bind the protocol digest, approved stores and fields, access limits, cost ceilings, dates, expiry, identities and revocation checks. Refuse missing, expired, withdrawn or mismatched grants. Stop on privacy or isolation failure, budget exhaustion or unsupported eligibility. A resolved-thread study requires independent authorization. Closing this decision grants no enrollment authority.

## Amendments and erasure

The seven public controls concern thread status, publication before merge, original review target versus final head, technical repair by merge, disposition authority, actual admission route and recorded deferral justification. Treat uncertain prior answers as sets of possible histories. Classify applicability separately when a route is unknown. Distinguish a recorded reason from an adequate reason. Test normal operation, enforcement failures, compound failures and incomplete or erroneous observations. Raw-field minima apply only to the tested projections and fault population.

First check that the combined checkpoint and allowed supplementary evidence respect the erasure contract. Specifically, histories required to be indistinguishable must have identical allowed views. If they differ, report an existing retention violation and stop. With incomplete decisive evidence, leave the class unset and mark the assessment indeterminate.

For a compliant closed inventory, classify in order.

1. **Incompatible** if the amended answer separates histories required to remain indistinguishable.
2. **Direct** if the checkpoint alone determines the answer.
3. **Recoverable** if the checkpoint plus permitted, retrievable evidence determines it.
4. **Irrecoverable** if the combined view still conflates two histories needing different answers.

Preserve the contracts, inventory, time boundaries, decoder or counterexample pairs and assessment for each result. A derived bit requires independent trust in its issuer, scope, inputs and verification path. Keep hidden amendments outside these public controls. Freeze the candidate and dependencies before independent authors prepare and commit to a sealed examination. Require a fresh examination after redesign.

## Authority and revision

A maintainer must approve this decision before dependent work relies on it. Supersede it prospectively with a dated version if any governing assumption changes. Keep earlier evidence and scores bound to their original versions. The [roadmap](../../ROADMAP.md) and [integration decision](axio-x-taskalisk/Axio-x-Taskalisk-ADR.md) retain their existing scope.
