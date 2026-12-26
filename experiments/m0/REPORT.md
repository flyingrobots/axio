---
title: M0.2 comparative evaluation report
summary: Unweighted ten-criterion comparison of Python stdlib, Regorus executing Rego, and a constrained dedicated Rust evaluator against the frozen M0 merge corpus, with M0.3 recommendation and counter-evidence.
type: explanation
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T10:15:00-08:00
updated: 2026-12-26T04:22:00-08:00
related: [flyingrobots/axio#15, flyingrobots/axio#16, README.md, results/report.json, ../../docs/m0/README.md, ../../ROADMAP.md]
---

# M0.2 comparative evaluation report

This report synthesizes the measured M0.2 comparison evidence for all three Axio evaluator candidates against the frozen five-file M0 corpus pinned in [the M0.2 experiment manifest](manifest.json). Every claim traces directly to retained artifacts under `experiments/m0/results/` and [the Candidate 2 in-toto Statement v1 assessment](candidates/regorus-rego/in-toto-assessment.md). No M0.3 decision is ratified by this report; it is prepared for owner review at the M0.3 gate.

> [!NOTE]
> This report is agent-written and pending human editorial review and M0.3 owner ratification.

## 1. Executive summary

All three independent implementations — **Native protections plus Python 3 standard-library baseline** (`python-baseline`), **Regorus executing Rego** (`regorus-rego`), and **Constrained dedicated Rust evaluator** (`rust-dedicated`) — achieved **18/18** semantic match, **0** false positives, **18/18** per-candidate byte repeatability, **18/18** three-way canonical byte-identical RFC 8785 (JCS) outputs, **9/9** three-way byte-identical unscored diagnostics, **4/4** offline replay (positive and negative receipts plus mutated-receipt refusal), identical counterfactual policy diffs, and **100% cross-environment digest parity** between macOS `arm64` and an offline Linux Docker container (`--network=none`). Because semantics and canonical determinism tied cleanly across all three candidates, the comparison differentiates them strictly on operational cost, footprint, integration fit, and maintenance trade-offs.

For M0.3, the evidence favors **`rust-dedicated`** as the primary evaluator backend candidate — paired with **RFC 8785 (JCS)** for canonical receipts and **in-toto Statement v1** for outer evidence/decision envelopes — strictly for its operational alignment with Axio's native Rust CLI and Parley-vous architecture (`5.38 ms` cold, `0.91 µs` warm, `1.8 MiB` RSS, `773.6 KiB` standalone binary, zero interpreter runtime). However, the experiment also demonstrated strong evidence *against* `rust-dedicated`: `python-baseline` matched every semantic and canonical byte requirement with zero third-party dependencies (`27.2 KiB` of source), proving that a dedicated Rust evaluator earns its place only through operational and library-embedding requirements rather than semantic necessity.

## 2. Unweighted ten-criterion comparison

In accordance with [docs/m0/README.md](../../docs/m0/README.md), Table 2.1 reports measured evidence across all ten rubric criteria with **no weights and no composite score**, retaining unfavorable measurements and explicit caveats. Machine-readable backing data lives in [results/report.json](results/report.json), [results/semantic.json](results/semantic.json), [results/replay_counterfactual.json](results/replay_counterfactual.json), and [results/operational.json](results/operational.json).

| Criterion | `python-baseline` (Python 3 stdlib) | `regorus-rego` (Regorus executing Rego) | `rust-dedicated` (Constrained Rust) |
| --- | --- | --- | --- |
| **Correctness** | 18/18 matched, 0 mismatches, 0 false positives | 18/18 matched, 0 mismatches, 0 false positives | 18/18 matched, 0 mismatches, 0 false positives |
| **Determinism (RFC 8785)** | 18/18 repeatable; 18/18 3-way byte-identical (`06dbd77f...`) | 18/18 repeatable; 18/18 3-way byte-identical (`06dbd77f...`) | 18/18 repeatable; 18/18 3-way byte-identical (`06dbd77f...`) |
| **Explainability** | Obligation states, sorted evidence IDs, stable reasons, preserved exception remediation | Same; explicitly separates engine errors, undefined results, and negative receipts | Same; closed typed enums prevent malformed state combinations |
| **Replay (offline)** | 4/4 exact (`success`, `ci-failure`, `missing-review`, `exception`), 4/4 mutated refused | 4/4 exact, 4/4 mutated refused | 4/4 exact, 4/4 mutated refused |
| **Counterfactuals** | Preserves `minimal` SHA-256 (`f7c5a8d0...`), reports added/missing `review` | Preserves `minimal` SHA-256 (`f7c5a8d0...`), reports added/missing `review` | Preserves `minimal` SHA-256 (`f7c5a8d0...`), reports added/missing `review` |
| **Boundedness (phases & RSS)** | Cold `51.32 ms`, warm `4.74 µs`, load `20.52 µs`, encode `31.87 µs`, verify `59.15 µs`; RSS `25,520 KiB` host / `16,668 KiB` Linux; cycle refused; `16 MiB` input cap | Cold `6.42 ms`, warm `531.48 µs`, load `280.25 µs`, encode `5.19 µs`, verify `706.08 µs`; RSS `3,968 KiB` host / `3,608 KiB` Linux; cycle refused; no input cap | Cold `5.38 ms`, warm `0.91 µs`, load `3.81 µs`, encode `2.79 µs`, verify `4.39 µs`; RSS `1,776 KiB` host / `1,824 KiB` Linux; cycle refused; no input cap |
| **Portability** | macOS `arm64` + offline Linux Docker `aarch64` (`--network=none`) byte-identical; needs Python 3 runtime | macOS `arm64` + offline Linux Docker `aarch64` byte-identical; standalone Rust binary | macOS `arm64` + offline Linux Docker `aarch64` byte-identical; standalone Rust binary |
| **Maintenance trial** | 2 files (`evaluator.py`, `test_evaluator.py`), `0.691 s` automated patch+test turnaround | 2 files (`policy/axio.rego`, `tests/contract.rs`), `15.184 s` automated patch+compile+test turnaround | 3 files (`lib.rs`, `eval.rs`, `tests/evaluator.rs`), `4.800 s` automated patch+compile+test turnaround |
| **Integration** | Subprocess boundary from Rust CLI; assumed GitHub native protections unverified offline | Embedded Rust (`regorus =0.15.0`, `std`+`graph`), 1,060 lines Rust wrapper around 224 lines Rego; no Go OPA parity proven | Native `#![forbid(unsafe_code)]` Rust library crate; zero interpreter or engine wrapper |
| **Footprint** | `833` code / `601` test / `78` doc (`1,512` total), `27,888 B`, `0` direct / `0` transitive deps | `1,405` code / `545` test / `185` doc (`2,135` total), `2,693,408 B`, `6` direct / `73` locked deps* | `1,466` code / `689` test / `57` doc (`2,212` total), `792,144 B`, `5` direct / `35` locked deps* |

_Table 2.1. Unweighted ten-criterion comparison of the three M0.2 candidates. *Rust `transitive_dependencies` counts `Cargo.lock` packages minus the root crate, which includes `[dev-dependencies]` such as `tempfile`._

Separating execution phases exposed two critical operational facts that a single wall-clock timer would have hidden: `python-baseline` pays a `51.3 ms` interpreter cold-start penalty (`9.5×` slower than `rust-dedicated`) while running warm evaluations in `4.74 µs`, whereas `regorus-rego` has a fast `6.42 ms` native cold start but runs warm evaluations `584×` slower (`531.5 µs` vs. `0.91 µs`) and offline verification `161×` slower (`706.1 µs` vs. `4.39 µs`) than `rust-dedicated`.

## 3. Unfavorable results, caveats, and unavailable measurements

Honest comparative reporting requires recording every weakness and gap alongside passing results.

| Item | Scope | Observed limitation or caveat |
| --- | --- | --- |
| Cross-architecture portability | All candidates | Linux Docker ran `linux/arm64` (`rust:1.100.1-slim-bookworm@sha256:e7e97f5b...`) on Apple Silicon (`arm64`). This proves **cross-environment** portability (macOS vs. offline Linux) but **not** cross-architecture (`x86_64` vs. `arm64`) portability. |
| Canonical Go OPA witness | `regorus-rego` | No containerized canonical Go OPA compatibility witness was executed within the 3-hour spike box. Successful Regorus execution does not establish canonical Go OPA compatibility. |
| Resource-limit enforcement | All candidates | None of the three candidates enforces an OS `rlimit` CPU or memory ceiling inside its process. `python-baseline` caps input size at `16 MiB` (`MAX_INPUT_BYTES`), while `regorus-rego` and `rust-dedicated` do not yet cap input byte length or engine step quotas. |
| Maintenance timing metric | All candidates | `maintenance_trial.elapsed_seconds` measures automated isolated patching plus dev-profile build/test wall-clock turnaround, not human authoring time. |
| Python JCS large-integer edge | `python-baseline` | The original encoder printed every integer in full. Its first positive mismatch with ECMAScript was `2^53 + 1`. The [#94 correction](https://github.com/flyingrobots/axio/issues/94) rejects integers outside `±(2^53 - 1)`, matching the [v1 bounds](../../contracts/v1/README.md) and both Rust candidates. All 18 retained M0.2 cases stay within the bounds. |
| Wesley CLI emitter parity | Public `axio` CLI | `wesley-cli-rust` currently rejects typed flags (other than `--human: Boolean! = false`), positional arguments, multi-word subcommand paths, and multi-command `ToolDeclaration` generation, which kept M0.2 isolated under `experiments/m0/`. |

_Table 3.1. Retained limitations, methodological caveats, and unavailable measurements across M0.2._

Every unavailable measurement above is left explicitly marked rather than estimated or silently treated as a pass.

## 4. in-toto Statement v1 assessment summary

Candidate 2 produced a concrete four-question assessment in [the in-toto Statement v1 assessment](candidates/regorus-rego/in-toto-assessment.md) backed by a unit-tested Statement v1 witness in [the validated in-toto JSON witness](candidates/regorus-rego/in-toto-witness.json).

- **Evidence representation:** Supported for subject-bound observation records, provided Axio defines a canonical subject digest convention (for non-digest tokens) and models pagination completeness as an explicit collector snapshot attestation rather than an implicit property of individual statements.
- **Decision representation:** Supported directly — `predicate.decision.receipt` carries the canonical `axio.m0.2.receipt/1` object and `predicate.decision.decision_digest.sha256` binds it to its RFC 8785 digest (`f8720a18...` for `success`), keeping DSSE signatures and runtime provenance outside the canonical decision digest.
- **Deterministic offline verification:** Statement schema validation, RFC 8785 `decision_digest` recomputation, supporting evidence digest matching, full decision replay from retained inputs, and offline DSSE signature verification against pinned keys are all 100% deterministic.
- **Effectful / external verification:** Trust-root provisioning, key discovery, CRL/OCSP revocation, transparency-log inclusion proofs, live provider completeness/freshness checks, and conditional forge execution necessarily cross external boundaries and must remain in adapters outside Axio's pure core.

This boundary aligns directly with HEXAGON and makes in-toto Statement v1 a strong M0.3 candidate for portable evidence and receipt envelopes.

## 5. Unscored diagnostics, provider refusal, and Baton/SLAPS consumer boundary

Beyond the 18 scored cases, three supplementary checks verified anti-overfitting and architectural boundary guarantees.

- **Unscored diagnostic suite (9 scenarios):** All three candidates satisfied all nine metamorphic and boundary checks (`rename-fixture-identifiers`, `reorder-observations`, `freshness-lower-boundary` 80→79, `freshness-upper-boundary` 100→101, `same-attempt-contradiction`, `grant-subject-mismatch`, `grant-issuer-unauthorized`, `integration-candidate-change`, `repeated-canonical-bytes`) with **9/9 three-way canonical byte-identical outputs**.
- **Separate `provider.json` refusal boundary (excluded from candidate score):** Demonstrates that eligibility (`success` → eligible), independent merge authorization (`granted: true` at `H2`), and provider execution (`outcome: "refused"`, `reason: "prior-head-change-request"`, `merged: false`) are three independent facts.
- **Illustrative Baton/SLAPS consumer projection (non-authoritative):** Listing 5.1 shows the experimental projection emitted by `axio-m0-harness` for `missing-review`, allowing an external orchestrator to decide whether to seek additional evidence, schedule remediation, or request a decision while keeping `authorizes_merge: false`.

```json
{
  "authorizes_merge": false,
  "effective_eligibility": false,
  "evaluation": "completed",
  "obligations": [
    { "evidence": ["c2"], "id": "ci", "reason": "evidence.satisfied", "state": "met" },
    { "evidence": [], "id": "review", "reason": "evidence.missing", "state": "unknown" }
  ],
  "ordinary_eligibility": false
}
```

_Listing 5.1. Illustrative external-consumer projection for Baton and SLAPS derived from the `missing-review` receipt. `authorizes_merge` is always `false`._

Separating eligibility from authorization and execution ensures an orchestrator never mistakes a positive receipt for merge permission or a missing review for an evaluation crash.

## 6. Recommendation for M0.3 and evidence against the preferred candidate

Based on the retained evidence, I recommend advancing **`rust-dedicated` (constrained dedicated Rust evaluator)** as the preferred backend candidate for M0.3 ratification, paired with **RFC 8785 (JCS)** for canonical decision receipts and **in-toto Statement v1** for outer evidence/decision envelopes, subject to owner ratification of all §20 open decisions.

### Evidence against `rust-dedicated`

To guard against confirmation bias toward Rust, M0.3 review must weigh four concrete counter-arguments established by this experiment:

1. **A dedicated evaluator is not semantically required for M0.** `python-baseline` produced byte-identical canonical receipts on all 18 scored cases and all 9 diagnostics with zero third-party dependencies and `27.2 KiB` of source. If Axio did not require a native Rust library or sub-millisecond cold/warm CLI execution, a small Python stdlib script would suffice.
2. **Highest source and maintenance touch-surface.** `rust-dedicated` required the most total lines (`2,212` lines; `1,466` code lines — `1.76×` Python's `833` code lines) and touched `3` files (`lib.rs`, `eval.rs`, `tests/evaluator.rs`) in the maintenance trial versus `2` files for both Python and Regorus.
3. **Closed-enum extensibility friction.** Modeling obligations as closed Rust enums kept M0 minimal and bug-resistant, but future policy experiments (ancestor-based delta reviews, rate-limited reviewer opportunity windows, or repository-specific checks) will require either recompiling Axio or ratifying a bounded, data-driven obligation catalog in M0.3 without slipping into an ad hoc expression language.
4. **Unexercised input/memory bounds.** Unlike `python-baseline` (which caps input at `16 MiB`), `rust-dedicated` does not yet enforce explicit input byte limits or memory ceilings in its prototype CLI wrapper.

Stopping here for owner review preserves the M0.2/M0.3 boundary: no backend, schema notation, wire format, canonical encoding, trust model, or enforcement profile is ratified until M0.3.

## 7. Appendices

Section 7 records the production provenance, verification checks, and editorial review state of this report.

### Colophon

Table 7.1 summarizes the authorship, formatting checks, and pending human review status for this comparative report.

| Field | Detail |
| --- | --- |
| Date | 2026-12-15 |
| Authors | Antigravity (Gemini 4 Neon, original M0.2 comparison author under James Ross's M0.2 charter); Gemini 3.1 Pro (documentation standards editor) |
| Checks applied | `wide-md --check`, `tests/doc_hygiene.rs`, `tests/m0_report.rs`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, and `git diff --check` |
| Human review status | Agent-written and ready for human review (not yet human-reviewed) |

_Table 7.1. Authorship, automated verification checks, and human editorial review status for the M0.2 comparative evaluation report._

All decision outcomes, oracle grades, and canonical JCS receipt digests under `experiments/m0/results/` remain reproducible offline from the pinned five-file M0 corpus, whereas recorded wall-clock durations, peak RSS figures, and host/container environment descriptors reflect the specific benchmark runs captured during M0.2.
