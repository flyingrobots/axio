"""Candidate 1: straightforward Python 3 standard-library evaluator for Axio M0.2."""

from __future__ import annotations

import sys


def evaluate_document(document: object) -> tuple[int, dict[str, object]]:
    """Evaluate a decoded axio.m0.2.input/1 document and return (exit_code, result_object)."""
    raise NotImplementedError("Candidate 1 evaluator is not implemented yet")


def diff_policies(from_document: object, to_document: object) -> dict[str, object]:
    """Compare two input documents under counterfactual policies."""
    raise NotImplementedError("Candidate 1 policy diff is not implemented yet")


def main(argv: list[str] | None = None) -> int:
    """CLI entrypoint for evaluate, verify, diff-policy, and bench subcommands."""
    _ = argv
    sys.stderr.write("not implemented\n")
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
