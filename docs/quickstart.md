---
title: Standalone quickstart
subtitle: CI for your CI policy in four offline commands
summary: Run Axio offline on ordinary JSON files to evaluate a merge bundle, verify the canonical receipt, explain its obligations, and test a stricter policy counterfactually.
type: tutorial
audience: engineers evaluating Axio standalone without companion tools
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T18:50:00Z
updated: 2026-12-15T01:15:00-08:00
related: [flyingrobots/axio#27, ../examples/ci-for-ci-policy/bundle.json, ../examples/ci-for-ci-policy/policy-standard.json]
---

# Standalone quickstart

Axio runs completely offline on ordinary JSON files with zero network access and zero companion tools required. You do not need Taskalisk, Wesley, Baker Street, KEEP, or Parley to evaluate merge evidence, verify receipts, explain obligations, or preview a stricter policy. This walkthrough uses the checked-in files under [examples/ci-for-ci-policy/](../examples/ci-for-ci-policy/) to run "CI for your CI policy" end to end.

## Prerequisites and workspace files

The only prerequisite is a built `axio` binary from this repository and the two example JSON files. Table 1 lists the input files and the artifacts produced during the walkthrough.

| Path | Role |
| --- | --- |
| [examples/ci-for-ci-policy/bundle.json](../examples/ci-for-ci-policy/bundle.json) | Retained merge evidence bundle where CI passed under the `ci-only` policy with no independent review recorded |
| [examples/ci-for-ci-policy/policy-standard.json](../examples/ci-for-ci-policy/policy-standard.json) | Proposed `standard` policy requiring both `ci` and `review` obligations |
| `receipt.json` | Canonical RFC 8785 (JCS) decision receipt written by `axio evaluate --out` |
| `decision.intoto.json` | Normative in-toto Statement v1 envelope written by `axio evaluate --in-toto` |

_Table 1. Files used and produced by the standalone quickstart. Every artifact is an ordinary local JSON file._

Build the standalone binary once with Cargo before running the commands below.

```bash
cargo build --locked
```

_Listing 1. Build the standalone `axio` binary from the workspace root._

Once built, `target/debug/axio` works in any directory with a cleared environment.

## Step 1: Evaluate a retained merge bundle

Evaluating [the CI-only merge bundle](../examples/ci-for-ci-policy/bundle.json) checks every required obligation in its policy (`ci-only`), emits a canonical RFC 8785 receipt to stdout, and writes both the receipt and an in-toto Statement v1 envelope to disk. Because the single `ci` obligation is satisfied by fresh, complete, trusted evidence, `axio evaluate` exits with code `0`.

```bash
target/debug/axio evaluate \
  --bundle examples/ci-for-ci-policy/bundle.json \
  --out receipt.json \
  --in-toto decision.intoto.json
```

_Listing 2. Evaluate the example merge bundle and write both `receipt.json` and `decision.intoto.json`._

When a bundle is validly evaluated as ineligible, `axio evaluate` writes the negative receipt and exits with code `1`; malformed inputs or unsupported schemas emit an `axio.merge.error/1` JSON error to stderr and exit with code `2`.

## Step 2: Verify the receipt offline

Verification replays the retained bundle offline and checks that canonical re-evaluation reproduces `receipt.json` byte-for-byte. Both positive and negative receipts exit with code `0` when reproduced, while any mutated receipt, mismatched bundle, or redacted/incomplete bundle exits with code `1`.

```bash
target/debug/axio verify \
  --bundle examples/ci-for-ci-policy/bundle.json \
  --receipt receipt.json
```

_Listing 3. Verify that `receipt.json` reproduces byte-for-byte from `bundle.json`._

Exact byte-for-byte verification guarantees that retained receipts cannot drift silently from the evidence and policy that produced them.

## Step 3: Explain the decision

The `explain` subcommand turns any canonical receipt into a structured obligation-level breakdown naming each obligation ID, state, reason code, and supporting observation identity. Add `--human` to render concise prose instead of JSON.

```bash
target/debug/axio explain --receipt receipt.json --human
```

_Listing 4. Render a human-readable explanation of `receipt.json` referencing exact obligation and evidence IDs._

Every explanation is derived strictly from the receipt itself without re-reading external state.

## Step 4: Preview a stricter policy counterfactually

Before tightening branch protection or merge policy, run `diff-policy` against retained bundles to see what would change without mutating any original receipt. Comparing `bundle.json` against [the proposed standard policy](../examples/ci-for-ci-policy/policy-standard.json) shows that `effective_eligibility_changed` is `true` and flags `review` under `unestablished_obligations` because no historical review observation was collected under `ci-only`.

```bash
target/debug/axio diff-policy \
  --bundle examples/ci-for-ci-policy/bundle.json \
  --to-policy examples/ci-for-ci-policy/policy-standard.json
```

_Listing 5. Compare a single retained bundle against the proposed `standard` policy without modifying `receipt.json`._

To evaluate an entire directory of retained `*.json` bundles at once, pass `--batch <dir>` instead of `--bundle <file>`.

## Exit codes

Every standalone subcommand uses the same deterministic exit-code contract, summarized in Table 2.

| Exit code | Meaning |
| --- | --- |
| `0` | Eligible receipt (`evaluate`), byte-for-byte reproduction (`verify`), valid explanation (`explain`), or valid comparison (`diff-policy`) |
| `1` | Valid negative receipt (`evaluate`), or receipt mismatch, tampered receipt, or incomplete/redacted bundle (`verify`) |
| `2` | Evaluation error, malformed JSON, unsupported schema or semantics, or resource limit exceeded (including inputs over 16 MiB) |
| `3` | Invalid CLI flags or usage error |
| `4` | Local filesystem I/O error (missing or unreadable file, or write failure) |

_Table 2. Deterministic exit codes for standalone Axio subcommands._

Distinguishing negative receipts (`1`) from evaluation errors (`2`), usage errors (`3`), and I/O failures (`4`) lets automation handle every outcome without scraping stderr prose.

## Verifiable release acceptance (M3)

Axio also supports cycle-free release acceptance bound to exact artifact bytes on disk and three-fact publication reconciliation using the checked-in bundle under [examples/release-acceptance/](../examples/release-acceptance/).

```bash
# 1. Evaluate a release bundle and emit both canonical receipt and in-toto Statement v1 envelope
target/debug/axio evaluate-release \
  --bundle examples/release-acceptance/release-input.json \
  --out release-receipt.json \
  --in-toto release-receipt.intoto.json

# 2. Verify exact artifact bytes on disk and canonical receipt replay
target/debug/axio verify-release \
  --bundle examples/release-acceptance/release-input.json \
  --receipt release-receipt.json \
  --artifacts-dir examples/release-acceptance/artifacts

# 3. Independently replay release evaluation and verify exact artifact bytes with Python 3 stdlib only
python3 contracts/v1/verify_release_independent.py \
  --bundle examples/release-acceptance/release-input.json \
  --receipt release-receipt.intoto.json \
  --artifacts-dir examples/release-acceptance/artifacts

# 4. Reconcile eligibility, publication authorization, and observed target publication
target/debug/axio reconcile-release \
  --receipt release-receipt.json \
  --authorization examples/release-acceptance/authorization.json \
  --publication examples/release-acceptance/publication-published.json
```

_Listing 6. Evaluate, verify exact artifact bytes, independently verify offline, and reconcile release publication outcomes._

Release eligibility (`eligible`), publication authorization (`authorized`), and observed target availability (`published`) remain three strictly distinct facts in `reconcile-release`: an eligible release that is unauthorized or refused by the target registry always reports `"published":false` (this tutorial is agent-written and ready for human review).
