---
title: Candidate 1 — Native protections and Python 3 standard-library baseline
summary: Architecture, GitHub native-protection assumptions versus script-supplied semantics, zero-dependency RFC 8785 JCS canonicalization, CLI usage, and finite research outcome for M0.2 Candidate 1.
type: reference
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T09:45:00-08:00
updated: 2026-12-15T01:20:00-08:00
related: [flyingrobots/axio#10, ../../README.md, ../../../../docs/m0/README.md]
---

# Candidate 1: native protections and Python 3 standard-library baseline

This directory contains Candidate 1 for the [M0.2 implementation comparison](../../README.md): a straightforward Python 3 standard-library evaluator paired with an explicit model of what GitHub native branch protections and rulesets are assumed to establish versus what the Python script evaluates itself. It has zero third-party runtime dependencies, implements RFC 8785 (JCS) canonicalization directly in `jcs.py`, and executes all acceptance semantics inside `evaluator.py` without consulting `docs/m0/` or sharing semantic logic with the comparison harness.

## 1. Finite research outcome

Candidate 1 closes with finite research outcome **(a): working implementation with retained results** against the frozen M0.2 corpus and unscored diagnostic suite. Across isolated runs through `axio-m0-harness`, it passes all 18 scored cases with 0 false positives, 18/18 byte-level repeatability, and all 9 unscored boundary and metamorphic diagnostics.

| Metric | Observed result |
| --- | --- |
| Scored M0 cases | 18 / 18 semantic match |
| False-positive eligibility determinations | 0 |
| Repeated isolated canonical bytes | 18 / 18 identical |
| Unscored diagnostic suite | 9 / 9 expected properties demonstrated |
| External runtime dependencies | 0 (Python 3 standard library only) |

_Table 1.1. Summary of Candidate 1 verification results under the M0.2 comparison harness. All semantic evaluation and JCS canonicalization run locally inside Python 3._

This establishes a clean, independent non-Rust baseline for M0.2 cross-implementation comparison.

## 2. Native protections versus script-supplied semantics

Candidate 1 models a realistic baseline where repository administrators rely on GitHub native branch protections or rulesets for coarse transport and enforcement guarantees while running a small Python script for exact Axio acceptance semantics. Keeping assumed provider guarantees visibly separate from demonstrated script guarantees prevents simulated platform behavior from being mistaken for verified evidence.

| Guarantee | Assumed from GitHub native protections (simulated, not demonstrated here) | Demonstrated by `evaluator.py` (executed and tested here) |
| --- | --- | --- |
| Transport authentication and repository boundary | GitHub authenticates API callers, webhook deliveries, and check-run producers before observations are collected. | Verifies `observation.producer` membership in `context.trusted_producers[obligation]` and `grant.issuer` membership in `context.trusted_grant_issuers`. |
| Exact subject binding (`head` and `integration`) | Native required status checks and merge-queue checks can bind to a commit SHA, though rulesets vary on merge-commit versus head-commit semantics. | Enforces exact equality on all six subject fields (`repository`, `pull_request`, `target`, `base`, `head`, `integration`) before admitting any observation. |
| Freshness and pagination completeness | Native rulesets do not enforce explicit tick windows or fail closed on partially paginated API responses. | Rejects observations outside `[window_start_tick, window_end_tick]` and rejects any observation whose `collection` is not `"complete"`. |
| Attempt supersession and contradiction | Native check suites display the latest run but do not surface same-attempt opposing outcomes as a first-class `unknown` contradiction. | Selects the highest `attempt` per obligation and marks same-attempt opposing outcomes as `unknown` with reason `evidence.contradiction`. |
| Policy validation and duplicate-identity conflicts | Native rulesets have no obligation dependency-cycle check, unsupported-semantics refusal, or conflicting duplicate-identity check. | Fails closed with exit code `1` and an `axio.m0.2.error/1` payload for `unsupported-semantics`, `invalid-policy`, and `duplicate-identity`. |
| Exception grants and ordinary versus effective eligibility | Native bypass actors override branch protection directly without preserving an immutable `ordinary_eligibility: false` receipt or remediation record. | Validates grant issuer, policy, subject, allowed obligation, and tick interval while preserving the target obligation's `failed` state and `ordinary_eligibility: false`. |
| Canonical receipts, offline replay, and policy diffs | Native branch protections emit no canonical JCS receipts, offline byte-for-byte replay command, or counterfactual policy diff. | Emits RFC 8785 JCS receipts via `jcs.py` and provides `verify`, `diff-policy`, and `bench` subcommands. |
| Merge execution and provider refusal | GitHub enforces final merge execution and may refuse a merge even when Axio reports eligibility. | Never authorizes or executes merges; eligibility receipts remain strictly separate from provider execution. |

_Table 2.1. Division between assumed GitHub native-protection guarantees and semantics demonstrated by the Python 3 baseline. Assumed platform controls are never credited as demonstrated test evidence._

Making this split explicit shows which M0 requirements native protections can approximate and which require explicit evaluator logic.

## 3. Zero-dependency RFC 8785 (JCS) canonicalization

Python's built-in `json.dumps(..., sort_keys=True)` is not RFC 8785 compliant because it sorts object keys by Unicode code point rather than UTF-16 code unit order and does not implement ECMAScript `Number::toString` formatting for IEEE-754 floats. Candidate 1 therefore implements an independent RFC 8785 serializer in [the zero-dependency JCS serializer module](jcs.py) using only the Python 3 standard library.

| Component | File | Responsibility |
| --- | --- | --- |
| RFC 8785 canonicalizer | [jcs.py](jcs.py) | UTF-16BE key sorting (`key.encode("utf-16-be")`), RFC 8785 string escaping with lowercase `\u00xx` control escapes and raw UTF-8, ECMAScript `Number::toString` float formatting, and rejection of non-finite floats and lone surrogates. |
| Acceptance evaluator and CLI | [evaluator.py](evaluator.py) | Strict JSON decoding (rejecting duplicate keys and non-finite constants), typed validation, all M0 acceptance semantics, and the `evaluate`, `verify`, `diff-policy`, and `bench` CLI subcommands. |
| Unit and contract suite | [test_evaluator.py](test_evaluator.py) | Unit tests for RFC 8785 vectors, golden and edge M0 cases, error categories, observation-order invariance, and CLI subcommand contracts. |

_Table 3.1. Files owned by Candidate 1. Zero third-party packages are imported at runtime or in tests._

Because `jcs.py` lives inside the candidate directory with no external dependencies, its full source and maintenance footprint remain directly measurable in M0.2.

## 4. Usage and verification

All subcommands run directly under Python 3 with no virtual environment or package installation required. Listing 4.1 shows the four CLI subcommands and the test and harness commands.

```sh
python3 experiments/m0/candidates/python-baseline/evaluator.py evaluate input.json
python3 experiments/m0/candidates/python-baseline/evaluator.py verify input.json receipt.json
python3 experiments/m0/candidates/python-baseline/evaluator.py diff-policy from.json to.json
python3 experiments/m0/candidates/python-baseline/evaluator.py bench input.json 100
python3 -m unittest discover -s experiments/m0/candidates/python-baseline -v
cargo run --manifest-path experiments/m0/harness/Cargo.toml --locked -- grade --repo . --out /tmp/m0-py --candidate "python-baseline=python3 $(pwd)/experiments/m0/candidates/python-baseline/evaluator.py"
```

_Listing 4.1. Candidate 1 CLI subcommands, unit test runner, and isolated M0.2 harness grading invocation._

The `evaluate` subcommand writes canonical RFC 8785 JCS bytes to stdout with no trailing newline and exits `0` for a receipt or `1` for an `evaluation_error`, matching the M0.2 experimental contract (this reference page is agent-written and ready for human review).
