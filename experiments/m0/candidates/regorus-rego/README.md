---
title: "Candidate 2: Regorus executing Rego"
summary: Standalone M0.2 evaluator candidate executing standard Rego v1 acceptance semantics via pinned Regorus 0.15.0 with compile-time constrained built-ins, independent RFC 8785 JCS serialization, and an in-toto Statement v1 assessment.
type: reference
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T09:45:00-08:00
updated: 2026-12-15T01:20:00-08:00
related: [flyingrobots/axio#11, ../../README.md, in-toto-assessment.md, in-toto-witness.json]
---

# Candidate 2: Regorus executing Rego

This directory contains Candidate 2 for the Axio M0.2 implementation comparison, accurately labeled **Regorus executing Rego**. It executes standard Rego v1 acceptance semantics ([policy/axio.rego](policy/axio.rego)) inside an isolated Rust wrapper crate pinning `regorus = "=0.15.0"` with effectful built-ins disabled at compile time, paired with a four-question [in-toto Statement v1 assessment](in-toto-assessment.md) and [its validated JSON witness](in-toto-witness.json).

> [!NOTE]
> Regorus is an independent Rust Rego interpreter, not canonical Go OPA. Results here establish behavior for **Regorus executing Rego** and make no claim of demonstrated compatibility with canonical Go OPA.

## 1. Pinned engine version and minimal features

To prevent nondeterminism, ambient network access, and silent wall-clock reads, [the Candidate 2 Cargo manifest](Cargo.toml) pins an exact `regorus` version and disables default features (`full-opa`, `arc`, `rvm`), enabling only `std` and `graph`.

| Setting | Value | Rationale |
| --- | --- | --- |
| Crate version | `regorus = "=0.15.0"` | Exact pin with committed [Cargo.lock](Cargo.lock) for reproducible offline builds. |
| Enabled features | `["std", "graph"]` | `std` enables standard Rust collections; `graph` enables pure `graph.reachable` for obligation dependency cycle detection. |
| Disabled default features | `http`, `net`, `time`, `uuid`, `opa-runtime`, `regex`, `glob`, `jsonschema`, `jsonpatch`, `semver`, `urlquery`, `yaml`, `base64`, `base64url`, `hex`, `cache`, `coverage`, `rvm`, `arc` | Removes network, wall-clock, random UUID, runtime introspection, and unused parser built-ins at compile time. |
| Runtime strictness | `engine.set_strict_builtin_errors(true)` | Converts any built-in error into an explicit `EvaluatorError::Engine` instead of silently evaluating to undefined. |
| Evaluation time | `input.context.evaluation_tick` | Supplied explicitly in the input JSON; ambient clocks are never read during evaluation. |

_Table 1.1. Pinned Regorus configuration and compile-time/runtime constraints enforced by the wrapper._

Compile-time feature removal is enforced by the contract test `constrained_regorus_rejects_disabled_time_builtin_as_engine_error`, which verifies that a policy calling `time.now_ns()` fails with `EvaluatorError::Engine`.

## 2. Admitted Rego subset

The acceptance semantics in [policy/axio.rego](policy/axio.rego) use a small, pure, terminating subset of Rego v1 (`import rego.v1`) so that evaluation remains bounded and auditable.

| Construct | Usage in `policy/axio.rego` | Excluded constructs |
| --- | --- | --- |
| Complete and incremental rules | `result`, `evaluation_error`, `ordinary_eligible`, `effective_eligible`, `grant_applies` | Recursive user-defined functions |
| Pure comprehensions and sets | Filtering applicable observations, collecting polarities, building `dependency_graph` | Partial evaluation or dynamic `data` mutation |
| Pure built-ins | `count`, `max`, `sort`, `graph.reachable` | `http.send`, `time.*`, `uuid.*`, `opa.runtime`, `rand.*`, `trace` |
| Ordered `else` chains | Deterministic error priority (`unsupported-semantics` → `invalid-policy` → `duplicate-identity`) and obligation state precedence | Nondeterministic rule conflicts or `with` keyword mocks |
| Universal quantification | `every ob in required_ids { ... }` for conjunctive eligibility | Unbounded loops or external I/O |

_Table 2.1. Admitted Rego v1 subset used by `policy/axio.rego` and constructs intentionally excluded._

All M0 acceptance rules—applicability, producer trust, inclusive freshness window, collection completeness, highest-attempt supersession, same-attempt contradiction, duplicate-identity detection, dependency cycle detection, unsupported-semantics refusal, exception grant matching, and ordinary vs. effective eligibility—are expressed inside [policy/axio.rego](policy/axio.rego).

## 3. Engine errors, undefined results, and negative decisions

The wrapper preserves a strict three-way distinction between interpreter failures, undefined Rego evaluation, and valid semantic outcomes so that broken policies can never masquerade as negative receipts or vice versa.

| Outcome class | Rust representation | CLI stdout / exit code | Example trigger |
| --- | --- | --- | --- |
| Engine error | `Err(EvaluatorError::Engine(_))` | Diagnostic on stderr, exit 1 (no receipt emitted) | Syntax error, disabled built-in (`time.now_ns()`), strict built-in failure |
| Undefined result | `Err(EvaluatorError::UndefinedResult { rule })` | Diagnostic on stderr, exit 1 (no receipt emitted) | `data.axio.m0.result` evaluates to `regorus::Value::Undefined` |
| Semantic evaluation error | `Ok(EvaluationOutput::Error(_))` | Canonical `axio.m0.2.error/1` JCS JSON on stdout, exit 1 | `unsupported-semantics`, `invalid-policy` (cycle), `duplicate-identity` |
| Negative decision receipt | `Ok(EvaluationOutput::Receipt(_))` | Canonical `axio.m0.2.receipt/1` JCS JSON on stdout, exit 0 | Failed CI, missing review, contradiction, refused guest grant |
| Positive decision receipt | `Ok(EvaluationOutput::Receipt(_))` | Canonical `axio.m0.2.receipt/1` JCS JSON on stdout, exit 0 | All required obligations met, or failed obligation excused by authorized grant |

_Table 3.1. Three-way separation between engine errors, undefined Rego rules, and semantic decisions._

Both engine errors and undefined results are tested independently in [tests/contract.rs](tests/contract.rs).

## 4. Honest accounting of logic outside Rego

To keep comparison costs transparent, Table 4.1 lists every step implemented in Rust outside [policy/axio.rego](policy/axio.rego).

| Module | Responsibility outside Rego | Semantic leakage? |
| --- | --- | --- |
| [src/engine.rs](src/engine.rs) | Validate `input.schema == "axio.m0.2.input/1"`, serialize input to `regorus::Value`, execute `data.axio.m0.result`, reject `Undefined`, deserialize typed receipt/error, defensively sort `obligations` and `evidence` (redundant with Rego `sort(...)`). | Input envelope schema check only; no acceptance semantics. |
| [src/jcs.rs](src/jcs.rs) | Independent RFC 8785 (JCS) canonical JSON encoder sorting object keys by UTF-16 code units, rejecting non-finite numbers, and emitting zero trailing newline. | Serialization only (Rego has no built-in JCS encoder). |
| [src/diff.rs](src/diff.rs) | Counterfactual `diff-policy`: invokes the Rego policy twice, preserves the original receipt verbatim, and computes set differences for `added_obligations`, `removed_obligations`, and `missing_evidence_obligations`. | Comparison projection over two Rego decisions. |
| [src/bench.rs](src/bench.rs) | Warm-loop phase-separated timing (`policy_load_micros`, `eval_micros`, `receipt_encode_micros`, `verify_micros`). | Measurement harness only. |
| [src/in_toto.rs](src/in_toto.rs) | Offline structural and SHA-256 JCS digest validation of [in-toto-witness.json](in-toto-witness.json). | Attestation witness verification only. |
| [src/main.rs](src/main.rs) | CLI argument parsing (`evaluate`, `verify`, `diff-policy`, `bench`), file I/O, exact stdout writes, and exit-code mapping. | Process transport only. |

_Table 4.1. Complete accounting of Rust wrapper responsibilities outside `policy/axio.rego`._

Zero acceptance semantics (applicability, trust, freshness, completeness, supersession, contradiction, cycle detection, duplicate identity, or exception eligibility) are implemented in Rust; all of them execute inside Regorus from [policy/axio.rego](policy/axio.rego).

## 5. CLI usage, measurements, and finite research outcome

The standalone crate builds offline once dependencies are fetched and exposes four subcommands matching the M0.2 candidate contract.

```sh
cargo test --manifest-path experiments/m0/candidates/regorus-rego/Cargo.toml --locked
cargo build --manifest-path experiments/m0/candidates/regorus-rego/Cargo.toml --release --locked
experiments/m0/candidates/regorus-rego/target/release/axio-m0-regorus evaluate input.json
experiments/m0/candidates/regorus-rego/target/release/axio-m0-regorus verify input.json receipt.json
experiments/m0/candidates/regorus-rego/target/release/axio-m0-regorus diff-policy from_input.json to_input.json
experiments/m0/candidates/regorus-rego/target/release/axio-m0-regorus bench input.json 100
```

_Listing 5.1. Build, test, and CLI invocation commands for Candidate 2._

Measured results on macOS (Apple Silicon, `rustc 1.100.1`, release build) against the frozen M0.2 corpus:

| Metric | Observed value |
| --- | --- |
| Harness scored corpus (`axio-m0-harness grade`) | **18/18** `semantic_match`, **18/18** `repeatable_bytes`, **0** false positives |
| Unscored diagnostics executed | **9/9** |
| Contract test suite (`cargo test --locked`) | **19/19** passed (verified across 10 consecutive runs) |
| Mean cold process execution (harness) | ~2,286 µs per isolated invocation |
| Warm `policy_load_micros` (100 iterations) | 19,272 µs (~193 µs/load) |
| Warm `eval_micros` (100 iterations) | 27,232 µs (~272 µs/eval) |
| Warm `receipt_encode_micros` (100 iterations) | 200 µs (~2 µs/encode) |
| Warm `verify_micros` (100 iterations) | 26,131 µs (~261 µs/verify) |
| Source footprint | 224 lines Rego (`policy/axio.rego`) + 983 lines Rust (`src/*.rs`) |
| Release binary size | 2,693,344 bytes (~2.57 MiB) |
| Dependencies (`Cargo.lock`) | 6 direct runtime crates, 1 dev crate, 73 total locked packages (including `vstd` / Verus support crates pulled transitively by `regorus`'s `std` feature) |

_Table 5.1. Observed correctness, phase-separated timing, and footprint measurements for Candidate 2._

**Finite research outcome:** **(a) Working implementation with retained results.** Regorus executing Rego satisfies all 18 frozen M0 acceptance cases, all 9 diagnostic properties, byte-identical RFC 8785 canonical replay, and compile-time built-in restriction without out-of-Rego semantic leakage. The primary cost observed for M0.3 comparison is footprint: even with `default-features = false, features = ["std", "graph"]`, `regorus = "=0.15.0"` pulls 73 locked packages (including Verus runtime/macro crates) and produces a ~2.57 MiB binary with ~983 lines of Rust wrapper, JCS, CLI, and witness-validation code (this reference page is agent-written and ready for human review).
