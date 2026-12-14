"""Integrity checks for comparison materials, independent of any candidate evaluator."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path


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
        return {}


def check(root: Path, cases: dict[str, Case]) -> None:
    raise NotImplementedError
