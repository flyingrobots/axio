---
title: Taskalisk standalone real-world demonstration (D2 Stage A)
subtitle: Eight offline standalone steps on real merged flyingrobots/taskalisk pull requests
summary: An unfamiliar-operator walkthrough demonstrating Axio standalone on two real merged flyingrobots/taskalisk pull requests (#538 and #539) with zero companion tools and zero network access during replay.
type: tutorial
audience: engineers evaluating Axio standalone on real repository merge evidence
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T20:00:00Z
updated: 2026-12-15T01:20:00-08:00
related: [flyingrobots/axio#46, ../../docs/quickstart.md, ../../docs/adr/0001-m0-3-minimum-contract.md, ../../contracts/v1/README.md]
---

# Taskalisk standalone real-world demonstration (D2 Stage A)

This directory retains a complete, sanitized, real-world standalone demonstration of Axio against two merged pull requests from `flyingrobots/taskalisk` (`#538` and `#539`). An unfamiliar operator can replay all eight standalone steps completely offline using only the `axio` binary built from this repository—no Taskalisk CLI, no SLAPS, no Wesley, and no network access are required during replay.

> [!IMPORTANT]
> This demonstration is strictly read-only shadow evidence. No production enforcement, branch-protection replacement, or live merge authorization is performed or authorized.

## Captured real pull requests

Read-only metadata was collected from the public GitHub REST and GraphQL APIs for two merged `flyingrobots/taskalisk` pull requests targeting `main`. Table 1 summarizes their exact merge subject coordinates and retained artifacts.

| PR | Directory | Base SHA | Head SHA | Integration SHA | Baseline eligibility | Counterfactual eligibility |
| --- | --- | --- | --- | --- | --- | --- |
| `#538` | [pr-538/](pr-538/bundle.json) | `d7e42f199d40fb21f9949d73f75b6e7316d63a60` | `eefc7193554c000f7e48de32c29a2c51242a3a85` | `e88480f889c97345414e7088d1cfc46ceea6dd95` | `true` (`ci`, `conversations_resolved`) | `false` (`review: unknown`) |
| `#539` | [pr-539/](pr-539/bundle.json) | `12ba93eb5401531ae6e64ca948bbb273ac5b8649` | `19cb35545e9d8cd494c357c7d6b627f23c8c8721` | `1144e7f5e8ef06a0e08c3ecb6d5fbfa47643ddf1` | `true` (`ci`, `conversations_resolved`) | `false` (`review: unknown`) |

_Table 1. Real merged `flyingrobots/taskalisk` pull requests captured for offline standalone replay._

On `pr-538`, the retained bundle also preserves two real review observations from GitHub: a dismissed bot review (`review-6328592786`) on a prior commit (`ffcb35e4dac4f07ee13e75b7fb8c0f7b03298ad9`) and a `commented` review (`review-6329102896`) on the merged head. Neither falsely satisfies the `review` obligation when the counterfactual policy is applied.

## Prerequisites

Build the standalone `axio` binary once from the repository root:

```bash
cargo build --locked
```

_Listing 1. Build the standalone `axio` binary._

Every command below runs offline against local JSON files and works with a cleared environment (`env -i`).

## The eight standalone steps

The walkthrough below uses `pr-538`; substitute `pr-539` to replay the second real pull request identically.

### Step 1: Retain the sanitized merge input bundle

Each PR directory retains a schema-valid `axio.merge.input/1` bundle ([pr-538/bundle.json](pr-538/bundle.json) and [pr-539/bundle.json](pr-539/bundle.json)) capturing the exact merge subject (`repository`, `pull_request`, `target`, `base`, `head`, `integration`), all ten `github-actions` CI check runs, review-thread resolution state, and sanitized review observations. Supporting GitHub API provenance is retained alongside each bundle in [pr-538/evidence.json](pr-538/evidence.json) and [pr-539/evidence.json](pr-539/evidence.json).

Per ADR 0001 Decision 9 (D1.4 initial live pilot policy), both bundles keep `policy.exception_allowed: false` and `context.trusted_grant_issuers: []`.

### Step 2: Identify the authoritative policy and explicit evaluation context

The baseline shadow policy ([the baseline Taskalisk policy](policy-baseline.json), `taskalisk-shadow-baseline/1`) requires `ci` (nonwaivable) and `conversations_resolved` under `axio.merge.eval/1`. The explicit `context` inside each bundle binds `evaluation_tick` to the pull request's merge timestamp, defines a one-hour freshness window (`[window_start_tick, window_end_tick]`), and enumerates `trusted_producers` explicitly with zero ambient clocks or keys.

### Step 3: Evaluate the retained merge bundle

Run `axio evaluate` offline to produce the canonical RFC 8785 decision receipt:

```bash
target/debug/axio evaluate \
  --bundle examples/taskalisk-standalone-demo/pr-538/bundle.json \
  --out /tmp/pr-538-receipt-baseline.json
```

_Listing 2. Evaluate the `pr-538` baseline bundle (exits `0`, `effective_eligibility: true`)._

The output matches [pr-538/receipt-baseline.json](pr-538/receipt-baseline.json) byte-for-byte (canonical digest `e1e304d7e0f6a097b72adb8b2f465759fb03610e84db50967a4d4b7d957a1591`).

### Step 4: Verify the canonical receipt offline

Replay the bundle against the retained receipt to verify exact byte-for-byte reproduction with zero network access:

```bash
target/debug/axio verify \
  --bundle examples/taskalisk-standalone-demo/pr-538/bundle.json \
  --receipt examples/taskalisk-standalone-demo/pr-538/receipt-baseline.json
```

_Listing 3. Offline byte-for-byte verification of the baseline receipt (exits `0`, `"verified":true`)._

Passing offline verification confirms that the retained bundle reproduces every digest and obligation field in `receipt-baseline.json`.

### Step 5: Explain the decision from the receipt

Render either structured JSON or a concise `--human` explanation directly from the canonical receipt without reading external state:

```bash
target/debug/axio explain \
  --receipt examples/taskalisk-standalone-demo/pr-538/receipt-baseline.json \
  --human
```

_Listing 4. Explain `pr-538/receipt-baseline.json` with exact obligation and evidence IDs (exits `0`)._

The explanation cites each satisfying `github-actions` check identity directly from the verified receipt without network calls.

### Step 6: Define a counterfactual policy changing one obligation

The counterfactual policy ([the review-gated counterfactual policy](policy-counterfactual.json), `taskalisk-shadow-with-review/1`) adds one required obligation—`review`—while keeping `ci`, `conversations_resolved`, `exception_allowed: false`, and `nonwaivable: ["ci"]` unchanged.

Evaluating [pr-538/bundle-counterfactual.json](pr-538/bundle-counterfactual.json) (which shares the exact same `subject`, `context`, `observations`, and `grant` as `bundle.json`) emits a valid negative receipt (exit code `1`) that reproduces [pr-538/receipt-counterfactual.json](pr-538/receipt-counterfactual.json) byte-for-byte:

```bash
target/debug/axio evaluate \
  --bundle examples/taskalisk-standalone-demo/pr-538/bundle-counterfactual.json \
  --out /tmp/pr-538-receipt-counterfactual.json
```

_Listing 5. Evaluate the counterfactual bundle (exits `1`, valid negative receipt with `review: unknown`)._

Exit code `1` distinguishes this valid negative decision (`effective_eligibility: false`) from a malformed-input error (`2`).

### Step 7: Compare policies counterfactually without rerunning CI or reviews

Run `axio diff-policy` directly on the baseline bundle against `policy-counterfactual.json` without mutating any original receipt and without rerunning CI or reviews:

```bash
target/debug/axio diff-policy \
  --bundle examples/taskalisk-standalone-demo/pr-538/bundle.json \
  --to-policy examples/taskalisk-standalone-demo/policy-counterfactual.json
```

_Listing 6. Counterfactual policy diff showing `effective_eligibility_changed: true` and `unestablished_obligations: ["review"]` (exits `0`)._

The output reproduces [pr-538/diff-report.json](pr-538/diff-report.json) byte-for-byte, keeping `evidence_manifest_digest` identical (`c82dba705285afb2a19730c023da25e049c2874764b19c7023388fc6c988b19c`) across both outcomes.

### Step 8: Retain both receipts, the diff report, and supporting evidence

Every artifact for both pull requests is retained under this directory (indexed in Table 2) and verified offline by [tests/d2_stage_a_standalone_demo.rs](../../tests/d2_stage_a_standalone_demo.rs):

| Group | Retained files |
| --- | --- |
| Policies | [policy-baseline.json](policy-baseline.json), [policy-counterfactual.json](policy-counterfactual.json) |
| PR `#538` | [pr-538/bundle.json](pr-538/bundle.json), [pr-538/bundle-counterfactual.json](pr-538/bundle-counterfactual.json), [pr-538/receipt-baseline.json](pr-538/receipt-baseline.json), [pr-538/receipt-counterfactual.json](pr-538/receipt-counterfactual.json), [pr-538/diff-report.json](pr-538/diff-report.json), [pr-538/evidence.json](pr-538/evidence.json) |
| PR `#539` | [pr-539/bundle.json](pr-539/bundle.json), [pr-539/bundle-counterfactual.json](pr-539/bundle-counterfactual.json), [pr-539/receipt-baseline.json](pr-539/receipt-baseline.json), [pr-539/receipt-counterfactual.json](pr-539/receipt-counterfactual.json), [pr-539/diff-report.json](pr-539/diff-report.json), [pr-539/evidence.json](pr-539/evidence.json) |

_Table 2. Complete inventory of retained policies, bundles, receipts, counterfactual diffs, and API provenance for `pr-538` and `pr-539`._

Run the automated clean-environment verification suite offline with:

```bash
cargo test --test d2_stage_a_standalone_demo --locked
```

_Listing 7. Verify schema conformance, clean-environment byte-for-byte replay, link integrity, and sanitization._

Running Listing 7 validates the retained Step 1–2 subject and policy fixtures in-process and executes the `axio` CLI commands for Steps 3–8 in an isolated temporary directory via `Command::env_clear()` (this walkthrough is agent-written and ready for human review).
