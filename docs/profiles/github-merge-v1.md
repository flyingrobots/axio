---
title: GitHub merge enforcement profile (github-merge-v1)
summary: M2b GitHub provider operations, preconditions, event reconciliation, non-atomic TOCTOU disclosures, privilege isolation, rollback rules, and promotion gate.
type: reference
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T19:20:00Z
updated: 2026-12-15T01:15:00-08:00
related: [flyingrobots/axio#30, ../adr/0001-m0-3-minimum-contract.md, ../../ROADMAP.md]
---

# GitHub merge enforcement profile (`github-merge-v1`)

This profile specifies the exact GitHub provider operations, current preconditions, supported events, unsupported atomic guarantees, privilege-isolation boundaries, operational recovery and rollback rules, and promotion gate for Axio merge acceptance evaluation.

> **Status:** Conformance-tested profile specification. **Production enforcement is NOT authorized.** See [Promotion gate](#promotion-gate).

## Scope and boundaries

Axio evaluates merge eligibility from normalized provider observations and produces a canonical v1 decision receipt (`axio.merge.receipt/1`). Axio does not execute merges, bypass native GitHub branch protections or rulesets, or embed GitHub semantics inside `axio-core`.

Even when `EnforcedGateGuard::evaluate_enforced` returns `EnforcedVerdict::Eligible`, the returned decision strictly sets `authorizes_merge: false`. Native GitHub repository protection and conditional merge execution remain authoritative for the conditions GitHub enforces.

## Provider operations and current preconditions

The `github-merge-v1` adapter operates strictly over captured or one-shot reconciled GitHub pull-request state and projects the resulting receipt to a single required status check (`axio/acceptance`).

| Operation | GitHub API / surface | Required precondition |
| --- | --- | --- |
| Read pull request subject | Pull Request REST/GraphQL metadata | Non-empty `repository`, `number >= 1`, `base_ref`, `base_sha`, `head_sha`, `merge_commit_sha`. |
| Read check runs | Check Runs API for exact `head_sha` | Explicit pagination completeness (`truncated == false`, `page == pages_total`, exact `runs.len() == total_count` with both shortages and excesses rejected as `incomplete`, and zero duplicate `(id, run_attempt)` records); non-negative `run_attempt`; unique check-run `name` per `app_slug` across all workflows executing on the pull request (all GitHub Actions workflows share `app_slug = "github-actions"`; duplicate `(app_slug, name, run_attempt)` records across distinct `id`s fail closed as `incomplete`); candidate-scoped `(app_slug, name)` supersession preserving underlying observations; complete accounting of expected required checks when configured (`GitHubRequiredMembers`). |
| Read reviews | Pull Request Reviews API | Each review remains bound strictly to its own `commit_id` (never rebound to current PR `head_sha`); explicit `truncated` check; candidate-scoped per-author supersession by `submitted_tick` across all GitHub review states (`"APPROVED"`, `"CHANGES_REQUESTED"`, `"COMMENTED"`, `"DISMISSED"`), so a newer `"COMMENTED"` or `"DISMISSED"` review on `head_sha` supersedes that author's prior `"APPROVED"` review to an unrecognized outcome (`unknown` under Decision 5) until a new `"APPROVED"` review is submitted (and under aggregate `"review"`, where every permitted reviewer in `context.trusted_producers["review"]` projects their latest review onto shared `attempt: 1`, any permitted reviewer whose latest review on `head_sha` is `"COMMENTED"` or `"DISMISSED"` also causes aggregate `"review"` to evaluate to `unknown`; declare per-member `review:<login>` obligations when independent per-reviewer streams are desired); complete accounting of mandatory reviewer participants when configured (`GitHubRequiredMembers`). |
| Read review threads | Review Threads GraphQL query | Explicit `unresolved_count`, `observed_tick`, `producer`, and `truncated` flag. |
| Publish status check | Check Run / Commit Status via trusted GitHub App | Published exclusively by `StatusPublisher::TrustedApp`; every refusal projects to `failure` (never `neutral`, `skipped`, or `success`). |
| Conditional merge execution | GitHub Merge API (`sha` / `expected_head_oid`) | Performed outside Axio; must enforce current `head_sha`, `base_sha`, and `merge_commit_sha` and native branch protections. |

_Table 1. GitHub provider operations and current preconditions for `github-merge-v1`._

Empty identity fields and negative attempts produce an adapter error. A zero page number, a zero page count or a page beyond the declared total returns `AdapterError::InvalidPagination`. Valid but incomplete pagination, truncated results and incomplete participant data produce `incomplete` (`unknown`).

## Supported events and reconciliation

Evaluation triggers on explicit state changes and one-shot reconciliation (never an indefinite polling loop):

| Event class | Triggering condition | Reconciliation rule |
| --- | --- | --- |
| Pull request lifecycle | `pull_request` opened, reopened, edited, or `synchronize` | Changes to `head_sha`, `base_sha`, or `merge_commit_sha` invalidate prior receipts (`RefusalCode::SubjectMismatch`). |
| Check run completion | `check_run` completed or re-requested | Higher `run_attempt` supersedes older attempts; older delayed completions never overwrite newer failures or invalidations. |
| Pull request review | `pull_request_review` submitted, edited, or dismissed | Reviews remain bound to their `commit_id`; withdrawal, `CHANGES_REQUESTED`, or a newer `COMMENTED` / `DISMISSED` review by any permitted reviewer on `head_sha` under aggregate `"review"` (or by that reviewer under `review:<login>`) invalidates prior approval (`failed` or `unknown`). |
| Review thread state | `pull_request_review_thread` resolved or unresolved | Reopening a thread invalidates eligibility on re-observation. |
| Authoritative policy change | Push to protected target branch policy file | Triggers re-evaluation against the new policy digest. |
| Missed or duplicated delivery | Duplicate `event_id` or missing sequence gap | Identical duplicate `event_id` redeliveries are ignored and recorded; conflicting payloads reusing an `event_id` or any missing sequence set `requires_full_reconciliation = true` and fail closed (`eligibility_valid = false`). |

_Table 2. Supported events and deterministic reconciliation rules in `crates/axio-adapters/src/enforce.rs`._

Reconciling state through sequence-checked events catches mid-stream delivery gaps, while pre-merge or periodic full snapshot recapture closes the remaining window where a trailing invalidation event was dropped with no subsequent sequence number.

## Unsupported atomic guarantees and TOCTOU disclosure

GitHub does not provide a single atomic snapshot across pull-request metadata, check runs, reviews, review threads, and merge execution. Accordingly, `github-merge-v1` explicitly discloses the following unsupported guarantees:

1. **Cross-endpoint snapshot races:** Pull-request metadata, check runs, reviews, and review threads are fetched from separate GitHub endpoints at distinct instants. A review can be withdrawn, a conversation reopened, or a base branch advanced between endpoint reads.
2. **TOCTOU race between receipt creation and conditional merge:** Even when a receipt is valid and verified against `(head_sha, base_sha, merge_commit_sha)`, a blocking conversation can be opened, a review dismissed, or an upstream check superseded between receipt publication and merge execution. Re-observation narrows this window but does not eliminate it.
3. **Pagination mutation during capture:** Although `normalize_github_snapshot` fails closed on any `truncated` flag, partial page, or short count (`CollectionState::Incomplete`), GitHub's API cannot prove that items were not shifted across pages concurrently during capture.
4. **Refusal of unsupported atomicity profiles:** Any deployment configuration setting `requires_provider_atomicity: true` when `provider_supports_atomicity: false` is unconditionally refused with `RefusalCode::UnsupportedAtomicityProfile`.
5. **Cross-workflow duplicate check names under one GitHub App (`app_slug`):** GitHub Check Runs identify the producing GitHub App (`app_slug`, which is `"github-actions"` for every GitHub Actions workflow in a repository) and check `name`, without a workflow-file identifier. While `normalize_github_snapshot` fails closed (`CollectionState::Incomplete`) whenever two distinct check-run `id`s report the same `(app_slug, name, run_attempt)`, unequal `run_attempt` values across two distinct workflows that reuse the same job `name` cannot be distinguished from a re-run of one workflow; unique check names per `app_slug` are therefore a mandatory profile precondition.

Any enforcement deployment must tolerate these non-atomic boundaries through conditional merge checks and native repository rulesets.

## Privilege isolation

`EnforcedGateGuard::evaluate_enforced` enforces four structural privilege boundaries before reading or verifying any receipt:

- **Trusted policy authority:** Policy MUST originate from `PolicyAuthoritySource::ProtectedTargetBranch` (or an equivalent trusted authority store). Any configuration reading policy from `PolicyAuthoritySource::CandidateBranch` is refused (`RefusalCode::CandidateControlledPolicy`).
- **Trusted evidence and grant-issuer context (`PolicyAuthorityMismatch`, `TrustContextMismatch`):** `AuthoritativeEnforcementContext` MUST supply `expected_policy_digest`, `expected_trusted_producers`, and `expected_trusted_grant_issuers` from trusted host configuration (never from the candidate bundle); any mismatch fails closed.
- **Trusted status publisher:** Acceptance check statuses MUST be published by `StatusPublisher::TrustedApp` with least-privilege credentials isolated from candidate-controlled workflows. Any configuration using `StatusPublisher::CandidateToken` is refused (`RefusalCode::CandidateControlledPublisher`).
- **No recursive acceptance check:** The Axio check name (`self_check_name`) MUST be non-empty and MUST NOT appear in `required_checks`. Recursive configurations are refused (`RefusalCode::RecursiveRequiredCheck`).
- **No favorable failure projection:** Every `EnforcedVerdict::Refused(_)` projects to `ProviderCheckStatus::Failure`. Outages, malformed receipts, unsupported versions, subject mismatches, replay verification failures, and negative receipts never map to `success`, `neutral`, or `skipped`.

Enforcing these five privilege boundaries ensures untrusted pull-request code cannot supply its own policy, trust roster, or status check.

## Fail-closed refusal, operational recovery, and rollback

In enforced mode, every error condition fails closed with `authorizes_merge: false`, `fallback_to_legacy: false`, and `check_status: ProviderCheckStatus::Failure`:

- **Outage (`AxioUnavailable`):** Missing evaluator or receipt artifact blocks admission rather than falling back silently to legacy checks.
- **Malformed or wrong-version artifacts (`InvalidOrMalformedReceipt`, `UnsupportedVersion`):** Truncated JSON, non-receipt payloads, or mismatched `schema` / `profile` / `evaluator_semantics` versions fail closed.
- **Subject drift (`SubjectMismatch`):** Any mismatch in `repository`, `pull_request`, `target`, `base`, `head`, `integration`, or `id` fails closed.
- **Stale or time-sliced evaluation context (`StaleEvaluationContext`):** `EnforcedGateGuard::evaluate_enforced` requires `input.context.evaluation_tick == authoritative.current_tick`, `input.context.window_end_tick == authoritative.current_tick`, and `input.context.window_start_tick == authoritative.expected_window_start_tick`, and requires any applied exception grant to satisfy `first_tick <= authoritative.current_tick <= last_tick`, so neither stale receipts nor right- or left-truncated freshness windows can exclude newer adverse observations; any mismatch fails closed and requires snapshot recapture at `current_tick`.
- **Replay mismatch (`ReplayVerificationFailed`):** Deterministic offline replay (`axio_core::verify_receipt`) must reproduce the supplied receipt bytes byte-for-byte.
- **Exception boundary:** Exception grants never waive `nonwaivable` integrity obligations, never bypass `policy.exception_allowed == false`, never apply across expired ticks, wrong issuers, or different subjects, and never set `authorizes_merge: true`.

### Authorized rollback procedure

Silent fallback from `GateMode::Enforced` to legacy admission is forbidden. Reverting an enforced repository back to `GateMode::Shadow` requires an explicit, audited human action via `execute_authorized_rollback`:

1. Record a `RollbackAuthorization` naming the human `authorizer`, an incident or ADR `authorization_ref`, the `reason`, the `authorized_tick`, and `preserve_native_protections: true`.
2. Execute the transition from `GateMode::Enforced` to `GateMode::Shadow` and retain the emitted `RollbackAuditRecord` (`silent_fallback: false`, `native_protections_preserved: true`).
3. Keep native GitHub branch protections and required upstream checks intact throughout and after rollback; any rollback request with `preserve_native_protections: false` is refused (`RollbackError::NativeProtectionsMustBePreserved`).

Requiring an audited human rollback record eliminates silent downgrade paths when enforced evaluation refuses a candidate.

## Promotion gate

**Production enforcement is NOT authorized by this profile or by M2b conformance tests.**

Promoting `github-merge-v1` from shadow mode to an authoritative required check requires a separate human owner ADR containing all of the following evidence (per [the delivery roadmap](../../ROADMAP.md) and [Founding Design §§10–11, 17](<../rfc/founding/Ratified Ridition™.md>)):

1. **Separate owner ADR:** Explicit human authorization ratifying the exact enforcement profile, policy authority, and accepted non-atomic limitations.
2. **Zero unresolved false-positive eligibility:** Any observed false-positive eligibility blocks promotion until investigated, remediated, and re-demonstrated.
3. **Live shadow pilot evidence:** Retention and classification of real repository shadow-mode decisions against observed outcomes over a live shadow pilot (proposed **30 days**, subject to owner confirmation — not a deadline or proof of correctness).
4. **Counterfactual policy impact:** At least one concrete acceptance-policy comparison informed by retained evidence bundles (`diff_policy_batch`) preserving original receipts untouched.
5. **Verified fail-closed refusal and rollback:** Demonstrated refusal on outage, tampering, subject drift, and privilege violations, plus a tested authorized rollback preserving native protections.

Until all five items are ratified in a separate owner ADR, `github-merge-v1` remains an agent-written, offline-tested specification ready for human review.
