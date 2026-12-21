---
title: Evaluate and replay offline distribution observations
summary: Trace synthetic observations to release v1 decisions and verify both eligible and ineligible results from the original evidence.
type: how-to
visibility: public
created: 2026-12-20T17:57:31-08:00
updated: 2026-12-20T19:04:00-08:00
---

# Evaluate and replay offline distribution observations

A refusal with the expected diagnostic can still fail. In the [complete report](fixtures/complete/record.json), observation 11 leaves protected state unchanged. Change only its `after` value to `planned` and expected row 19 fails. Submit both versions at the same attempt and the row stays disputed. Both negative decisions withhold eligibility.

Use the [outcome table](#2-read-the-outcome) to interpret a fresh assessment. To check a past result at its original evaluation time, [replay the retained evidence](#4-replay-a-historical-decision).

## 1. Run the controls

From the repository root, use the pinned Rust toolchain and a populated Cargo cache. The [projection tests](../../../crates/axio-adapters/tests/distribution_projection.rs) supply the synthetic inputs directly. The [binding tests](../../../crates/axio-adapters/tests/distribution_binding.rs) cover the original, stricter entry point.

```bash
set -euo pipefail
cargo test --offline --locked -p axio-adapters --test distribution_binding --test distribution_projection
```

_Listing 1.1. Runnable offline checks. The projection suite compares all 30 expected rows, each projected input and the canonical receipt bytes with both saved AX01 examples._

Check that both suites passed with zero ignored tests. If a saved result differs, compare the original record and independent pins with the [fixture reconstruction steps](fixtures/README.md#4-reconstruct-the-projection) before inspecting the family summary.

## 2. Read the outcome

Call [`evaluate_distribution`](../../../crates/axio-adapters/src/distribution/projection.rs) with the same independent `TrustedCapture` and `DistributionFiles` used for [binding](binding.md#2-supply-independent-inputs). Retain those inputs with the result. The adapter verifies the original bytes, joins the matrix and projects family observations. The [existing release evaluator](../../../crates/axio-core/src/release.rs) computes both eligibility fields.

| Synthetic observation | Key disposition | Family in the receipt |
| --- | --- | --- |
| Correct refusal diagnostic and unchanged state, other keys met | `Met` | `met` |
| Matching diagnostic with an unexpected write, or the wrong diagnostic | `Failed` | `failed` |
| Operation fails after successful installation, isolation and preview | `Failed` | `failed` |
| Windows missing from the reported inventory with all payloads independently available | `InventoryMismatch` | Inventory `failed`. Absent platform controls leave their families `unknown` |
| Distinct current records for the same key | `Conflict` | `unknown` unless another key in the family fails |
| Missing observation, incomplete latest attempt or unrecognized latest outcome | `Missing`, `Incomplete` or `Unrecognized` | `unknown` unless another key in the family fails |
| Policy excludes vendor approval | `Excluded` with issuer and reason | Vendor coverage still applies. No new receipt state |
| Missing payload, mismatched capture or unsupported revision | Operational error | No receipt |
| Contradictory success template or a projected input exceeding 16 MiB | Operational error | No receipt |

_Table 2.1. The AX03 truth table distinguishes confirmed adverse facts, unresolved evidence, authorized exclusions and faults that prevent evaluation._

A pinned template can name states and diagnostics. It must still describe the scenario. Refusal and preview preserve state. Creation changes it. Installation runs outside the workspace, and installed creation uses the package. Successful operations exit with zero. Isolation hides the forbidden tool and detects its deliberate injection. Regeneration requires at least two clean runs, all matching, with an unchanged checkout. Governance counts must be zero, including the vendor count under this exclusion.

If the policy expects outside installation and the observation shows inside installation, the key fails. If the policy itself calls inside installation a success, evaluation stops with a policy error. The adapter also measures the compact v1 representation before copying repeated strings into family claims. Both input and receipt must fit the public reader's 16 MiB limit.

Inspect `rows` in expected-key order. Each `observation_rows` list points to all matching one-based positions in the original record. The `current_rows` list keeps the first position of each byte-distinct observation at the highest attempt within that key. The adapter validates earlier attempts too. A new attempt cannot supersede another participant or platform.

A wholly absent family remains required without a family observation. A partially established family projects as `incomplete` with outcome `missing`. A separate failed key projects as `complete` with outcome `fail` while individual gaps and disputes stay visible. Each reported family uses the collector's attempt and tick and binds the full canonical record digest. Exceptions remain disabled.

## 3. Reproduce a newer attempt

The original `ax01-fixture/1` evidence has no status marker. Only the experimental evaluation path accepts the synthetic report format `ax03-record/1`. The candidate, snapshot, matrix and [release v1 contracts](../../../contracts/v1/README.md) stay unchanged. The original `bind_distribution` still refuses this report version and distinct observations for one key.

In the [attempt control](../../../crates/axio-adapters/tests/distribution_projection.rs), change the report format, copy observation 11, set the copy's attempt to 8 and tick to 18, and replace only its evidence with `{"collection":"incomplete"}` or `{"unrecognized_outcome":"deferred"}`. Each marker must be the sole evidence field. An unrecognized outcome must be a nonblank string other than `pass` or `fail` after trimming. Keep every observation on its own canonical line and use a fresh independent pin for the changed report. Either ordering leaves row 19 unknown.

These synthetic controls exercise the proposed [offline profile](eligibility.md#2-bind-and-evaluate-observations). They perform no platform execution or live authentication. The fixture has no separate preflight field. The positive prerequisites and failed operation in Table 2.1 are recorded facts in the synthetic example. No result authorizes enforcement or publication.

## 4. Replay a historical decision

AX04 can verify an ineligible decision. The [missing Windows report](fixtures/missing-windows/record.json) leaves eight required keys open. The original Windows payload still exists, so the adapter can check its bytes and reproduce both negative eligibility fields. Remove the report or the payload and full replay is incomplete.

Run the [replay tests](../../../crates/axio-adapters/tests/distribution_replay.rs) from the repository root with the same toolchain and populated Cargo cache used in section 1.

```bash
set -euo pipefail
cargo test --offline --locked -p axio-adapters --test distribution_replay
```

_Listing 4.1. Runnable offline controls. Both historical decisions reproduce. The tests also remove each of twelve required documents in turn and check that the error names it._

For a portable copy, preserve the original bytes in Table 4.1. Keep the trusted capture in independently controlled storage with the historical implementation revision. Protect confidential evidence and restrict access to the copy.

| Input to [`replay_distribution`](../../../crates/axio-adapters/src/distribution/replay.rs) | What to retain for each decision |
| --- | --- |
| `ReplayBundle.documents` | The shared [candidate](fixtures/candidate.json), [snapshot](fixtures/snapshot.json) and [expected keys](fixtures/expected-keys.json), plus `record.json`, `release-input.json` and `release-receipt.json` from one [complete](fixtures/complete/) or [missing Windows](fixtures/missing-windows/) case. Use the six base filenames as keys |
| Same document map | All six public files listed in the snapshot's `contract_files_sha256`, including the [mapping](mapping.md). Use the listed repository-relative paths as keys and the [pinned revision](fixtures/README.md#3-freeze-the-inputs) for the bytes |
| `ReplayBundle.artifacts` | All six [payloads](fixtures/artifacts/) keyed by manifest name, even when the submitted inventory omitted one |
| Separate `TrustedCapture` | The [independent subject, policy and expected-key pins](fixtures/README.md#3-freeze-the-inputs), issuer `fixture-authority`, collector `fixture-collector`, attempt 1, cut 20, no withdrawals and the original record's raw SHA-256 from Table 4.2 |

_Table 4.1. The caller supplies bytes and a historical capture. The adapter reads no checkout, clock, account or network._

The snapshot binds the policy, authority, versions and vendor approval exclusion. Evidence for individual observations is inline in the original report. Record the digest of those raw bytes at capture time. Recomputing a trusted pin from a replacement report would let the replacement define its own identity.

| Retained case | SHA-256 of original `record.json` bytes | Ordinary eligibility | Effective eligibility |
| --- | --- | --- | --- |
| Complete | `eb877ea292e0d179996db0c97259e100adf9e79bda3847de94b0195c8fdac422` | true | true |
| Missing Windows | `6d479bbbdf950d8c46b720864c71dfc998dbdc9867d4ce46477d7eba41e651a0` | false | false |

_Table 4.2. Both synthetic cases reproduce their [canonical receipt digests](fixtures/README.md#2-verify-both-receipts). The raw report digest includes whitespace and differs from the canonical record digest used in the projection._

Inspect `evaluation.rows` for the reconstructed join and `evaluation.receipt` for the artifact, policy, evidence and evaluation input digests. The adapter compares every projected field and requires the exact canonical receipt bytes. The [release v1 verifier](../../../crates/axio-core/src/release.rs) then checks the saved pair and payload digests. Its report is in `verification`. A matching pair from another report can pass v1 verification alone while failing the profile reconstruction.

Recover missing documents or payloads from the original capture if you get `ReplayError::Incomplete`. A changed report, including redacted inline evidence, fails reconstruction against its original pin. No replay error returns a decision. Keep the historical capture intact when trust, approval or time changes. Use `evaluate_distribution` with new inputs for that separate assessment. Neither result grants permission to publish.

### Colophon

OpenAI Codex prepared this guide on 20 December 2026. Human review is pending.
