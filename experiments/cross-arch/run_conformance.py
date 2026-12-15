#!/usr/bin/env python3
"""Run offline canonical receipt conformance for Axio merge and release inputs.

Produces a machine-readable JSON record (free of machine-local paths) containing
environment metadata and exact SHA-256 digests of canonical JCS receipts and
in-toto Statement v1 envelopes.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import struct
import subprocess
import sys
import tempfile
from pathlib import Path


def sha256_file(path: Path) -> tuple[str, int]:
    data = path.read_bytes()
    return hashlib.sha256(data).hexdigest(), len(data)


def run_checked(cmd: list[str], cwd: Path) -> subprocess.CompletedProcess[bytes]:
    proc = subprocess.run(cmd, cwd=cwd, capture_output=True, check=False)
    if proc.returncode != 0:
        raise RuntimeError(
            f"command failed (exit {proc.returncode}): {' '.join(cmd)}\n"
            f"stdout:\n{proc.stdout.decode('utf-8', errors='replace')}\n"
            f"stderr:\n{proc.stderr.decode('utf-8', errors='replace')}"
        )
    return proc


def eval_merge(axio: Path, bundle: Path, work: Path, label: str) -> dict[str, object]:
    receipt = work / f"{label}.receipt.json"
    in_toto = work / f"{label}.intoto.json"
    run_checked(
        [
            str(axio),
            "evaluate",
            "--bundle",
            str(bundle),
            "--out",
            str(receipt),
            "--in-toto",
            str(in_toto),
        ],
        cwd=work,
    )
    run_checked(
        [
            str(axio),
            "verify",
            "--bundle",
            str(bundle),
            "--receipt",
            str(receipt),
        ],
        cwd=work,
    )
    in_sha, _ = sha256_file(bundle)
    rcpt_sha, rcpt_len = sha256_file(receipt)
    toto_sha, toto_len = sha256_file(in_toto)
    return {
        "input_sha256": in_sha,
        "receipt_sha256": rcpt_sha,
        "receipt_bytes": rcpt_len,
        "in_toto_sha256": toto_sha,
        "in_toto_bytes": toto_len,
        "axio_verify_ok": True,
    }


def eval_release(
    axio: Path, repo: Path, bundle: Path, artifacts_dir: Path, work: Path
) -> dict[str, object]:
    receipt = work / "release.receipt.json"
    in_toto = work / "release.intoto.json"
    run_checked(
        [
            str(axio),
            "evaluate-release",
            "--bundle",
            str(bundle),
            "--out",
            str(receipt),
            "--in-toto",
            str(in_toto),
        ],
        cwd=work,
    )
    run_checked(
        [
            str(axio),
            "verify-release",
            "--bundle",
            str(bundle),
            "--receipt",
            str(receipt),
            "--artifacts-dir",
            str(artifacts_dir),
        ],
        cwd=work,
    )
    py_verifier = repo / "contracts/v1/verify_release_independent.py"
    run_checked(
        [
            sys.executable,
            str(py_verifier),
            "--receipt",
            str(receipt),
            "--bundle",
            str(bundle),
            "--artifacts-dir",
            str(artifacts_dir),
        ],
        cwd=work,
    )
    run_checked(
        [
            sys.executable,
            str(py_verifier),
            "--receipt",
            str(in_toto),
            "--bundle",
            str(bundle),
            "--artifacts-dir",
            str(artifacts_dir),
        ],
        cwd=work,
    )
    in_sha, _ = sha256_file(bundle)
    rcpt_sha, rcpt_len = sha256_file(receipt)
    toto_sha, toto_len = sha256_file(in_toto)
    return {
        "input_sha256": in_sha,
        "receipt_sha256": rcpt_sha,
        "receipt_bytes": rcpt_len,
        "in_toto_sha256": toto_sha,
        "in_toto_bytes": toto_len,
        "axio_verify_ok": True,
        "independent_python_verify_ok": True,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Run Axio cross-architecture conformance.")
    parser.add_argument("--axio", required=True, type=Path, help="Path to compiled axio binary")
    parser.add_argument("--repo", required=True, type=Path, help="Path to Axio repository root")
    parser.add_argument("--platform", required=True, help="Platform label (e.g. linux/arm64)")
    parser.add_argument("--network-mode", default="none", help="Network mode label (default: none)")
    parser.add_argument("--out", type=Path, default=None, help="Optional JSON output file path")
    args = parser.parse_args(argv)

    repo = args.repo.resolve()
    axio = args.axio.resolve()

    rustc_version = os.environ.get("AXIO_RUSTC_VERSION", "unknown")
    if rustc_version == "unknown":
        proc = subprocess.run(["rustc", "--version"], capture_output=True, check=False)
        if proc.returncode == 0:
            rustc_version = proc.stdout.decode("utf-8", errors="replace").strip()

    with tempfile.TemporaryDirectory(prefix="axio-xarch-") as tmp_str:
        work = Path(tmp_str)

        # Extract merge-input-valid from contracts/v1/golden-vectors.json
        golden_doc = json.loads((repo / "contracts/v1/golden-vectors.json").read_text("utf-8"))
        valid_vec = next(
            v["document"] for v in golden_doc["vectors"] if v.get("id") == "merge-input-valid"
        )
        golden_bundle = work / "merge-input-valid.json"
        golden_bundle.write_text(json.dumps(valid_vec, sort_keys=True), encoding="utf-8")

        ci_bundle = repo / "examples/ci-for-ci-policy/bundle.json"
        rel_bundle = repo / "examples/release-acceptance/release-input.json"
        rel_artifacts = repo / "examples/release-acceptance/artifacts"

        inputs = {
            "merge_ci_for_ci": {
                "source": "examples/ci-for-ci-policy/bundle.json",
                **eval_merge(axio, ci_bundle, work, "merge_ci_for_ci"),
            },
            "merge_golden_valid": {
                "source": "contracts/v1/golden-vectors.json#merge-input-valid",
                **eval_merge(axio, golden_bundle, work, "merge_golden_valid"),
            },
            "release_acceptance": {
                "source": "examples/release-acceptance/release-input.json",
                **eval_release(axio, repo, rel_bundle, rel_artifacts, work),
            },
        }

    result = {
        "platform": args.platform,
        "uname_s": platform.system(),
        "uname_m": platform.machine(),
        "pointer_bits": struct.calcsize("P") * 8,
        "endianness": sys.byteorder,
        "rustc_version": rustc_version,
        "python_version": platform.python_version(),
        "network_mode": args.network_mode,
        "lc_all": os.environ.get("LC_ALL", ""),
        "tz": os.environ.get("TZ", ""),
        "inputs": inputs,
    }

    encoded = json.dumps(result, indent=2, sort_keys=True) + "\n"
    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(encoded, encoding="utf-8")
    else:
        sys.stdout.write(encoded)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
