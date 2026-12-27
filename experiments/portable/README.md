---
title: Replay portable execution evidence
summary: Compare disclosure of a single pass with a complete synthetic execution history through the offline Axio CLI.
type: explanation
visibility: public
authors: [Codex]
created: 2026-12-27T05:43:00Z
updated: 2026-12-27T10:54:39Z
related: [flyingrobots/axio#121, ../../docs/README.md]
---

# Replay portable execution evidence

A test passes once and fails twice. If the submitter discloses only the pass, what can a reviewer conclude? In the [synthetic corpus](src/corpus.rs), one authenticated, authorized pass with a complete witness proves that a pass exists. The other three [retry rules](src/retry.rs) need more evidence.

| Rule | Only the pass disclosed | Complete pass, fail, fail |
| --- | --- | --- |
| Any success | Met | Met |
| Latest succeeded | Unknown | Failed |
| All succeeded | Unknown | Failed |
| Last three succeeded | Unknown | Failed |

_Table 1. The last rule needs three consecutive successes at the end of the history. An authorized failure alone can disprove the all-success rule, as in `partial-counterexample`._

## Reproduce the trial

Start at the repository root with the pinned Rust toolchain. Cache dependencies with `cargo fetch --locked` and `cargo fetch --locked --manifest-path experiments/portable/Cargo.toml` before going offline. Use the default target directory and a fresh output path. The [experiment workspace](Cargo.toml) runs separately from the product tests.

```sh
cargo build --offline --locked --bin axio
export AXIO_BIN="$(pwd)/target/debug/axio"
cd experiments/portable
cargo test --offline --locked
cargo run --offline --locked -- run ../../target/portable-results
cargo run --offline --locked -- verify ../../target/portable-results/preemptive 4d71b4e641672feb495942e6ef857a802ea1b47957a35a2c1c2d72f9c72e5355
```

_Listing 1. Seven tests pass. The run creates the corpus and prints metrics. Verification exits zero on success. A mismatched trusted digest or changed evidence returns a JSON refusal and exit code 1._

Across 48 cases, eight obligations were met, five failed and 35 remained unknown. The [runner](src/main.rs) retained 15 applicable failure submissions, including repeated executions under different policies. Of these, 14 were admissible and counted toward `adverse` in the index. In `unverified-latest`, `run-1` matches the requested scope but fails signature verification. Its `signature.invalid` row remains visible, and the latest outcome stays unknown. Withheld executions fall outside that count. All five counts in `metrics.json` were zero for false satisfaction, unauthorized acceptance, lost failures, unexplained refusals and identical-input replay disagreements. The [regression](tests/replay.rs) pins the original index digest and substitutes a different case both as a whole and one file at a time.

## Inspect one decision

Open `target/portable-results/index.json` from the repository root. Compare `preemptive` with `reassessed` and `reevaluated-expired`. The same claim survives changes of evaluation, policy and time. Its authority can lapse.

1. In `claims.json`, a signed execution binds its identifier, repository, target, base, head, integration revision, tree, job, environment, inputs, signer, completion tick, optional challenge, witness digest and outcome. The synthetic witness covers two named tests. Treat the original bytes as immutable.
2. In `assessment.json`, the [verifier](src/evidence.rs) records authenticity, authorization, applicability, witness completeness, currency and outcome separately for every submission. It checks the required dispatch challenge when present. Identical repetitions count once. Conflicting admissible claims for one execution prevent a decision. Coverage requires exactly the distinct admissible claim digests in the independent history. Its order governs retries.
3. In `receipt.json`, Axio evaluates the single aggregate observation from `bundle.json`. Unknown assessments send no observation. Preserve the assessment alongside the receipt to retain the explanation, including failures under a rule that permits a pass.

For an unmet obligation, read `reason`, each rejected row’s `reasons` and the assessment’s `next` field. Address a failure before retrying. For incomplete history obtain the authoritative ordering and missing claims. Resolve conflicts with the custodian. For missing runs, a short streak or invalid evidence run conventional CI. Keep conventional CI required throughout.

## Limits

The generator fixes the request in `input.json` and builds the census before withholding claims. The trusted digest must come from outside the submission. Whoever controls that pin can choose the trust roots, job, policy and history. Replay limits each fixture file to one MiB and assumes a trusted CLI, an independent custodian and a stable directory. It cannot discover concealed runs on its own. Use a new directory after any partial run. Create-new files provide no durable write protection.

Public fixture seeds confer no real authority. Never enroll them. This offline experiment performs no live execution, deployment, enforcement or cross-candidate reuse. It measures no CI savings. Ready for human editorial review.
