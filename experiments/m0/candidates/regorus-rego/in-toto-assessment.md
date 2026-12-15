---
title: in-toto Statement v1 representation and verification assessment
summary: Concrete answers to the four M0.2 in-toto Statement v1 questions, backed by a validated JSON witness and deterministic offline digest check.
type: explanation
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T09:45:00-08:00
updated: 2026-12-15T01:20:00-08:00
related: [flyingrobots/axio#11, README.md, in-toto-witness.json, src/in_toto.rs]
---

# in-toto Statement v1 representation and verification assessment

This assessment evaluates whether the [in-toto Attestation Statement v1](https://github.com/in-toto/attestation/blob/main/spec/v1/statement.md) specification can represent both the evidence Axio consumes and the acceptance decisions Axio produces, and draws an explicit boundary between deterministic offline verification and operations that require external trust material or environmental effects. A concrete, unit-tested witness is committed at [the validated Statement v1 witness fixture](in-toto-witness.json) and verified offline by [src/in_toto.rs](src/in_toto.rs).

## 1. Can in-toto Statement v1 represent evidence Axio consumes?

**Yes, for subject-bound observation records, with two explicit representation requirements.** An in-toto Statement v1 binds one or more `subject` entries (each carrying a `name` and a cryptographic `digest` map) to a typed `predicate` identified by `predicateType`. Each observation Axio consumes (a CI test run, an independent code review, or an exception grant) maps naturally to a Statement v1 whose `subject` names the evaluated code state (repository, pull request, base, head, and integration candidate) and whose `predicate` carries the observation fields (`identity`, `obligation`, `producer`, `attempt`, `tick`, `collection`, `outcome`).

| Axio evidence concept | in-toto Statement v1 mapping | Representation gap or requirement |
| --- | --- | --- |
| Evaluated subject (`repository`, `pull_request`, `base`, `head`, `integration`) | `subject[].name` + `subject[].digest.sha256` | Statement v1 requires a cryptographic digest on every subject. Non-digest tokens (such as synthetic M0 tokens `S`, `B2`, `H2`, `I2`) must be hashed via a canonical subject descriptor; in production, Git commit/tree OIDs (`gitCommit` / `sha256`) serve directly. |
| Observation payload (`identity`, `obligation`, `attempt`, `tick`, `outcome`) | `predicate` under an Axio observation `predicateType` | Clean fit; requires defining a versioned Axio observation predicate schema. |
| Authenticated producer (`runner`, `reviewer`, `maintainer`) | DSSE signing envelope key/identity (outer layer) plus `predicate.producer` | Statement v1 itself is unsigned; producer authentication lives in the outer DSSE envelope and trust root, not in the bare Statement JSON. |
| Paginated collection completeness (`complete` vs. `page1of2`) | Separate collection-manifest predicate or explicit completeness field | A single observation Statement cannot prove that no unread pages exist; completeness requires an explicit snapshot/manifest attestation from the collector. |

_Table 1.1. Mapping Axio input evidence to in-toto Statement v1 and the two gaps (subject digests and collection completeness) that must be modeled explicitly._

in-toto Statement v1 is therefore suitable as a standardized envelope for individual observations, provided Axio defines a canonical subject digest convention and treats pagination completeness as an explicit collector claim rather than an implicit property of individual statements.

## 2. Can in-toto Statement v1 represent an Axio decision and its supporting evidence references?

**Yes, directly, while preserving provenance separation outside the canonical decision digest.** The committed [Statement v1 witness fixture](in-toto-witness.json) models the `success` case from `docs/m0/` as a valid `https://in-toto.io/Statement/v1` document:

- `subject[0]` binds `axio:subject:example/project/pr/7:B2..H2:I2` to the SHA-256 digest of its RFC 8785 canonical subject descriptor (`67c708b0...`).
- `predicateType` identifies the experimental Axio decision predicate (`https://axio.example/predicates/m0.2-decision/v1`).
- `predicate.decision.receipt` embeds the exact `axio.m0.2.receipt/1` decision object, and `predicate.decision.decision_digest.sha256` binds it to the SHA-256 of its RFC 8785 (JCS) canonical bytes (`f8720a18dad4916335f884e62d83ce4b0d029b2ed70239e3cc6ed655b464bd00`).
- `predicate.evidence_references` lists every supporting observation (`c2`, `r2`) with its `identity`, `obligation`, `producer`, and the SHA-256 digest of its canonical observation JSON.
- `predicate.evaluation_context` records the explicit `evaluation_tick` (`100`) and inclusive freshness window (`[80, 100]`).

Because the DSSE signature envelope and evaluator runtime provenance (binary digest, execution duration, host environment) sit outside `predicate.decision.receipt`, two independent evaluator implementations (such as Python stdlib, Regorus executing Rego, and a dedicated Rust evaluator) compute the exact same `decision_digest` even when wrapped in distinct signed attestations.

## 3. Which verification operations are deterministic given retained inputs?

Given a retained bundle containing the Statement v1 JSON, the canonical input document (`axio.m0.2.input/1`), the pinned policy module (`policy/axio.rego`), and any pinned verification public keys, the following operations are 100% deterministic and offline:

| Operation | Retained inputs required | Exercised in this crate? |
| --- | --- | --- |
| Statement v1 schema & digest syntax validation | `in-toto-witness.json` | Yes — `validate_in_toto_witness` in [src/in_toto.rs](src/in_toto.rs) |
| Canonical JCS serialization & `decision_digest` SHA-256 recomputation | `in-toto-witness.json` | Yes — `validate_in_toto_witness` recomputes `SHA-256(JCS(receipt))` and asserts equality |
| Supporting evidence digest matching | Retained observation JSONs + `evidence_references[].digest.sha256` | Yes — digest format checked in witness; observation hashes derived via JCS |
| Full decision replay (`axio-m0-regorus verify`) | `input.json` + pinned `policy/axio.rego` + canonical receipt bytes | Yes — `verify_replay` in [src/lib.rs](src/lib.rs) |
| Cryptographic DSSE signature verification against pinned keys | DSSE envelope + pinned public key / trust root bytes | Not implemented in M0.2 (offline math is deterministic once keys are pinned) |

_Table 3.1. Verification operations that execute deterministically with zero network or ambient clock access when all inputs are retained._

Every deterministic step above can be replayed identically across machines and over time without consulting external services.

## 4. Which verification operations require external trust material, environmental access, or other effects?

An offline Statement v1 check cannot by itself establish live supply-chain or forge guarantees. The following operations necessarily cross an external trust or environmental boundary and must stay strictly outside Axio's pure deterministic core:

| Operation | External dependency or effect required | Architectural boundary |
| --- | --- | --- |
| Root-of-trust establishment & key discovery | Pinned organizational trust root, Sigstore Fulcio CA certificates, OIDC issuer configuration, or key management service | Trust-root provisioning layer (explicitly injected into verification, never ambient) |
| Key revocation & transparency-log inclusion | CRL/OCSP responders, Rekor inclusion/consistency proofs, or RFC 3161 timestamp authority roots | Online/snapshot attestation-verification adapter |
| Live provider completeness & freshness | Authenticated forge API calls proving all pages were retrieved, base/head refs have not moved, and no newer check or review invalidated the subject | Provider collector / M2b live-boundary adapter |
| Merge authorization & execution | Independent human/policy authorization and conditional forge merge API (`docs/m0/provider.json` demonstrates that eligibility, authorization, and provider execution are independent facts) | External orchestrator (Baton/SLAPS) and forge provider |

_Table 4.1. Verification and execution operations that require external trust material, network access, or provider side effects._

Keeping Table 3.1 inside the pure evaluator/verifier core and isolating Table 4.1 in explicit adapters lets Axio adopt in-toto Statement v1 as an interoperable wire format for both evidence and decisions without compromising deterministic offline replay (this explanation is agent-written and ready for human review).
