# Post-Merge Review Finding Feedback Loop

This document defines the lightweight operational workflow for turning material post-merge review findings into tracked corrective work. It lives strictly outside `crates/axio-core/` and reuses existing repository issue and pull request tracking (including Taskalisk DAG issues where appropriate).

> [!IMPORTANT]
> **Architectural and authorization boundary.** This workflow operates strictly outside `crates/axio-core/` and does **not** alter `axio.merge.eval/1`, v1 schemas, or deterministic receipt verification. Recording or reconciling a finding never grants automatic merge authority, branch-protection changes, or cross-repo write authority.

## 1. Status Separation

Per [the documentation index](../README.md), this workflow distinguishes four states:

- **Implemented capabilities:** Schema-validated remediation ledger (`remediation-ledger.schema.json`), reconciled feasibility ledger (`remediation-ledger.json`), and offline completeness verification (`tests/post_merge_feedback.rs`).
- **Demonstrated guarantees:** Offline tests prove every material finding (`genuine_defect` or `correctness_or_reliability_risk`) in [the feasibility adjudication ledger](../../experiments/coderabbit/adjudication.json) has a valid, non-duplicate reconciliation entry with explicit disposition and authorization boundaries.
- **Outstanding evidence:** Prospective 30-day shadow pilot validation of post-merge finding turnaround times and cross-repo triage cadence.
- **Authorized deployment:** Offline evaluation and documentation/ledger tracking only; **no production enforcement**, **no live publication**, and **no unauthorized cross-repo writes** are authorized.

## 2. When a Finding Enters the Feedback Loop

A post-merge review finding enters this workflow when all three conditions hold:

1. An asynchronous reviewer (such as CodeRabbit, Codex, Baker Street, or a human reviewer) posts a review comment after the candidate pull request has already merged.
2. Adjudication classifies the finding as material: either `genuine_defect` or `correctness_or_reliability_risk` under [the CodeRabbit experiment protocol](../../experiments/coderabbit/PROTOCOL.md).
3. The defect was not already resolved on `main` before adjudication.

Non-material findings (`documentation_improvement`, `maintainability_improvement`, `style_or_preference`, `duplicate_finding`, `incorrect_or_inapplicable`) and `indeterminate` items remain recorded in the adjudication ledger and do not require mandatory corrective tracking unless an owner promotes them.

## 3. Required Remediation Ledger Fields

Every material finding is tracked in a Draft 2020-12 JSON Schema–validated ledger ([remediation-ledger.schema.json](../../experiments/coderabbit/remediation-ledger.schema.json)). Table 1 defines every required field on each ledger entry.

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
| `disposition` | Closed enum (Table 2) | Current reconciliation state of the finding |
| `corrective_task_or_pr` | Non-empty string or `null` | Linked issue or PR (for example `flyingrobots/axio#57`), or `null` when awaiting cross-repo authorization |
| `verification_evidence` | `{ status, references, summary }` | Concrete test, commit, or check references once verified, or explicit `pending` / `not_applicable` status |

_Table 1. Required fields for every entry in a post-merge remediation ledger._

### 3.1. Closed Disposition Enum

Table 2 defines the closed set of allowed `disposition` values enforced by [remediation-ledger.schema.json](../../experiments/coderabbit/remediation-ledger.schema.json).

| Disposition | `corrective_task_or_pr` | Meaning |
| --- | --- | --- |
| `tracked_in_repo` | Required (`owner/repo#N`) | Defect is accepted and tracked in an open issue or PR in the owning repository |
| `remediated_in_pr` | Required (`owner/repo#N`) | Corrective PR merged and `verification_evidence.status` is `verified` with concrete references |
| `awaiting_cross_repo_authorization` | Must be `null` | Finding belongs to another repository; surfaced for owner authorization before any cross-repo issue or PR is opened |
| `superseded` | String or `null` | Underlying code or contract was replaced before remediation was needed |
| `wont_fix_with_rationale` | String or `null` | Owner explicitly accepted the risk or declined the change with documented rationale in `verification_evidence.summary` or `notes` |

_Table 2. Closed disposition values and schema invariants._

## 4. Operational Triage Procedure

1. **Adjudicate and deduplicate:** Classify the late finding in `adjudication.json` and record all independent detectors (`codex`, `baker_street`, `ci`, `human_reviewer`, etc.) with exact observation timestamps.
2. **Check repository ownership:**
   - **In-repo finding (`flyingrobots/axio`):** Link the finding to an existing or newly opened Taskalisk-tracked issue or PR, set `disposition` to `tracked_in_repo`, and record the planned verification scope in `verification_evidence`.
   - **Cross-repo finding (for example `flyingrobots/taskalisk`):** Record the finding with `disposition: "awaiting_cross_repo_authorization"` and `corrective_task_or_pr: null`. Do **not** push branches, open issues, or modify files in the external repository until the repository owner grants explicit authorization.
3. **Close with verification evidence:** Once a corrective PR merges and its regression tests pass, update `disposition` to `remediated_in_pr`, set `verification_evidence.status` to `verified`, and record the commit SHA, PR number, and test target in `verification_evidence.references`.
4. **Verify offline:** Run `cargo test --test post_merge_feedback --locked` to verify Draft 2020-12 schema conformance, 1-to-1 coverage of every material finding in `adjudication.json`, valid local documentation links, and zero machine-local paths.

## 5. Feasibility Experiment Reconciliation Summary

[The reconciled feasibility ledger](../../experiments/coderabbit/remediation-ledger.json) accounts for all **13 material findings** (`8` `genuine_defect`, `5` `correctness_or_reliability_risk`) documented in [the initial feasibility report](../../experiments/coderabbit/FEASIBILITY_REPORT.md):

- **`flyingrobots/axio#34` (4 findings — 2 exclusive to CodeRabbit, 2 independently caught earlier by Codex):** All 4 are reconciled with `disposition: "remediated_in_pr"` and verified against `flyingrobots/axio#62` (`22dfbe6`: exception golden vector manifest digest, `AppliedException.original_state` enum restriction, trailing-newline SHA-256 regex rejection, and normative v1 obligation registry).
- **`flyingrobots/taskalisk#431` (5 exclusive findings) and `flyingrobots/taskalisk#525` (4 exclusive findings):** All 9 are reconciled with `disposition: "awaiting_cross_repo_authorization"` and `corrective_task_or_pr: null`, surfacing them for separate owner authorization without touching `flyingrobots/taskalisk`.
- **Prospective post-feasibility tracking (`flyingrobots/axio#64`, 3 post-merge CodeRabbit test comments arriving 5m17s after merge):** Recorded in `prospective_entries` (`cr-axio-64-4921077111`, `cr-axio-64-4921077123`, `cr-axio-64-4921077133`) and remediated in `flyingrobots/axio#66` (`flyingrobots/axio#65`) while preserving the 1-to-1 baseline bijection between `entries` and the frozen 12-PR `adjudication.json` sample.
