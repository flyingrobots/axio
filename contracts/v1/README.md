---
title: Axio v1 normative contracts
summary: Normative v1 contract identity, versioning, domain separation, RFC 8785 canonical encoding rules, explicit array ordering, and resource limits.
type: reference
visibility: public
version: "1"
authors: [Gemini 3.1 Pro]
created: 2026-12-14T18:35:00Z
updated: 2026-12-26T12:21:00Z
related: [flyingrobots/axio#95, flyingrobots/axio#25, ../../docs/adr/0001-m0-3-minimum-contract.md, ../../ROADMAP.md]
---

# Axio v1 normative contracts

This directory publishes the M0.4 normative v1 contract artifacts for Axio merge eligibility evaluation, verifiable offline with standard JSON Schema 2020-12 tooling and Python 3 standard library only—no Rust, Wesley, or third-party dependencies required.

## 1. Contract identity, versioning, and domain separation

Every v1 wire document carries explicit domain-separation fields binding its schema version, profile, evaluator semantics, and result kind so that an error can never be mistaken for a negative receipt and an unsupported contract version fails closed.

| Artifact | File | Normative identifier |
| --- | --- | --- |
| GraphQL structural SDL | [axio-v1.graphql](axio-v1.graphql) | Structural authoring source for v1 types |
| Merge input schema | [merge-input.schema.json](merge-input.schema.json) | `schema: "axio.merge.input/1"` |
| Merge receipt schema | [receipt.schema.json](receipt.schema.json) | `schema: "axio.merge.receipt/1"`, `profile: "merge/1"`, `evaluator_semantics: "axio.merge.eval/1"`, `result_kind: "receipt"` |
| Evaluation error schema | [evaluation-error.schema.json](evaluation-error.schema.json) | `schema: "axio.merge.error/1"`, `evaluator_semantics: "axio.merge.eval/1"`, `result_kind: "evaluation_error"` |
| in-toto decision envelope schema | [in-toto-decision.schema.json](in-toto-decision.schema.json) | `_type: "https://in-toto.io/Statement/v1"`, `predicateType: "https://axio.flyingrobots.dev/predicates/merge-decision/v1"` |
| Release input schema (M3) | [release-input.schema.json](release-input.schema.json) | `schema: "axio.release.input/1"` |
| Release receipt schema (M3) | [release-receipt.schema.json](release-receipt.schema.json) | `schema: "axio.release.receipt/1"`, `profile: "release/1"`, `evaluator_semantics: "axio.release.eval/1"`, `result_kind: "receipt"` |
| Observed publication schema (M3) | [release-publication.schema.json](release-publication.schema.json) | `schema: "axio.release.publication/1"` |
| Normative obligation registry | [obligation-registry.json](obligation-registry.json) | `schema: "axio.obligation_registry/1"` bound to `axio.merge.eval/1` and `axio.release.eval/1` |
| RFC 8785 golden vectors | [golden-vectors.json](golden-vectors.json) | Cross-implementation canonical byte and SHA-256 digest vectors |
| Independent validator | [validate_independent.py](validate_independent.py) | Standalone Python 3 stdlib JSON and RFC 8785 verifier |
| Independent release verifier (M3) | [verify_release_independent.py](verify_release_independent.py) | Standalone Python 3 stdlib exact-byte release receipt / in-toto Statement v1 verifier |

_Table 1.1. Normative v1 contract files and their domain-separation identifiers._

Breaking structural or semantic changes require incrementing the major version suffix (for example, `axio.merge.receipt/2` or `axio.merge.eval/2`). All v1 JSON Schemas set `"additionalProperties": false` and reject unknown fields.

## 2. Canonical encoding and ordering rules

Canonical digests (`policy_digest`, `evidence_manifest_digest`, `evaluation_input_digest`, `artifact_manifest_digest`, and receipt `decision_digest.sha256` / `receipt_digest.sha256`) are computed as lowercase 64-character hexadecimal SHA-256 over the UTF-8 bytes of the document's RFC 8785 (JCS) canonical JSON serialization with no trailing newline.

| Rule | Normative requirement |
| --- | --- |
| Object key ordering | Sorted lexicographically by UTF-16 code units per RFC 8785 §3.2.3 (note: supplementary plane characters `U+10000`–`U+10FFFF` encode as surrogate pairs `0xD800`–`0xDFFF`, sorting before BMP code points `U+E000`–`U+FFFF`) |
| Safe integer bounds | Every integer MUST lie within IEEE-754 exact safe integer bounds: `-9_007_199_254_740_991` to `9_007_199_254_740_991` (`±(2^53 - 1)`). Integers outside this range and non-integer floating-point numbers are rejected |
| Duplicate keys | Duplicate object keys are forbidden and MUST be rejected at parse time |
| `obligations` array ordering | Sorted ascending by UTF-16 code-unit order of `obligation.id` |
| `evidence` array ordering | Sorted ascending by UTF-16 code-unit order of observation `identity` |
| Digest encoding | Exact 64-character lowercase hexadecimal SHA-256 (`minLength: 64`, `maxLength: 64`, `\A[0-9a-f]{64}\Z`; trailing newlines and extra characters rejected) |
| `policy_digest` preimage | `SHA-256(JCS(input.policy))` over the exact decoded `policy` object from `MergeInput` or `ReleaseInput` |
| `evidence_manifest_digest` preimage | `SHA-256(JCS({"observations": input.observations_sorted}))` where `observations_sorted` contains every observation in `input.observations` (including rejected or inapplicable observations so the manifest commits to the entire supplied evidence set), sorted lexicographically by `(identity, obligation, producer, attempt, tick, head, integration, collection, outcome, ...)` |
| `evaluation_input_digest` preimage | `SHA-256(JCS({"domain": DOMAIN, "schema": input.schema, "subject": canonical_subject, "context": canonical_context, "policy": input.policy, "observations": input.observations_sorted, "grant": input.grant}))`, where `DOMAIN` is `"axio.merge.evaluation_input/1"` (merge) or `"axio.release.evaluation_input/1"` (release), `canonical_context` sorts each `trusted_producers[obligation]` list and `trusted_grant_issuers` ascending by UTF-16 code-unit order, `observations_sorted` uses the exact `evidence_manifest_digest` observation sort order (preserving 3-state `occurrence_tick` and observation arrival-order invariance), and `canonical_subject` on release inputs sorts `subject.artifacts` ascending by UTF-16 code-unit order of `name` |
| As-of temporal ordering | `context.window_start_tick <= context.window_end_tick <= context.evaluation_tick` is required across merge and release inputs; violations fail closed with `EvaluationError` (`error_category: "invalid-context"`, `reason: "context.invalid_window"`), while observation time (`tick`) and occurrence time (`occurrence_tick`) remain distinct |

_Table 2.1. Normative RFC 8785 (JCS), array-ordering, and digest-preimage rules for v1 canonical identity._

Any two conforming implementations given the same canonical input MUST emit byte-identical canonical JSON and identical SHA-256 digests.

### 2.1 Optional-field canonicality and nullability audit

Every optional or nullable wire field across the merge and release contracts follows one of three explicit schema rules so decoding and RFC 8785 canonicalization never collapse distinct JSON representations:

| Contract type | Field | JSON Schema rule | Decoding & JCS behavior |
| --- | --- | --- | --- |
| `Observation` | `occurrence_tick` | Optional, nullable (`oneOf: [null, safe_int]`) | 3-state (`OptionalField<i64>`): omitted (`ea6612386599…`), explicit `null` (`e0f92dc936ac…`), and safe integer (`fbbecac0c3b2…`) remain strictly distinct |
| `MergeInput`, `ReleaseInput` | `grant` | Required, nullable (`oneOf: [null, exception_grant]`) | Omission rejected; `null` serialized as `"grant":null`; `first_tick > last_tick` is structurally valid (empty grant interval -> `exception: null` receipt, never `EvaluationError`) |
| `MergeReceipt`, `ReleaseReceipt` | `exception` | Required, nullable (`oneOf: [null, applied_exception]`) | Omission rejected; `null` serialized as `"exception":null` |
| `EvaluationError` | `subject_id`, `policy_id` | Required, nullable (`oneOf: [null, non_empty_string]`) | Omission rejected; `null` serialized explicitly |
| `Policy` | `obligation_specs` | Optional, non-nullable (`object`) | Omission preserved; explicit `null` rejected |
| `MergeDecisionPredicate` | `evidence_references`, `evaluation_context` | Optional, non-nullable (`array` / `object`) | Omission preserved; explicit `null` rejected |
| `ReleaseObservation` | `attestation_uri`, `predicate_type` | Optional, non-nullable (`non_empty_string`) | Omission preserved; explicit `null` and empty strings rejected |
| `PublicationAuthorization` | `reason` | Optional, non-nullable (`non_empty_string`) | Omission preserved; explicit `null` and empty strings rejected |
| `ObservedPublication` | `detail` | Optional, non-nullable (`non_empty_string`) | Omission preserved; explicit `null` and empty strings rejected |

_Table 2.2. Complete optional-field and nullability audit across v1 merge and release contracts._

Enforcing these three distinct categories prevents decoders from collapsing omitted keys and explicit `null` tokens into equivalent canonical preimages.

### 2.2 Normative v1 default obligation registry

The [normative obligation registry](obligation-registry.json) publishes the language-independent built-in obligation vocabulary and evaluation rules bound to `evaluator_semantics`, summarized in Table 2.3.

| Rule | Normative v1 requirement |
| --- | --- |
| `axio.merge.eval/1` built-ins | `ci` (`success`/`pass` vs `failure`/`fail`), `review` (`approved` vs `changes_requested`), `conversations_resolved` (`resolved` vs `unresolved`), and `attestation_present` (`verified` vs `missing`/`invalid`) |
| `axio.release.eval/1` built-ins | `slsa_provenance` (`verified`/`passed`/`valid` vs `failed`/`invalid`/`missing`/`tampered`), `build_reproducible` (`reproducible`/`verified`/`matched` vs `mismatch`/`non_reproducible`/`failed`), `security_scan` (`clean`/`passed`/`pass`/`no_critical_findings` vs `vulnerable`/`failed`/`fail`/`critical_findings`), and `release_approval` (`approved` vs `rejected`/`changes_requested`/`revoked`) |
| Omitted `obligation_specs` and `"baseline"` alias | Uses the exact built-in map bound to `evaluator_semantics`; both `axio.merge.input/1` and `axio.release.input/1` accept `policy.semantics: "baseline"` as an M0 compatibility alias resolving to the built-in vocabulary of `"axio.merge.eval/1"` or `"axio.release.eval/1"`, while emitted receipts always record canonical `evaluator_semantics` |
| Override and extension precedence | Supplied `policy.obligation_specs` entries extend the registry for new IDs and replace the built-in entry for any colliding ID (subject to `MAX_OBLIGATIONS = 64`, non-empty `positive_outcomes`, and disjoint `positive_outcomes` / `adverse_outcomes`) |
| Supersession identity and required participants | One obligation ID represents one logically comparable ordered sequence of attempts; `context.trusted_producers` lists *permitted* evidence authorities rather than mandatory participants. Policies requiring independent checks, mandatory reviewer rosters, or distinct release jobs declare per-member obligation IDs (`ci:<producer>/<name>`, `review:<participant>`) or supply an explicit expected member set to the provider adapter, leaving missing or ambiguous mappings unestablished (`unknown`) |
| Supersession before completeness | Applicability checks exact obligation, exact subject binding, trusted producer, and freshness window `[window_start_tick, window_end_tick]` *before* collection completeness or outcome polarity. The evaluator computes `max_attempt` across all applicable observations (including `collection: "incomplete"` and unrecognized outcomes). If any applicable observation at `max_attempt` has `collection: "incomplete"`, the obligation MUST evaluate to `state: "unknown"`, `reason: "evidence.missing"`, `evidence: []` and MUST NEVER fall back to an older attempt or establish `met` |
| Same-attempt opposing outcomes | When all applicable observations at `max_attempt` are `collection: "complete"` and include at least one positive outcome and at least one adverse outcome, the obligation MUST evaluate to `state: "unknown"`, `reason: "evidence.contradiction"`, with `evidence` listing only the IDs of applicable observations with recognized positive or adverse outcomes at `max_attempt`, sorted in ascending UTF-16 code-unit order. Exclude IDs for unrecognized outcomes |
| Unrecognized outcomes | Applicable observations with unrecognized outcome strings are retained when computing `max_attempt` for supersession; any complete observation with an unrecognized outcome at `max_attempt` (without an incomplete observation or contradiction) evaluates to `state: "unknown"`, `reason: "evidence.missing"`, `evidence: []` |
| Unsupported obligations | A `policy.required` obligation absent from the merged registry fails closed with an `EvaluationError` (`error_category: "unsupported-semantics"`, `reason: "policy.unsupported_obligation"`) |
| Versioning | Changing any built-in obligation or outcome vocabulary is a breaking semantic change requiring a major `evaluator_semantics` version increment |

_Table 2.3. Built-in obligation vocabularies, supersession ordering, and extension precedence bound to `axio.merge.eval/1` and `axio.release.eval/1`._

Any independent implementer can reproduce Axio's obligation outcomes directly from `obligation-registry.json` and Table 2.3 without inspecting Rust source code.

### 2.3 Numerical profile for evidence

Axio v1 binds numerical exactness to `bunny.binary64.finite/v1` with the `exact` conversion policy. An admitted number must also be a JSON integer token within the safe range in Table 2.1. Bunny represents `9007199254740992` exactly, but it exceeds that range. Axio also refuses fractional and exponent spellings such as `1.0` and `1e0` even when the mathematical value is integral.

Bunny supplies the numerical reference. Axio retains RFC 8785 receipt bytes. For the integer token `1`, Bunny's canonical text is `1.0` and Axio emits `1`. The integer tokens `-0` and `0` both produce `0` in Axio.

The [offline corpus](../../tests/fixtures/bunny/binary64_finite_v1.jsonl) is an unmodified copy of [Bunny's Apache-2.0 vectors at revision `b95c4fbd7ffabe95e44bd60cde8021b780ba0879`](https://github.com/flyingrobots/bunny/blob/b95c4fbd7ffabe95e44bd60cde8021b780ba0879/crates/bunny-num/corpus/binary64_finite_v1.jsonl). The [conformance tests](../../tests/bunny_profile.rs) verify the file against its pinned SHA-256 before selecting the 48 exact-policy rows. A changed file fails with `Bunny corpus drift`. Review the upstream revision and its vectors together before updating the pin.

From the repository root, run `cargo test --locked --test bunny_profile` with the locked dependencies available and Python 3 on the path. The tests compare the Rust parser and encoder and [both independent encoders](../../tests/bunny_verifiers.py) against the shared cases and four additional boundary cases. The checks run offline and add no runtime dependency.

## 3. Resource limits

Conforming evaluators and validators MUST enforce the following pre-allocation limits and fail closed with an `EvaluationError` when exceeded.

| Constant | Value | Meaning |
| --- | --- | --- |
| `MAX_INPUT_BYTES` | `16777216` (`16 MiB`) | Maximum raw UTF-8 byte length of any input payload |
| `MAX_OBLIGATIONS` | `64` | Maximum required obligations (including transitive closure), dependency entries, nonwaivable entries, or `obligation_specs` entries in a policy |
| `MAX_TRUSTED_PRODUCERS` | `64` | Maximum obligation keys in `context.trusted_producers` and maximum producer entries per obligation |
| `MAX_TRUSTED_GRANT_ISSUERS` | `64` | Maximum authorized grant issuer entries in `context.trusted_grant_issuers` across merge and release inputs |
| `MAX_OBSERVATIONS` | `4096` | Maximum observation entries in a merge or release input bundle |
| `MAX_DEPENDENCY_DEPTH` | `32` | Maximum acyclic dependency depth across obligations (cycles forbidden) |
| `MAX_ARTIFACTS` | `256` | Maximum artifact entries in a release subject or observed publication record |

_Table 3.1. Normative v1 resource bounds._

These bounds protect offline and CI verifiers from unbounded memory or CPU exhaustion on adversarial inputs.

## 4. Independent offline verification

Run the standalone Python 3 standard-library validator from the repository root with zero external packages or Rust tooling:

```bash
python3 contracts/v1/validate_independent.py
```

_Listing 4.1. Command to verify all v1 JSON Schemas and RFC 8785 golden vectors using only Python 3 stdlib._

The validator exits `0` only when all schemas parse cleanly without duplicate keys and every golden vector in [the canonical golden vector suite](golden-vectors.json) matches its canonical JSON bytes and SHA-256 digest byte-for-byte.

To verify exact release artifact bytes and replay `axio.release.eval/1` downstream against a canonical `axio.release.receipt/1` or in-toto Statement v1 envelope (`predicateType: https://axio.dev/release-receipt/v1`) without Axio or Rust installed, run:

```bash
python3 contracts/v1/verify_release_independent.py \
  --bundle examples/release-acceptance/release-input.json \
  --receipt release-receipt.json \
  --artifacts-dir examples/release-acceptance/artifacts
```

_Listing 4.2. Standalone Python 3 stdlib replay and exact-byte verification against a release receipt or in-toto Statement v1 envelope._

Pass `--bundle <release-input.json>` to replay `axio.release.eval/1`, verify `evaluation_input_digest`, `policy_digest`, and `evidence_manifest_digest`, and bind all receipt fields to the canonical evaluation input (ADR 0001 Decision 4); omitting `--bundle` checks only structural receipt schema validity and exact `--artifacts-dir` file hashes (rejecting symlinks and undeclared extra files) against the receipt's declared manifest (this contract reference is agent-written and ready for human review).
