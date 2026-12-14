# Taskalisk Read-Only Inventory and Shadow Integration (M2a)

This document records the read-only observation inventory of Taskalisk's `gate` and `admit` commands and specifies Axio's M2a shadow-mode adapter and comparison consumer. Every structure and field listed below was verified directly against the Taskalisk repository (`flyingrobots/taskalisk`) without modifying Taskalisk. Under M2a shadow mode, legacy Taskalisk admission remains authoritative in every branch and `authorizes_merge` is always `false`.

## Inspection Scope and Read-Only Boundary

This inventory was produced strictly read-only from four Taskalisk source modules; zero files in the Taskalisk repository were modified, staged, or generated. Keeping Taskalisk untouched preserves the HEXAGON dependency direction established in [ADR: Consume Axio Eligibility Through Replaceable Adapters](../adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md) (D3–D7) and [ROADMAP](../../ROADMAP.md) (M2a).

| Taskalisk module | Role in Taskalisk | Verified key symbols |
| --- | --- | --- |
| `crates/issue-dag-gh/src/gate.rs` | Bounded GraphQL reads of PR metadata, comments, head checks, and required checks | `PullRequestGate`, `HeadCheck`, `CheckKind`, `CheckState`, `GateComment`, `GATE_PAGE` (100), `GATE_COMMENT_CAP` (1000) |
| `crates/taskalisk/src/gate.rs` | Pure evidence reporting (`taskalisk.merge_gate` 1.0.0), trust resolution, latest-run selection, head re-read | `Request`, `Trust`, `Permissions`, `Review`, `Chosen`, `TRUSTED_PERMISSIONS`, `line`, `review` |
| `crates/taskalisk/src/gate/receipt.rs` | Fail-closed marker-block parser for `taskalisk.review_receipt` 1.0.0 and 1.1.0 | `Receipt`, `Parsed`, `Block`, `DECISIONS`, `SCOPES`, `parse` |
| `crates/taskalisk/src/admit.rs` | Candidate-head merge admission (`taskalisk.merge_admission` 1.0.0) over `gate` inputs | `Arguments`, `complete`, `without`, `admit`, `line`, refusal codes |

_Table 1. Taskalisk source modules inspected read-only to ground the M2a adapter and shadow consumer. No changes were made to the Taskalisk repository._

All Axio-side integration code lives exclusively inside [`crates/axio-adapters/src/taskalisk.rs`](../../crates/axio-adapters/src/taskalisk.rs) and is tested offline in [`crates/axio-adapters/tests/taskalisk_shadow.rs`](../../crates/axio-adapters/tests/taskalisk_shadow.rs), leaving `axio-core` completely free of Taskalisk knowledge.

## Verified Taskalisk Observation Inventory

Taskalisk separates raw GitHub evidence collection (`PullRequestGate` and `taskalisk gate`) from candidate-head admission evaluation (`taskalisk admit`). Both commands read GitHub only, re-read the PR head SHA after all other reads to detect head movement, and never merge or authorize a merge.

```mermaid
flowchart LR
    GH["GitHub GraphQL (bounded pages)"] --> PRG["PullRequestGate (issue-dag-gh)"]
    PRG --> GATE["taskalisk gate (taskalisk.merge_gate 1.0.0)"]
    PRG --> ADMIT["taskalisk admit (taskalisk.merge_admission 1.0.0)"]
    PRG --> ADAPTER["axio-adapters::taskalisk::normalize_taskalisk_snapshot"]
    ADAPTER --> CORE["axio-core::evaluate (MergeReceipt / EvaluationError)"]
    ADMIT --> SHADOW["ShadowConsumer::compare"]
    CORE --> SHADOW
    SHADOW --> AUDIT["ShadowComparisonRecord (authoritative == legacy, authorizes_merge: false)"]
```

_Figure 1. Shadow-mode data flow from shared Taskalisk observations to legacy admission and Axio evaluation. The shadow consumer records comparisons without altering legacy authority or granting merge authorization._

### `PullRequestGate` and `HeadCheck` (`crates/issue-dag-gh/src/gate.rs`)

