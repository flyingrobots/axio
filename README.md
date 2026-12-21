---
title: Axio
summary: Offline deterministic RFC 8785 (JCS) merge and release acceptance evaluator and byte-for-byte receipt verifier.
type: reference
visibility: public
authors: [James Ross, Gemini 3.1 Pro]
created: 2026-12-11T23:00:00-08:00
updated: 2026-12-21T06:59:00-08:00
related: [flyingrobots/axio#4, ROADMAP.md, docs/README.md]
---

# Axio

Axio evaluates merge and release acceptance evidence offline into deterministic RFC 8785 (JCS) decision receipts and verifies them byte-for-byte. **Authorized deployment is limited to offline evaluation and read-only shadow pilot only; no production enforcement is authorized and no live publication is authorized.**

## Project status (M0–M3)

Repository code now spans M0 through M3, but code existence and offline test passage are distinct from empirically demonstrated guarantees, outstanding evidence, and deployment authorization. Table 1 separates those four states explicitly across every milestone.

| Milestone | Implemented capabilities | Demonstrated guarantees | Outstanding evidence | Authorized deployment |
| --- | --- | --- | --- | --- |
| **M0** | Frozen 18-case corpus (`axio check`), three-candidate harness (`python-baseline`, `regorus-rego`, `rust-dedicated`), v1 GraphQL SDL and JSON Schema 2020-12 contracts, proposed [ADR 0001](docs/adr/0001-m0-3-minimum-contract.md) | 18/18 three-way byte-identical RFC 8785 receipts, 0 false positives, offline replay (4/4 exact, 4/4 mutated refused), macOS `arm64` + offline Linux Docker parity | ADR 0001 final owner ratification; cross-arch `x86_64`/`arm64` native verification | Offline evaluation only; **no production enforcement**; **no live publication** |
| **M1** | Pure Rust `axio-core` evaluator, standalone CLI (`evaluate`, `verify`, `explain`, `diff-policy`), single/batch counterfactual diffs, in-toto Statement v1 envelope, [quickstart](docs/quickstart.md) | Deterministic offline evaluation, byte-for-byte replay, incomplete/redacted refusal, clean-environment quickstart tests | D2 Stage A–C real-world Taskalisk shadow pilot; CodeRabbit counterfactual policy experiment | Offline evaluation and read-only shadow pilot only; **no production enforcement**; **no live publication** |
| **M2a / M2b** | Read-only [Taskalisk shadow adapter and consumer](docs/integration/taskalisk-shadow.md), [`github-merge-v1` provider profile](docs/profiles/github-merge-v1.md), adversarial conformance suite, fail-closed `EnforcedGateGuard`, authorized rollback audit | Offline shadow isolation (`authorizes_merge: false`), pagination/supersession/TOCTOU refusal, privilege-isolation and rollback tests | D2 Stage A–C real-world Taskalisk shadow pilot; 30-day live shadow evidence; separate owner promotion ADR | Read-only shadow pilot only; **no production enforcement**; **no live publication** |
| **M3** | Release acceptance evaluator (`evaluate-release`), exact-byte artifact verifier (`verify-release`), publication reconciliation (`reconcile-release`), in-toto release statements | Offline exact-byte digest verification, path-escape refusal, separation of eligibility, authorization, and observed publication | Real release rehearsal on an identified artifact set; cross-arch `x86_64`/`arm64` verification; separate owner release authorization | Offline evaluation only; **no production enforcement**; **no live publication** |

_Table 1. Honest status separation across M0–M3. Implementation and offline conformance never substitute for live evidence or explicit owner authorization._

For the four-command offline walkthrough, see the [standalone quickstart](docs/quickstart.md). For why M1/M3 subcommands use handwritten dispatch in [src/cli.rs](src/cli.rs) alongside the Wesley-generated `check` command, see the [Wesley CLI upstream parity handoff](docs/integration/wesley-cli-handoff.md).

## Check the corpus

From the repository root on Unix, use Rust 1.100.1 with Cargo. The first build fetches dependencies pinned in [Cargo.lock](Cargo.lock). The binary runs offline without Python, TypeScript or a separate Wesley installation.

```sh
cargo build --workspace --locked
target/debug/axio check --human
```

_Listing 1. A successful check prints `Verified 18 M0 cases` and exits with status 0._

Run `target/debug/axio --help` or `target/debug/axio check --help` for the command declaration. A bare invocation also displays help. Use `target/debug/axio --schema` to obtain the JSON Schemas. Machine output uses JSON Lines on both streams. The `--human` and `--humanize` flags select prose.

The [Wesley declaration](schemas/axio.graphql) defines the command and its result. Axio compiles the [generated Rust module](src/generated.rs) into the binary. Wesley computes the CLI canon fingerprint during generation. The [result](schemas/check.json) carries that fingerprint in `canon`, the boolean `ok`, the number of verified `cases` and a `reason`. A failed check reports zero verified cases. Each regular input file is limited to 64 KiB.

| Exit | Meaning | Next step |
| --- | --- | --- |
| 0 | Verified corpus or successful discovery | For a check, confirm the result and the final `end` agree. |
| 1 | Corpus unavailable or inconsistent | Check the working directory and compare the fixtures with the frozen revision. |
| 2 | Invalid arguments or input recording failure | Read the structured error on stderr. The check takes no operands. |
| 3 | Parley-vous startup failed | Check the diagnostic and receipt directory permissions. |
| 4 | Command binding, adapter or output failure | Treat missing or incomplete evidence as inconclusive. |

_Table 2. Use the process status and the matching terminal event to distinguish a completed check from incomplete evidence._

Checking both the exit code and the terminal JSON event prevents partial runs from masquerading as verified corpus passes.

## Inspect a run

Native Parley-vous writes local receipts under `.parley-vous/receipts` or a state directory when the local location is unsuitable. The machine-mode `run` event names the actual receipt. A check records the SHA-256 of the bytes observed for each of the five inputs in `receipt.inputs`, or `input.unreadable` when the file could not be used. Rejected operands become a fixed marker. Keep receipts private because the writer records local paths.

To test shared history, use a new private directory. Listing 2 uses a separate `jq` process to display each check result and terminal status after both writers exit. The second check deliberately fails with status 2.

```sh
history_dir=$(mktemp -d)
PARLEY_VOUS_HISTORY="${history_dir:?}" target/debug/axio check --human
PARLEY_VOUS_HISTORY="${history_dir:?}" target/debug/axio check extra || test "$?" -eq 2
jq -c 'select(.event == "result" or .event == "end") | {run, event, reason, status}' "${history_dir:?}"/*.jsonl
```

_Listing 2. Match by `run` to find `verified` with status 0 and `arguments` with status 2. Run identifiers vary._

The adapter also uses an existing `$XDG_STATE_HOME/parley-vous/history` directory when `PARLEY_VOUS_HISTORY` is unset. Set `PARLEY_VOUS_HISTORY=off` to disable shared history. A history warning can leave a gap without changing the exit status. The adapter retains 14 daily segments by default. A missing `end` leaves the outcome unconfirmed. Local files offer no independent proof of authenticity.

## Regenerate the Rust CLI

Edit the [Wesley declaration](schemas/axio.graphql), then run Listing 3 from the repository root with Cargo and `jq`. This replaces `src/generated.rs` using the generator revision pinned in [the workspace Cargo manifest](Cargo.toml).

```sh
manifest=$(cargo metadata --locked --format-version 1 | jq -er '.packages[] | select(.name == "wesley-cli-rust").manifest_path') &&
  generator=target/wesley-$(cargo metadata --locked --format-version 1 | jq -er '.packages[] | select(.name == "wesley-cli-rust").source | split("#") | last') &&
  cargo build --locked --manifest-path "${manifest:?}" --bin wesley-cli-rust --target-dir "$generator" &&
  "$generator/debug/wesley-cli-rust" --parley-vous schemas/axio.graphql -o src/generated.rs &&
  cargo test --locked --test generated
```

_Listing 3. The regeneration test compares the checked-in Rust module with the generator output byte for byte._

Review the generated changes alongside the declaration. The module supplies command parsing and the Parley-vous declaration. [Axio](src/main.rs) handles discovery and rendering switches, redacts rejected arguments and runs the corpus checks.

## Check the Python tools

From the repository root, run `npx --yes pyright@1.1.414 --project pyrightconfig.json` with Python 3.13 available. The [configuration](pyrightconfig.json) checks `contracts`, `experiments` and `tests` in strict mode, ignores type-ignore comments and reports import cycles as errors. It resolves the Python baseline’s sibling imports from the same directory as the standalone scripts.

Pyright is a development tool. The [independent verifiers](contracts/v1/README.md) run with the Python standard library alone.

## Design records

The following records define Axio's proposed role in merge decisions.

| Record | Path | Status |
| --- | --- | --- |
| Founding design (authoritative) | [docs/rfc/founding/Ratified Ridition™.md](<docs/rfc/founding/Ratified Ridition™.md>) | Accepted 2026-12-11 |
| Axio × Taskalisk integration RFC | [docs/rfc/axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md](docs/rfc/axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md) | Accepted — architecture only |
| Taskalisk accepting ADR | [docs/adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md](docs/adr/axio-x-taskalisk/Axio-x-Taskalisk-ADR.md) | Accepted — architecture only |
| Delivery sequence | [ROADMAP.md](ROADMAP.md) | Foundation through M3 gates |

_Table 3. Start with the ratified founding design; the RFC and ADR apply it without replacing it._

The [documentation index](docs/README.md) links the design records and comparison charter. The binary links the native Parley-vous adapter and runs independently of Taskalisk; only generation and tests need Wesley (agent-updated status sections in this README are ready for human review).
