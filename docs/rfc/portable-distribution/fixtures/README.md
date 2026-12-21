---
title: Reproduce the AX01 distribution fixtures
summary: Compare two synthetic reports against one frozen matrix and replay the resulting release v1 receipts offline.
type: how-to
visibility: public
created: 2026-12-20T15:50:31-08:00
---

# Reproduce the AX01 distribution fixtures

Both synthetic reports contain 29 observations. Only the first covers all 29 required keys. The second repeats eight Linux rows and omits Windows from both its inventory and its observations. The candidate, expected keys, trust and evaluation cut remain identical.

Start with [the coverage check](#1-compare-the-reports), then [replay both receipts](#2-verify-both-receipts). To reproduce the projection independently, [freeze the inputs](#3-freeze-the-inputs) and [join the records](#4-reconstruct-the-projection). The [proposed profile](../eligibility.md) and [AX01 plan](../plan.md#ax) distinguish fixture coverage from production evidence.

## 1. Compare the reports

Run this read-only query from the repository root with jq. It computes set differences directly from the frozen keys, exclusions and two raw reports. It does not read the saved joins or receipts.

```bash
set -euo pipefail
fixtures=docs/rfc/portable-distribution/fixtures
jq -cs '{required: (.[0].rows - [.[1].exclusions[].key]), report: .[2:][]} |
  {reported: .report.reported, received: (.report.observations | length),
  distinct: ([.report.observations[].key] | unique | length),
  missing: (.required - [.report.observations[].key])}' \
  "$fixtures/expected-keys.json" "$fixtures/snapshot.json" \
  "$fixtures/complete/record.json" "$fixtures/missing-windows/record.json"
```

_Listing 1.1. Runnable comparison. Both reports have the same length, while the second leaves eight distinct keys missing._

| Report | Distinct required keys seen | Missing inventory | Consequence |
| --- | --- | --- | --- |
| [Complete](complete/record.json) | 29 of 29 | None | Seven families met |
| [Missing Windows](missing-windows/record.json) | 21 of 29 | `windows` | Inventory failed. Installation, isolation, refusal and runtime unknown. Generation and governance met |

_Table 1.1. The coverage query establishes membership only. The consequences also depend on the observations and policy checks in section 4._

Inspect [the complete join](complete/join.json) and [the incomplete join](missing-windows/join.json). Expected row 7 receives observations 6 and 22 in the incomplete report. Both describe the same Linux installation. Expected row 9 still has no Windows installation. Rows 12, 15, 18, 21, 24, 27 and 30 show the other Windows gaps.

## 2. Verify both receipts

Use the [public Python verifier](../../../../contracts/v1/verify_release_independent.py) from the repository root. The commands below ran with Python 3.9.6, its standard library, the published v1 files and these fixtures. Keep the same six [payloads](artifacts/) for both runs. Each file contains its own ASCII name without a newline.

```bash
set -euo pipefail
fixtures=docs/rfc/portable-distribution/fixtures
python3 -B contracts/v1/verify_release_independent.py --json \
  --bundle "$fixtures/complete/release-input.json" \
  --receipt "$fixtures/complete/release-receipt.json" \
  --artifacts-dir "$fixtures/artifacts"
python3 -B contracts/v1/verify_release_independent.py --json --allow-ineligible \
  --bundle "$fixtures/missing-windows/release-input.json" \
  --receipt "$fixtures/missing-windows/release-receipt.json" \
  --artifacts-dir "$fixtures/artifacts"
```

_Listing 2.1. Runnable offline replay. Both commands exited 0 and returned `verified: true`. The second accepts an ineligible receipt for verification only._

| Projected input and canonical result | Ordinary and effective eligibility | SHA-256 of receipt bytes |
| --- | --- | --- |
| [Complete input](complete/release-input.json) and [receipt](complete/release-receipt.json) | Both true | `c31a0fd00ef4479e166b7c81a26324a77e10a8ab56b83a4db45ab87a837d36b4` |
| [Missing Windows input](missing-windows/release-input.json) and [receipt](missing-windows/release-receipt.json) | Both false | `5664a50539567de0dfbfb1fe5fa01cd8d03ea44acca448d0582d7d7b3c15f2c2` |

_Table 2.1. A negative decision can reproduce exactly. Each receipt has a null exception._

For a contrast, repeat the second command with only the receipt path changed to the complete receipt. The verifier exited 1 on the mismatched pair. Omitting `--allow-ineligible` from the unmodified second command also produced exit 1 because it checks eligibility by default. An artifact directory missing the actual Windows file failed byte verification even with that flag.

The verifier checks the v1 bundle, receipt and payload. Reconstruct the preceding join separately to check how the collector reached its seven observations.

## 3. Freeze the inputs

The external format `ax01-fixture/1` narrows [the reviewed mapping](../mapping.md) to two synthetic cases. It uses the exact objects, fields, types and column order in these files. All fields are required. Only the explicitly absent key dimensions use JSON null. Reject duplicate members, unknown fields, unsupported revisions and unresolved references. Apply [v1 canonicalization and bounds](../../../../contracts/v1/README.md) to the projected files.

| Frozen file | Contents and reference rule |
| --- | --- |
| [Candidate](candidate.json) | Repository, source commit, version, target, package, build and manifest. Names uniquely identify payloads under this subject. Check every size and raw SHA-256 against the files, including Windows |
| [Expected keys](expected-keys.json) | Subject, column names and 30 distinct tuples. Six global controls and eight controls for each of three platform, architecture and executable combinations. Each row inherits the subject ID |
| [Policy snapshot](snapshot.json) | Profile, semantic and file pins, candidate, expected-key digest, platform triples, source package, cut, authorities, exclusions and expected observation values. Its synthetic authority is valid at ticks 10 through 20 with no withdrawals |

_Table 3.1. The snapshot fixes the expected rows before either report is read. The collector cannot reduce the policy to submitted names._

Let `H` denote SHA-256 of RFC 8785 canonical UTF-8 JSON with no final newline, encoded in lowercase hex. The subject ID is `ax-subject/1:` plus `H(candidate)`. Require the exact value in both the keys and snapshot. Check `expected_keys_sha256` against `H(expected-keys)`. The policy ID is `ax-policy/1:` plus `H(snapshot)`. The snapshot pins the raw bytes of contract files at Axio `236119e9084fd97001e5ed12f81c6052f65fc065`. Use the original file bytes if checkout line endings differ.

| Value fixed before collection | Digest |
| --- | --- |
| `H(candidate)` | `83c63488d49420626f9f7600d2761ecb2cb9494d95e1382fb24a1ec2ebf4a70a` |
| `H(expected-keys)` | `2ca76d7d61f43dc3e0caee4b47fb74899f3a15d5ce7e42348cf55c673297be8f` |
| `H(snapshot)` | `1ac2f0ea25ad23151b741743dd55541ec9dea25ce53e6c0cf4ad86888ce1185e` |

_Table 3.2. Shared reference values for the two cases. These digests identify fixture content. Production use would require an independently authenticated policy source._

Preserve all input arrays as supplied when hashing. The frozen manifest already orders unique names by UTF-16 code units, and platform triples use platform order. Reject changes to the shared reference values. Keep observation arrival order and repeats in `H(record)`. Canonical v1 ordering applies separately after projection.

An expected key comprises the subject and every column in the row. The platform triple identifies the operating system, architecture and candidate executable. The install and source scenarios also use the snapshot's source package. Archive and contract names identify the shared skill inputs. Null means that a dimension does not apply and never acts as a wildcard. The final column identifies a mandatory participant drawn from the producer roster.

The snapshot excludes only row 4, vendor approval, on the stated authority and reason. Row 5 still requires zero vendors and zero unlisted entries. Retain excluded rows in the join. Only families with remaining required keys enter the v1 requirements, trust roster, specs and observations. Never remove integrity constraints, leave dangling dependencies or accept an empty policy. Both cases retain all seven families, disable exceptions and supply no grant.

## 4. Reconstruct the projection

Start with the independent inputs from section 3. These steps reproduce the fixture producer's data transformation. The external files are outside the closed release v1 envelopes.

1. Require a matching format, subject ID, policy ID and collector on the record. Require the cut and inclusive window from the snapshot. The issuer, collector and participants are synthetic identities assumed for this exercise. Each observation supplies its own key, attempt, tick and inline evidence. Its participant identifies the producer. Require the authorized participant for that exact key and a tick within the window through collection.

2. Match the full key, preserving each one-based observation position. In these fixtures one distinct observation is permitted per active key. Collapse only identical observation object bytes for coverage. Each object is encoded as canonical JSON on one line, excluding indentation and the array separator. Different records for one key require the broader conflict and supersession checks in [RFC III](../eligibility.md#2-bind-and-evaluate-observations). Never use one platform's attempt number to rank another.

3. For inventory, check `evidence.reported_sha256` against `H(record.reported)` and compare that sorted name list with the entire candidate manifest. A missing submitted name yields `inventory.mismatch`. For every other required control, compare the complete inline evidence object with the snapshot's `expected_evidence` entry for that control. This includes the diagnostic and unchanged state for refusals. Missing rows remain unknown.

4. Reproduce `join.json` in expected-key order. It carries `H(record)`, `H(expected-keys)`, missing inventory names and one row per expected tuple. The columns give the one-based expected index, matching observation indices, state and reason. Compare the derived rows with the saved join. Treat the join as a result, never as an input to the comparison.

5. Project the [release input](../../../../contracts/v1/release-input.schema.json) as in the [mapping](../mapping.md). Preserve subject fields except package and build, which are bound through the subject ID. Sort family IDs by UTF-16 code units. Each required family trusts only the collector and uses positive `pass` and adverse `fail`. Dependencies are empty. Copy the nonwaivable set and cut, use an empty grant issuer list and set `grant` to null.

6. Emit each family observation with the collector's attempt 1 and tick 20. Use the repeated subject fields, `H(candidate.artifacts)` and identity `ax-evidence/1:` followed by the family, a colon and `H(record)`. An established failure yields `complete` and `fail`. Otherwise a partial family with gaps yields `incomplete` and `missing`. A fully covered family yields `complete` and `pass`. A wholly absent family stays required without an observation.

Compare the resulting bundle to the saved input and perform section 2's replay. AX01 establishes the membership contrast on synthetic values. No installation, platform execution, authenticated approval, shadow deployment or publication took place. The proposal grants no enforcement or publication authority.

### Colophon

Prepared by Codex (GPT-6) on 2026-12-20. The examples ran with jq 1.8.2 and Python 3.9.6. The same Python implementation produced and replayed both receipts. Independent conformance and human review remain separate.