`PullRequestGate` captures all pull-request evidence for a single head SHA using bounded GraphQL queries (`GATE_PAGE = 100`, `GATE_COMMENT_CAP = 1000`). If any list exceeds its bound, `issue-dag-gh` returns `GhError::ListLimitReached` and refuses to emit a partial gate report.

| Struct | Field | Type | Verified semantics |
| --- | --- | --- | --- |
| `PullRequestGate` | `head` | `String` | Head commit SHA (`headRefOid`) every other input must belong to |
| `PullRequestGate` | `author` | `Option<String>` | Pull request author login (`name[bot]` for bots, `None` for deleted account) |
| `PullRequestGate` | `base` | `String` | Base branch ref name (`baseRefName`) |
| `PullRequestGate` | `state` | `String` | Pull request state (`OPEN`, `CLOSED`, `MERGED`) |
| `PullRequestGate` | `draft` | `bool` | Whether the pull request is a draft |
| `PullRequestGate` | `cross_repository` | `bool` | Whether the head resides in another repository (fork); sets `ci_trusted = !cross_repository` |
| `PullRequestGate` | `mergeable` | `String` | GitHub mergeability (`MERGEABLE`, `CONFLICTING`, `UNKNOWN`) |
| `PullRequestGate` | `open_review_requests` | `u64` | Count of pending review requests |
| `PullRequestGate` | `unresolved_threads` | `u64` | Count of unresolved review threads |
| `PullRequestGate` | `comments` | `Vec<GateComment>` | Chronological PR comments (`author`, `bot`, `body`, `hidden`, `edited`) |
| `PullRequestGate` | `checks` | `Vec<HeadCheck>` | All check runs and status contexts reported on the head commit SHA |
| `PullRequestGate` | `required` | `BTreeSet<(String, Option<u64>)>` | Base branch required checks, optionally pinned to an app database ID |
| `HeadCheck` | `name`, `app`, `kind`, `state`, `at` | `String`, `Option<u64>`, `CheckKind`, `CheckState`, `Option<String>` | Check identity, app ID, `CheckRun`/`Status`, `Passed`/`Pending`/`Failed`, ISO-8601 start/create timestamp |

_Table 2. Verified observation fields in `PullRequestGate` and `HeadCheck`. Every field is read-only evidence scoped to one head commit._

### Review Receipts and Gate Output (`crates/taskalisk/src/gate.rs` and `gate/receipt.rs`)

`taskalisk gate` parses marker-block comments (`<!-- taskalisk.review_receipt -->`) into `Receipt` values with unique JSON keys, rejecting edited, hidden, malformed, or untrusted-author receipts. Its emitted `taskalisk.merge_gate` 1.0.0 event explicitly hardcodes `"authorizes_merge": false` and reports `review.status` as `"current"`, `"stale"`, `"missing"`, or `"unsettled"` (fail-closed when a trusted reviewer posts a later unreadable receipt).

| Symbol | Verified values / fields | Fail-closed rule |
| --- | --- | --- |
| `Receipt` | `head`, `decision`, `scope: Option<String>`, `open_findings: Option<u64>` | Rejects duplicate JSON keys, wrong PR ref, malformed marker layout |
| `DECISIONS` | `READY`, `CHANGES_REQUIRED`, `INVESTIGATION_REQUIRED`, `BLOCKED`, `REFERRAL` | Only `READY` can satisfy admission |
| `SCOPES` | `full`, `delta` (1.1.0); `None` (1.0.0) | `admit` requires `scope == Some("full")` and `open_findings == Some(0)` |
| `TRUSTED_PERMISSIONS` | `write`, `maintain`, `admin` (plus explicit `--trust` entries) | Bots are trusted only when explicitly allowlisted; deleted accounts never |
| `taskalisk.merge_gate` | `"authorizes_merge": false`, `ci_trusted`, `review`, `checks`, `required_missing` | Head re-read mismatch aborts with `gate.head_moved` |

_Table 3. Verified review receipt and merge-gate evidence rules in Taskalisk. Neither `gate` nor `admit` ever authorizes a merge._

### Legacy Admission Semantics (`crates/taskalisk/src/admit.rs`)

