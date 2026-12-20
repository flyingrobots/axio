---
title: AX01 mapping fixture for release v1
summary: Review the proposed mapping of an omitted platform into a closed Axio v1 release input.
type: reference
visibility: public
created: 2026-12-20T15:40:26-08:00
status: draft
---

# AX01 mapping fixture for release v1

**Illustrative, awaiting review before implementation.** This synthetic example for [RFC III](eligibility.md) intentionally omits Windows from the producer's inventory and report. The independently frozen candidate still includes it. Expect a failed inventory and unknown runtime. No platform ran and no issuer granted real authority. The [AX01 controls](plan.md#ax) still need a complete positive matrix and independent review.

## 1. Supported mapping

The proposed external profile `portable-distribution/1` projects onto [axio.release.input/1](../../../contracts/v1/release-input.schema.json). Require [axio.release.receipt/1](../../../contracts/v1/release-receipt.schema.json) with profile `release/1`, evaluator semantics `axio.release.eval/1` and result kind `receipt`. Pin the schemas, [registry](../../../contracts/v1/obligation-registry.json), [canonicalization and semantics](../../../contracts/v1/README.md) and mapping revision. Emit the explicit semantics even though v1 supports the historical `baseline` alias. Refuse unsupported revisions and unknown fields. No new field enters either closed schema.

Use RFC 8785 canonical JSON with UTF-16 key ordering, UTF-8 encoding and no final newline. Reject duplicate keys, fractions and integers outside ±9,007,199,254,740,991. Let `H(x)` be lowercase SHA-256 hex of those canonical bytes. Hash raw files directly. Enforce the v1 bounds before allocation, including 16 MiB per input, 1–256 artifacts, 4,096 observations, 64 obligations including closure, 64 entries per bounded policy or trust collection and dependency depth 32. Reject cycles and excess input without truncation.

| External fact | Proposed binding |
| --- | --- |
| Frozen candidate | Copy repository, source commit, version, registry and artifacts. Set `subject.id` to `ax-subject/1:` followed by `H(candidate)`, including package and build identity. Use `H(artifacts)` in observations after sorting names by UTF-16 code units |
| Independent snapshot | Set `policy.id` to `ax-policy/1:` followed by `H(snapshot)`. Bind the authorized policy, required keys, exclusions, trust and cut separately from the report. Retain authority evidence, including revocations |
| Collection | Set `identity` to `ax-evidence/1:`, family ID, a colon and `H(record)`. Retain the complete record with raw references, digests, provenance and per-key reasons. Copy the authorized collector, collection attempt and tick. Repeat exact subject fields and artifact manifest digest |
| Policy and context | Use distinct custom `obligation_specs`, no collision with built-ins. The collector summarizes an entire family at one cut. Missing families remain required with no observation. A partially observed family with a gap is incomplete unless a separate key establishes failure |

_Table 1.1. The v1 evaluator sees a projection. An independent verifier also needs the original evidence and the rule that produced each family observation._

Require `window_start_tick <= window_end_tick <= evaluation_tick`. Select applicable evidence within the inclusive window before comparing attempts. Keep exclusions in the bound snapshot. The schema permits `na`, but [release evaluation](../../../crates/axio-core/src/release.rs) derives only `met`, `failed` and `unknown`. A new native derivation would require separate semantic review.

## 2. Frozen inputs

Each synthetic payload consists of its ASCII name with no newline. Recover the candidate by taking Listing 3.1's `subject`, removing `id` and adding `"package":"demo"` and `"build":"b1"`. In Listing 2.1, hash the two nested objects separately. The fixture assumes a trusted collector solely for demonstrating the mapping.

```json
{
  "snapshot": {
    "profile":"portable-distribution/1",
    "subject_id":"ax-subject/1:83c63488d49420626f9f7600d2761ecb2cb9494d95e1382fb24a1ec2ebf4a70a",
    "authority":"fixture-only","collector":"fixture-collector","producer":"fixture-runner",
    "platforms":["linux","macos","windows"],"scenario":"plan",
    "window":[10,20],"cut":20,"exclusions":[]
  },
  "record": {
    "policy_id":"ax-policy/1:2ff8e7dc5cca0943a2f23574ed42f94ca35bdbce20bb70e375455cda951a79b5",
    "attempt":1,"tick":20,
    "reported":["archive","contract","linux","macos","package"],
    "runtime":[["linux",1,14,"pass"],["linux",1,14,"pass"],["macos",2,17,"pass"]]
  }
}
```

_Listing 2.1. Synthetic policy and abbreviated collection. Each runtime tuple carries platform, producer attempt, tick and claimed outcome._

Expect three runtime keys, one per platform with its matching executable, the shared archive and contract, the plan scenario and the specified producer. The identical Linux tuple counts once. The macOS attempt cannot supersede Linux or fill Windows. This example omits authentication and operation transcripts, so it cannot demonstrate a successful real operation.

## 3. Projected v1 input

The complete illustrative wire object retains all seven requirements. Only two families have reports. The incorrect submitted inventory is an observed failure. The missing Windows operation leaves runtime incomplete.

