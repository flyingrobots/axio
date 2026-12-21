"""Deterministic operational, resource, footprint, maintenance, and Docker portability runner for M0.2."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import platform
import re
import shlex
import shutil
import stat
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Sized, cast

import tomllib

RESULTS_SCHEMA = "axio.m0.2.operational_results/1"
BASE_IMAGE_REF = "rust:1.100.1-slim-bookworm"
BASE_IMAGE_DIGEST = (
    "sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc"
)
CROSS_ARCH_CAVEAT = (
    "Linux Docker execution on Apple Silicon runs a linux/arm64 guest on arm64 hardware; "
    "this demonstrates cross-environment portability (macOS host vs. offline Linux container) "
    "but does not demonstrate cross-architecture (x86_64 vs. arm64) portability."
)

REQUIRED_FIXTURES: tuple[str, ...] = (
    "docs/m0/cases.csv",
    "docs/m0/evidence.csv",
    "docs/m0/grants.csv",
    "docs/m0/policies.csv",
    "docs/m0/provider.json",
)

REQUIRED_LOCKFILES: tuple[str, ...] = (
    "Cargo.lock",
    "experiments/m0/harness/Cargo.lock",
    "experiments/m0/candidates/regorus-rego/Cargo.lock",
    "experiments/m0/candidates/rust-dedicated/Cargo.lock",
)

CANDIDATE_IDS: tuple[str, ...] = (
    "python-baseline",
    "regorus-rego",
    "rust-dedicated",
)

FORBIDDEN_PATH_MARKERS: tuple[str, ...] = (
    "/Users/",
    "/home/",
    "/var/folders/",
    "C:\\Users\\",
)

_REDACT_PATH_RE = re.compile(
    r"(?:/Users/|/home/|/var/folders/|C:\\Users\\)[^\s'\"`<>|;,]+"
)


def sanitize_diagnostic(text: str) -> str:
    """Redact machine-local home/temp paths from diagnostic strings."""
    return _REDACT_PATH_RE.sub("<redacted-path>", text)


def sha256_file(path: Path) -> str:
    """Return lowercase hex SHA-256 digest of a file."""
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run_cmd(
    argv: list[str],
    *,
    cwd: Path,
    env: dict[str, str] | None = None,
    timeout_seconds: float = 300.0,
) -> subprocess.CompletedProcess[bytes]:
    """Run a subprocess with an explicit argument vector and timeout."""
    return subprocess.run(
        argv,
        cwd=cwd,
        env=env,
        capture_output=True,
        check=False,
        timeout=timeout_seconds,
    )


def command_version(argv: list[str], cwd: Path) -> str:
    """Return the first stdout line of a version command."""
    proc = run_cmd(argv, cwd=cwd, timeout_seconds=30.0)
    if proc.returncode != 0:
        stderr = proc.stderr.decode("utf-8", errors="replace").strip()
        raise RuntimeError(f"command {argv!r} failed ({proc.returncode}): {stderr}")
    return proc.stdout.decode("utf-8", errors="replace").splitlines()[0].strip()


def make_standard_input(*, cyclic: bool = False) -> dict[str, object]:
    """Build a deterministic CandidateInput matching docs/m0 success or cyclic malformed case."""
    dependencies: list[dict[str, str]] = (
        [{"from": "ci", "to": "review"}, {"from": "review", "to": "ci"}]
        if cyclic
        else []
    )
    return {
        "schema": "axio.m0.2.input/1",
        "subject": {
            "id": "S",
            "repository": "example/project",
            "pull_request": "7",
            "target": "main",
            "base": "B2",
            "head": "H2",
            "integration": "I2",
        },
        "context": {
            "evaluation_tick": 100,
            "window_start_tick": 80,
            "window_end_tick": 100,
            "trusted_producers": {
                "ci": ["runner"],
                "review": ["reviewer"],
            },
            "trusted_grant_issuers": ["maintainer"],
        },
        "policy": {
            "id": "cycle" if cyclic else "standard",
            "semantics": "baseline",
            "required": ["ci", "review"],
            "dependencies": dependencies,
            "exception_allowed": ["ci"],
        },
        "observations": [
            {
                "identity": "c2",
                "obligation": "ci",
                "producer": "runner",
                "repository": "example/project",
                "pull_request": "7",
                "target": "main",
                "base": "B2",
                "head": "H2",
                "integration": "I2",
                "attempt": 2,
                "tick": 90,
                "collection": "complete",
                "outcome": "success",
            },
            {
                "identity": "r2",
                "obligation": "review",
                "producer": "reviewer",
                "repository": "example/project",
                "pull_request": "7",
                "target": "main",
                "base": "B2",
                "head": "H2",
                "integration": "I2",
                "attempt": 1,
                "tick": 92,
                "collection": "complete",
                "outcome": "approved",
            },
        ],
        "grant": None,
    }


def verify_and_collect_digests(repo_root: Path) -> dict[str, str]:
    """Verify all five docs/m0 fixture digests against manifest.json and return them."""
    manifest = json.loads(
        (repo_root / "experiments/m0/manifest.json").read_text(encoding="utf-8")
    )
    expected_map = manifest["fixtures"]
    digests: dict[str, str] = {}
    for rel in REQUIRED_FIXTURES:
        actual = sha256_file(repo_root / rel)
        expected = expected_map[rel]
        if actual != expected:
            raise RuntimeError(
                f"fixture digest mismatch for {rel}: expected {expected}, got {actual}"
            )
        digests[rel] = actual
    return digests


def collect_lockfile_digests(repo_root: Path) -> dict[str, str]:
    """Compute SHA-256 digests of all workspace and M0 Cargo.lock files."""
    return {rel: sha256_file(repo_root / rel) for rel in REQUIRED_LOCKFILES}


def build_rust_crate_release(crate_dir: Path, bin_name: str, target_dir: Path) -> Path:
    """Build a Rust binary in --release --locked mode using an external target directory."""
    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = str(target_dir)
    proc = run_cmd(
        ["cargo", "build", "--release", "--locked"],
        cwd=crate_dir,
        env=env,
        timeout_seconds=600.0,
    )
    if proc.returncode != 0:
        stderr = proc.stderr.decode("utf-8", errors="replace")
        raise RuntimeError(
            f"cargo build --release --locked failed in {crate_dir.name}: {stderr}"
        )
    binary = target_dir / "release" / bin_name
    if not binary.is_file():
        raise RuntimeError(f"expected release binary not found: {binary.name}")
    return binary


def _write_candidate_wrapper(wrappers_dir: Path, cand_id: str, cmd: list[str]) -> Path:
    """Write a whitespace-free executable POSIX wrapper preserving exact argv boundaries."""
    wrapper = wrappers_dir / f"{cand_id}.sh"
    if any(ch.isspace() for ch in str(wrapper)):
        raise RuntimeError(
            "temporary wrapper directory path contains whitespace; set TMPDIR to a whitespace-free path"
        )
    quoted = " ".join(shlex.quote(arg) for arg in cmd)
    wrapper.write_text(f'#!/bin/sh\nexec {quoted} "$@"\n', encoding="utf-8")
    wrapper.chmod(stat.S_IRWXU)
    return wrapper


def run_harness_corpus_digests(
    repo_root: Path,
    harness_bin: Path,
    candidate_cmds: dict[str, list[str]],
) -> dict[str, str]:
    """Run axio-m0-harness grade on all 18 cases and return per-candidate combined SHA-256."""
    with tempfile.TemporaryDirectory(prefix="axio-m0-grade-") as tmp:
        out_dir = Path(tmp)
        wrappers_dir = out_dir / "wrappers"
        wrappers_dir.mkdir(parents=True, exist_ok=True)
        argv = [
            str(harness_bin),
            "grade",
            "--repo",
            str(repo_root),
            "--out",
            str(out_dir),
        ]
        for cand_id in CANDIDATE_IDS:
            wrapper = _write_candidate_wrapper(
                wrappers_dir, cand_id, candidate_cmds[cand_id]
            )
            argv.extend(["--candidate", f"{cand_id}={wrapper}"])
        proc = run_cmd(argv, cwd=repo_root, timeout_seconds=180.0)
        if proc.returncode != 0:
            stderr = proc.stderr.decode("utf-8", errors="replace")
            raise RuntimeError(f"harness grade failed ({proc.returncode}): {stderr}")
        semantic = json.loads((out_dir / "semantic.json").read_text(encoding="utf-8"))
        grades_by_cand = semantic["grades_by_candidate"]
        combined: dict[str, str] = {}
        for cand_id in CANDIDATE_IDS:
            rows = sorted(
                grades_by_cand[cand_id], key=lambda item: str(item["case_id"])
            )
            hasher = hashlib.sha256()
            for row in rows:
                digest = row["provenance"]["decision_digest"]
                hasher.update(f"{row['case_id']}:{digest}\n".encode())
            combined[cand_id] = hasher.hexdigest()
        return combined


def measure_cold_eval_micros(cmd: list[str], input_path: Path, runs: int = 5) -> float:
    """Measure median cold-start process evaluation latency in microseconds."""
    samples: list[float] = []
    for _ in range(runs):
        t0 = time.perf_counter_ns()
        proc = run_cmd([*cmd, "evaluate", str(input_path)], cwd=input_path.parent)
        elapsed_us = (time.perf_counter_ns() - t0) / 1000.0
        if proc.returncode != 0:
            stderr = proc.stderr.decode("utf-8", errors="replace")
            raise RuntimeError(f"cold eval failed for {cmd[0]}: {stderr}")
        samples.append(elapsed_us)
    return round(statistics.median(samples), 3)


def measure_bench_phases(
    cand_id: str, cmd: list[str], input_path: Path, iterations: int = 200
) -> dict[str, object]:
    """Run candidate bench subcommand and normalize all phases to per-iteration microseconds."""
    proc = run_cmd(
        [*cmd, "bench", str(input_path), str(iterations)],
        cwd=input_path.parent,
        timeout_seconds=120.0,
    )
    if proc.returncode != 0:
        stderr = proc.stderr.decode("utf-8", errors="replace")
        raise RuntimeError(f"bench failed for {cand_id}: {stderr}")
    raw = json.loads(proc.stdout.decode("utf-8"))
    # python-baseline already divides by iterations; Rust candidates return totals over iterations.
    divisor = 1.0 if cand_id == "python-baseline" else float(iterations)
    return {
        "bench_iterations": iterations,
        "warm_eval_micros": round(float(raw["eval_micros"]) / divisor, 3),
        "policy_load_micros": round(float(raw["policy_load_micros"]) / divisor, 3),
        "receipt_encode_micros": round(
            float(raw["receipt_encode_micros"]) / divisor, 3
        ),
        "verify_micros": round(float(raw["verify_micros"]) / divisor, 3),
    }


def measure_peak_rss_kib(cmd: list[str], input_path: Path) -> tuple[int, str]:
    """Measure peak resident set size in KiB via /usr/bin/time (-l on macOS, -v on Linux)."""
    system = platform.system()
    if system == "Darwin":
        time_cmd = ["/usr/bin/time", "-l", *cmd, "evaluate", str(input_path)]
        tool_label = "/usr/bin/time -l (macOS max RSS bytes / 1024)"
    else:
        time_cmd = ["/usr/bin/time", "-v", *cmd, "evaluate", str(input_path)]
        tool_label = "/usr/bin/time -v (GNU time max RSS kbytes)"
    proc = run_cmd(time_cmd, cwd=input_path.parent, timeout_seconds=60.0)
    if proc.returncode != 0:
        stderr = proc.stderr.decode("utf-8", errors="replace")
        raise RuntimeError(f"RSS probe failed for {cmd[0]}: {stderr}")
    stderr_text = proc.stderr.decode("utf-8", errors="replace")
    if system == "Darwin":
        match = re.search(r"(\d+)\s+maximum resident set size", stderr_text)
        if match is None:
            raise RuntimeError(f"could not parse macOS max RSS from: {stderr_text!r}")
        rss_bytes = int(match.group(1))
        return max(1, math.ceil(rss_bytes / 1024)), tool_label
    match = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)", stderr_text)
    if match is None:
        raise RuntimeError(f"could not parse Linux max RSS from: {stderr_text!r}")
    return max(1, int(match.group(1))), tool_label


def measure_refusal_probe(cmd: list[str], cyclic_input_path: Path) -> dict[str, object]:
    """Run cyclic-dependency refusal probe and verify structured non-zero refusal."""
    t0 = time.perf_counter_ns()
    proc = run_cmd(
        [*cmd, "evaluate", str(cyclic_input_path)],
        cwd=cyclic_input_path.parent,
        timeout_seconds=60.0,
    )
    elapsed_us = round((time.perf_counter_ns() - t0) / 1000.0, 3)
    payload = json.loads(proc.stdout.decode("utf-8"))
    reason = str(payload.get("reason", ""))
    refused = proc.returncode != 0 and reason == "policy.dependency_cycle"
    return {
        "workload": "cyclic-obligation-dependency-graph (ci <-> review)",
        "refused": refused,
        "exit_code": int(proc.returncode),
        "error_reason": reason,
        "duration_micros": elapsed_us,
    }


def count_candidate_lines(cand_dir: Path) -> dict[str, int]:
    """Count physical lines broken down into code, tests, docs, and total."""
    code = 0
    tests = 0
    docs = 0
    for path in sorted(cand_dir.rglob("*")):
        if not path.is_file():
            continue
        rel_parts = path.relative_to(cand_dir).parts
        if any(part in {"target", "__pycache__"} for part in rel_parts):
            continue
        if path.name in {"Cargo.lock", ".gitignore"}:
            continue
        line_count = len(path.read_text(encoding="utf-8").splitlines())
        if path.suffix == ".md":
            docs += line_count
        elif "tests" in rel_parts or path.name.startswith("test_"):
            tests += line_count
        elif path.suffix in {".py", ".rs", ".rego", ".toml", ".json"}:
            code += line_count
    return {"code": code, "tests": tests, "docs": docs, "total": code + tests + docs}


def count_rust_dependencies(cand_dir: Path) -> tuple[int, int]:
    """Return (direct_dependencies, transitive_dependencies) from Cargo.toml and Cargo.lock."""
    cargo_toml = tomllib.loads((cand_dir / "Cargo.toml").read_text(encoding="utf-8"))
    deps_table = cargo_toml.get("dependencies", {})
    # These container checks establish that len is available regardless of contents.
    direct = len(cast(Sized, deps_table)) if isinstance(deps_table, dict) else 0

    lock_doc = tomllib.loads((cand_dir / "Cargo.lock").read_text(encoding="utf-8"))
    packages = lock_doc.get("package", [])
    total_pkgs = len(cast(Sized, packages)) if isinstance(packages, list) else 0
    # Subtract 1 for the root candidate package itself.
    transitive = max(0, total_pkgs - 1)
    return direct, transitive


def run_maintenance_trial_python(repo_root: Path) -> dict[str, object]:
    """Measure adding a 'security' obligation + test in an isolated copy of python-baseline."""
    src_dir = repo_root / "experiments/m0/candidates/python-baseline"
    with tempfile.TemporaryDirectory(prefix="axio-maint-py-") as tmp:
        copy_dir = Path(tmp) / "python-baseline"
        shutil.copytree(src_dir, copy_dir)
        t0 = time.perf_counter()

        eval_path = copy_dir / "evaluator.py"
        eval_text = eval_path.read_text(encoding="utf-8")
        updated_eval = eval_text.replace(
            'POSITIVE_OUTCOMES = frozenset({"success", "approved"})',
            'POSITIVE_OUTCOMES = frozenset({"success", "approved", "passed"})',
        ).replace(
            'NEGATIVE_OUTCOMES = frozenset({"failure", "changes_requested"})',
            'NEGATIVE_OUTCOMES = frozenset({"failure", "changes_requested", "failed"})',
        )
        if updated_eval == eval_text:
            raise RuntimeError("python maintenance trial failed to patch evaluator.py")
        eval_path.write_text(updated_eval, encoding="utf-8")

        test_path = copy_dir / "test_evaluator.py"
        test_text = test_path.read_text(encoding="utf-8")
        extra_test = (
            "\n\nclass SecurityObligationTrialTests(unittest.TestCase):\n"
            "    def test_security_obligation_passed_establishes_eligibility(self) -> None:\n"
            '        ctx = make_context(trusted_producers={"ci": ["runner"], "review": ["reviewer"], "security": ["scanner"]})\n'
            '        pol = make_policy(required=["ci", "review", "security"])\n'
            '        sec = make_observation(identity="s1", obligation="security", producer="scanner", attempt=1, tick=95, outcome="passed")\n'
            "        doc = make_input(context=ctx, policy=pol, observations=[make_observation(), make_review_observation(), sec])\n"
            "        code, receipt = evaluator.evaluate_document(doc)\n"
            "        self.assertEqual(code, 0)\n"
            '        self.assertTrue(receipt["ordinary_eligibility"])\n'
        )
        test_path.write_text(
            test_text.replace(
                'if __name__ == "__main__":',
                f'{extra_test}\n\nif __name__ == "__main__":',
            ),
            encoding="utf-8",
        )

        proc = run_cmd(
            [sys.executable, "-m", "unittest", "discover", "-s", str(copy_dir), "-v"],
            cwd=copy_dir,
            timeout_seconds=120.0,
        )
        elapsed = round(time.perf_counter() - t0, 3)
        if proc.returncode != 0:
            stderr = proc.stderr.decode("utf-8", errors="replace")
            raise RuntimeError(f"python maintenance trial tests failed: {stderr}")
        return {
            "measurement_kind": "automated_patch_and_test_turnaround",
            "human_authoring_time": "unavailable",
            "task_description": "Add 'security' obligation (passed/failed outcomes) and contract test in isolated copy",
            "elapsed_seconds": max(0.001, elapsed),
            "changed_files": [
                "experiments/m0/candidates/python-baseline/evaluator.py",
                "experiments/m0/candidates/python-baseline/test_evaluator.py",
            ],
            "tests_passed": True,
            "isolated_copy_only": True,
        }


def _copy_rust_toolchain_pin(repo_root: Path, dest_dir: Path) -> None:
    """Copy root rust-toolchain.toml into isolated Rust trial copies when present."""
    toolchain = repo_root / "rust-toolchain.toml"
    if toolchain.is_file():
        shutil.copy2(toolchain, dest_dir / "rust-toolchain.toml")


def run_maintenance_trial_regorus(
    repo_root: Path, shared_target_dir: Path
) -> dict[str, object]:
    """Measure adding a 'security' obligation + test in an isolated copy of regorus-rego."""
    src_dir = repo_root / "experiments/m0/candidates/regorus-rego"
    with tempfile.TemporaryDirectory(prefix="axio-maint-regorus-") as tmp:
        copy_dir = Path(tmp) / "regorus-rego"
        shutil.copytree(src_dir, copy_dir, ignore=shutil.ignore_patterns("target"))
        _copy_rust_toolchain_pin(repo_root, copy_dir)
        t0 = time.perf_counter()

        rego_path = copy_dir / "policy/axio.rego"
        rego_text = rego_path.read_text(encoding="utf-8")
        anchor = 'outcome_polarity("review", "changes_requested") := "failed"'
        addition = (
            f"{anchor}\n"
            'outcome_polarity("security", "passed") := "met"\n'
            'outcome_polarity("security", "failed") := "failed"'
        )
        if anchor not in rego_text:
            raise RuntimeError("regorus maintenance trial anchor missing in axio.rego")
        rego_path.write_text(rego_text.replace(anchor, addition, 1), encoding="utf-8")

        test_path = copy_dir / "tests/contract.rs"
        extra_test = """