`taskalisk admit` evaluates the `PullRequestGate` snapshot against `--head SHA`, optional `--require-reviewer` roster entries, and `--check` exclusions (so an admission check does not gate itself), then re-reads `head_now`. It emits `taskalisk.merge_admission` 1.0.0 with `admitted: refusals.is_empty()` and exits `0` when admitted, `1` when refused, or `2` on read error.

| Refusal code | Trigger condition in `admit.rs` |
| --- | --- |
| `head_mismatch` | `observed.head != arguments.head` |
| `head_moved` | `head_now != observed.head` |
| `not_open`, `draft` | `gate["state"] != "open"` or `observed.draft` |
| `review_not_current` | `gate["review"]["status"] != "current"` |
| `review_not_ready`, `review_scope_undeclared`, `review_delta_only`, `review_findings_open` | Current receipt lacks `decision == "READY"`, `scope == Some("full")`, or `open_findings == Some(0)` |
| `required_review_pending` | Any `--require-reviewer` lacks their own complete full-scope `READY` receipt |
| `ci_untrusted`, `ci_not_passed` | `cross_repository` is true or gating CI state is not `"passed"` |
| `unresolved_threads`, `open_review_requests`, `conflicting` | `unresolved_threads > 0`, `open_review_requests > 0`, or `mergeable == "conflicting"` |

_Table 4. Complete inventory of legacy refusal codes verified in `crates/taskalisk/src/admit.rs`. Every refusal reflects a concrete observation predicate._

## Mapping to Axio `MergeInput` and Shadow Isolation Rules

The Axio adapter (`crates/axio-adapters/src/taskalisk.rs`) translates `TaskaliskObservationSnapshot` into a normative `axio_core::MergeInput` bundle without collapsing raw evidence into the legacy `admitted` boolean. `ShadowConsumer::compare` then classifies the shadow Axio outcome against `LegacyAdmissionOutcome` while enforcing strict shadow isolation.

| Taskalisk snapshot field | Axio `MergeInput` / `ShadowComparisonRecord` mapping | Fail-closed invariant |
| --- | --- | --- |
| `repository`, `pull_request`, `base_ref`, `base_sha`, `head_sha`, `integration_sha` | `Subject` fields and deterministic `taskalisk_subject_id` | Non-empty strings and `pull_request >= 1` required |
| `collection_complete` and `head_sha == head_now_sha` | `CollectionState::Complete` vs `CollectionState::Incomplete` | Incomplete capture or head movement never becomes `"complete"` |
| `checks` (`TaskaliskHeadCheck`) | `obligation: "ci"`, `outcome`: `Passed -> "success"`, `Failed -> "failure"`, `Pending -> "pending"` | `cross_repository: true` namespaces producer as `untrusted-cross-repo:<producer>` so fork CI never matches trusted producers |
| `review_receipts` (`TaskaliskReviewReceipt`) | `obligation: "review"`, bound to exact `receipt.head_sha` | Only `READY` + `Full` + `open_findings == Some(0)` maps to `"approved"`; `Delta`, `Undeclared`, or open findings emit non-positive outcomes |
| `threads` (`TaskaliskThreadSummary`) | `obligation: "conversations_resolved"` | `unresolved_count > 0` maps to `"unresolved"`; `open_review_requests > 0` maps to `"open_review_requests"`; incomplete maps to `"incomplete"` |
| `ShadowConsumer::compare` | `Agreement`, `Disagreement`, `AxioUnavailable`, `AxioEvaluationError`, `AxioMalformedReceipt` | `authoritative_eligible == legacy.eligible` and `authorizes_merge == false` in every branch |

_Table 5. Normative mapping from Taskalisk observations to Axio v1 bundles and shadow comparison classifications. No shadow failure, refusal, malformed receipt, or disagreement can alter legacy authority._

Because `normalize_taskalisk_snapshot` emits standard `axio_core::MergeInput` bundles with no Taskalisk-only extensions in `axio-core`, any independently constructed non-Taskalisk `MergeInput` carrying equivalent subject, policy, context, and observations produces byte-identical canonical receipt bytes (HEXAGON Laws III and VI).
