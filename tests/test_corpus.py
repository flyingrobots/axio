"""Check the shared M0 experiment inputs and calibrate each refusal with a mutation."""

from dataclasses import replace
from pathlib import Path
from unittest import TestCase

from corpus import Case, check

ROOT = Path(__file__).resolve().parents[1] / "docs" / "m0"


class Integrity(TestCase):
    def setUp(self) -> None:
        self.cases = Case.load(ROOT / "cases.csv")

    def test_complete_comparison_set(self) -> None:
        self.assertTrue(self.cases, "missing M0 cases")
        check(ROOT, self.cases)

    def test_removing_any_required_case_breaks_coverage(self) -> None:
        self.assertTrue(self.cases, "no cases to remove")
        for name in self.cases:
            with self.subTest(name=name):
                partial = self.cases.copy()
                del partial[name]
                with self.assertRaisesRegex(ValueError, "coverage"):
                    check(ROOT, partial)

    def test_missing_reference(self) -> None:
        self.assertIn("success", self.cases)
        for field in ("policy", "evidence", "grant"):
            with self.subTest(field=field):
                copy = self.cases.copy()
                copy["success"] = replace(copy["success"], **{field: "absent"})
                with self.assertRaisesRegex(ValueError, field):
                    check(ROOT, copy)

    def test_errors_cannot_also_return_receipts(self) -> None:
        self.assertIn("success", self.cases)
        copy = self.cases.copy()
        copy["success"] = replace(copy["success"], error="invalid-policy")
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            check(ROOT, copy)

    def test_policy_comparison_requires_identical_evidence(self) -> None:
        self.assertIn("missing-review", self.cases)
        copy = self.cases.copy()
        copy["missing-review"] = replace(copy["missing-review"], evidence="pass ready")
        with self.assertRaisesRegex(ValueError, "counterfactual"):
            check(ROOT, copy)

    def test_exception_cannot_erase_original_failure(self) -> None:
        self.assertIn("exception", self.cases)
        copy = self.cases.copy()
        copy["exception"] = replace(copy["exception"], ci="met", ordinary="yes")
        with self.assertRaisesRegex(ValueError, "original"):
            check(ROOT, copy)
