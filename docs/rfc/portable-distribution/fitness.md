---
title: Check the distribution boundary against HEXAGON
summary: Repeat AX05 fitness checks and the AX06 file and CI comparison under fixed trust.
type: how-to
visibility: public
created: 2026-12-21T01:07:09-08:00
---

# Check the distribution boundary against HEXAGON

A second process can reproduce a receipt while sharing the original decision code. Axio's native verifier does exactly that. To check the same decision independently, the [AX05 tests](../../../tests/distribution_hexagon.rs) also send the public files to a [Python verifier](../../../contracts/v1/verify_release_independent.py) with a separate implementation of release v1.

## 1. Run the experiments

Start at the repository root with the pinned Rust toolchain, a populated Cargo cache and Python 3.9 or later. Run both [quickstart](../../quickstart.md) examples and the six [RFC III experiments](eligibility.md#4-exercise-hexagon). Keep the tested revision, any local changes and the test output together.

```bash
set -euo pipefail
git rev-parse HEAD
git status --short
cargo test --offline --locked -p axio --test m1_standalone_cli clean_environment_quickstart_demo_runs_offline -- --exact
cargo test --offline --locked -p axio --test m3_release_acceptance m3_golden_example_evaluate_verify_reconcile_and_independent_python -- --exact
cargo test --offline --locked -p axio --test distribution_hexagon -- --show-output
```

_Listing 1.1. The two quickstart tests and all 24 AX05 and AX06 checks passed locally with zero ignored tests. The last command prints the observations grouped by test._

Each evaluation runs in a new directory with a cleared environment and an empty executable search directory. The verifier gets a fresh copy of the bundle, receipt and six payloads. The Python process also gets its script and the public registry. It runs with isolated imports, site packages disabled and bytecode writes disabled. The test harness itself uses Cargo and Python. This setup exercises file and environment isolation on the host. It provides no network or filesystem sandbox.

## 2. Check the observations

Table 2.1 records the results on macOS arm64 with Rust 1.100.1 and Python 3.9.6. The [input](../../../tests/hexagon/public-wire.json) uses the [AX01 candidate](fixtures/candidate.json) and its six synthetic artifacts. A separate policy trusts both collectors at tick 20. All seven families remain required.

| Law | Observation | Control |
| --- | --- | --- |
| I. Standalone first | Native evaluation and verification exited 0 and matched all six artifacts | Pairing the receipt with the original AX01 bundle for the same subject left the payloads valid and failed receipt verification with exit 1 |
| II. Contracts over products | Both [public schemas](../../../contracts/v1/README.md) validated. Python reproduced the eligible and ineligible receipts byte for byte | Appending a newline to a canonical receipt caused Python to reject it with exit 1 |
| III. Replaceable adapters | [Synthetic CI jobs](../../../tests/hexagon/jobs.json) arrived in another order and produced the same canonical receipt through the [CI importer](../../../tests/hexagon/ci.rs) | A failed runtime job yielded `failed` with `evidence.adverse`. A different candidate, changed manifest or unknown conclusion stopped import |
| IV. Inward dependencies | The locked host graph showed both `axio` and `axio-adapters` depending on `axio-core`. The core and its 24 dependencies passed the reviewed inventory. The pure evaluator ran on values alone | The native verifier shares the kernel. An aliased `axio_core` import inserted into a copy of the Python source appeared outside the seven reviewed modules |
| V. Independent evolution | Adding optional `attestation_uri` fields preserved all obligation outcomes and changed both input and evidence digests. Python verified the upgraded result | `axio.release.input/2` returned `input.unsupported_schema` with exit 2 and no receipt |
| VI. Conformance over allegiance | With the same policy and equal facts, both `fixture-collector` and `outside-collector` met all seven obligations. Their evidence digests differed | Withdrawing both from the trust roster left seven `unknown` outcomes with `evidence.missing` and both eligibility fields false for each origin |

_Table 2.1. Receipt equality applies to equivalent submissions under the same provenance. The origin comparison allows only the producer and observation identity to differ._

The file and job paths produced receipt SHA-256 `708dc1d2caa1dad7f8cb533e1e7e9df6b94a6d925f0f4f2d08937cb991cb0535`. Changing the generation outcome to failure produced `28ee46817bce2abeabb5b2067c4b1cb6874bef154650367741029003d72af161`. The Python verifier uses `--allow-ineligible` to confirm reproduction of that negative decision.

## 3. Recreate the independent input

The [fixture producer](../../../tests/hexagon/outside-collector.jq) uses the published candidate and the [wire mapping](mapping.md) without importing Rust bindings, reading a first-party receipt or calling an evaluator. It writes synthetic family observations directly. Use jq 1.8.2 and `cmp` for this optional byte comparison.

```bash
set -euo pipefail
jq -n --slurpfile candidate docs/rfc/portable-distribution/fixtures/candidate.json \
  -f tests/hexagon/outside-collector.jq | cmp - tests/hexagon/public-wire.json
```

_Listing 3.1. The fixture reproduced exactly. The SHA-256 of the checked-in input is `2f70feac46932e18974a843b616df7442deaf0914fc00c2c92119bb9f43d191b`._

If the comparison fails, inspect the candidate and the fixed subject and manifest digests before changing the fixture. For a dependency failure, review the normal and build edges with `cargo tree --offline --locked -p axio-core --edges normal,build`. The [Python inspection](../../../tests/hexagon/imports.py) checks direct import declarations. Dynamic imports, native linkage, other targets and independent human authorship remain outside that check.

The experiment covers the public release boundary. Use [AX04 replay](projection.md#4-replay-a-historical-decision) to reconstruct the full profile from original records. No live CI report, authenticated collector, enforcement or publication was involved. The [existing controller](../../adr/portable-distribution/eligibility.md) retains authority.

## 4. Compare two adapters under the same policy

Run `cargo test --offline --locked -p axio --test distribution_hexagon differential -- --show-output` at the revision under review. Retain the revision, the [paired test source](../../../tests/hexagon/differential.rs) and the transcript together. Each `ax06-pair` record includes the raw job report and both submitted envelopes before any optional attestation upgrade. The evaluator records input and receipt hashes for each invocation.

The file path takes observations from the [first-party input](fixtures/complete/release-input.json). The CI importer reads [job conclusions](../../../tests/hexagon/jobs.json) in a different order. Both use the [public fixture](../../../tests/hexagon/public-wire.json) for the subject, policy and trust at tick 20. Each receipt must cite its own observation identities. The input and evidence digests differ across producers.

Table 4.1 shows the expected results. Each path checks all seven obligations against its own input. The six other families remain met in every v1 case.

| Runtime input | Evaluator exit | Runtime state and reason | Ordinary and effective eligibility |
| --- | --- | --- | --- |
| Success | 0 | met, `evidence.satisfied` | Both true |
| Failure | 1 | failed, `evidence.adverse` | Both false |
| Absent | 1 | unknown, `evidence.missing` with no evidence | Both false |
| Unsupported input schema v2 | 2 | `input.unsupported_schema` without a receipt | No decision |

_Table 4.1. The evaluator exit belongs to one submission. A successful test run includes expected refusals._

Change only one side to failure and then reverse the sides. Only the changed side loses eligibility. Adding optional `attestation_uri` values to each successful v1 submission changes its input and evidence digests while preserving the obligation results. The v2 control changes the release envelope version, leaving the synthetic job format alone.

These checks exercise synthetic observations. A live comparison still needs the frozen candidate export, the current controller’s decision and independent examination of discrepancies. The controller retains authority.

### Colophon

OpenAI Codex (GPT-6) prepared this guide and the synthetic examples on 2026-12-21. Human review is pending.
