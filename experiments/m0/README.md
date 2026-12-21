---
title: M0.2 implementation comparison charter
summary: Frozen scope, semantic boundary, oracle-leakage rules, canonicalization protocol, and 18-hour budget for comparing three Axio evaluator candidates.
type: reference
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T09:30:00-08:00
updated: 2026-12-21T14:53:00Z
related: [flyingrobots/axio#8, flyingrobots/axio#16, ../../docs/m0/README.md, ../../ROADMAP.md]
---

# M0.2 implementation comparison charter

This charter governs the bounded M0.2 implementation trials under `experiments/m0/`. It compares three working evaluator candidates against identical, oracle-free semantic inputs assembled from the frozen [M0 corpus](../../docs/m0/README.md) without modifying the existing `axio check` CLI or frozen fixture files. No evaluator selection, permanent wire contract, or production enforcement is authorized by this experiment.

## 1. Budget and frozen inputs

The approved M0.2 engineering budget is **18 human-hours** with a hard stop and explicit reporting of any incomplete measurements; the earlier six-hour budget applied only to M0.1. Every candidate and comparison task operates against the exact five-file baseline pinned in [the M0.2 experiment manifest](manifest.json) at commit `847f25409d033ab0fee064a49ea94ba678bb0637`.

| File | SHA-256 digest | Role in M0.2 |
| --- | --- | --- |
| `docs/m0/cases.csv` | `81bf20d20a4b3186d57144720ebea90258e70f80f2f5d94d2cbef0632764290c` | 18 scored comparison cases |
| `docs/m0/evidence.csv` | `4188eea728138f98a215648ce207076e85b4264fd2d4790859cbf81006c89859` | Observation records |
| `docs/m0/grants.csv` | `a679d96075a1879423423ee76afec1039c9523a3101dccf3b907a058a998434f` | Exception grants |
| `docs/m0/policies.csv` | `9dea5896ac5934224a716f71175e051238164dca6a0308f0792223a902445930` | Authoritative policies |
| `docs/m0/provider.json` | `fe1a2ca88da5bba9061fc59d71362c137ca2ac3206b61701f8381436bc510b46` | Separate unscored provider-refusal boundary witness |

_Table 1.1. All five frozen `docs/m0/` inputs pinned for M0.2. The M0.1 CLI pins only the four CSV digests; M0.2 records `provider.json` alongside them for full reproducibility._

Preserving all five digests unchanged ensures every candidate is measured against identical baseline bytes.

## 2. Harness versus candidate semantic boundary

Protecting the validity of the comparison requires keeping all acceptance semantics inside each candidate rather than inside a shared harness. The harness owns transport, isolation, grading, and measurement; each candidate owns every semantic decision.

| Component | Owned responsibilities |
| --- | --- |
| Comparison harness (`experiments/m0/harness/`) | Read and decode fixture files; verify all five digests; resolve table references into self-contained oracle-free input documents; launch candidates in isolated temporary working directories; capture raw bytes and phase measurements; validate output structure; grade against frozen expectations; preserve all evidence including failures. |
| Each candidate (`experiments/m0/candidates/*`) | Evidence applicability; producer trust evaluation; freshness; completeness; attempt supersession; contradiction handling; duplicate-identity detection; policy validity and cycle detection; unsupported-semantics refusal; obligation satisfaction; exception applicability; ordinary and effective eligibility; explanations with supporting evidence references; independent canonical receipt serialization. |

_Table 2.1. Strict division of labor between the comparison harness and each candidate. Any shared component performing semantic work must be disclosed and accounted for._

This separation prevents a shared wrapper from hiding the true semantic implementation cost of any candidate.

## 3. Oracle-leakage prevention

Fixture identifiers such as `wrong-head`, `stale`, `contradiction`, `pass`, `previous`, and `expired` carry semantic hints that must never reach a candidate process. Before invoking any candidate, the harness resolves all table references into concrete semantic values and strips every fixture-only identifier (`case` name, `evidence` row key, expected outcome columns, and `rationale`), while preserving semantic identities including intentional collisions such as duplicate observation identity `c2`.

Candidates execute in fresh temporary working directories containing only the single assembled input file, with `docs/m0/` and expected outcomes inaccessible from the working directory.

## 4. Candidates and finite research outcomes

Three experimental candidates are evaluated fairly under identical inputs and the unweighted ten-criterion rubric in [docs/m0/README.md](../../docs/m0/README.md).

| Candidate | Accurate label | Budget | Key constraints |
| --- | --- | --- | --- |
| Candidate 1 | Native protections plus Python 3 standard-library baseline | 2h | Straightforward stdlib evaluation; no bespoke policy language; account separately for any canonicalization dependency; keep assumed native protections visibly separate from demonstrated provider guarantees. |
| Candidate 2 | Regorus executing Rego | 3h | Pin `regorus` version and features; document admitted Rego subset; constrain nondeterministic or effectful built-ins; supply evaluation time explicitly; separate policy-load from evaluation timing; document wrapper complexity and any out-of-Rego semantics; include a four-question in-toto Statement v1 representation and verification assessment with a working witness. |
| Candidate 3 | Constrained dedicated Rust evaluator | 3h | Smallest typed predicate algebra required by the fixtures; no ad hoc expression language; pure core with no ambient I/O or clocks; zero shared semantic code with the harness. |

_Table 4.1. Candidate specifications and hard time boxes. Rust enjoys no presumption of victory._

Every candidate task closes with one finite research outcome: (a) a working implementation with retained results, (b) a reproducible incompatibility with required semantics, (c) a demonstrated resource or integration limitation, or (d) documented budget exhaustion with retained partial artifacts and explicit unanswered questions subject to owner disposition. Budget exhaustion alone never counts as passing evidence.

## 5. Canonicalization and provenance separation

M0.2 uses **RFC 8785 (JCS)** as the experimental canonical encoding while leaving permanent encoding selection open for M0.3. Because normalizing all candidate outputs through one shared harness library would test only that library, the harness preserves each candidate's raw output bytes before any normalization and reports semantic equivalence, repeatability, and cross-implementation equivalence as three distinct comparisons.

| Comparison | Question answered |
| --- | --- |
| Semantic equivalence | Did the candidates reach equivalent obligation states, eligibility decisions, or error categories? |
| Repeatability | Does each candidate reproduce its own exact canonical bytes across repeated isolated runs? |
| Cross-implementation equivalence | Do independent implementations produce byte-identical canonical receipts for equivalent decisions? |

_Table 5.1. Three-part canonicalization evaluation. Unrelated encodings or differing bytes are retained rather than smoothed over._

Canonical decision receipts follow a deterministic projection with explicit ordering rules: `obligations` sorted ascending by `id`, `evidence` references sorted ascending by observation identity, and `reasons` sorted ascending by code. Provenance metadata (binary digest, implementation version, execution measurements, and Parley-vous invocation receipts) lives in an outer provenance envelope outside the canonical decision digest, while the semantic evaluator identity remains inside the decision.

## 6. Unscored diagnostic suite, provider boundary, and consumer example

Because the 18-case frozen corpus is small enough to overfit, M0.2 runs a separate **unscored diagnostic suite** defined in [the M0.2 experiment manifest](manifest.json) covering nine metamorphic and boundary checks: renaming fixture-only identifiers, reordering semantically unordered observations, freshness lower boundary (tick `80` to `79`), freshness upper boundary (tick `100` to `101`), same-attempt contradiction, grant subject mismatch, unauthorized grant issuer, integration candidate change with retained head, and repeated canonical bytes.

The separate `docs/m0/provider.json` scenario stays excluded from the 18-case candidate score and demonstrates that positive eligibility, independent merge authorization, and provider refusal (`merged: false`) are independent facts. The harness (`experiments/m0/harness/`) also produces an illustrative, non-authoritative external-consumer projection for Baton and SLAPS with `authorizes_merge: false`.

```sh
cargo run --manifest-path experiments/m0/harness/Cargo.toml --locked -- provider-demo .
cargo run --manifest-path experiments/m0/harness/Cargo.toml --locked -- grade --repo . --out /tmp/m0-grade --candidate "python-baseline=python3 $(pwd -P)/experiments/m0/candidates/python-baseline/evaluator.py"
```

_Listing 6.1. Harness entrypoints for the separate provider-boundary demo and isolated candidate grading._

Run from the repository root in a checkout whose absolute path contains no whitespace. The harness splits each `--candidate` command on whitespace, then launches the evaluator in a fresh working directory. The absolute script path keeps the evaluator reachable. Pass additional `--candidate` flags to compare candidates without exposing expected outcomes.

## 7. Portability and execution-phase measurements

Portability is verified by reproducing the comparison inside a Linux Docker container alongside the macOS host, recording host and guest operating systems, processor architecture, container image digest, compiler and runtime versions, dependency lockfiles, all five input digests, and offline network state (`--network=none` during evaluation). A Linux container on Apple Silicon demonstrates cross-environment portability rather than cross-architecture portability.

Operational measurements record five phases separately — cold execution, warm execution, policy loading, receipt construction, and independent verification — alongside peak memory, source lines, installed bytes, direct and transitive dependencies, and measured maintenance effort. Unanswered questions or unavailable measurements are marked explicitly, and M0.2 stops for owner review before M0.3 ratification.

## 8. Retained M0.2 evidence and reproduction

All M0.2 comparison results and final reports are indexed in Table 8.1 and verified offline by `cargo test --workspace --locked`.

| Artifact | Path | Role |
| --- | --- | --- |
| Comparative analysis (human-readable) | [REPORT.md](REPORT.md) | Unweighted ten-criterion synthesis, caveats, in-toto summary, and M0.3 recommendation with counter-evidence |
| Comparative report (machine-readable) | [results/report.json](results/report.json) | Structured rubric synthesis verified by `tests/m0_report.rs` |
| Semantic & diagnostic results | [results/semantic.json](results/semantic.json) | 18-case grades, 3-way canonical byte equivalence, 9 unscored diagnostics, `provider.json` demo, Baton/SLAPS consumer projection |
| Replay & counterfactual results | [results/replay_counterfactual.json](results/replay_counterfactual.json) | Offline positive/negative `verify` replay and `minimal` vs. `missing-review` counterfactual diffs |
| Operational & Docker results | [results/operational.json](results/operational.json) | Cold/warm/load/encode/verify timings, peak RSS, footprint, maintenance trial, and offline Linux Docker parity |
| Linux Docker portability build | [Dockerfile](Dockerfile) | Pinned `rust:1.100.1-slim-bookworm` container evaluated with `docker run --rm --network=none` |
| Operational measurement script | [measure_operational.py](measure_operational.py) | Reproducible host and container measurement driver |

_Table 8.1. Complete index of retained M0.2 comparison artifacts under `experiments/m0/`._

Reproduce the offline Linux Docker portability verification with `docker build -f experiments/m0/Dockerfile -t axio-m0-operational:local . && docker run --rm --network=none axio-m0-operational:local` (this charter reference is agent-written and ready for human review).
