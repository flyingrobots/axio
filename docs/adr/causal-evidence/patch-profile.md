---
title: Ratify the interactive patch profile and disposition table
summary: Decide the six mandatory patch obligations, three-polarity disposition table, per-challenge grant authority, normative four-step aggregation ladders, Desk RFC 0020 Gate G3 reconciliation, and frozen merge/release preservation for flyingrobots/axio#136.
type: decision
visibility: public
status: accepted
created: 2026-12-30T19:00:00Z
updated: 2026-12-30T19:00:00Z
related: [flyingrobots/axio#134, flyingrobots/axio#135, flyingrobots/axio#136, flyingrobots/axio#138, flyingrobots/axio#143, ../../rfc/causal-evidence/patch-acceptance.md, ../../rfc/causal-evidence/README.md, boundary.md, ../../../ROADMAP.md]
---

# Ratify the interactive patch profile and disposition table

**Accepted (2026-12-30) — interactive patch acceptance profile and disposition table ratified for `flyingrobots/axio#136` (`A02`).** Adopt the non-PR, offline patch profile specification in [the interactive patch acceptance RFC](../../rfc/causal-evidence/patch-acceptance.md): bind six mandatory obligations over the [causal kernel boundary](boundary.md), freeze the three-polarity disposition table and per-challenge grant rules, standardize the four-step aggregation ladders within and across keys, reconcile every transferred Gate G3 case from Desk RFC 0020 with zero semantic drift, and keep existing merge and release evaluators byte-for-byte unchanged.

## Context and decision

Desk RFC 0020 defined interactive patch evaluation where technical verifiers, multi-device reviewers, and blocking counterexample challenges interact asynchronously over a frozen review frontier. Following [the causal kernel boundary decision](boundary.md) (`flyingrobots/axio#134`) and Desk's [Gate G3 transfer manifest](https://github.com/flyingrobots/desk/blob/90bec05248741b97cfe6c19cbd80f028c6473054/docs/rfcs/0020-g3-transfer-manifest.md) (`flyingrobots/desk#150`, commit `90bec05248741b97cfe6c19cbd80f028c6473054`), Axio owns the normative acceptance rules while Desk owns evidence capture, snapshot reconciliation, and UI presentation.

We adopt six binding profile rulings for `axio.patch.eval/1`:

- **Six mandatory obligations with zero v1 exceptions:** Every evaluation checks `Source binding`, `Reproduction`, `Behavioral contract`, `Attribution`, `Review`, and `Challenges` under recipient-selected anchors (`axio.patch.input/1`); only six `Met / evidence.satisfied` results yield a favorable advisory receipt (`axio.patch.receipt/1`), and invalid inputs fail before aggregation with `axio.patch.error/1`.
- **Three-polarity disposition table and commentary exclusion:** `Review` maps `approved -> Positive`, `changes_requested -> Adverse`, and `withdrawn -> Neutral`; `Challenges` maps `blocking_contested -> Adverse`, `accepted -> Positive` (self-only), `dismissed with reason -> Positive` (self-or-grant with mandatory non-empty reason), and `withdrawn -> Neutral`. `Comment` and `Response` are commentary only, never dispositions, and are excluded from `V_P` and `V_C` while preserving transitive causal ancestry (Round 7 `F-3`).
- **Explicit grant authority and disposition-kind isolation:** Cross-principal clearance requires both the `dismissed with reason` disposition kind (with a non-empty reason) and a per-challenge grant in the pinned recipient policy at evaluation time. Ordinary `accepted` clears only the producer's own `Adverse` objections even when the producer holds a grant; a later same-producer `Positive` supersedes an earlier one and recomputes eligibility from the later disposition kind (`aA bD0 bP1 -> Failed`, Round 7 `F-1`); and adding or revoking a grant takes effect immediately on reevaluation without rewriting history.
- **Per-objection clean-vs-contested rescue and conservative v1 `Review` concurrency:** Same-producer concurrent retraction (`{Positive || Neutral}` or `{Positive || Adverse}`) contests only that clearance rather than deadlocking the challenge, allowing clean authorized rescue (`CX1`–`CX3`) while preserving fresh subsequent dissent (`Attack D -> Failed`) and restoring objections upon withdrawal (`1E -> Failed`) unless another clean active authorized clearance survives. In `Review`, every event in `V_P` MUST belong to principal `P` (closing PR #144 follow-up `F-10`), and incomparable conflicting maxima or historical `Neutral || active Positive` remain `Unknown / evidence.contradiction` in v1 until merged by a common successor (Round 7 `F-2`).
- **Normative four-step precedence within challenges, across keys, and across obligations:** Within a `challenge_id`, objections resolve before consulting required reruns so a contested unresolved challenge with a failed rerun stays `Unknown / evidence.contradiction` while retaining the failed rerun diagnostic (Round 7 `F-5`). Across `Review` principals (requiring `1 <= k <= |E|`, `mandatory ⊆ E`, and author exclusion per Round 7 `F-4`), across `challenge_id`s, and across the six obligations, apply `Failed / evidence.adverse` > `Unknown / evidence.contradiction` > `Unknown / evidence.missing` > `Met / evidence.satisfied` while preserving all subordinate diagnostics. Optional absent or `Neutral` reviewers never turn `k`-of-`n` into unanimity, whereas unmet quorum, absent mandatory reviewers, missing required challenge inventory, or missing reruns yield `Unknown / evidence.missing` and never pass by vacuity.
- **Zero-drift Gate G3 reconciliation and frozen baseline preservation:** All ten numbered fixture families (`1`–`10`), all fourteen non-numbered controls, and Round 7 edge-seam follow-ups (`F-1`–`F-5`) from Desk RFC 0020 (`f670fa46a2bab4b32723f302803f572c97aaf50a`) are preserved without semantic divergence, and existing `merge/1`, `release/1`, and `docs/m0/` baselines remain untouched.

These rulings lock down the exact profile semantics required by downstream wire schema and evaluator issues (`flyingrobots/axio#138`–`#143`) without authorizing production enforcement, live publication, or automated installation.

## Options and trade-offs

Three semantic choices required explicit adjudication to prevent silent overrides, deadlocks, or precedence ambiguity across keys.

| Choice area | Adopted ruling | Rejected alternative | Trade-off |
| --- | --- | --- | --- |
| Grant-holder ordinary `accepted` and `bD0 -> bP1` | Ordinary `accepted` clears only own objections; later `Positive` recomputes eligibility from its own kind (`F-1`) | Inherit prior `dismissed with reason` authority across later `accepted` events | Requires explicit `dismissed with reason` for cross-principal supersession, preventing accidental override of another reviewer's objection |
| Contested unresolved challenge with failed rerun | Resolve objections first: stay `Unknown / evidence.contradiction` at that key while retaining `rerun.failed` (`F-5`) | Let failed rerun overwrite intra-key contradiction with `Failed` | Preserves the distinction between a definitively resolved objection with a failing rerun and an unmerged clearance split; a second failed challenge still outranks it at aggregate level |
| Historical `Neutral \|\| active Positive` in `Review` | Keep literal v1 rule: fail closed to `Unknown / evidence.contradiction` until a common successor merges both branches (`F-2`) | Restrict `Neutral` concurrency checks to maximal events only | Slightly more conservative on unmerged multi-device histories in exchange for zero silent loss of concurrent withdrawals before a dedicated v2 review |

_Table 1. Key semantic rulings and trade-offs adopted for `axio.patch.eval/1`._

Each ruling favors fail-closed auditability and exact replay over implicit heuristics, keeping future relaxations behind explicit versioned profile revisions.

## Frozen merge and release baselines

Ratifying the interactive patch profile makes zero modifications to existing merge, release, or M0 corpus paths, and `axio.patch.eval/1` MUST NEVER fall back to or dispatch into `axio.merge.*` or `axio.release.*`.

| Baseline path | Git blob SHA-1 | File SHA-256 | Freeze status |
| --- | --- | --- | --- |
| `crates/axio-core/src/eval.rs` | `41b5dca598d7ab3d130e4eb7c1f383e4459adf85` | `004f5ab65e3939116202cad387e1adaa5a54d3d11d6c87ecc77efe06cb7a6948` | Verified unchanged |
| `crates/axio-core/src/release.rs` | `0531bf165508a80b1b7df05060639cab7f35973f` | `f58ec6997108a245ca906205f7d3d8e9c209566094481ef8f8d05671352fba36` | Verified unchanged |
| `docs/m0/` frozen corpus | Tracked by `tests/m0_manifest.rs` | Verified by `cargo test --workspace --locked` and `cargo run --locked -- check --human` | Verified unchanged |

_Table 2. Frozen merge, release, and M0 corpus baselines preserved across patch profile ratification._

Both [the patch profile disposition tests](../../../tests/patch_profile_disposition.rs) and [the causal kernel boundary tests](../../../tests/causal_kernel_boundary.rs) enforce these SHA-256 digests on every workspace test run.

## Offline verification controls

Reproduce all offline profile disposition, grant-change, concurrent-rescue, aggregation-precedence, documentation hygiene, and frozen baseline checks from the repository root:

```sh
cargo test --locked --test patch_profile_disposition
cargo test --locked --test doc_hygiene
cargo test --locked --test causal_kernel_boundary
cargo test --locked --test m0_manifest
cargo run --locked -- check --human
```

_Listing 1. Reproduce offline patch profile verification and frozen baseline checks for `flyingrobots/axio#136`._

These tests validate the normative single-key and multi-key profile rules via an in-memory reference oracle and check RFC/ADR/index consistency; wire schemas (`flyingrobots/axio#138`), bounded graph encoding (`flyingrobots/axio#135`), pure reachability (`flyingrobots/axio#137`), production Rust evaluators (`flyingrobots/axio#139`–`#142`), and full G3 corpus replay (`flyingrobots/axio#143`) remain downstream implementation gates.

## Ratification and rollout boundaries

On `2026-12-30`, James Ross ratified and approved the interactive patch acceptance profile and disposition table for `flyingrobots/axio#136` (`A02`). Assign the next available ADR number if published into a numbered series. Ratification adopts [the interactive patch acceptance RFC](../../rfc/causal-evidence/patch-acceptance.md) as the normative specification for downstream Axio implementation issues (`flyingrobots/axio#138`–`#143`) and Desk consumer adoption (`flyingrobots/desk#151`–`#156`), while keeping human editorial review pending and leaving production enforcement, live publication, installation, and existing merge/release authorization unchanged.

Keep `axio.patch.eval/1` strictly offline and advisory behind its explicit versioned entry point. If a conformance mismatch appears during implementation or corpus replay, disable the patch profile entry point, retain original evidence and receipts, and refuse unsupported versions without ever falling back to `eval.rs` or `release.rs`.
