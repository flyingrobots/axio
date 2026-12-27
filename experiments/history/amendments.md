---
title: Challenge a checkpoint under amended policy
summary: Seven synthetic questions test when a retained view can support an amended answer.
type: reference
visibility: public
authors: [Codex]
created: 2026-12-27T11:25:00Z
updated: 2026-12-27T11:25:00Z
related: [flyingrobots/axio#125, ../../docs/adr/historical-reconstruction.md]
---

# Challenge a checkpoint under amended policy

The [checkpoint](checkpoint.md) distinguishes a resolution at position 4 from an unchanged open thread at position 7. Add a third history that started resolved and never changed, and the auditor needs the initial witness. The six other questions below each have a pair the checkpoint cannot distinguish.

_This page is ready for human editorial review. Independent review and target-reader review are pending._

## Implemented capabilities

Run the [seven public controls](../../tests/history_amendments.rs) from the repository root.

```sh
cargo test --locked --test history_amendments
```

_Listing 1. Expect seven passing tests and zero failures._

The [classifier](amendments.rs) uses the proposed [amendment rules](../../docs/adr/historical-reconstruction.md#amendments-and-erasure) and the checkpoint at revision `6a35a9a`. Fix the following before comparison.

- The auditor uses `axio-history/1`, access interval [10, 20) and assessment time 14. Admission is at time 10, inclusive position 7. The later reopen at 8 falls outside that cut. Merge is at time 12. These are synthetic units.
- The closed `checkpoint/1` inventory contains the projection and permitted initial witness. Each named extension below adds exactly one evidence record. All other bindings, coverage, event times and rows are constant within each comparison. The tests represent constant projections by `()` and varying projections by their complete differing fields. They compare values, never byte counts.
- Under `identity/1`, each distinct history has its own group. Under `erase-route/1`, the paired route alternatives share a group. The fixture supplies group membership, independent binary answers and records. Identifiers stand in for trusted commitments. The harness checks equality and availability but cannot authenticate them.

A differing allowed view within one group stops the assessment as a **retention violation**, even when an earlier pair suggested incompatibility. Missing or changed commitments withhold classification. For complete compliant views, the classifier first checks whether truth separates a protected pair. It then tries a lookup by checkpoint alone, followed by a lookup with the supplement. It records the two zero-based input positions for any separation or remaining collision.

## Demonstrated guarantees

Table 1 gives each question and the first two contrasting histories in its fixture. The status pair is direct under the declared view of the deltas. In each remaining row the pair is irrecoverable under the closed base inventory and recoverable with its named record under accurate observation.

| Binary question | Contrasting evidence | Additional evidence |
| --- | --- | --- |
| Resolved at admission? | Open and unchanged versus resolved at 4 | Initial state when unchanged histories can start differently |
| Published before merge? | Source time 11 versus 12, both observed at 14 | `publication/1` |
| Originally reviewed final head? | Earlier head versus h | `review-target/1` |
| Technically repaired by merge? | Repair at 12 versus 13 | `repair/1` |
| Authorized at disposition? | Grant [10, 11) versus [9, 10) for the same subject, principal and action | `grant/1` |
| Admitted via queue? | Bypass versus queue | `route/1` |
| Deferral reason recorded? | Absent versus “later” | `recorded-reason/1` |

_Table 1. Finite lookup results. The recorded reason says nothing about adequacy._

The status test runs [projection and replay](checkpoint.rs) and checks the metered read. Its direct decoder assumes access to the retained delta at capture. The replay API itself always requests the witness on complete coverage. A denied, expired or missing witness leaves the assessment indeterminate. A mismatched inventory causes a separate binding refusal.

The fixtures also cross repair with resolution, test revocation at disposition and include publication after merge. With enforced queue admission the route answer is constant. Allow bypass and a false queue report, and histories 0 and 2 share the report but differ in actual route. An unknown route leaves applicability of a queue-specific rule unknown. Under route erasure the question is incompatible if both views coincide. A retained distinguishing record instead exposes an existing violation.

## Outstanding evidence

The missing binary prior admits two completions, one direct and one irrecoverable. The harness conservatively withholds a decoder for incomplete truth. An open inventory cannot prove loss. Unverified bits can expose a retention violation but cannot establish recovery. A real derived answer would need independent issuer, scope, input and verification evidence.

Each extension compares retaining the whole named record with omitting it. This establishes sufficiency only for those raw projections and enumerated faults. It gives no lower bound on arbitrary encodings, no estimate for other populations and no proof about unseen inputs. Independent reviewers still need to check the declared populations, answers and counterexamples. Private examination remains separate.

## Authorized deployment

Only offline synthetic comparisons are exercised. No live observation, enrollment, deployment or enforcement is authorized.
