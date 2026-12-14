"""Integrity checks for comparison materials, independent of any candidate evaluator."""

from __future__ import annotations

import csv
from dataclasses import dataclass, fields
from pathlib import Path

COVERAGE = frozenset(
    [
        "success",
        "ci-failure",
        "missing-ci",
        "minimal",
        "missing-review",
        "wrong-head",
        "wrong-integration",
        "incomplete",
        "contradiction",
        "untrusted",
        "stale",
        "superseded",
        "change-request",
        "exception",
        "refusal",
        "unsupported",
        "duplicate",
        "malformed",
    ]
)
ERRORS = {
    "unsupported": "unsupported-semantics",
    "malformed": "invalid-policy",
    "duplicate": "duplicate-identity",
}


def _rows(path: Path, columns: str) -> dict[str, list[str]]:
    """Preserve conflicting evidence identities inside a case but require distinct row keys."""
    result: dict[str, list[str]] = {}
    with path.open(encoding="utf-8", newline="") as source:
        rows = csv.reader(source, strict=True)
        header = columns.split()
        if next(rows, []) != header:
            raise ValueError(f"{path.name} expected columns {header}")
        for number, row in enumerate(rows, 2):
            if len(row) != len(header) or not all(field.strip() for field in row):
                raise ValueError(f"{path.name} incomplete row {number}")
            key, *values = row
            if key in result:
                raise ValueError(f"{path.name} duplicate row {key}")
            result[key] = values
    return result


@dataclass(frozen=True)
class Case:
    policy: str
    evidence: str
    grant: str
    ci: str
    review: str
    ordinary: str
    effective: str
    error: str
    rationale: str

    @classmethod
    def load(cls, path: Path) -> dict[str, Case]:
        header = "case " + " ".join(field.name for field in fields(cls))
        return {name: cls(*values) for name, values in _rows(path, header).items()}


def _expectation(name: str, case: Case) -> None:
    """A fixture declares either a complete receipt expectation or a specific error."""
    outcomes = (case.ci, case.review, case.ordinary, case.effective)
    if case.error != ERRORS.get(name, "-"):
        raise ValueError(f"{name} ambiguous error classification")
    if name in ERRORS:
        if outcomes != ("-", "-", "-", "-"):
            raise ValueError(f"{name} ambiguous receipt alongside an error")
        return
    states = {"met", "failed", "unknown"}
    if case.ci not in states or case.review not in states | {"na"}:
        raise ValueError(f"{name} invalid obligation outcomes")
    if (case.review == "na") != (case.policy == "ci-only"):
        raise ValueError(f"{name} invalid applicability")
    if name in {"exception", "refusal"} and outcomes[:3] != ("failed", "met", "no"):
        raise ValueError(f"{name} lost the original failure")
    if case.ordinary not in {"yes", "no"} or case.effective not in {"yes", "no"}:
        raise ValueError(f"{name} incomplete eligibility")
    all_met = case.ci == "met" and case.review in {"met", "na"}
    if all_met != (case.ordinary == "yes"):
        raise ValueError(f"{name} inconsistent ordinary eligibility")
    expected_grant = {"exception": "grant", "refusal": "refused"}.get(name, "-")
    if case.grant != expected_grant:
        raise ValueError(f"{name} unexpected grant {case.grant}")
    if (case.ordinary != case.effective) != (name == "exception"):
        raise ValueError(f"{name} inconsistent exception effect")


def check(root: Path, cases: dict[str, Case]) -> None:
    if cases.keys() != COVERAGE:
        raise ValueError(f"coverage mismatch {sorted(cases.keys() ^ COVERAGE)}")
    policies = _rows(
        root / "policies.csv", "policy semantics required dependencies exception"
    )
    evidence = _rows(
        root / "evidence.csv",
        "row identity obligation producer head integration attempt tick collection outcome",
    )
    grants = _rows(
        root / "grants.csv",
        "grant issuer policy subject obligation first_tick last_tick reason remediation",
    )
    for name, case in cases.items():
        if case.policy not in policies:
            raise ValueError(f"{name} unknown policy {case.policy}")
        if not case.evidence.split() or set(case.evidence.split()).difference(evidence):
            raise ValueError(f"{name} unknown evidence {case.evidence}")
        if case.grant != "-" and case.grant not in grants:
            raise ValueError(f"{name} unknown grant {case.grant}")
        _expectation(name, case)
    for key, (_, policy, subject, *_) in grants.items():
        if policy not in policies or subject != "S":
            raise ValueError(f"{key} unknown grant policy or subject")
    before, after = cases["minimal"], cases["missing-review"]
    if (
        before.evidence != after.evidence
        or before.grant != after.grant
        or before.policy == after.policy
        or (before.effective, after.effective) != ("yes", "no")
    ):
        raise ValueError("counterfactual needs shared evidence and a changed decision")
