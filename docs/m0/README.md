---
title: Merge comparison charter
summary: Compare proposed evaluators against one frozen synthetic corpus before choosing a backend.
type: reference
visibility: public
created: 2026-12-14T06:24:00-08:00
---

# Merge comparison charter

Can a small script, an existing policy engine or a dedicated evaluator explain the same merge decisions from retained evidence? [Issue 1](https://github.com/flyingrobots/axio/issues/1) limits M0.1 to six human-hours for this baseline. The owner has deferred implementation selection. The [roadmap](../../ROADMAP.md) places implementation trials in M0.2 and ratification in M0.3.

The [founding design](<../rfc/founding/Ratified Ridition™.md>) governs. These 18 synthetic cases use local conventions for the comparison only. Neither the CSV layout nor the example identities, clock values and error names prescribe a public contract. The experiment grants no authority to merge or change provider protections.

## Reproduce the baseline

From the repository root, run `cargo test --workspace --locked`. The [Rust CLI tests](../../tests/cli.rs) run offline after the dependencies have been fetched. They check fixture membership, references, receipt consistency, policy comparison and file digests. They also corrupt private copies in temporary directories. Passing establishes the integrity of the comparison materials. Evaluator correctness requires a separate trial.

Use the same Git revision for all candidates. Record the commit and the four SHA-256 digests in the [frozen input manifest](../../src/corpus.rs). An intentional revision requires a rationale, review of the changed expectations, updated digests and a new comparison for every candidate. Preserve earlier results with their revision.

## Assemble a case

Read [the cases](cases.csv) as a manifest. Each row selects one policy, the listed evidence rows in order and optionally a grant. A dash means absent. Supply only the inputs to each implementation. Reserve the expected columns and rationale for comparison after the run.

1. **Subject.** Every case requests synthetic subject `S`, repository `example/project`, pull request 7, target `main`, base `B2`, head `H2` and integration candidate `I2`. Treat these tokens as exact, opaque identities. Every observation inherits the repository, pull request, target and base. The row specifies its head and integration candidate. Both must match.
2. **Policy.** The experiment owner supplies the [policy](policies.csv) named by the case. Its required obligations are conjunctive. `ci` means a successful integration test and `review` means an approved independent review. The baseline vocabulary supports only these two. A dependency `a>b` means that a requires b. A cycle invalidates the policy. The future semantics are intentionally unsupported.
3. **Evidence.** In [the observation table](evidence.csv), use the row key for lookup and the identity for detecting collisions within a case. Keep each original outcome. Only the listed rows exist for that case. A complete collection covers all pages for that obligation. The page marker in `partial` means that page two is unavailable.
4. **Context.** Evaluate at synthetic tick 100. The fixed trusted context admits observations from ticks 80 through 100 inclusive. The experiment stipulates authenticated identities. Only `runner` can establish CI and only `reviewer` can establish review. The highest attempt number for each applicable obligation supersedes earlier attempts. Equal attempts with opposing claims by distinct observation identities leave the result unestablished.
5. **Exception.** The [grant table](grants.csv) supplies synthetic authenticated grants. Only `maintainer` may excuse failed CI under `standard`, for the named subject and inclusive tick interval. Retain the original result and the required remediation. A guest's request has no effect. No grant can excuse a subject mismatch or waive integrity requirements.

## Read the expected outcomes

A case with an empty error marker (`-`) expects a valid receipt. Read `met` as established, `failed` as adverse evidence, `unknown` as unestablished and `na` as outside the policy. Ordinary eligibility requires all applicable obligations to be met. Effective eligibility accounts for a permitted grant. In the three error cases, no receipt exists and all four result fields are absent. A verifier can reproduce a negative receipt successfully.

The `minimal` and `missing-review` cases use exactly the same subject, context and single observation `pass`. Under `ci-only` the candidate qualifies. Under the proposed `standard` policy it lacks review evidence. Record the added obligation and changed result without collecting new evidence. The missing record establishes no historical defect in the reviewer.

The Taskalisk pilot inspired the partial collection, superseded attempt and change-request cases. A finished review can request repairs. These fixtures contain no operational transcripts or credentials.

## Compare the candidates

Run the native-protection baseline with a small script, an existing engine with its adapter, and the dedicated evaluator against identical inputs. Include adapter work and document any reuse of in-toto or other attestations. Use Table 1 without weights or a combined score. Retain the exact command, environment, candidate revision, inputs, results, diagnostics and measurements. Mark missing capabilities explicitly. An unresolved question cannot count as a pass.

| Criterion | Evidence to retain for each candidate |
| --- | --- |
| Correctness | Per-case actual and expected obligation states, ordinary and effective eligibility, or error category. List every mismatch and highlight false positives. |
| Determinism | Compare repeated canonical output bytes on supported platforms. Identify the encoding used and retain differing bytes. Mark unrelated encodings incomparable. |
| Explanation | Trace each refusal to its obligation, input identifiers, reason and any exception. |
| Replay | Reproduce both positive and negative results offline from the saved inputs. Record hidden inputs or network dependencies. |
| Counterfactual | Compare the fixed policy pair and preserve the original result. List added obligations and missing evidence. |
| Boundedness | Record observed time, peak memory and refusal behavior under identical workloads. Document any limits that could not be exercised. |
| Portability | Reproduce the procedure independently on a second environment. Record runtime, toolchain and required companions. |
| Maintenance | Record human time and changed files needed to revise one obligation and update its tests. |
| Integration | Measure adapter effort, deployment steps and native protection limitations. |
| Footprint | Record source lines, installed bytes and direct and transitive dependencies, including wrappers. |

_Table 1. Each candidate supplies the same evidence. This rubric assigns no numerical thresholds or rankings._

Report gaps against the simpler baseline alongside any benefit. Stop for owner review before choosing a backend or changing the experiment.

## Keep provider guarantees separate

An offline case cannot prove that a live provider returned every page, authenticated a producer, noticed a changed base, invalidated a stale check or enforced a conditional merge. Test these guarantees separately in M2b with provider observations and operation records. Keep current admission in force under the [integration decision](../adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md).

The separate [provider regression](provider.json) models a synthetic GitHub refusal. The `success` case establishes eligibility and an independent authorization permits delivery at `H2`. GitHub still refuses execution because a change request on `H1` remains open. Preserve all three facts and record the unmerged result. Exclude this scenario from candidate scores. The offline test checks the retained example only.