#[test]
fn maintenance_trial_security_obligation_passed_is_met() {
    let mut input = make_input(standard_policy(), vec![pass_ci(), ready_review()], None);
    input.policy.required.push("security".to_owned());
    input.context.trusted_producers.insert("security".to_owned(), vec!["scanner".to_owned()]);
    let mut sec = pass_ci();
    sec.identity = "s1".to_owned();
    sec.obligation = "security".to_owned();
    sec.producer = "scanner".to_owned();
    sec.outcome = "passed".to_owned();
    input.observations.push(sec);
    let EvaluationOutput::Receipt(receipt) = evaluate_input(&input).unwrap() else {
        panic!("expected receipt");
    };
    assert!(receipt.ordinary_eligibility);
    assert!(receipt.obligations.iter().any(|ob| ob.id == "security" && ob.state == "met"));
}
"""
        test_path.write_text(
            test_path.read_text(encoding="utf-8") + extra_test, encoding="utf-8"
        )

        env = dict(os.environ)
        env["CARGO_TARGET_DIR"] = str(shared_target_dir)
        proc = run_cmd(
            ["cargo", "test", "--locked"], cwd=copy_dir, env=env, timeout_seconds=300.0
        )
        elapsed = round(time.perf_counter() - t0, 3)
        if proc.returncode != 0:
            stderr = proc.stderr.decode("utf-8", errors="replace")
            raise RuntimeError(f"regorus maintenance trial tests failed: {stderr}")
        return {
            "measurement_kind": "automated_patch_and_test_turnaround",
            "human_authoring_time": "unavailable",
            "task_description": "Add 'security' obligation (passed/failed outcomes) in Rego policy and contract test in isolated copy",
            "elapsed_seconds": max(0.001, elapsed),
            "changed_files": [
                "experiments/m0/candidates/regorus-rego/policy/axio.rego",
                "experiments/m0/candidates/regorus-rego/tests/contract.rs",
            ],
            "tests_passed": True,
            "isolated_copy_only": True,
        }


def run_maintenance_trial_rust(
    repo_root: Path, shared_target_dir: Path
) -> dict[str, object]:
    """Measure adding a 'security' obligation + test in an isolated copy of rust-dedicated."""
    src_dir = repo_root / "experiments/m0/candidates/rust-dedicated"
    with tempfile.TemporaryDirectory(prefix="axio-maint-rust-") as tmp:
        copy_dir = Path(tmp) / "rust-dedicated"
        shutil.copytree(src_dir, copy_dir, ignore=shutil.ignore_patterns("target"))
        _copy_rust_toolchain_pin(repo_root, copy_dir)
        t0 = time.perf_counter()

        lib_path = copy_dir / "src/lib.rs"
        lib_text = lib_path.read_text(encoding="utf-8")
        patched_lib = (
            lib_text.replace(
                "    /// Independent code review.\n    Review,\n}",
                "    /// Independent code review.\n    Review,\n    /// Security scan check.\n    Security,\n}",
                1,
            )
            .replace(
                '            "review" => Some(Self::Review),\n            _ => None,',
                '            "review" => Some(Self::Review),\n            "security" => Some(Self::Security),\n            _ => None,',
                1,
            )
            .replace(
                '            Self::Review => "review",\n        }',
                '            Self::Review => "review",\n            Self::Security => "security",\n        }',
                1,
            )
            .replace(
                "    /// Review requesting changes.\n    ChangesRequested,\n}",
                "    /// Review requesting changes.\n    ChangesRequested,\n    /// Security scan passed.\n    Passed,\n    /// Security scan failed.\n    Failed,\n}",
                1,
            )
            .replace(
                '            "changes_requested" => Some(Self::ChangesRequested),\n            _ => None,',
                '            "changes_requested" => Some(Self::ChangesRequested),\n            "passed" => Some(Self::Passed),\n            "failed" => Some(Self::Failed),\n            _ => None,',
                1,
            )
        )
        if patched_lib == lib_text:
            raise RuntimeError(
                "rust-dedicated maintenance trial failed to patch src/lib.rs"
            )
        lib_path.write_text(patched_lib, encoding="utf-8")

        eval_path = copy_dir / "src/eval.rs"
        eval_text = eval_path.read_text(encoding="utf-8")
        patched_eval = eval_text.replace(
            "        (ObligationKind::Ci, ObservationOutcome::Success)\n"
            "        | (ObligationKind::Review, ObservationOutcome::Approved) => Some(OutcomePolarity::Positive),\n"
            "        (ObligationKind::Ci, ObservationOutcome::Failure)\n"
            "        | (ObligationKind::Review, ObservationOutcome::ChangesRequested) => {",
            "        (ObligationKind::Ci, ObservationOutcome::Success)\n"
            "        | (ObligationKind::Review, ObservationOutcome::Approved)\n"
            "        | (ObligationKind::Security, ObservationOutcome::Passed) => Some(OutcomePolarity::Positive),\n"
            "        (ObligationKind::Ci, ObservationOutcome::Failure)\n"
            "        | (ObligationKind::Review, ObservationOutcome::ChangesRequested)\n"
            "        | (ObligationKind::Security, ObservationOutcome::Failed) => {",
            1,
        )
        if patched_eval == eval_text:
            raise RuntimeError(
                "rust-dedicated maintenance trial failed to patch src/eval.rs"
            )
        eval_path.write_text(patched_eval, encoding="utf-8")

        test_path = copy_dir / "tests/evaluator.rs"
        extra_test = """
