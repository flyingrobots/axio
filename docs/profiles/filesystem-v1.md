---
title: Offline filesystem conformance (filesystem-v1)
summary: Evaluate a Keep retention campaign against an independently pinned plan and report evidence gaps and violations.
type: reference
visibility: public
authors: [Codex]
created: 2026-12-26T15:30:00Z
updated: 2026-12-26T15:48:24Z
related: [flyingrobots/axio#92, ../../contracts/v1/filesystem-input.schema.json, ../../contracts/v1/filesystem-receipt.schema.json]
---

# Offline filesystem conformance

Run the following command from the checkout on Unix after `cargo build --locked --bin axio`. The evaluator needs only the binary, plan, trusted digest and packet. It never runs Keep or opens a path from the packet. The result grants no runtime permission and changes no merge or release gate.

```sh
target/debug/axio evaluate-filesystem \
  --plan tests/filesystem/plan.json \
  --plan-blake3 bbab893f92e393a7c05c535c4d3453e9c87209f4a882de9c11e525eb85063052 \
  --bundle tests/filesystem/ext4.json
```

_Listing 1. Evaluate the retained ext4 campaign._

The [packet](../../tests/filesystem/ext4.json) is the uncompressed portable output from [Keep job 160667887492](https://github.com/flyingrobots/keep/actions/runs/51965401194/job/160667887492) at tested revision `55c46354954249b847d070dda10b4e2c4c493d11`. The [plan](../../tests/filesystem/plan.json) matches the launcher's pre-run SHA-256 `c58f933c7594eab413f9876d344828ed9fe3eef460a03f41f7f5bf199938d1be`. Supply the BLAKE3 pin independently for each campaign. Taking it from the packet would let the producer rewrite the law.

## Inputs

The [input schema](../../contracts/v1/filesystem-input.schema.json) describes the three arguments together. Pass them separately in the order shown. The CLI checks strict JSON, the plan vocabulary and cross-file invariants. The schema describes structure and cannot verify digests or execution provenance.

- Use regular files without symlink components or parent traversal. The plan limit is 65,536 bytes and the packet limit is 16 MiB. The index covers each virtual member exactly once, up to 2,048 entries. Each member is at most 65,536 bytes after canonical encoding for JSON or hex decoding for binary and text.
- Supply a Keep retention `keep.plan/1` for Linux ext4 with one repetition and a `keep.campaign/1` packet. The profile interprets the plan's fixed fields as predicates. An unknown predicate, unsupported version, malformed path, duplicate key, absent indexed member or unresolved reference fails evaluation.
- Equality binds the embedded plan, candidate, policy, run identity, termination and placement. Exact sets cover the case keys and opened objects. Recovery steps are ordered. Markers bind each boundary to the planned coordinate, and retry starts at the final reader. For each phase the generation, head and root must match together in the row for that key. When preservation is required, named stored effects must match across phases. Keep supplies the legal rows.
- Axio checks launcher observations and restores the portable scratch and loop prefixes for the report hash. It checks internal consistency against the pinned plan. Authenticating the runner, the actual binary executed and the capture channel remains external. Producer summaries have no authority.

Use the original campaign records to verify provenance before relying on the receipt.

## Results

Standard output holds one [receipt](../../contracts/v1/filesystem-receipt.schema.json) in the repository's [RFC 8785 subset](../../contracts/v1/README.md), without a trailing newline. Plan, bundle and index identifiers are BLAKE3 over canonical JSON. The subject comes from the trusted plan. Reasons sort by case key, field and code, with campaign-wide reasons under the empty key first.

| Exit | Result | Meaning |
| --- | --- | --- |
| 0 | `ELIGIBLE` | All required observations satisfy the plan. |
| 1 | `INCOMPLETE` | Evidence such as a reader observation is absent. |
| 1 | `VIOLATED` | At least one contradiction exists. Missing observations remain listed. |
| 2 | Evaluation error | Invalid input or unsupported contract. No receipt. |
| 3 | Usage error | Invalid arguments. |
| 4 | Output error | Discard any partial output. |

_Table 1. CLI exit codes and evidence outcomes._

This agent-written profile is ready for human review.

## Negative controls

Run `cargo test --locked --test filesystem mutations` to exercise the [mutation corpus](../../tests/filesystem/mutations.rs) beside its unmodified control. The tests compare complete, ordered findings. They reindex altered evidence and also retain a stale-digest control. Reordering index entries and opened objects preserves eligibility. Swapping recovery actions violates the ordered plan. A literal `ELIGIBLE` summary alongside a proven violation adds `false-success`. A missing observation alone still yields `INCOMPLETE`.

The missing-sync case removes the supervisor's reached marker at [Keep boundary 037](https://github.com/flyingrobots/keep/blob/2f151787d57098dd59d52dc0a1e7ddcaca7f6147/docs/formats/store/retention-recovery.md), immediately after root stage synchronization. This tests evidence coverage. The packet supplies no syscall trace. The [replacement root](../../tests/filesystem/generation-two.hex) comes from a second generation. The test updates the artifact, reader, case and index together, leaving only the illegal generation and root pairing.

The optional `environment.json` member field `admission_probe` records the underlying `filesystem` and whether Keep `admitted` it. When present, both fields are required. The observation can contradict the mount driver. Admission outside the plan yields `outside-profile-admitted` even under an ext4 driver. A refusal on another filesystem yields `outside-profile` for this positive ext4 campaign. With no probe the receipt covers only the original retention observations. It cannot qualify production admission.

The [historical control](../../tests/filesystem/ext2.json) transcribes [Keep's recorded negative control](https://github.com/flyingrobots/keep/blob/e8a3a0b609db98bf78e18f0108c72f862c8e8aff/docs/testing-evidence/ext-filesystem-admission.md). Revision `a783487f` admitted ext2 and passed 12 of 12 catalog writer tests. The test reconstructs the ext4-driver variant with the historical revision and result, a synthetic all-zero binary identifier and the later retention packet as a test harness. The original historical binary and campaign packet were unavailable. The reconstruction proves the evaluator's refusal only.
