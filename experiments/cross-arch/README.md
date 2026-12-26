---
title: Cross-architecture canonical conformance (arm64 and x86_64)
summary: Native Linux and macOS evidence and Docker reproduction for canonical digest parity and release verification.
type: reference
visibility: public
authors: [Gemini 3.1 Pro, Codex]
created: 2026-12-14T19:55:00Z
updated: 2026-12-26T16:37:00Z
related: [flyingrobots/axio#44, ../../contracts/v1/README.md, ../../examples/release-acceptance/README.md]
---

# Cross-architecture canonical conformance (`arm64` and `x86_64`)

This directory retains offline cross-architecture canonical receipt conformance evidence for Axio on `linux/arm64` (`aarch64`) and `linux/amd64` (`x86_64`). Both architectures execute identical merge and release inputs inside containers built from the pinned multi-arch Rust 1.100.1 image with `--network=none` during evaluation.

## Recorded parity results

All three canonical inputs produce byte-identical RFC 8785 (JCS) receipts and in-toto Statement v1 envelopes across `aarch64` and `x86_64`. Machine-readable evidence is retained in [the cross-architecture conformance ledger](results.json).

| Input | Source | Canonical receipt SHA-256 (`arm64` == `x86_64`) | Bytes | in-toto Statement v1 SHA-256 (`arm64` == `x86_64`) |
| --- | --- | --- | --- | --- |
| `merge_ci_for_ci` | `examples/ci-for-ci-policy/bundle.json` | `6d963d6f26195169ea52a27cb3407cc9c63d62924912d2da4cab675ca2532858` | 619 | `342f77c3cd438aba885aec81abee0c92f307edc503f3e40e3a1dd43be84d0090` |
| `merge_golden_valid` | `contracts/v1/golden-vectors.json#merge-input-valid` | `54505274099c16ae2613a712ffe8f75cdd0f9a4cf17c789dd02f62c56d54fc6d` | 677 | `ce510235b84a4d2cdac1181aef0745d3afd965e0a8d5228a0e60344d906837dc` |
| `release_acceptance` | `examples/release-acceptance/release-input.json` | `7a5d54c0265b7b6a37c978b9db2ebde65f0ac105a8d1de9f5527ecbcd4bf9d28` | 1563 | `f71ba0884354442f3af5ff41381db7097698d30133abf5803099942e62ce3ee7` |

_Table 1. Byte-identical canonical receipt and in-toto Statement v1 SHA-256 digests observed across `linux/arm64` (`aarch64`) and `linux/amd64` (`x86_64`) with `--network=none`._

Matching every 64-character SHA-256 digest across these three tested merge and release inputs confirms zero architecture-dependent integer width, endianness, or hash-map ordering drift on the exercised code paths.

## Environment metadata

Table 2 records the pinned container images, toolchains, and hermetic execution settings used on both targets.

| Field | `arm64` container | `x86_64` container |
| --- | --- | --- |
| Base image | `rust:1.100.1-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc` | `rust:1.100.1-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc` |
| Platform | `linux/arm64` | `linux/amd64` |
| `uname -m` | `aarch64` | `x86_64` |
| Compiler | `rustc 1.100.1 (20ddd0171 2026-11-25)` | `rustc 1.100.1 (20ddd0171 2026-11-25)` |
| Python verifier | `3.11.2` | `3.11.2` |
| Network mode | `none` | `none` |
| Locale / TZ | `LC_ALL=C`, `TZ=UTC` | `LC_ALL=C`, `TZ=UTC` |

_Table 2. Containerized offline execution environments for the two architectures._

Pinning the exact Bookworm base image digest and `LC_ALL=C` / `TZ=UTC` reduces userspace and locale variance across containers, while noting that host kernel or build-time `apt` package revisions can still vary and that local `linux/amd64` Docker runs on Apple Silicon use user-mode emulation rather than separate physical `x86_64` hardware (which is exercised independently by native GitHub Actions runners).

## Reproduction

Run Listing 1 as a Bash script from the repository root. It stops on a failed build, run or digest comparison. After a successful comparison it removes both temporary images. Use a disposable environment where the listed tags and output filenames are unused.

```bash
set -euo pipefail

# Build and run offline linux/arm64 conformance
docker build --platform linux/arm64 -f experiments/cross-arch/Dockerfile -t axio-cross-arch:arm64 .
docker run --rm --network=none --platform linux/arm64 axio-cross-arch:arm64 --platform linux/arm64 > /tmp/axio-cross-arch-arm64.json

# Build and run offline linux/amd64 conformance
docker build --platform linux/amd64 -f experiments/cross-arch/Dockerfile -t axio-cross-arch:amd64 .
docker run --rm --network=none --platform linux/amd64 axio-cross-arch:amd64 --platform linux/amd64 > /tmp/axio-cross-arch-amd64.json

# Compare canonical receipt and in-toto Statement SHA-256 maps across architectures
python3 - <<'PYTHON'
import json
from pathlib import Path

def digests(arch):
    report = Path(f"/tmp/axio-cross-arch-{arch}.json")
    inputs = json.loads(report.read_text(encoding="utf-8"))["inputs"]
    if set(inputs) != {"merge_ci_for_ci", "merge_golden_valid", "release_acceptance"}:
        raise SystemExit(f"Unexpected cases for {arch}")
    return {name: (row["receipt_sha256"], row["in_toto_sha256"]) for name, row in inputs.items()}

if digests("arm64") != digests("amd64"):
    raise SystemExit("Canonical digests differ")
PYTHON

# Clean up temporary images when finished
docker rmi axio-cross-arch:arm64 axio-cross-arch:amd64
```

_Listing 1. Local Docker reproduction commands for offline `arm64` and `x86_64` canonical conformance._

Continuous integration also enforces native `x86_64` (`ubuntu-latest`) and `arm64` (`macos-latest`) canonical digest parity and the M3 release rehearsal in [.github/workflows/cross-arch-conformance.yml](../../.github/workflows/cross-arch-conformance.yml) (this reference page is agent-written and ready for human review).

## Native evidence

[Run 51970651512, attempt 1](https://github.com/flyingrobots/axio/actions/runs/51970651512) tested pull request head 4c916e0605d2587e0390f179fd94c2ca44082162 against base cf050425511a0f752a4622c1deff9a2e422abc6f. Both jobs checked out f713b249fd58c481d5581cefe58920caf7fa7720. Its tree f5e3a87a1635e0c363581319cbe64351df451d97 matches the tree that landed in e237448c4f1acf0cf4851795b4f37c31e36980ef.

- [Linux x86_64 report](native-51970651512/conformance-x86_64.json) and [rehearsal excerpt](native-51970651512/job-160684557324.txt) from [job 160684557324](https://github.com/flyingrobots/axio/actions/runs/51970651512/job/160684557324). Artifact 17920173259 archive SHA-256 was efe435fd9bae91ba03a7d934e566f7848580c56bca9aeb614febf57060b16867.
- [macOS arm64 report](native-51970651512/conformance-arm64.json) and [rehearsal excerpt](native-51970651512/job-160684557573.txt) from [job 160684557573](https://github.com/flyingrobots/axio/actions/runs/51970651512/job/160684557573). Artifact 17921245661 archive SHA-256 was 32d2ce291d5f3a9d467bd7dc4ed1bfd5c3b3899d6ccc8cd91bf8df03539b8e80.
- [Comparison excerpt](native-51970651512/job-160685313760.txt) from [job 160685313760](https://github.com/flyingrobots/axio/actions/runs/51970651512/job/160685313760). Both downloaded archives matched GitHub's recorded digests. All three input records agreed, including receipt and in-toto digests. Both real-binary rehearsals explicitly reported no publication.

The comparison covers the three common conformance inputs. It cannot establish identical native binaries, observed distribution or authorization to publish. The excerpts omit machine paths and other job output.
