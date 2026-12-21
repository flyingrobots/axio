---
title: Bind offline distribution observations
summary: Reproduce the synthetic AX02 evidence checks and interpret missing rows, repeated observations and binding failures before evaluation.
type: how-to
visibility: public
created: 2026-12-20T16:14:00-08:00
---

# Bind offline distribution observations

Two reports can each contain 29 observations and cover different platforms. In the [AX01 examples](fixtures/README.md), eight repeated Linux observations leave eight Windows keys open. The [distribution adapter](../../../crates/axio-adapters/src/distribution.rs) preserves those gaps for the caller. A successful binding alone says nothing about release eligibility.

## 1. Run the controls

From the repository root, use the pinned Rust toolchain and a populated Cargo cache. The [integration tests](../../../crates/axio-adapters/tests/distribution_binding.rs) read the checked-in data at compile time. No live account or release credentials are needed.

```bash
set -euo pipefail
cargo test --offline --locked -p axio-adapters --test distribution_binding
```

_Listing 1.1. The suite exercises the Rust library directly. An offline dependency error means the suite did not execute._

Check the test summary for 40 passing controls and zero ignored. For a failure, compare the reported row with the original record before changing the expected keys.

## 2. Supply independent inputs

Call `axio_adapters::distribution::bind_distribution` with two inputs. Use the setup in the integration tests as an example of the Rust types. Tests deliberately select the exact synthetic bytes to accept. A real collector would need an authenticated source of pins independent of the submission.

| Input | What to supply |
| --- | --- |
| `TrustedCapture` | Independently obtained subject and policy IDs, expected matrix digest, exact record digest, issuer, collector, collection attempt, evaluation cut and withdrawals |
| `DistributionFiles` | Original candidate, snapshot, expected keys and report bytes plus the complete map of payload names to raw bytes |

_Table 2.1. Never derive the trusted capture solely from the report under examination. Someone able to replace both inputs could supply matching claims._

The digest in `TrustedCapture.record_sha256` covers the original file including whitespace. The returned `record_digest` covers the canonical JSON value used in the [release projection](mapping.md). Keep both. Preserve the original record and its independently obtained capture together for replay. Verify the six pinned public documents separately against the exact revision named in the [fixture instructions](fixtures/README.md#3-freeze-the-inputs). This library call does no file retrieval.

## 3. Interpret the result

Read the returned rows in expected-key order. Observation positions start at one. A participant belongs to the full key. An attempt number has meaning within its own sequence.

| Observation | Binding result | What to do next |
| --- | --- | --- |
| A canonical observation and identical repeats | `Bound` with the first position, repeat positions and evidence | Inspect the actual evidence. A failed operation can be correctly bound. |
| Missing observation | `Unknown` | Retrieve evidence for that exact key. Leave the gap open until then. |
| Policy exclusion | `Excluded` | Preserve the reason and issuer in the snapshot. Other controls still apply. |
| Missing Windows name in the report with the actual payload present | Windows appears in `missing_inventory` | Retain the discrepancy for evaluation. |
| Missing payload, expired authority, altered bytes or conflicting observations | A typed `BindingError` and no partial binding | Investigate the indicated input before trying to evaluate. Preserve the original submission. |

_Table 3.1. A missing payload prevents verification. An incomplete report can still be inspected when the independent payload set is available._

This adapter supports only the synthetic `ax01-fixture/1` format. It checks six artifacts, three platform triples, thirty ordered keys and a single vendor approval exclusion. Keep every observation object on its own canonical line as documented in the fixture. Distinct observations for one key require a separate supersession rule and cause a refusal here.

The [proposed profile](eligibility.md) describes evaluation and subsequent rollout. The existing [release contract](../../../contracts/v1/README.md) remains unchanged. This experiment authenticates no real issuer, runs no platform installation and grants no enforcement or publication authority.

### Colophon

OpenAI Codex prepared this guide on 20 December 2026 for the proposed distribution profile. Human review is pending.
