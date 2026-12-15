---
title: Verifiable release acceptance example
summary: Runnable M3 release acceptance bundle demonstrating exact-byte artifact binding, independent Python 3 downstream verification, and three-fact publication reconciliation.
type: tutorial
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T19:15:00Z
updated: 2026-12-15T01:20:00-08:00
related: [flyingrobots/axio#31, ../../contracts/v1/README.md, ../../docs/quickstart.md]
---

# Verifiable release acceptance example

This directory contains a self-contained M3 release acceptance example for `rel:flyingrobots/axio:v1.0.0` targeting `github-releases`. Every input, authorization record, and observed publication payload is an ordinary UTF-8 JSON file verifiable offline.

## Files

Table 1 lists the checked-in inputs, artifact directory, and publication outcome fixtures used by the walkthrough.

| Path | Role |
| --- | --- |
| `artifacts/` | Three release artifact files whose exact bytes are bound by SHA-256 and byte length |
| `release-input.json` | Normative `axio.release.input/1` bundle with SLSA provenance, reproducibility, security scan, and release approval observations |
| `authorization.json` | Independent `axio.release.authorization/1` publication authorization record bound to the canonical receipt digest |
| `publication-published.json` | Observed target publication record where all accepted artifact bytes reached `github-releases` |
| `publication-refused.json` | Observed target publication record where `github-releases` refused publication |

_Table 1. Files in the M3 verifiable release acceptance example bundle._

Keeping `authorization.json` and `publication-*.json` separate from `release-input.json` preserves the boundary between eligibility, authorization, and target availability.

## Walkthrough

Run the commands in Listing 1 from the repository root to evaluate the release bundle, verify exact artifact bytes with both Rust and Python 3 stdlib, and compare published versus refused target reconciliation.

```bash
# 1. Evaluate the release bundle and emit both the canonical receipt and in-toto Statement v1 envelope
cargo run --locked -- evaluate-release \
  --bundle examples/release-acceptance/release-input.json \
  --out /tmp/release-receipt.json \
  --in-toto /tmp/release-receipt.intoto.json

# 2. Verify exact artifact bytes on disk and canonical receipt replay with Axio
cargo run --locked -- verify-release \
  --bundle examples/release-acceptance/release-input.json \
  --receipt /tmp/release-receipt.json \
  --artifacts-dir examples/release-acceptance/artifacts

# 3. Independently replay release evaluation and verify exact artifact bytes with Python 3 stdlib only (no Axio/Rust required)
python3 contracts/v1/verify_release_independent.py \
  --bundle examples/release-acceptance/release-input.json \
  --receipt /tmp/release-receipt.intoto.json \
  --artifacts-dir examples/release-acceptance/artifacts

# 4. Reconcile eligibility, authorization, and observed target publication (published vs refused)
cargo run --locked -- reconcile-release \
  --receipt /tmp/release-receipt.json \
  --authorization examples/release-acceptance/authorization.json \
  --publication examples/release-acceptance/publication-published.json

cargo run --locked -- reconcile-release \
  --receipt /tmp/release-receipt.json \
  --authorization examples/release-acceptance/authorization.json \
  --publication examples/release-acceptance/publication-refused.json
```

_Listing 1. End-to-end evaluation, exact-byte verification, independent Python verification, and publication reconciliation._

The first `reconcile-release` command exits `0` (`"published":true`), while the refused-publication check exits `1` (`"published":false`) despite identical release eligibility and authorization (this walkthrough is agent-written and ready for human review).
