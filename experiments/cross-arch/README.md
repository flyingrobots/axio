---
title: Cross-architecture canonical conformance (arm64 and x86_64)
summary: Offline Docker linux/arm64 and linux/amd64 canonical receipt digest parity evidence and reproduction instructions for Axio merge and release evaluation.
type: reference
visibility: public
created: 2026-12-14T19:55:00Z
related: [flyingrobots/axio#44, ../../contracts/v1/README.md, ../../examples/release-acceptance/README.md]
---

# Cross-architecture canonical conformance (`arm64` and `x86_64`)

This directory retains offline cross-architecture canonical receipt conformance evidence for Axio on `linux/arm64` (`aarch64`) and `linux/amd64` (`x86_64`). Both architectures execute identical merge and release inputs inside containers built from the pinned multi-arch Rust 1.100.1 image with `--network=none` during evaluation.

## Recorded parity results

All three canonical inputs produce byte-identical RFC 8785 (JCS) receipts and in-toto Statement v1 envelopes across `aarch64` and `x86_64`. Machine-readable evidence is retained in [results.json](results.json).

| Input | Source | Canonical receipt SHA-256 (`arm64` == `x86_64`) | Bytes | in-toto Statement v1 SHA-256 (`arm64` == `x86_64`) |
| --- | --- | --- | --- | --- |
| `merge_ci_for_ci` | `examples/ci-for-ci-policy/bundle.json` | `25596e49b1fb6f31f6ed79a6f02cd815e027f42e20adbe5afb34175af925feeb` | 526 | `e504f5f7d3f3db230129914701503ed98051ba14a7c1f5e06992a460e7bbae24` |
| `merge_golden_valid` | `contracts/v1/golden-vectors.json#merge-input-valid` | `1f927ec9c2edcb7b1008ebd2daaa0c2d8c03378f4b5e1a88925cda1eef5aa809` | 584 | `3c7a511cf2d860c5acf223dd41e0d2e054ee4dd6e61d71aa0373b6edeb5ca0d8` |
| `release_acceptance` | `examples/release-acceptance/release-input.json` | `9c462d507bc29177e2abc1613c0b38cafb2c483240c8fd3edd9afb514bf448db` | 1470 | `c19981330b25d17cc35cbd4c32088181c8dc08b69ff6f940352f4365978b1962` |

_Table 1. Byte-identical canonical receipt and in-toto Statement v1 SHA-256 digests observed across `linux/arm64` (`aarch64`) and `linux/amd64` (`x86_64`) with `--network=none`._

## Environment metadata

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

## Reproduction

```bash
# Build and run offline linux/arm64 conformance
docker build --platform linux/arm64 -f experiments/cross-arch/Dockerfile -t axio-cross-arch:arm64 .
docker run --rm --network=none --platform linux/arm64 axio-cross-arch:arm64 --platform linux/arm64

# Build and run offline linux/amd64 conformance
docker build --platform linux/amd64 -f experiments/cross-arch/Dockerfile -t axio-cross-arch:amd64 .
docker run --rm --network=none --platform linux/amd64 axio-cross-arch:amd64 --platform linux/amd64

# Clean up temporary images when finished
docker rmi axio-cross-arch:arm64 axio-cross-arch:amd64
```

_Listing 1. Local Docker reproduction commands for offline `arm64` and `x86_64` canonical conformance._

Continuous integration also enforces native `x86_64` (`ubuntu-latest`) and `arm64` (`macos-latest`) canonical digest parity and the M3 release rehearsal in [.github/workflows/cross-arch-conformance.yml](../../.github/workflows/cross-arch-conformance.yml).
