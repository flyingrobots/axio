---
title: Taskalisk distribution shadow comparison
summary: Replay a frozen Linux release evaluation and check whether the simulated controller changed under disagreement and faults.
type: reference
visibility: public
created: 2026-12-26T21:35:00Z
related: [flyingrobots/axio#102, ../../docs/rfc/portable-distribution/eligibility.md, ../../ROADMAP.md]
---

# Taskalisk distribution shadow comparison

**Axio withheld eligibility. The actual comparison is incomparable.** No authoritative distribution decision accompanied the Linux candidate. A successful merge check answers a different question. The disagreement in Table 1 was a deliberate control. This read-only rehearsal for [milestone #79](https://github.com/flyingrobots/axio/issues/79) and [release #80](https://github.com/flyingrobots/axio/issues/80) grants no publication or enforcement authority.

## Frozen subject

The [Linux job](https://github.com/taskalisk/taskalisk/actions/runs/52006878215/job/160799809681) from [Taskalisk #691](https://github.com/taskalisk/taskalisk/pull/691) supplied one [candidate record](evidence/candidate.json) with both native and source-installed observations. The release input uses the [release v1 CLI](../../docs/quickstart.md#verifiable-release-acceptance-m3) directly. The [six-artifact AX01 adapter](../../docs/rfc/portable-distribution/binding.md) is limited to synthetic fixtures. The Linux record’s SHA-256 was `0e5a4a372564c5d3dd2011a3964cf8fc0578d8ee2b7f1dcfa1ccafe9a8c9beb3`. Its source was the CI merge `1b7ece2654fad22ef9d597cfc552d070a33d227b`. The [release input](evidence/input.json) retains all 13 artifact identities under `ax-subject/1:c8e96966d60501d0d2fc0348f236157c86f5e6518132cb561cc649e81dffe441`. The Windows and macOS exports describe different subjects.

The [TA02 projection](https://github.com/taskalisk/taskalisk/blob/1b299dc1b42baff0c38570f3ea699102831c207e/tests/shadow_comparison.py) applied the [rehearsal policy](evidence/snapshot.json) at logical cut 1. That policy requires Linux, macOS and Windows. Generation and governance observations were absent. Installation, inventory, isolation, refusal and runtime observations were incomplete. The [canonical receipt](evidence/axio/receipt.json) records seven `unknown` obligations with reason `evidence.missing`. Both ordinary and effective eligibility were false. Missing evidence establishes no adverse finding about the executable.

## Independent adjudication

A separate reviewer replayed [Taskalisk #692](https://github.com/taskalisk/taskalisk/pull/692) with [Axio at ea7c6c1](https://github.com/flyingrobots/axio/commit/ea7c6c135564f98f80ee8c701c737d2eafaaba59). The output matched both retained runs byte for byte, including the Linux export, receipt and [comparison matrix](evidence/matrix.json). The reviewer compared every controller record and status with the captures taken before [evaluation](evidence/axio/before.json), [malformed output](evidence/malformed/before.json) and [timeout](evidence/timeout/before.json).

| Evaluator result | Actual comparison | Refusal control | Success control |
| --- | --- | --- | --- |
| Valid negative receipt, exit 1 | Incomparable | Agreement, kept 1 | Disagreement, kept 0 |
| Malformed output, exit 0 | Unavailable | Kept 1 | Kept 0 |
| Timeout, no exit status | Unavailable | Kept 1 | Kept 0 |

_Table 1. All six control decisions and statuses survived the three evaluator outcomes._

The reviewer judged the refusal consistent with the evidence gaps. The simulated success assumed eligibility that the policy could not establish. That explains the disagreement without attributing a false approval to a live controller. The two fault cases yielded no usable evaluation.

## Replay the decision

From the repository root, use Bash with `shasum`, `jq`, `cmp` and a built [Axio CLI](../../docs/quickstart.md). Set `AXIO` to the executable's absolute path. Listing 1 checks the retained files, reproduces the receipt offline and compares every captured decision to its entry in the matrix.

```bash
(
  set -eu
  cd experiments/distribution-shadow
  shasum -a 256 -c SHA256SUMS
  work=$(mktemp -d)
  status=0
  "${AXIO:?set AXIO to the absolute CLI path}" evaluate-release \
    --bundle evidence/input.json --out "$work/receipt.json" >"$work/output" || status=$?
  test "$status" -eq 1
  cmp "$work/receipt.json" evidence/axio/receipt.json
  jq -e '.cases.axio.actual == "incomparable" and
    .cases.axio.controls[1].comparison == "disagreement" and
    .cases.axio.controls[1].status == 0' evidence/matrix.json
  jq -se '
    ([.[0].cases | .axio, .malformed, .timeout | .controls | map(.controller)] == .[1:]) and
    ([.[0].cases[] | .controls | map(.status)] == [[1,0],[1,0],[1,0]])' \
    evidence/matrix.json evidence/axio/before.json \
    evidence/malformed/before.json evidence/timeout/before.json
  printf 'Replay files retained in %s\n' "$work"
)
```

_Listing 1. A valid negative decision exits 1, matches the retained receipt and leaves two successful checks printing `true`._

For a fresh fault rehearsal, follow the [TA02 instructions](https://github.com/taskalisk/taskalisk/blob/1b299dc1b42baff0c38570f3ea699102831c207e/docs/rfc/0023-distribution-shadow.md#reproduce-the-ta02-comparison-matrix) with that exact Taskalisk revision. The matrix binds the script and executable by SHA-256. A different binary can change the matrix digest. [SHA256SUMS](SHA256SUMS) records the bytes retained here, including the malformed output digest.

## Remaining evidence

This replay covers release evaluation and simulated controls. The original payload bytes, independent authorization and a matching controller decision are absent. The [full AX04 replay](../../docs/rfc/portable-distribution/eligibility.md#3-replay-offline) remains incomplete. Before considering promotion, obtain those records and demonstrate live controller independence and [disable and rollback behavior](https://github.com/taskalisk/taskalisk/issues/630). Keep promotion blocked pending a separate decision.
