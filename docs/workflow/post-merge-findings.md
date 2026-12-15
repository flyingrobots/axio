---
title: Post-merge review finding feedback loop
summary: Operational workflow and Draft 2020-12 remediation-ledger specification for tracking material post-merge review findings outside axio-core.
type: how-to
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T20:25:00Z
updated: 2026-12-15T01:15:00-08:00
related: [flyingrobots/axio#59, ../../experiments/coderabbit/PROTOCOL.md, ../../experiments/coderabbit/FEASIBILITY_REPORT.md]
---

# Post-merge review finding feedback loop

This document defines the lightweight operational workflow for turning material post-merge review findings into tracked corrective work. It lives strictly outside `crates/axio-core/` and reuses existing repository issue and pull request tracking (including Taskalisk DAG issues where appropriate).

> [!IMPORTANT]
> **Architectural and authorization boundary.** This workflow operates strictly outside `crates/axio-core/` and does **not** alter `axio.merge.eval/1`, v1 schemas, or deterministic receipt verification. Recording or reconciling a finding never grants automatic merge authority, branch-protection changes, or cross-repo write authority.

## 1. Status separation

Per [the documentation index](../README.md), Table 1.1 separates implemented ledger checks from prospective pilot evidence and deployment authority.

| Status dimension | Current state |
| --- | --- |
| Implemented capabilities | Schema-validated remediation ledger (`remediation-ledger.schema.json`), reconciled feasibility ledger (`remediation-ledger.json`), and offline completeness verification (`tests/post_merge_feedback.rs`). |
| Demonstrated guarantees | Offline tests prove every material finding (`genuine_defect` or `correctness_or_reliability_risk`) in [the feasibility adjudication ledger](../../experiments/coderabbit/adjudication.json) has a valid, non-duplicate reconciliation entry with explicit disposition and authorization boundaries. |
| Outstanding evidence | Prospective 30-day shadow pilot validation of post-merge finding turnaround times and cross-repo triage cadence. |
| Authorized deployment | Offline evaluation and documentation/ledger tracking only; **no production enforcement**, **no live publication**, and **no unauthorized cross-repo writes** are authorized. |

_Table 1.1. Four-state status separation for the post-merge finding feedback loop._

Keeping this loop outside `crates/axio-core/` ensures operational triage never contaminates pure deterministic receipt evaluation.

## 2. When a finding enters the feedback loop

A post-merge review finding enters this workflow when all three conditions hold:

1. An asynchronous reviewer (such as CodeRabbit, Codex, Baker Street, or a human reviewer) posts a review comment after the candidate pull request has already merged.
2. Adjudication classifies the finding as material: either `genuine_defect` or `correctness_or_reliability_risk` under [the CodeRabbit experiment protocol](../../experiments/coderabbit/PROTOCOL.md).
3. The defect was not already resolved on `main` before adjudication.

Non-material findings (`documentation_improvement`, `maintainability_improvement`, `style_or_preference`, `duplicate_finding`, `incorrect_or_inapplicable`) and `indeterminate` items remain recorded in the adjudication ledger and do not require mandatory corrective tracking unless an owner promotes them.

## 3. Required remediation ledger fields

Every material finding is tracked in a Draft 2020-12 JSON Schema–validated ledger ([the remediation ledger JSON Schema](../../experiments/coderabbit/remediation-ledger.schema.json)). Table 3.1 defines every required field on each ledger entry.

| Field | Type / Constraint | Purpose |
| --- | --- | --- |
| `original_pr` | `{ repository, number }` | Repository (`owner/name`) and pull request number where the finding originated |
| `reviewed_head` | 40-char lowercase hex SHA | Exact commit SHA reviewed when the finding was produced |
| `finding_id` | Non-empty string | Stable finding identifier matching `adjudication.json` |
| `underlying_defect_id` | Non-empty string | Deduplicated defect identifier linking duplicate reports across reviewers |
| `defect_description` | Non-empty string | Concise, concrete description of the defect and affected file/line |
| `category` | `genuine_defect` \| `correctness_or_reliability_risk` | Materiality classification matching `adjudication.json` |
| `severity` | `critical` \| `high` \| `medium` \| `low` | Assessed severity matching `adjudication.json` |
| `independent_detection_history` | Non-empty array of detection events | Chronological record of every reviewer or CI check that detected the defect, with `detector`, `observed_at`, `reference`, and `timing_relative_to_merge` |
| `disposition` | Closed enum (Table 3.2) | Current reconciliation state of the finding |
| `corrective_task_or_pr` | Non-empty string or `null` | Linked issue or PR (for example `flyingrobots/axio#57`), or `null` when awaiting cross-repo authorization |
| `verification_evidence` | `{ status, references, summary }` | Concrete test, commit, or check references once verified, or explicit `pending` / `not_applicable` status |

_Table 3.1. Required fields for every entry in a post-merge remediation ledger._

### 3.1. Closed disposition enum

Table 3.2 defines the closed set of allowed `disposition` values enforced by [the remediation ledger JSON Schema](../../experiments/coderabbit/remediation-ledger.schema.json).

| Disposition | `corrective_task_or_pr` | Meaning |
| --- | --- | --- |
| `tracked_in_repo` | Required (`owner/repo#N`) | Defect is accepted and tracked in an open issue or PR in the owning repository |
| `remediated_in_pr` | Required (`owner/repo#N`) | Corrective PR merged and `verification_evidence.status` is `verified` with concrete references |
| `awaiting_cross_repo_authorization` | Must be `null` | Finding belongs to another repository; surfaced for owner authorization before any cross-repo issue or PR is opened |
| `superseded` | String or `null` | Underlying code or contract was replaced before remediation was needed |
| `wont_fix_with_rationale` | String or `null` | Owner explicitly accepted the risk or declined the change with documented rationale in `verification_evidence.summary` or `notes` |

_Table 3.2. Closed disposition values and schema invariants._

Requiring `corrective_task_or_pr: null` on `awaiting_cross_repo_authorization` prevents unapproved cross-repository issue creation while keeping every finding visible.

## 4. Operational triage procedure

Follow these four ordered steps whenever an asynchronous review comment arrives after a pull request has merged:

1. **Adjudicate and deduplicate:** Classify the late finding in `adjudication.json` and record all independent detectors (`codex`, `baker_street`, `ci`, `human_reviewer`, etc.) with exact observation timestamps.
2. **Route by repository ownership (choose Step 2a for in-repository findings or Step 2b for cross-repository findings):** For `flyingrobots/axio` findings (Step 2a), link an existing or newly opened Taskalisk-tracked issue or PR, set `disposition: "tracked_in_repo"`, and record the planned verification scope in `verification_evidence`; for external repositories such as `flyingrobots/taskalisk` (Step 2b), record `disposition: "awaiting_cross_repo_authorization"`, `corrective_task_or_pr: null`, and `verification_evidence.status: "pending"`, and do **not** push branches, open issues, or modify files in the external repository until the owner grants explicit authorization.
3. **Close remediated findings with verification evidence:** Once an authorized corrective PR merges and its regression tests pass, update `disposition` to `remediated_in_pr`, set `verification_evidence.status` to `verified`, and record the commit SHA, PR number, and test target in `verification_evidence.references`.
4. **Verify offline:** Run `cargo test --test post_merge_feedback --locked` to verify Draft 2020-12 schema conformance, 1-to-1 coverage of every material finding in `adjudication.json`, valid local documentation links, and zero machine-local paths.

Completing Step 4 confirms that no adjudicated material defect lacks an explicit owner disposition and verification trail.

## 5. Feasibility experiment reconciliation summary

[The reconciled feasibility ledger](../../experiments/coderabbit/remediation-ledger.json) accounts for all **13 material findings** (`8` `genuine_defect`, `5` `correctness_or_reliability_risk`) documented in [the initial feasibility report](../../experiments/coderabbit/FEASIBILITY_REPORT.md), plus prospective post-merge tracking:

| Source pull requests | Finding count | Disposition and verification status |
| --- | --- | --- |
| `flyingrobots/axio#34` | `4` (`2` exclusive to CodeRabbit, `2` caught earlier by Codex) | All `4` reconciled with `disposition: "remediated_in_pr"` and verified against `flyingrobots/axio#62` (`22dfbe6`). |
| `flyingrobots/taskalisk#431` and `flyingrobots/taskalisk#525` | `9` (`5` on `#431`, `4` on `#525`, all exclusive to CodeRabbit) | All `9` reconciled with `disposition: "awaiting_cross_repo_authorization"` and `corrective_task_or_pr: null` pending separate owner authorization. |
| `flyingrobots/axio#64` (`prospective_entries`) | `3` post-merge test comments (`5m17s` after merge) | All `3` (`cr-axio-64-4921077111`, `cr-axio-64-4921077123`, `cr-axio-64-4921077133`) transitioned to `disposition: "remediated_in_pr"` and verified against merged `flyingrobots/axio#66` (`4545313`). |
| `flyingrobots/axio#68` (`prospective_entries`) | `6` post-merge `tests/doc_hygiene.rs` functional comments | Tracked in `prospective_entries` (`disposition: "tracked_in_repo"`, `flyingrobots/axio#70`) with regression coverage in `tests/doc_hygiene.rs`. |

_Table 5.1. Reconciliation summary across retrospective feasibility findings and prospective post-merge comments._

Every material post-merge finding in the repository sample is accounted for without mutating neighboring repositories (this workflow guide is agent-written and ready for human review).