```json
{
  "schema":"axio.release.input/1",
  "subject":{
    "id":"ax-subject/1:83c63488d49420626f9f7600d2761ecb2cb9494d95e1382fb24a1ec2ebf4a70a",
    "repository":"example/demo","version":"1.0.0",
    "source_commit":"1111111111111111111111111111111111111111","target_registry":"example.invalid",
    "artifacts":[
      {"name":"archive","sha256":"0eb3e36bfb24dcd9bb1d1bece1531216b59539a8fde17ee80224af0653c92aa3","size_bytes":7},
      {"name":"contract","sha256":"cc8321d6375c494d043fdd0260f21bc0ec51dacc9f6abb7f909cdcd3041b78bf","size_bytes":8},
      {"name":"linux","sha256":"caf90169eefa5f807d577486b9f795ab86ae2983c5c20806cff959117e90af18","size_bytes":5},
      {"name":"macos","sha256":"a0c0485eff9c817deee7190edf264622b1677fc992920657411b36a6aed48f83","size_bytes":5},
      {"name":"package","sha256":"bc4a71180870f7945155fbb02f4b0a2e3faa2a62d6d31b7039013055ed19869a","size_bytes":7},
      {"name":"windows","sha256":"340d600392818df2413382dc7d8325c360d83ea49a262d31760348484bbc10b5","size_bytes":7}
    ]
  },
  "context":{
    "window_start_tick":10,"window_end_tick":20,"evaluation_tick":20,
    "trusted_producers":{
      "generation":["fixture-collector"],"governance":["fixture-collector"],
      "installation":["fixture-collector"],"inventory":["fixture-collector"],
      "isolation":["fixture-collector"],"refusal":["fixture-collector"],"runtime":["fixture-collector"]
    },
    "trusted_grant_issuers":[]
  },
  "policy":{
    "id":"ax-policy/1:2ff8e7dc5cca0943a2f23574ed42f94ca35bdbce20bb70e375455cda951a79b5",
    "semantics":"axio.release.eval/1",
    "required":["generation","governance","installation","inventory","isolation","refusal","runtime"],
    "dependencies":{},"exception_allowed":false,"nonwaivable":["inventory"],
    "obligation_specs":{
      "generation":{"positive_outcomes":["pass"],"adverse_outcomes":["fail"]},
      "governance":{"positive_outcomes":["pass"],"adverse_outcomes":["fail"]},
      "installation":{"positive_outcomes":["pass"],"adverse_outcomes":["fail"]},
      "inventory":{"positive_outcomes":["pass"],"adverse_outcomes":["fail"]},
      "isolation":{"positive_outcomes":["pass"],"adverse_outcomes":["fail"]},
      "refusal":{"positive_outcomes":["pass"],"adverse_outcomes":["fail"]},
      "runtime":{"positive_outcomes":["pass"],"adverse_outcomes":["fail"]}
    }
  },
  "observations":[
    {
      "identity":"ax-evidence/1:inventory:f6b829e70ddf10c8a393eda3a79e1c599c0d2a839c571ba4a6b17be1ff4b5289",
      "obligation":"inventory","producer":"fixture-collector",
      "subject_id":"ax-subject/1:83c63488d49420626f9f7600d2761ecb2cb9494d95e1382fb24a1ec2ebf4a70a",
      "repository":"example/demo","version":"1.0.0",
      "source_commit":"1111111111111111111111111111111111111111","target_registry":"example.invalid",
      "artifact_manifest_digest":"9cb0a52f5a0d57f8b5e526d3f7649caf424a8bd9033622fe20f76fc28ea589c7",
      "attempt":1,"tick":20,"collection":"complete","outcome":"fail"
    },
    {
      "identity":"ax-evidence/1:runtime:f6b829e70ddf10c8a393eda3a79e1c599c0d2a839c571ba4a6b17be1ff4b5289",
      "obligation":"runtime","producer":"fixture-collector",
      "subject_id":"ax-subject/1:83c63488d49420626f9f7600d2761ecb2cb9494d95e1382fb24a1ec2ebf4a70a",
      "repository":"example/demo","version":"1.0.0",
      "source_commit":"1111111111111111111111111111111111111111","target_registry":"example.invalid",
      "artifact_manifest_digest":"9cb0a52f5a0d57f8b5e526d3f7649caf424a8bd9033622fe20f76fc28ea589c7",
      "attempt":1,"tick":20,"collection":"incomplete","outcome":"missing"
    }
  ],
  "grant":null
}
```

_Listing 3.1. Illustrative release input. The frozen manifest keeps Windows present even when the submitted inventory omits it._

Expect `inventory` to produce `failed` with `evidence.adverse` and the other six obligations to produce `unknown` with `evidence.missing`. Both eligibility fields should be false with a null exception. A matching receipt alone cannot authenticate the synthetic observations. Full profile replay still requires the independent evidence described in [RFC III](eligibility.md#3-replay-offline).

### Colophon

Drafted by Codex (GPT-6) on 2026-12-20 for mapping review. No implementation, independent approval or operational authority is implied.
