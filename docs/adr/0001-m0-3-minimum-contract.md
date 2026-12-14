---
title: ADR 0001 — M0.3 minimum contract decisions
summary: Records all eleven M0.3 minimum-contract decisions grounded in M0.2 comparative evidence, with status proposed — awaiting owner sign-off.
type: decision
visibility: public
status: draft
created: 2026-12-14T18:35:00Z
related: [flyingrobots/axio#25, ../../ROADMAP.md, ../../experiments/m0/REPORT.md, ../../experiments/m0/results/report.json, ../../contracts/v1/README.md]
---

# ADR 0001 — M0.3 minimum contract decisions

**Status:** `proposed — awaiting owner sign-off`\
**Date:** 2026-12-14\
**Authority:** Grounded in [experiments/m0/REPORT.md](../../experiments/m0/REPORT.md) and [experiments/m0/results/report.json](../../experiments/m0/results/report.json); governed by [Founding design](<../rfc/founding/Ratified Ridition™.md>) and [ROADMAP.md](../../ROADMAP.md).

> [!IMPORTANT]
> This ADR is `proposed — awaiting owner sign-off` for formal M0.3 ratification. It establishes the actionable normative baseline for M0.4–M3 artifacts without claiming production enforcement or owner ratification.

## 1. Executive summary

All three M0.2 evaluator candidates (`python-baseline`, `regorus-rego`, and `rust-dedicated`) tied cleanly on correctness (`18/18` matched, `0` false positives), deterministic RFC 8785 canonical output (`18/18` three-way byte-identical, combined SHA-256 `06dbd77f...`), offline replay (`4/4` exact, `4/4` mutated refused), counterfactual policy diffs, and cross-environment digest parity (`macOS arm64` and offline Linux Docker `--network=none`). Because semantics and determinism tied, the eleven M0.3 decisions below select the smallest independently implementable contract based on operational footprint, library-embedding fit, explicit security bounds, and retained counter-evidence.

| # | Decision area | Proposed M0.3 choice | Primary M0.2 evidence basis |
| --- | --- | --- | --- |
| 1 | Evaluator backend | Constrained pure Rust core (`axio-core`) | `5.38 ms` cold, `0.91 µs` warm, `1.8 MiB` RSS, `792,144 B` binary, `#![forbid(unsafe_code)]`; counter-evidence retained |
| 2 | Schema authoring | GraphQL SDL + normative JSON Schema 2020-12 | Offline validation without Wesley/Rust tooling; `contracts/v1/axio-v1.graphql` and `contracts/v1/*.schema.json` |
| 3 | Wire representation | Human-readable UTF-8 JSON | Readable inspection, zero custom parser, strict `additionalProperties: false` |
| 4 | Canonical encoding | RFC 8785 (JCS) with IEEE-754 safe integers and explicit array ordering | `18/18` 3-way byte-identical across Python, Regorus, and Rust; `±9_007_199_254_740_991` integer bound |
| 5 | Subject, evidence, and predicate semantics | Exact opaque merge subject, bounded data-driven obligation registry, 4-valued states (`met`, `failed`, `unknown`, `na`) | Addresses closed-enum friction noted in M0.2 counter-evidence without an ad hoc expression language |
| 6 | Trust and admission | Explicit injected trust context, no ambient keys or clocks, in-toto Statement v1 outer envelope | `experiments/m0/candidates/regorus-rego/in-toto-assessment.md` and validated witness |
| 7 | Resource limits | Explicit `16 MiB` input cap, `64` obligations, `4096` observations, `32` dependency depth, `256` release artifacts | Closes unexercised-bounds caveat observed on `rust-dedicated` and `regorus-rego` in M0.2 |
| 8 | CLI contract | Machine JSON Lines + `--human`, distinct exit codes (`0`, `1`, `2`, `3`, `4`) | Separates success, negative/mismatch/discrepancy (`1` on `stdout`), eval error (`2` on `stderr`), usage (`3`), and I/O (`4`) |
| 9 | Exception model | Preserves original adverse outcome and remediation; nonwaivable integrity refusal; disabled in initial live pilot | Verified across M0.2 `exception` and `nonwaivable` fixtures (`4/4` replay); operational issuance deferred until pre-enforcement prerequisites are met |
| 10 | Provider profile | Documented GitHub merge profile assumptions (offline M2b adversarial conformance implemented; live enforcement unauthorized) | `provider.json` prior-head refusal boundary separates eligibility, authorization, and execution |
| 11 | Pilot repository | `flyingrobots/taskalisk` **selected** (settled decision); existing protections preserved | Shadow-first adoption under [Axio-x-Taskalisk ADR](axio-x-taskalisk/Axio-x-Taskalisk-ADR.md) |

_Table 1.1. Summary of all eleven proposed M0.3 contract decisions and their M0.2 evidence anchors._

Each decision is recorded individually in Section 2 so the owner can ratify, amend, or reject any item independently before formal M0.3 ratification (M1–M3 offline capabilities are implemented against this proposed baseline while remaining unratified for enforcement).

## 2. Contract decisions

This section records the eleven M0.3 contract decisions required by [ROADMAP.md](../../ROADMAP.md) M0.3 and Founding Design §20, preserving counter-evidence and explicit limitations from [experiments/m0/REPORT.md](../../experiments/m0/REPORT.md) and [experiments/m0/results/report.json](../../experiments/m0/results/report.json).

### Decision 1: Evaluator backend — constrained pure Rust core (`axio-core`)

Axio adopts a constrained pure Rust library crate (`axio-core`, `#![forbid(unsafe_code)]`, no ambient network, filesystem, environment, or wall-clock effects) as its primary evaluator backend. In M0.2 (`experiments/m0/results/report.json`), `rust-dedicated` achieved `5.38 ms` cold evaluation, `0.91 µs` warm evaluation (`584×` faster than `regorus-rego` at `531.48 µs`), `4.39 µs` offline verification (`161×` faster than `regorus-rego` at `706.08 µs`), `1,776 KiB` host / `1,824 KiB` Linux peak RSS, and a `792,144 B` standalone binary with zero interpreter runtime, directly embeddable into the Rust CLI and Parley-vous. Retained counter-evidence from `experiments/m0/REPORT.md` §6 is acknowledged explicitly: `python-baseline` matched all `18/18` semantic and canonical byte checks with zero third-party dependencies (`27,888 B`, `833` code lines vs. `1,466` code lines in Rust), proving that `axio-core` earns its place through operational footprint and library embedding rather than semantic necessity.

The pure Rust core remains replaceable behind the normative v1 contract so any independent implementation can reproduce identical receipts.

### Decision 2: Schema authoring — GraphQL SDL plus normative JSON Schema 2020-12

Axio authors its human-oriented structural contract in GraphQL SDL ([contracts/v1/axio-v1.graphql](../../contracts/v1/axio-v1.graphql)) and publishes normative, self-contained JSON Schema 2020-12 documents ([contracts/v1/merge-input.schema.json](../../contracts/v1/merge-input.schema.json), [contracts/v1/receipt.schema.json](../../contracts/v1/receipt.schema.json), [contracts/v1/evaluation-error.schema.json](../../contracts/v1/evaluation-error.schema.json), [contracts/v1/in-toto-decision.schema.json](../../contracts/v1/in-toto-decision.schema.json), [contracts/v1/release-input.schema.json](../../contracts/v1/release-input.schema.json), [contracts/v1/release-receipt.schema.json](../../contracts/v1/release-receipt.schema.json), and [contracts/v1/release-publication.schema.json](../../contracts/v1/release-publication.schema.json)) for machine wire validation.

Per Founding Design §20, Table 2.0 compares the preferred GraphQL SDL candidate against schema-authoring alternatives on the same contract requirements:

| Candidate | Human readability | Independent offline validation | Strict wire bounds (`additionalProperties`, `±(2^53-1)`) | Tooling independence | Assessment |
| --- | --- | --- | --- | --- | --- |
| GraphQL SDL + normative JSON Schema 2020-12 (selected) | High (concise SDL types) | Standard JSON Schema 2020-12 + stdlib Python validator | Native in JSON Schema 2020-12 | Zero Rust/Wesley dependency | Selected; automated field-level drift detection enforces lockstep parity |
| Standalone JSON Schema 2020-12 only | Moderate (verbose `$defs`) | Standard JSON Schema 2020-12 | Native | Zero Rust/Wesley dependency | Viable fallback, but loses compact human overview of the domain model |
| GraphQL SDL + Wesley-generated codecs only | High | Requires Wesley toolchain | Not expressible in SDL alone | Fails M0.2 observation (`wesley-cli-rust` CLI limitations) | Rejected for v1 normative boundary; Wesley remains an optional adapter |
| Protobuf / FlatBuffers / CDDL + CBOR | Moderate | Requires binary schema compiler or CBOR decoder | Requires custom canonicalization profile | Adds binary toolchain friction for operators | Rejected for v1 human-inspectable JSON wire contract |
| Language-first structs (Rust / TypeScript) | High in one language | Ties contract to one compiler/runtime | Ad hoc per language | Violates HEXAGON replaceability | Rejected |

_Table 2.0. Founding Design §20 schema-authoring comparison against v1 contract requirements._

**Contract ownership and drift prevention:** The Draft 2020-12 JSON Schemas own normative wire validation (`additionalProperties: false`, required keys, explicit nullability, exact 64-character SHA-256 bounds, and IEEE-754 safe integer bounds), while `contracts/v1/axio-v1.graphql` owns the human-oriented structural summary. Because GraphQL SDL cannot alone distinguish optional-absent, optional-nullable, and required-nullable wire fields, automated field-level drift detection in both Rust (`tests/d1_contract_conformance.rs`) and the standalone Python 3 validator (`contracts/v1/validate_independent.py`) pairs SDL parsing of every `input`, `type`, and `enum` with an explicit tested wire-presence and nullability contract map, failing immediately on any missing field, extra field, required-vs-optional presence drift, nullability drift, or enum discrepancy (`ObligationState`, `AdverseObligationState`, `CollectionState`) across all mapped normative schemas.

Independent implementers can validate all v1 documents using standard JSON Schema 2020-12 tooling without installing Rust or Wesley.

### Decision 3: Wire representation — human-readable UTF-8 JSON

Axio uses UTF-8 JSON as its sole v1 wire representation for merge inputs, release inputs, decision receipts, standalone policies, publication records, evaluation errors, and outer in-toto envelopes. Human-readable JSON allows operators and external consumers (such as Baton and SLAPS) to inspect retained evidence bundles and receipts with standard tools without a proprietary decoder.

Wire admission separates **strict decoder responsibilities** from **JSON Schema 2020-12 responsibilities** uniformly across every v1 CLI and library entry point (`evaluate`, `verify`, `explain`, `diff-policy`, `evaluate-release`, `verify-release`, and `reconcile-release`):

- **Strict decoder (`parse_strict_json_value`):** Enforces the pre-parse raw byte cap (`16 MiB`), valid UTF-8, duplicate JSON object-key rejection at every nesting depth (including nested policy maps such as `dependencies`, `obligation_specs`, and `trusted_producers`), IEEE-754 exact safe integer bounds (`±(2^53 - 1)`), rejection of floating-point numbers and non-finite numeric tokens, and rejection of trailing non-whitespace tokens.
- **JSON Schema 2020-12:** Owns structural shape, required vs. optional property presence, `"additionalProperties": false`, field types, explicit nullability (`missing`, `null`, empty, `0`, and `false` strictly distinct), closed enums, string lengths, and regex patterns (such as exact 64-character lowercase SHA-256 digests).

All v1 wire documents remain valid UTF-8 JSON conforming to both the strict decoder and their declared schema identifier.

### Decision 4: Canonical encoding — RFC 8785 (JCS) with safe integers and explicit array ordering

Axio adopts RFC 8785 JSON Canonicalization Scheme (JCS) over UTF-8 with SHA-256 digests (`hex` lowercase, 64 characters) for canonical document identity, policy digests, evidence manifest digests, and receipt digests. All three M0.2 implementations achieved `18/18` three-way byte-identical RFC 8785 outputs across macOS `arm64` and offline Linux Docker (`experiments/m0/results/report.json`). To close the Python large-integer edge documented in `experiments/m0/REPORT.md` Table 3.1, v1 restricts all JSON integers in canonicalized documents to IEEE-754 exact safe integer bounds (`-9_007_199_254_740_991` to `9_007_199_254_740_991`, i.e., `±(2^53 - 1)`), forbids floating-point numbers in v1 contract fields, mandates UTF-16 code-unit object-key sorting per RFC 8785 §3.2.3, enforces explicit array ordering (`obligations` sorted ascending by `id`, `evidence` sorted ascending by observation `identity`), and applies domain separation via explicit `schema`, `profile`, `evaluator_semantics`, and `result_kind` fields.

Canonical identity binds every normative component necessary to interpret a receipt: `schema`, `profile`, `evaluator_semantics`, `result_kind`, `policy_digest`, and `evidence_manifest_digest` (plus `artifact_manifest_digest` on release receipts). Unsupported versions must fail closed with an evaluation error. Absent keys, explicit `null`, and present values remain strictly distinct through decoding and JCS canonicalization: in particular, `Observation.occurrence_tick` preserves all three states (`absent` -> `ea6612386599…`, explicit `null` -> `e0f92dc936ac…`, integer `95` -> `fbbecac0c3b2…`), while optional non-nullable fields (`Policy.obligation_specs`, `ReleaseObservation.{attestation_uri, predicate_type}`, `PublicationAuthorization.reason`, `ObservedPublication.detail`, `MergeDecisionPredicate.{evidence_references, evaluation_context}`) reject explicit `null`, and required nullable fields (`MergeInput.grant`, `ReleaseInput.grant`, `MergeReceipt.exception`, `ReleaseReceipt.exception`) reject omission (full audit in [contracts/v1/README.md](../../contracts/v1/README.md)).

### Decision 5: Subject, evidence, and predicate semantics — exact merge subject, bounded obligation registry, 4-valued states

Axio evaluates an exact opaque merge subject (`id`, `repository`, `pull_request`, `target`, `base`, `head`, `integration`) against explicit observations bound to that exact subject, attempt, tick, producer, and collection completeness. Each required obligation evaluates to one of four closed states: `met`, `failed`, `unknown`, or `na`. To resolve the closed-enum extensibility friction identified as M0.2 counter-evidence (`experiments/m0/REPORT.md` §6), v1 publishes a normative language-independent built-in obligation registry ([contracts/v1/obligation-registry.json](../../contracts/v1/obligation-registry.json)) bound to `evaluator_semantics` (`axio.merge.eval/1` and `axio.release.eval/1`) alongside a bounded, data-driven `obligation_specs` map on `Policy` mapping obligation IDs to explicit `{positive_outcomes, adverse_outcomes}` string sets—allowing new repository obligations without recompiling `axio-core` and without introducing a Turing-complete or ad hoc expression language.

**Supersession before completeness:** For every obligation (in both merge and release evaluation), applicability checks exact obligation ID, exact subject binding, trusted producer authority, and freshness (`window_start_tick <= tick <= window_end_tick`) *before* checking `collection` completeness or outcome polarity. The evaluator computes `max_attempt` over all applicable observations—including `collection: "incomplete"` and unrecognized outcomes. If any applicable observation at `max_attempt` has `collection: "incomplete"`, the obligation MUST evaluate to `state: "unknown"`, `reason: "evidence.missing"`, `evidence: []` and MUST NEVER fall back to an older attempt or establish `met`. Contradictory complete observations at `max_attempt`, untrusted producers, stale ticks outside `[window_start_tick, window_end_tick]`, subject mismatches, unrecognized outcomes at `max_attempt`, and incomplete collections never silently produce `met`.

**Semantic compatibility assessment:** Fixing newer-incomplete-attempt supersession is a pre-ratification v1 defect fix applied while ADR 0001 remains `proposed — awaiting owner sign-off` and before freezing `axio.merge.eval/1` and `axio.release.eval/1`. Frozen M0 comparative inputs under `docs/m0/` remain untouched, and all previously published M0.4 golden vectors and cross-architecture canonical digests remain byte-identical.

Evaluation errors (`result_kind: "evaluation_error"`) remain strictly distinct from valid negative receipts (`result_kind: "receipt"`, `effective_eligibility: false`).

### Decision 6: Trust and admission — explicit injected trust context and in-toto Statement v1 envelope

Axio's pure evaluator accepts all trust roots and time bounds exclusively through the explicit `EvaluationContext` (`evaluation_tick`, `window_start_tick`, `window_end_tick`, `trusted_producers`, `trusted_grant_issuers`) with zero ambient keys, ambient clocks, or hidden environment reads. Grounded in [in-toto-assessment.md](../../experiments/m0/candidates/regorus-rego/in-toto-assessment.md) and its validated witness ([in-toto-witness.json](../../experiments/m0/candidates/regorus-rego/in-toto-witness.json)), v1 adopts `https://in-toto.io/Statement/v1` with `predicateType: "https://axio.flyingrobots.dev/predicates/merge-decision/v1"` as the portable outer envelope for decision receipts, keeping DSSE signatures, key discovery, revocation, and runtime provenance strictly outside the canonical receipt digest.

Deterministic offline verification stays inside the pure core while effectful key-management and live-provider checks stay in HEXAGON adapters.

### Decision 7: Resource limits — explicit input and structural caps

To close the unexercised resource-limit caveat recorded for `rust-dedicated` and `regorus-rego` in `experiments/m0/REPORT.md` Table 3.1, v1 mandates explicit, bounded limits across every conforming evaluator and validator, with explicit enforcement timing:

| Constant | Normative v1 limit | Enforcement timing | Purpose |
| --- | --- | --- | --- |
| `MAX_INPUT_BYTES` | `16777216` (`16 MiB`) | Pre-parse (bounded file read and raw slice length check before JSON decoding) | Maximum raw UTF-8 byte length of any JSON wire document (bundles, receipts, policies, authorizations, publications) |
| `MAX_OBLIGATIONS` | `64` | During decoding / pre-evaluation structural validation | Maximum distinct required obligations, dependency entries, nonwaivable entries, or `obligation_specs` entries per policy |
| `MAX_OBSERVATIONS` | `4096` | During decoding (strict array cap) and pre-evaluation validation | Maximum observation records per merge or release input bundle |
| `MAX_DEPENDENCY_DEPTH` | `32` | During decoding / pre-evaluation structural validation | Maximum acyclic dependency chain depth across policy obligations (cycles refused) |
| `MAX_ARTIFACTS` | `256` | During decoding / pre-evaluation structural validation | Maximum artifact entries in a release subject or observed publication record |

_Table 2.1. Normative v1 resource limits and enforcement timing._

**Release artifact payload streaming:** Exact-byte release verification (`verify-release` and `verify_release_independent.py`) hashes release artifact files on disk using bounded `8 KiB` streaming SHA-256 reads independently of the `16 MiB` JSON document limit, so large release archives never require in-memory buffering while JSON metadata documents remain strictly capped at `16 MiB`.

Any JSON input exceeding these limits or containing a dependency cycle must be refused deterministically with an `EvaluationError` rather than truncated or silently ignored.

### Decision 8: CLI contract — JSON Lines, `--human`, and distinct exit codes

The v1 CLI emits deterministic machine-readable JSON Lines on `stdout` by default and provides an explicit `--human` flag for human-readable diagnostic summaries, reserving `stderr` for structured evaluation/verification errors and operational CLI/I/O diagnostics. Exit codes strictly distinguish successful commands, valid negative/mismatch/discrepancy outcomes, and errors so orchestrators never confuse an ineligible merge or verification mismatch with a tool crash:

| Exit code | Meaning | Stream contract |
| --- | --- | --- |
| `0` | Successful command, including eligible evaluation (`effective_eligibility: true`), successful verification (including verification of a valid negative receipt), `explain`, `diff-policy`, and clean `reconcile-release` | Canonical result JSON line (or `--human` summary) on `stdout`; `stderr` empty |
| `1` | Valid negative evaluation (`effective_eligibility: false`), verification mismatch (`verified: false`), or reconciliation discrepancy (`discrepancies` non-empty), according to the command | Canonical negative receipt, verification report, or reconciliation report on `stdout`; `stderr` empty |
| `2` | Structured evaluation, schema, or verification error (`result_kind: "evaluation_error"`) | Structured `EvaluationError` JSON line (or `--human` diagnostic) emitted on `stderr`; `stdout` empty |
| `3` | CLI usage or argument error | Structured CLI error JSON line (or `--human` diagnostic) emitted on `stderr`; `stdout` empty |
| `4` | I/O or filesystem error (unreadable input, write failure) | Structured CLI error JSON line (or `--human` diagnostic) emitted on `stderr`; `stdout` empty |

_Table 2.2. Normative v1 CLI exit codes and stream contracts across `evaluate`, `verify`, `explain`, `diff-policy`, `evaluate-release`, `verify-release`, and `reconcile-release`._

Machine consumers parse the structured JSON contract and exit code together without scraping `--human` output.

### Decision 9: Exception model — preserved adverse outcome, nonwaivable integrity refusal, and pilot disablement

In the offline pure core, an `ExceptionGrant` matches by explicit string identifiers (`grant.issuer` in `context.trusted_grant_issuers`, `grant.policy == policy.id`, `grant.subject == subject.id`, `grant.obligation`, and `first_tick <= evaluation_tick <= last_tick`) and may adjust `effective_eligibility` to `true` only when `policy.exception_allowed` is `true` and the target obligation is not listed in `policy.nonwaivable`. When an exception applies, the receipt MUST preserve `ordinary_eligibility: false`, preserve the obligation's original adverse state (`failed` or `unknown`) inside `obligations`, and record the full `AppliedException` (`grant_issuer`, `obligation`, `original_state` restricted to `AdverseObligationState` (`failed` or `unknown`) and matching the preserved obligation state, `reason`, `remediation`, `validity_interval`). Grants targeting a `nonwaivable` obligation, an unauthorized issuer, a mismatched subject/policy, or an expired tick interval are refused without altering eligibility. Integrity requirements (such as `nonwaivable` obligations) remain intrinsically nonwaivable.

**Offline identifier matching vs. authenticated production authorization:** Offline core evaluation matches `ExceptionGrant.policy` and `ExceptionGrant.subject` by opaque string IDs against caller-supplied trust context; it does **not** constitute authenticated production grant authorization. Production enforcement requires independently authenticated issuance cryptographically bound to `policy_digest` and complete subject coordinates (repository, pull request / release version, base/head/integration or source commit and `artifact_manifest_digest`) so a grant cannot be forged or replayed across force-pushes or policy revisions.

**Initial live pilot policy:** Operational exception issuance and consumption remain **disabled during the initial live pilot** (`flyingrobots/taskalisk` shadow pilot: pilot policies keep `exception_allowed: false` and `trusted_grant_issuers: []`, while core exception semantics and conformance tests remain verified offline). Before operational exceptions may be enabled for any enforcement profile, all five of the following pre-enforcement prerequisites MUST be designed, implemented, and verified:

1. **Authorized grant issuers:** Explicit governance and trust-anchor roster defining which principals or keys may issue grants for each repository and policy.
2. **Grant authenticity:** Cryptographic signing and offline verification of `ExceptionGrant` payloads (binding issuer identity to a verifiable signature outside the pure core).
3. **Revocation semantics:** Deterministic revocation or early-invalidation handling (for example, short-lived validity windows, revocation lists, or superseding revocation records).
4. **Subject and policy binding:** Strict binding of grants to exact subject coordinates (commit/integration identity) and `policy_digest` so a grant cannot be replayed across pull requests, force-pushes, or policy revisions.
5. **Auditable issuance workflows:** Dual-control or break-glass approval workflows, mandatory follow-up remediation tracking, and immutable audit logging of every grant issued and consumed.

Exceptions remain auditable overrides on top of unmodified factual outcomes rather than silent erasures of failed obligations, and integrity requirements remain intrinsically nonwaivable.

### Decision 10: Provider profile — GitHub merge profile assumptions and offline M2b conformance

The v1 contract models provider-agnostic exact-subject observations while documenting GitHub merge-profile assumptions ([docs/profiles/github-merge-v1.md](../profiles/github-merge-v1.md)). As demonstrated by the unscored `docs/m0/provider.json` refusal boundary in `experiments/m0/REPORT.md` §5, Axio's eligibility receipt (`effective_eligibility: true`), independent merge authorization, and GitHub forge execution (`merged: false` on `prior-head-change-request`) are three separate facts. Collection completeness (`collection` state), pagination exhaustion, check-run/review supersession across force-pushes, and branch-protection race windows remain explicit adapter responsibilities that are verified offline in the M2b adversarial conformance suite (`tests/m2b_provider_conformance.rs`); live enforcement still requires retained live shadow evidence and a separate owner promotion ADR.

No production GitHub enforcement or required-check replacement is authorized by this ADR.

### Decision 11: Pilot repository — `flyingrobots/taskalisk` selected with existing protections preserved

`flyingrobots/taskalisk` is **selected** as the shadow-pilot repository (settled decision). Consistent with [Axio-x-Taskalisk ADR](axio-x-taskalisk/Axio-x-Taskalisk-ADR.md) and [ROADMAP.md](../../ROADMAP.md), the pilot runs strictly in shadow mode with all existing branch protections and legacy admission gates preserved unchanged; Taskalisk consumes Axio outputs through replaceable adapters where `authorizes_merge` remains `false` under Axio receipts.

Real pilot evidence from `flyingrobots/taskalisk` will inform any future promotion ADR without risking live merge safety.

## 3. Unresolved items and caveats

Three caveats remain explicitly tracked rather than hidden behind this ADR:

1. **Cross-architecture parity and M3 release rehearsal (`#44`):** Offline Docker `linux/arm64` and `linux/amd64` canonical receipt digest parity (`3/3` merge and release inputs byte-identical under `--network=none`) is retained in `experiments/cross-arch/results.json`, and `.github/workflows/cross-arch-conformance.yml` exercises native GitHub Actions `ubuntu-latest` (`x86_64`) and `macos-latest` (`arm64`) parity plus real-binary M3 release rehearsal (`scripts/release-rehearsal.sh`). The emulation vs. native-hardware distinction is preserved explicitly: the local retained `experiments/cross-arch/results.json` run used Docker emulation for `linux/amd64` on an `arm64` host, whereas native dual-hardware verification runs on GitHub Actions `ubuntu-latest` (`x86_64`) and `macos-latest` (`arm64`).
2. **Exception grant issuance and signing authority:** Operational exception issuance, cryptographic grant signing, and revocation workflows remain open pre-enforcement prerequisites before exceptions may be enabled on any enforcement profile.
3. **OS-level `rlimit` enforcement:** Process memory and CPU limits remain an operational deployment concern outside the pure Rust core.

Recording these open items explicitly preserves the evidence discipline required by [ROADMAP.md](../../ROADMAP.md).

## Appendices

### Colophon

- **Date:** 2026-12-14
- **Authors:** Antigravity (delegated worker for `flyingrobots/axio#25`) under James Ross's M0.3 charter.
- **Checks applied:** `tests/m0_4_contracts.rs`, `python3 contracts/v1/validate_independent.py`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, and `git diff --check`.
- **Review status:** `proposed — awaiting owner sign-off`; independent Baker Street review and human ratification pending.
