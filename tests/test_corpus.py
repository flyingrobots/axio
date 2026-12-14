"""Check the shared M0 experiment inputs and calibrate each refusal with a mutation."""

import csv
import json
from dataclasses import replace
from hashlib import sha256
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

    def test_failed_ci_cannot_declare_ordinary_eligibility(self) -> None:
        copy = self.cases.copy()
        copy["ci-failure"] = replace(
            copy["ci-failure"], ordinary="yes", effective="yes"
        )
        with self.assertRaisesRegex(ValueError, "inconsistent ordinary"):
            check(ROOT, copy)

    def test_grant_must_remain_bound_to_the_exception_case(self) -> None:
        copy = self.cases.copy()
        copy["exception"] = replace(copy["exception"], grant="-")
        with self.assertRaisesRegex(ValueError, "grant"):
            check(ROOT, copy)

    def test_duplicate_identity_stays_a_receipt_free_error(self) -> None:
        copy = self.cases.copy()
        copy["duplicate"] = replace(copy["duplicate"], effective="no")
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            check(ROOT, copy)

    def test_revision_of_frozen_inputs_requires_an_explicit_update(self) -> None:
        for filename, expected in {
            "cases.csv": "81bf20d20a4b3186d57144720ebea90258e70f80f2f5d94d2cbef0632764290c",
            "evidence.csv": "a47e7210286d21df826fd7704bb1044292642bca41e58ab6d0e7da6a291a29ac",
            "grants.csv": "a679d96075a1879423423ee76afec1039c9523a3101dccf3b907a058a998434f",
            "policies.csv": "9dea5896ac5934224a716f71175e051238164dca6a0308f0792223a902445930",
        }.items():
            with self.subTest(filename=filename):
                self.assertEqual(
                    sha256((ROOT / filename).read_bytes()).hexdigest(), expected
                )

    def test_prior_head_request_can_block_authorized_delivery(self) -> None:
        provider = json.loads((ROOT / "provider.json").read_text(encoding="utf-8"))
        self.assertNotIn(provider["scenario"], self.cases)
        self.assertEqual(provider["eligibility_case"], "success")
        self.assertEqual(self.cases["success"].effective, "yes")
        self.assertEqual(provider["authorization"], {"head": "H2", "granted": True})
        self.assertEqual(provider["change_request"], {"head": "H1", "open": True})
        self.assertEqual(
            provider["execution"],
            {"head": "H2", "outcome": "refused", "reason": "prior-head-change-request"},
        )
        self.assertFalse(provider["merged"])

    def test_subject_mismatches_isolate_one_field_each(self) -> None:
        with (ROOT / "evidence.csv").open(encoding="utf-8", newline="") as source:
            evidence = {row["row"]: row for row in csv.DictReader(source)}
        baseline = self.cases["success"].evidence.split()
        for name, field in (
            ("wrong-head", "head"),
            ("wrong-integration", "integration"),
        ):
            with self.subTest(case=name):
                keys = self.cases[name].evidence.split()
                self.assertEqual(len(keys), len(baseline))
                differences = [
                    column
                    for ref, key in zip(baseline, keys)
                    for column, value in evidence[ref].items()
                    if column not in {"row", "identity"}
                    and evidence[key][column] != value
                ]
                self.assertEqual(differences, [field])
