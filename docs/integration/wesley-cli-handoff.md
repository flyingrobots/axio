---
title: Wesley CLI upstream parity handoff
subtitle: Six parity requirements before Axio replaces handwritten CLI dispatch
summary: Specifies the six upstream wesley-cli-rust parity capabilities required to unify Axio's CLI under Wesley generation while keeping Parley-vous invocation receipts semantically independent from Axio eligibility receipts.
type: reference
audience: maintainers of wesley-cli-rust, parley-vous, and axio
visibility: public
authors: [Gemini 3.1 Pro]
created: 2026-12-14T19:45:00Z
updated: 2026-12-15T01:15:00-08:00
related: [flyingrobots/axio#43, ../../schemas/axio.graphql, ../../src/generated.rs, ../../src/cli.rs, ../../src/main.rs]
---

# Wesley CLI upstream parity handoff

Axio currently splits its command-line surface between a Wesley-generated `check` command ([src/generated.rs](../../src/generated.rs)) and handwritten argument dispatch for its seven M1/M3 subcommands ([src/cli.rs](../../src/cli.rs)). This handoff records the six concrete upstream `wesley-cli-rust` parity requirements observed directly against [schemas/axio.graphql](../../schemas/axio.graphql), [src/generated.rs](../../src/generated.rs), [src/main.rs](../../src/main.rs), and [src/cli.rs](../../src/cli.rs). **Axio retains the handwritten `src/cli.rs` dispatch until Wesley CLI reaches parity and will not build a second durable CLI framework.**

## Current split in Axio

Axio pins `wesley-cli-rust` (`rev = 3898e32ec5e22706d6f576cc50a29fcc5be82fdb`) and `parley-vous` (`rev = e540b3217ae5bfba3bd0b7ad5826879e1b471ee4`) in [the workspace Cargo manifest](../../Cargo.toml), and verifies byte-for-byte regeneration of [src/generated.rs](../../src/generated.rs) from [schemas/axio.graphql](../../schemas/axio.graphql) in [tests/generated.rs](../../tests/generated.rs). Because the pinned generator only supports a single zero-argument command (`check`) with a boolean `--human` switch, [src/main.rs](../../src/main.rs) intercepts all M1 and M3 subcommands before entering the generated `parley_vous::Adapter` path.

```mermaid
flowchart LR
    ARGV["axio argv"] --> MAIN["src/main.rs"]
    MAIN -->|"check / --help / --schema"| GEN["src/generated.rs (wesley-cli-rust)"]
    GEN --> PV["parley_vous::Adapter (local invocation receipt)"]
    MAIN -->|"evaluate / verify / explain / diff-policy / evaluate-release / verify-release / reconcile-release"| HAND["src/cli.rs (handwritten dispatch)"]
    HAND --> CORE["axio-core (canonical RFC 8785 eligibility receipt)"]
```

_Figure 1. Current command dispatch split in `src/main.rs`. Only `check` passes through Wesley-generated bindings and Parley-vous; the seven M1/M3 commands route through `src/cli.rs`._

| Surface | Current owner | Commands | Observed generator limit |
| --- | --- | --- | --- |
| M0 corpus check | [schemas/axio.graphql](../../schemas/axio.graphql) -> [src/generated.rs](../../src/generated.rs) | `check` | Single command, zero typed flags, `human: false`, `words.next().is_none()` |
| M1 merge CLI | [src/cli.rs](../../src/cli.rs) | `evaluate`, `verify`, `explain`, `diff-policy` | Requires typed path flags, mutual exclusion, canonical `stdout`, exit codes `0`–`4` |
| M3 release CLI | [src/cli.rs](../../src/cli.rs) | `evaluate-release`, `verify-release`, `reconcile-release` | Requires typed path/dir flags, multi-word command names, streaming artifact hashing |

_Table 1. Current command ownership across Axio. Every gap traced in this handoff maps directly to a concrete command already tested in Axio._

Until upstream `wesley-cli-rust` closes the six parity items below, Axio will keep [src/cli.rs](../../src/cli.rs) as a thin, explicitly temporary handwritten dispatch layer and will not introduce a second durable CLI framework (such as a custom macro DSL or parallel code generator).

## Required upstream parity items

Six concrete capabilities are required in `wesley-cli-rust` before Axio can migrate all eight subcommands into [schemas/axio.graphql](../../schemas/axio.graphql) and retire [src/cli.rs](../../src/cli.rs). Table 2 summarizes each requirement alongside its current behavior in [src/generated.rs](../../src/generated.rs) and target behavior in [src/cli.rs](../../src/cli.rs).

| # | Parity item | Observed behavior in `src/generated.rs` | Required behavior for Axio parity |
| --- | --- | --- | --- |
| 1 | Typed flags | Only boolean `--human` / `--humanize`; `CheckArgs` has no fields | Typed value flags (`--bundle <path>`, `--policy <path>` / `--to-policy <path>`, `--out <path>`, `--in-toto <path>`, `--artifacts-dir <dir>`, `--receipt <path>`, `--batch <dir>`, `--authorization <path>`, `--publication <path>`) with required/optional, duplicate rejection, and mutual exclusion |
| 2 | Positional arguments | `parse()` rejects any token beyond the command name (`words.next().is_none()`) | Declared ordered positional operands (required, optional, or variadic) with typed decoding |
| 3 | Multi-command `ToolDeclaration` | `Command::declaration(&self, ...)` emits one `DeclaredCommand` per `ToolDeclaration` | Single tool-level `ToolDeclaration` covering all declared subcommands, per-command effects, schemas, and unified discovery |
| 4 | Multi-word subcommand paths | Single-token `lookup(words.next()?)` | Support hyphenated multi-word commands (`diff-policy`, `evaluate-release`, `verify-release`, `reconcile-release`) and nested multi-word command paths |
| 5 | Exit-code and stream preservation | `src/main.rs` maps adapter statuses (`0`, `1`, `2`, `3`, `4`) for `check` only | Preserve exact `0`/`1`/`2`/`3`/`4` exit codes and clean `stdout` (canonical JSON) vs `stderr` (structured errors) routing |
| 6 | Native Parley-vous invocation receipts | Single-command `Adapter` bridge in `src/main.rs` | Native Parley-vous invocation receipt integration across all commands while keeping Parley-vous invocation receipts and Axio eligibility receipts semantically independent |

_Table 2. The six upstream parity items required in `wesley-cli-rust`. All six must be present before Axio retires handwritten dispatch._

### 1. Typed flags beyond boolean switches

In [schemas/axio.graphql](../../schemas/axio.graphql), `input CheckArgs` declares no fields and [src/generated.rs](../../src/generated.rs) hardcodes `human: false` with a single `human_flag(word: &str)` predicate matching `--human` and `--humanize`. By contrast, [src/cli.rs](../../src/cli.rs) parses typed path flags across all seven M1/M3 subcommands, including `--bundle <path>`, `--policy <path>` (exposed as `--to-policy <policy.json>` on `diff-policy`), `--out <path>`, `--in-toto <path>`, `--artifacts-dir <dir>`, `--receipt <receipt.json>`, `--batch <dir>`, `--authorization <auth.json>`, and `--publication <pub.json>`.

| Subcommand in `src/cli.rs` | Required flags | Optional / mutually exclusive flags |
| --- | --- | --- |
| `evaluate` | `--bundle <file>` | `--out <receipt.json>`, `--in-toto <stmt.json>`, `--human` |
| `verify` | `--bundle <file>`, `--receipt <receipt.json>` | `--human` |
| `explain` | `--receipt <receipt.json>` | `--human` |
| `diff-policy` | `--to-policy <policy.json>` plus one of `--bundle <file>` or `--batch <dir>` | Mutually exclusive `--bundle` / `--batch`; `--human` |
| `evaluate-release` | `--bundle <file>` | `--out <receipt.json>`, `--in-toto <stmt.json>`, `--human` |
| `verify-release` | `--bundle <file>`, `--receipt <receipt.json>`, `--artifacts-dir <dir>` | `--human` |
| `reconcile-release` | `--receipt <receipt.json>` | `--authorization <auth.json>`, `--publication <pub.json>`, `--human` |

_Table 3. Exact flag inventory currently parsed in `src/cli.rs`. Every flag rejects duplicates and missing values with exit code `3` (`cli.usage`)._

Upstream `wesley-cli-rust` needs GraphQL SDL input-field lowering to Rust typed structs (supporting `PathBuf` / `OsString`, strings, integers, booleans, enums, optionality, duplicate-flag rejection, and one-of mutual exclusion) so Axio does not hand-write flag loops.

### 2. Positional arguments

The generated `parse(args: &[String])` function in [src/generated.rs](../../src/generated.rs) consumes exactly one non-flag token as the command name and fails if any additional token remains (`words.next().is_none()`). While Axio's current subcommands use explicit named flags to avoid ambiguity in automated pipelines, upstream Wesley CLI needs declarative positional argument support (ordered required, optional, and variadic operands) so schema-defined CLIs can express standard Unix positional inputs without dropping out of generated parsing.

Positional arguments must reject unexpected extra operands deterministically rather than silently ignoring trailing tokens.

### 3. Multi-command `ToolDeclaration` support

In [src/generated.rs](../../src/generated.rs), `Command::declaration(&self, ...)` constructs a `ToolDeclaration` whose `commands` vector contains only `vec![DeclaredCommand { ... }]` for a single command, and [src/main.rs](../../src/main.rs) asserts `let [check] = generated::COMMANDS`. Adding a second `@cliCommand` input object to [schemas/axio.graphql](../../schemas/axio.graphql) cannot currently produce a single unified `ToolDeclaration` covering all Axio commands for Parley-vous discovery (`--help`, `--schema`) and execution.

Upstream `wesley-cli-rust` needs a tool-level declaration builder (for example, `generated::declaration(...) -> Option<ToolDeclaration>`) that registers every command in `COMMANDS` with its own `DeclaredEffects` (`reads`, `writes`, `network`, `idempotent`), result schemas, and help text in one Parley-vous `ToolDeclaration`.

### 4. Multi-word subcommand paths

Axio's subcommands include hyphenated multi-word commands (`diff-policy`, `evaluate-release`, `verify-release`, `reconcile-release`) alongside single-word commands (`check`, `evaluate`, `verify`, `explain`). Today `parse()` in [src/generated.rs](../../src/generated.rs) splits only a single command word (`lookup(words.next()?)`), which leaves no structured support for nested command groups (such as `policy diff` or `release evaluate`) and no documented contract for multi-word command routing in `ToolDeclaration`.

Upstream `wesley-cli-rust` must support both hyphenated multi-word command names (`diff-policy`, `evaluate-release`, `verify-release`, `reconcile-release`) and hierarchical multi-word subcommand paths (`["release", "verify"]`) with per-path help discovery and unambiguous dispatch.

### 5. Exit-code and output-stream preservation

Orchestrators and downstream verifiers rely on Axio's exit codes and stream routing to distinguish an ineligible merge or release from an evaluation error, a bad invocation, or an I/O failure. Table 4 records the exact contract enforced in [src/cli.rs](../../src/cli.rs).

| Exit code | Constant in `src/cli.rs` | `stdout` payload (machine mode) | `stderr` payload (machine mode) | Meaning |
| --- | --- | --- | --- | --- |
| `0` | `EXIT_OK` | Canonical RFC 8785 (JCS) JSON (`MergeReceipt`, `ReleaseReceipt`, `VerificationReport`, `ReleaseVerificationReport`, `ReceiptExplanation`, `PolicyDiffReport`, `BatchPolicyDiffReport`, `PublicationReconciliation`, or `help`) | Empty | Eligible receipt, exact verification, valid explanation/diff, zero-discrepancy reconciliation, or `--help` |
| `1` | `EXIT_NEGATIVE_OR_MISMATCH` | Canonical RFC 8785 (JCS) JSON (valid negative receipt, verification mismatch/refusal, or reconciliation with discrepancies) | Empty | Valid negative decision, replay mismatch, incomplete/redacted refusal, or publication discrepancy |
| `2` | `EXIT_EVAL_ERROR` | Empty | Canonical JSON `axio.merge.error/1` or `axio.release.error/1` | Malformed input, unsupported schema, resource limit exceeded, or artifact path escape |
| `3` | `EXIT_USAGE` | Empty | JSON `{"kind":"cli_error","code":"cli.usage","message":...}` | Unknown subcommand, missing/duplicate/mutually exclusive flag, or non-UTF-8 flag |
| `4` | `EXIT_IO` | Empty | JSON `{"kind":"cli_error","code":"cli.io","message":...}` | Unreadable file, missing directory, write failure, or adapter failure |

_Table 4. Exit-code and output-stream contract in `src/cli.rs`. Machine mode keeps `stdout` strictly canonical JSON and routes all errors exclusively to `stderr`._

Any Wesley-generated wrapper or Parley-vous adapter integration must preserve exit codes `0`, `1`, `2`, `3`, and `4` verbatim and must never mix lifecycle envelopes or diagnostic text into `stdout` when a caller requests canonical JSON output.

### 6. Native Parley-vous invocation receipts and semantic independence

Parley-vous provides local execution receipts (`run.bootstrap`, `result`, `error`, `warning`, `end`) written under `.parley-vous/receipts` or `$XDG_STATE_HOME/parley-vous/history`, recording observed input SHA-256 hashes, redacted argv, and exit status. Axio wants native Parley-vous invocation receipt support across all generated subcommands so local operator runs carry consistent execution telemetry without per-command boilerplate.

At the same time, **Parley-vous invocation receipts and Axio eligibility receipts must remain strictly semantically independent**:

| Property | Parley-vous invocation receipt | Axio eligibility receipt (`axio.merge.receipt/1`, `axio.release.receipt/1`) |
| --- | --- | --- |
| Purpose | Local operational execution telemetry for a CLI invocation | Deterministic, portable policy-eligibility decision for a merge or release subject |
| Inputs | Process argv, local file paths, observed byte hashes, run IDs, exit status | Pure `(subject, policy, context, observations, grant)` domain inputs only |
| Portability | Local and private (contains machine-local paths; never committed or shared) | Publicly reproducible byte-for-byte (RFC 8785 JCS) across machines and architectures |
| Effect on eligibility | None — must never alter `ordinary_eligibility`, `effective_eligibility`, or canonical digests | Authoritative decision artifact verified offline by `axio verify` / `axio verify-release` |
| Dependency direction | Optional outer CLI operational wrapper | Independent of Parley-vous and Wesley; verifiable offline without either tool |

_Table 5. Semantic boundary between Parley-vous invocation receipts and Axio eligibility receipts. Keeping these two receipt layers independent preserves HEXAGON pure-core isolation._

Upstream `wesley-cli-rust` must therefore allow a command to emit a pure domain result payload (such as an Axio canonical receipt on `stdout` or via `--out`) while recording a separate Parley-vous invocation receipt out of band, without embedding Parley-vous run identifiers, timestamps, or local file paths inside the domain receipt.

## Adoption boundary and verification

Axio will not fork `wesley-cli-rust` and will not build a second durable CLI framework while waiting for these six items. Once upstream `wesley-cli-rust` ships parity for all six requirements, Axio can expand [schemas/axio.graphql](../../schemas/axio.graphql), regenerate [src/generated.rs](../../src/generated.rs), verify that all existing CLI integration tests ([tests/cli.rs](../../tests/cli.rs), [tests/m1_standalone_cli.rs](../../tests/m1_standalone_cli.rs), and [tests/m3_release_acceptance.rs](../../tests/m3_release_acceptance.rs)) pass unchanged, and delete the temporary dispatch code in [src/cli.rs](../../src/cli.rs).

This handoff document is agent-written and ready for human review before filing or linking upstream `wesley-cli` tracking issues.