#[test]
fn maintenance_trial_security_obligation_passed_is_met() {
    let mut policy = standard_policy();
    policy.required.push("security".to_owned());
    let mut input = build_input(policy, vec![obs_pass(), obs_ready()], None);
    input.context.trusted_producers.insert("security".to_owned(), vec!["scanner".to_owned()]);
    let mut sec = obs_pass();
    sec.identity = "s1".to_owned();
    sec.obligation = "security".to_owned();
    sec.producer = "scanner".to_owned();
    sec.outcome = "passed".to_owned();
    input.observations.push(sec);
    let EvaluationOutcome::Receipt(receipt) = evaluate(&input) else {
        panic!("expected receipt");
    };
    assert!(receipt.ordinary_eligibility);
    assert!(receipt.obligations.iter().any(|ob| ob.id == "security" && ob.state == ObligationState::Met));
}
"""
        test_path.write_text(
            test_path.read_text(encoding="utf-8") + extra_test, encoding="utf-8"
        )

        env = dict(os.environ)
        env["CARGO_TARGET_DIR"] = str(shared_target_dir)
        proc = run_cmd(
            ["cargo", "test", "--locked"], cwd=copy_dir, env=env, timeout_seconds=300.0
        )
        elapsed = round(time.perf_counter() - t0, 3)
        if proc.returncode != 0:
            stderr = proc.stderr.decode("utf-8", errors="replace")
            raise RuntimeError(
                f"rust-dedicated maintenance trial tests failed: {stderr}"
            )
        return {
            "measurement_kind": "automated_patch_and_test_turnaround",
            "human_authoring_time": "unavailable",
            "task_description": "Add 'security' obligation enum variant (passed/failed outcomes) and contract test in isolated copy",
            "elapsed_seconds": max(0.001, elapsed),
            "changed_files": [
                "experiments/m0/candidates/rust-dedicated/src/lib.rs",
                "experiments/m0/candidates/rust-dedicated/src/eval.rs",
                "experiments/m0/candidates/rust-dedicated/tests/evaluator.rs",
            ],
            "tests_passed": True,
            "isolated_copy_only": True,
        }


def run_container_mode(repo_root: Path) -> int:
    """Execute offline inside Linux Docker (--network=none) and emit JSON to stdout."""
    fixture_digests = verify_and_collect_digests(repo_root)
    candidate_cmds: dict[str, list[str]] = {
        "python-baseline": [
            sys.executable,
            str(repo_root / "experiments/m0/candidates/python-baseline/evaluator.py"),
        ],
        "regorus-rego": ["/usr/local/bin/axio-m0-regorus"],
        "rust-dedicated": ["/usr/local/bin/axio-m0-rust-dedicated"],
    }
    harness_bin = Path("/usr/local/bin/axio-m0-harness")
    corpus_digests = run_harness_corpus_digests(repo_root, harness_bin, candidate_cmds)

    rss_by_cand: dict[str, int] = {}
    refusal_by_cand: dict[str, dict[str, object]] = {}
    with tempfile.TemporaryDirectory(prefix="axio-m0-linux-") as tmp:
        tmp_path = Path(tmp)
        std_input = tmp_path / "standard.json"
        cyc_input = tmp_path / "cyclic.json"
        std_input.write_text(
            json.dumps(make_standard_input(cyclic=False)), encoding="utf-8"
        )
        cyc_input.write_text(
            json.dumps(make_standard_input(cyclic=True)), encoding="utf-8"
        )
        for cand_id in CANDIDATE_IDS:
            rss_kib, _tool = measure_peak_rss_kib(candidate_cmds[cand_id], std_input)
            rss_by_cand[cand_id] = rss_kib
            refusal_by_cand[cand_id] = measure_refusal_probe(
                candidate_cmds[cand_id], cyc_input
            )

    payload = {
        "guest_os": f"{platform.system()} {platform.release()}",
        "guest_arch": platform.machine(),
        "rustc_version": command_version(["rustc", "--version"], repo_root),
        "cargo_version": command_version(["cargo", "--version"], repo_root),
        "python_version": command_version([sys.executable, "--version"], repo_root),
        "fixture_digests": fixture_digests,
        "corpus_digests": corpus_digests,
        "peak_rss_kib": rss_by_cand,
        "refusal_probes": refusal_by_cand,
    }
    sys.stdout.write(json.dumps(payload, indent=2, sort_keys=True) + "\n")
    return 0


def run_linux_docker_verification(
    repo_root: Path,
    docker_tag: str,
    host_corpus_digests: dict[str, str],
) -> dict[str, object]:
    """Build pinned Linux Docker image and execute offline evaluation with --network=none."""
    try:
        build_proc = run_cmd(
            [
                "docker",
                "build",
                "-f",
                "experiments/m0/Dockerfile",
                "-t",
                docker_tag,
                ".",
            ],
            cwd=repo_root,
            timeout_seconds=900.0,
        )
    except (OSError, subprocess.TimeoutExpired) as err:
        return {
            "status": "unavailable",
            "network_during_eval": "none",
            "cross_architecture_caveat": CROSS_ARCH_CAVEAT,
            "unavailable_reason": sanitize_diagnostic(
                f"docker build invocation failed: {err}"
            ),
        }
    if build_proc.returncode != 0:
        err = build_proc.stderr.decode("utf-8", errors="replace").strip()
        return {
            "status": "unavailable",
            "network_during_eval": "none",
            "cross_architecture_caveat": CROSS_ARCH_CAVEAT,
            "unavailable_reason": sanitize_diagnostic(
                f"docker build failed ({build_proc.returncode}): {err[-400:]}"
            ),
        }

    try:
        run_proc = run_cmd(
            ["docker", "run", "--rm", "--network=none", docker_tag],
            cwd=repo_root,
            timeout_seconds=300.0,
        )
    except (OSError, subprocess.TimeoutExpired) as err:
        return {
            "status": "unavailable",
            "network_during_eval": "none",
            "cross_architecture_caveat": CROSS_ARCH_CAVEAT,
            "unavailable_reason": sanitize_diagnostic(
                f"docker run --network=none invocation failed: {err}"
            ),
        }
    if run_proc.returncode != 0:
        err = run_proc.stderr.decode("utf-8", errors="replace").strip()
        return {
            "status": "unavailable",
            "network_during_eval": "none",
            "cross_architecture_caveat": CROSS_ARCH_CAVEAT,
            "unavailable_reason": sanitize_diagnostic(
                f"docker run --network=none failed ({run_proc.returncode}): {err[-400:]}"
            ),
        }

    guest = json.loads(run_proc.stdout.decode("utf-8"))
    guest_digests: dict[str, str] = guest["corpus_digests"]
    candidate_digests: dict[str, dict[str, object]] = {}
    all_match = True
    for cand_id in CANDIDATE_IDS:
        host_sha = host_corpus_digests[cand_id]
        linux_sha = guest_digests[cand_id]
        matched = host_sha == linux_sha
        all_match = all_match and matched
        candidate_digests[cand_id] = {
            "host_sha256": host_sha,
            "linux_sha256": linux_sha,
            "match": matched,
            "linux_peak_rss_kib": guest["peak_rss_kib"][cand_id],
        }

    return {
        "status": "passed" if all_match else "failed",
        "guest_os": guest["guest_os"],
        "guest_arch": guest["guest_arch"],
        "image_ref": f"{BASE_IMAGE_REF}@{BASE_IMAGE_DIGEST}",
        "image_digest": BASE_IMAGE_DIGEST,
        "rustc_version": guest["rustc_version"],
        "cargo_version": guest["cargo_version"],
        "python_version": guest["python_version"],
        "network_during_eval": "none",
        "cross_architecture_caveat": CROSS_ARCH_CAVEAT,
        "cross_env_digest_parity": all_match,
        "candidate_digests": candidate_digests,
    }


def assert_no_machine_paths(serialized: str) -> None:
    """Fail loudly if any machine-local absolute path appears in serialized output."""
    for marker in FORBIDDEN_PATH_MARKERS:
        if marker in serialized:
            raise RuntimeError(
                f"refusing to write operational results containing machine-local path {marker!r}"
            )


def run_host_mode(
    repo_root: Path, output_path: Path, docker_tag: str, skip_docker: bool
) -> int:
    """Collect host measurements, run Linux Docker verification, and write operational.json."""
    fixture_digests = verify_and_collect_digests(repo_root)
    lockfile_digests = collect_lockfile_digests(repo_root)

    with tempfile.TemporaryDirectory(prefix="axio-m0-target-") as target_root:
        target_base = Path(target_root)
        harness_bin = build_rust_crate_release(
            repo_root / "experiments/m0/harness",
            "axio-m0-harness",
            target_base / "harness",
        )
        regorus_bin = build_rust_crate_release(
            repo_root / "experiments/m0/candidates/regorus-rego",
            "axio-m0-regorus",
            target_base / "regorus",
        )
        rust_bin = build_rust_crate_release(
            repo_root / "experiments/m0/candidates/rust-dedicated",
            "axio-m0-rust-dedicated",
            target_base / "rust-dedicated",
        )

        py_dir = repo_root / "experiments/m0/candidates/python-baseline"
        candidate_cmds: dict[str, list[str]] = {
            "python-baseline": [sys.executable, str(py_dir / "evaluator.py")],
            "regorus-rego": [str(regorus_bin)],
            "rust-dedicated": [str(rust_bin)],
        }

        host_corpus_digests = run_harness_corpus_digests(
            repo_root, harness_bin, candidate_cmds
        )

        std_input_path = target_base / "standard.json"
        cyc_input_path = target_base / "cyclic.json"
        std_input_path.write_text(
            json.dumps(make_standard_input(cyclic=False)), encoding="utf-8"
        )
        cyc_input_path.write_text(
            json.dumps(make_standard_input(cyclic=True)), encoding="utf-8"
        )

        installed_bytes_map = {
            "python-baseline": (py_dir / "evaluator.py").stat().st_size
            + (py_dir / "jcs.py").stat().st_size,
            "regorus-rego": regorus_bin.stat().st_size,
            "rust-dedicated": rust_bin.stat().st_size,
        }

        notes_map = {
            "python-baseline": (
                "Zero third-party packages; stdlib Python 3 evaluator plus self-contained "
                "RFC 8785 JCS serializer (jcs.py). Requires host Python 3 interpreter."
            ),
            "regorus-rego": (
                "Rust CLI wrapper around regorus =0.15.0 (std, graph features) plus embedded "
                "policy/axio.rego and custom RFC 8785 JCS canonicalizer (src/jcs.rs)."
            ),
            "rust-dedicated": (
                "Standalone Rust binary with pure typed evaluator (src/eval.rs), closed "
                "obligation enums, and custom RFC 8785 JCS canonicalizer (src/jcs.rs); "
                "no external policy engine."
            ),
        }

        unexercised_map = {
            "python-baseline": [
                "No OS rlimit CPU or memory ceiling enforced inside evaluator process; input size capped at 16 MiB (MAX_INPUT_BYTES)."
            ],
            "regorus-rego": [
                "No explicit input byte-length cap or Regorus instruction/memory quota configured in CLI wrapper."
            ],
            "rust-dedicated": [
                "No explicit input byte-length cap or OS memory rlimit configured in CLI wrapper."
            ],
        }

        maintenance_map = {
            "python-baseline": run_maintenance_trial_python(repo_root),
            "regorus-rego": run_maintenance_trial_regorus(
                repo_root, target_base / "regorus"
            ),
            "rust-dedicated": run_maintenance_trial_rust(
                repo_root, target_base / "rust-dedicated"
            ),
        }

        candidates_out: dict[str, dict[str, object]] = {}
        for cand_id in CANDIDATE_IDS:
            cand_dir = repo_root / "experiments/m0/candidates" / cand_id
            cmd = candidate_cmds[cand_id]
            phases = measure_bench_phases(cand_id, cmd, std_input_path, iterations=200)
            phases["cold_eval_micros"] = measure_cold_eval_micros(cmd, std_input_path)
            rss_kib, rss_tool = measure_peak_rss_kib(cmd, std_input_path)
            refusal = measure_refusal_probe(cmd, cyc_input_path)
            direct_deps, trans_deps = (
                (0, 0)
                if cand_id == "python-baseline"
                else count_rust_dependencies(cand_dir)
            )
            candidates_out[cand_id] = {
                "phases": phases,
                "boundedness": {
                    "peak_rss_kib": rss_kib,
                    "rss_measurement_tool": rss_tool,
                    "refusal_probe": refusal,
                    "unexercised_limits": unexercised_map[cand_id],
                },
                "footprint": {
                    "source_lines": count_candidate_lines(cand_dir),
                    "installed_bytes": installed_bytes_map[cand_id],
                    "direct_dependencies": direct_deps,
                    "transitive_dependencies": trans_deps,
                    "wrapper_and_canonicalizer_notes": notes_map[cand_id],
                },
                "maintenance_trial": maintenance_map[cand_id],
            }

    if skip_docker:
        docker_result: dict[str, object] = {
            "status": "unavailable",
            "network_during_eval": "none",
            "cross_architecture_caveat": CROSS_ARCH_CAVEAT,
            "unavailable_reason": "Docker verification explicitly skipped via --skip-docker",
        }
    else:
        docker_result = run_linux_docker_verification(
            repo_root, docker_tag, host_corpus_digests
        )

    result_doc: dict[str, object] = {
        "schema": RESULTS_SCHEMA,
        "fixture_digests": fixture_digests,
        "environments": {
            "host": {
                "os": f"{platform.system()} {platform.release()}",
                "arch": platform.machine(),
                "rustc_version": command_version(["rustc", "--version"], repo_root),
                "cargo_version": command_version(["cargo", "--version"], repo_root),
                "python_version": command_version(
                    [sys.executable, "--version"], repo_root
                ),
                "lockfile_digests": lockfile_digests,
                "network_during_eval": "offline",
            },
            "linux_docker": docker_result,
        },
        "candidates": candidates_out,
    }

    serialized = json.dumps(result_doc, indent=2, sort_keys=True) + "\n"
    assert_no_machine_paths(serialized)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(serialized, encoding="utf-8")
    return 0


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Parse CLI arguments for the M0.2 operational measurement runner."""
    parser = argparse.ArgumentParser(
        description="Measure M0.2 operational, resource, footprint, maintenance, and Docker metrics."
    )
    parser.add_argument(
        "--repo",
        type=Path,
        default=Path("."),
        help="Repository root path (default: current directory).",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=Path("experiments/m0/results/operational.json"),
        help="Output JSON path (host mode only).",
    )
    parser.add_argument(
        "--docker-tag",
        default="axio-m0-operational:local",
        help="Docker image tag for Linux portability verification.",
    )
    parser.add_argument(
        "--skip-docker",
        action="store_true",
        help="Skip Docker verification and mark linux_docker as unavailable.",
    )
    parser.add_argument(
        "--container-mode",
        action="store_true",
        help="Run offline container evaluation and print Linux JSON summary to stdout.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    """CLI entrypoint."""
    args = parse_args(argv)
    repo_root = args.repo.resolve()
    if args.container_mode:
        return run_container_mode(repo_root)
    return run_host_mode(repo_root, args.output, args.docker_tag, args.skip_docker)


if __name__ == "__main__":
    raise SystemExit(main())
