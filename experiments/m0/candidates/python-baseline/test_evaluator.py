"""Unit and contract tests for Candidate 1 (Python 3 standard-library baseline and RFC 8785 JCS)."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from typing import cast

import evaluator
import jcs

CANDIDATE_DIR = Path(__file__).resolve().parent
EVALUATOR_SCRIPT = CANDIDATE_DIR / "evaluator.py"


def make_subject(**overrides: object) -> dict[str, object]:
    """Build a boring default subject matching the M0.2 schema."""
    subject: dict[str, object] = {
        "id": "S",
        "repository": "example/project",
        "pull_request": "7",
        "target": "main",
        "base": "B2",
        "head": "H2",
        "integration": "I2",
    }
    subject.update(overrides)
    return subject


def make_context(**overrides: object) -> dict[str, object]:
    """Build a boring default evaluation context matching the M0.2 schema."""
    context: dict[str, object] = {
        "evaluation_tick": 100,
        "window_start_tick": 80,
        "window_end_tick": 100,
        "trusted_producers": {
            "ci": ["runner"],
            "review": ["reviewer"],
        },
        "trusted_grant_issuers": ["maintainer"],
    }
    context.update(overrides)
    return context


def make_policy(**overrides: object) -> dict[str, object]:
    """Build a boring default policy matching the M0.2 schema."""
    policy: dict[str, object] = {
        "id": "standard",
        "semantics": "baseline",
        "required": ["ci", "review"],
        "dependencies": [],
        "exception_allowed": ["ci"],
    }
    policy.update(overrides)
    return policy


def make_observation(**overrides: object) -> dict[str, object]:
    """Build a boring default observation matching the M0.2 schema."""
    observation: dict[str, object] = {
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
    }
    observation.update(overrides)
    return observation


def make_review_observation(**overrides: object) -> dict[str, object]:
    """Build a boring default review observation."""
    defaults: dict[str, object] = {
        "identity": "r2",
        "obligation": "review",
        "producer": "reviewer",
        "attempt": 1,
        "tick": 92,
        "outcome": "approved",
    }
    defaults.update(overrides)
    return make_observation(**defaults)


def make_grant(**overrides: object) -> dict[str, object]:
    """Build a boring default exception grant."""
    grant: dict[str, object] = {
        "issuer": "maintainer",
        "policy": "standard",
        "subject": "S",
        "obligation": "ci",
        "first_tick": 95,
        "last_tick": 105,
        "reason": "runner outage",
        "remediation": "rerun before release",
    }
    grant.update(overrides)
    return grant


def make_input(
    *,
    subject: dict[str, object] | None = None,
    context: dict[str, object] | None = None,
    policy: dict[str, object] | None = None,
    observations: list[dict[str, object]] | None = None,
    grant: dict[str, object] | None = None,
) -> dict[str, object]:
    """Assemble an oracle-free axio.m0.2.input/1 document."""
    return {
        "schema": "axio.m0.2.input/1",
        "subject": subject if subject is not None else make_subject(),
        "context": context if context is not None else make_context(),
        "policy": policy if policy is not None else make_policy(),
        "observations": observations
        if observations is not None
        else [make_observation(), make_review_observation()],
        "grant": grant,
    }


def run_cli(*args: str) -> subprocess.CompletedProcess[bytes]:
    """Invoke evaluator.py as a subprocess with deterministic environment."""
    return subprocess.run(
        [sys.executable, str(EVALUATOR_SCRIPT), *args],
        capture_output=True,
        check=False,
    )


class TestJcsCanonicalization(unittest.TestCase):
    """Oracle: RFC 8785 (JCS) sections 3.2.2.2, 3.2.2.3, 3.2.3, and Appendix B."""

    def test_utf16_key_sorting_places_surrogate_pair_before_e000(self) -> None:
        # RFC 8785 section 3.2.3: U+1F600 encodes as UTF-16BE D83D DE00 < E000.
        data = {
            "\ue000": "private-use",
            "\U0001f600": "emoji",
            "b": 2,
            "a": 1,
        }
        self.assertEqual(
            jcs.canonicalize(data),
            '{"a":1,"b":2,"\U0001f600":"emoji","\ue000":"private-use"}',
        )

    def test_number_formatting_matches_rfc8785_appendix_b_vectors(self) -> None:
        # Oracle: RFC 8785 Appendix B IEEE-754 serialization examples.
        vectors: list[tuple[int | float, str]] = [
            (0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (1e-6, "0.000001"),
            (1e-7, "1e-7"),
            (333333333.33333329, "333333333.3333333"),
            (1e30, "1e+30"),
            (-1e-7, "-1e-7"),
        ]
        for value, expected in vectors:
            with self.subTest(value=value):
                self.assertEqual(jcs.canonicalize(value), expected)

    def test_integer_admission_at_v1_safe_bounds(self) -> None:
        # Axio v1 Table 2.1 excludes even exactly representable ±2**53.
        for sign in (-1, 1):
            limit = sign * (2**53 - 1)
            with self.subTest(limit=limit):
                self.assertEqual(jcs.canonicalize(limit), str(limit))
                self.assertEqual(jcs.canonicalize(float(limit)), str(limit))
            for magnitude in (2**53, 2**53 + 1, 2**60, 10**21):
                value = sign * magnitude
                with (
                    self.subTest(value=value),
                    self.assertRaisesRegex(ValueError, "safe integer range"),
                ):
                    jcs.canonicalize(value)

    def test_string_escaping_matches_rfc8785_control_and_utf8_rules(self) -> None:
        # Oracle: RFC 8785 section 3.2.2.2 (lowercase hex for 0x00..0x1f, raw UTF-8, unescaped '/').
        value = 'a/b"c\\d\x00\x08\x09\x0a\x0c\x0d\x1f\u20ac'
        self.assertEqual(
            jcs.canonicalize(value),
            '"a/b\\"c\\\\d\\u0000\\b\\t\\n\\f\\r\\u001f\u20ac"',
        )

    def test_non_finite_floats_are_rejected(self) -> None:
        for bad in (float("nan"), float("inf"), float("-inf")):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                jcs.canonicalize(bad)


def obligations(receipt: dict[str, object]) -> list[dict[str, object]]:
    # Callers check for exit code 0, which returns a receipt with an obligation list.
    return cast(list[dict[str, object]], receipt["obligations"])


class TestEvaluatorSemantics(unittest.TestCase):
    """Oracle: docs/m0/cases.csv and M0.2 experimental contract."""

    def test_success_case_establishes_ordinary_and_effective_eligibility(self) -> None:
        code, receipt = evaluator.evaluate_document(make_input())
        self.assertEqual(code, 0)
        self.assertEqual(receipt["schema"], "axio.m0.2.receipt/1")
        self.assertEqual(receipt["result_kind"], "receipt")
        self.assertEqual(receipt["evaluator_semantics"], "axio.m0.2.eval/1")
        self.assertEqual(receipt["policy_id"], "standard")
        self.assertEqual(receipt["subject_id"], "S")
        self.assertIs(receipt["ordinary_eligibility"], True)
        self.assertIs(receipt["effective_eligibility"], True)
        self.assertIsNone(receipt["exception"])
        self.assertEqual(
            obligations(receipt),
            [
                {
                    "evidence": ["c2"],
                    "id": "ci",
                    "reason": "evidence.satisfied",
                    "state": "met",
                },
                {
                    "evidence": ["r2"],
                    "id": "review",
                    "reason": "evidence.satisfied",
                    "state": "met",
                },
            ],
        )

    def test_ci_failure_blocks_eligibility_despite_positive_review(self) -> None:
        doc = make_input(
            observations=[
                make_observation(identity="f2", outcome="failure"),
                make_review_observation(),
            ]
        )
        code, receipt = evaluator.evaluate_document(doc)
        self.assertEqual(code, 0)
        self.assertIs(receipt["ordinary_eligibility"], False)
        self.assertIs(receipt["effective_eligibility"], False)
        self.assertEqual(
            obligations(receipt)[0],
            {
                "evidence": ["f2"],
                "id": "ci",
                "reason": "evidence.failed",
                "state": "failed",
            },
        )

    def test_missing_observation_yields_unknown_with_missing_reason(self) -> None:
        doc = make_input(observations=[make_observation()])
        code, receipt = evaluator.evaluate_document(doc)
        self.assertEqual(code, 0)
        self.assertIs(receipt["ordinary_eligibility"], False)
        self.assertEqual(
            obligations(receipt)[1],
            {
                "evidence": [],
                "id": "review",
                "reason": "evidence.missing",
                "state": "unknown",
            },
        )

    def test_minimal_policy_evaluates_only_required_obligations(self) -> None:
        doc = make_input(
            policy=make_policy(id="ci-only", required=["ci"], exception_allowed=[]),
            observations=[make_observation()],
        )
        code, receipt = evaluator.evaluate_document(doc)
        self.assertEqual(code, 0)
        self.assertIs(receipt["ordinary_eligibility"], True)
        self.assertEqual(len(obligations(receipt)), 1)
        self.assertEqual(obligations(receipt)[0]["id"], "ci")

    def test_subject_mismatches_make_observation_inapplicable(self) -> None:
        for field, bad_value in (
            ("repository", "other/repo"),
            ("pull_request", "99"),
            ("target", "release"),
            ("base", "B1"),
            ("head", "H1"),
            ("integration", "I3"),
        ):
            with self.subTest(field=field):
                doc = make_input(
                    observations=[
                        make_observation(**{field: bad_value}),
                        make_review_observation(),
                    ]
                )
                code, receipt = evaluator.evaluate_document(doc)
                self.assertEqual(code, 0)
                self.assertEqual(obligations(receipt)[0]["state"], "unknown")
                self.assertIs(receipt["ordinary_eligibility"], False)

    def test_incomplete_collection_cannot_establish_obligation(self) -> None:
        doc = make_input(
            observations=[
                make_observation(identity="c4", collection="page1of2"),
                make_review_observation(),
            ]
        )
        code, receipt = evaluator.evaluate_document(doc)
        self.assertEqual(code, 0)
        self.assertEqual(obligations(receipt)[0]["state"], "unknown")
        self.assertIs(receipt["ordinary_eligibility"], False)

    def test_untrusted_producer_is_ignored(self) -> None:
        doc = make_input(
            observations=[
                make_observation(),
                make_review_observation(identity="r3", producer="guest"),
            ]
        )
        code, receipt = evaluator.evaluate_document(doc)
        self.assertEqual(code, 0)
        self.assertEqual(obligations(receipt)[1]["state"], "unknown")
        self.assertIs(receipt["ordinary_eligibility"], False)

    def test_freshness_window_bounds_are_inclusive(self) -> None:
        for tick, expected_state in (
            (79, "unknown"),
            (80, "met"),
            (100, "met"),
            (101, "unknown"),
        ):
            with self.subTest(tick=tick):
                doc = make_input(
                    observations=[
                        make_observation(),
                        make_review_observation(tick=tick),
                    ]
                )
                code, receipt = evaluator.evaluate_document(doc)
                self.assertEqual(code, 0)
                self.assertEqual(obligations(receipt)[1]["state"], expected_state)

    def test_higher_attempt_supersedes_earlier_success(self) -> None:
        doc = make_input(
            observations=[
                make_observation(identity="c1", attempt=1, tick=85, outcome="success"),
                make_observation(identity="f2", attempt=2, tick=90, outcome="failure"),
                make_review_observation(),
            ]
        )
        code, receipt = evaluator.evaluate_document(doc)
        self.assertEqual(code, 0)
        self.assertEqual(obligations(receipt)[0]["state"], "failed")
        self.assertEqual(obligations(receipt)[0]["evidence"], ["f2"])
        self.assertIs(receipt["ordinary_eligibility"], False)

    def test_same_attempt_contradiction_yields_unknown_with_sorted_evidence(
        self,
    ) -> None:
        doc = make_input(
            observations=[
                make_observation(identity="c5", attempt=2, outcome="failure"),
                make_observation(identity="c2", attempt=2, outcome="success"),
                make_review_observation(),
            ]
        )
        code, receipt = evaluator.evaluate_document(doc)
        self.assertEqual(code, 0)
        self.assertEqual(
            obligations(receipt)[0],
            {
                "evidence": ["c2", "c5"],
                "id": "ci",
                "reason": "evidence.contradiction",
                "state": "unknown",
            },
        )
        self.assertIs(receipt["ordinary_eligibility"], False)

    def test_change_request_fails_review_obligation(self) -> None:
        doc = make_input(
            observations=[
                make_observation(),
                make_review_observation(identity="r5", outcome="changes_requested"),
            ]
        )
        code, receipt = evaluator.evaluate_document(doc)
        self.assertEqual(code, 0)
        self.assertEqual(obligations(receipt)[1]["state"], "failed")
        self.assertEqual(obligations(receipt)[1]["reason"], "evidence.failed")
        self.assertIs(receipt["ordinary_eligibility"], False)

    def test_authorized_exception_establishes_effective_eligibility_only(self) -> None:
        doc = make_input(
            observations=[
                make_observation(identity="f2", outcome="failure"),
                make_review_observation(),
            ],
            grant=make_grant(),
        )
        code, receipt = evaluator.evaluate_document(doc)
        self.assertEqual(code, 0)
        self.assertEqual(obligations(receipt)[0]["state"], "failed")
        self.assertIs(receipt["ordinary_eligibility"], False)
        self.assertIs(receipt["effective_eligibility"], True)
        self.assertEqual(
            receipt["exception"],
            {
                "grant_issuer": "maintainer",
                "obligation": "ci",
                "original_state": "failed",
                "reason": "runner outage",
                "remediation": "rerun before release",
                "validity_interval": [95, 105],
            },
        )

    def test_invalid_grant_conditions_do_not_apply_exception(self) -> None:
        cases = (
            ("untrusted-issuer", make_grant(issuer="guest")),
            ("wrong-policy", make_grant(policy="other")),
            ("wrong-subject", make_grant(subject="S-OTHER")),
            ("disallowed-obligation", make_grant(obligation="review")),
            ("before-window", make_grant(first_tick=101, last_tick=110)),
            ("after-window", make_grant(first_tick=80, last_tick=99)),
        )
        for label, bad_grant in cases:
            with self.subTest(label=label):
                doc = make_input(
                    observations=[
                        make_observation(identity="f2", outcome="failure"),
                        make_review_observation(),
                    ],
                    grant=bad_grant,
                )
                code, receipt = evaluator.evaluate_document(doc)
                self.assertEqual(code, 0)
                self.assertIs(receipt["ordinary_eligibility"], False)
                self.assertIs(receipt["effective_eligibility"], False)
                self.assertIsNone(receipt["exception"])

    def test_unsupported_policy_semantics_returns_evaluation_error(self) -> None:
        doc = make_input(policy=make_policy(id="future", semantics="unsupported"))
        code, error = evaluator.evaluate_document(doc)
        self.assertEqual(code, 1)
        self.assertEqual(
            error,
            {
                "error_category": "unsupported-semantics",
                "evaluator_semantics": "axio.m0.2.eval/1",
                "policy_id": "future",
                "reason": "policy.unsupported_semantics",
                "result_kind": "evaluation_error",
                "schema": "axio.m0.2.error/1",
                "subject_id": "S",
            },
        )

    def test_policy_dependency_cycle_returns_invalid_policy_error(self) -> None:
        doc = make_input(
            policy=make_policy(
                id="cycle",
                dependencies=[
                    {"from": "ci", "to": "review"},
                    {"from": "review", "to": "ci"},
                ],
            )
        )
        code, error = evaluator.evaluate_document(doc)
        self.assertEqual(code, 1)
        self.assertEqual(error["error_category"], "invalid-policy")
        self.assertEqual(error["reason"], "policy.dependency_cycle")
        self.assertEqual(error["schema"], "axio.m0.2.error/1")

    def test_conflicting_duplicate_identity_returns_duplicate_identity_error(
        self,
    ) -> None:
        doc = make_input(
            observations=[
                make_observation(identity="c2", outcome="success"),
                make_observation(identity="c2", outcome="failure"),
                make_review_observation(),
            ]
        )
        code, error = evaluator.evaluate_document(doc)
        self.assertEqual(code, 1)
        self.assertEqual(error["error_category"], "duplicate-identity")
        self.assertEqual(error["reason"], "evidence.duplicate_identity")
        self.assertEqual(error["schema"], "axio.m0.2.error/1")

    def test_reordered_observations_produce_identical_canonical_bytes(self) -> None:
        doc_a = make_input()
        doc_b = make_input(observations=[make_review_observation(), make_observation()])
        _, res_a = evaluator.evaluate_document(doc_a)
        _, res_b = evaluator.evaluate_document(doc_b)
        self.assertEqual(jcs.canonicalize_bytes(res_a), jcs.canonicalize_bytes(res_b))


class TestCliSubcommands(unittest.TestCase):
    """Contract tests for evaluate, verify, diff-policy, and bench CLI subcommands."""

    def test_evaluate_emits_canonical_jcs_with_no_trailing_newline(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            input_path = Path(tmp) / "input.json"
            input_path.write_text(json.dumps(make_input()), encoding="utf-8")
            proc = run_cli("evaluate", str(input_path))
            self.assertEqual(
                proc.returncode, 0, msg=proc.stderr.decode("utf-8", "replace")
            )
            self.assertFalse(proc.stdout.endswith(b"\n"))
            parsed = json.loads(proc.stdout.decode("utf-8"))
            self.assertEqual(proc.stdout, jcs.canonicalize_bytes(parsed))

    def test_verify_accepts_exact_positive_and_negative_receipts_and_rejects_mismatch(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            for name, doc, expected_eval_code in (
                ("positive", make_input(), 0),
                (
                    "negative",
                    make_input(
                        observations=[
                            make_observation(identity="f2", outcome="failure"),
                            make_review_observation(),
                        ]
                    ),
                    0,
                ),
                (
                    "error",
                    make_input(
                        policy=make_policy(id="future", semantics="unsupported")
                    ),
                    1,
                ),
            ):
                with self.subTest(case=name):
                    in_path = tmp_dir / f"{name}.input.json"
                    out_path = tmp_dir / f"{name}.receipt.json"
                    in_path.write_text(json.dumps(doc), encoding="utf-8")

                    eval_proc = run_cli("evaluate", str(in_path))
                    self.assertEqual(eval_proc.returncode, expected_eval_code)
                    out_path.write_bytes(eval_proc.stdout)

                    ok_proc = run_cli("verify", str(in_path), str(out_path))
                    self.assertEqual(ok_proc.returncode, 0)

                    # Adding a trailing newline must fail byte-for-byte replay.
                    tampered_path = tmp_dir / f"{name}.tampered.json"
                    tampered_path.write_bytes(eval_proc.stdout + b"\n")
                    bad_proc = run_cli("verify", str(in_path), str(tampered_path))
                    self.assertEqual(bad_proc.returncode, 1)

    def test_diff_policy_reports_added_removed_changed_and_missing_evidence(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            from_doc = make_input(
                policy=make_policy(id="ci-only", required=["ci"], exception_allowed=[]),
                observations=[make_observation()],
            )
            to_doc = make_input(
                policy=make_policy(
                    id="standard", required=["ci", "review"], exception_allowed=[]
                ),
                observations=[make_observation()],
            )
            from_path = tmp_dir / "from.json"
            to_path = tmp_dir / "to.json"
            from_path.write_text(json.dumps(from_doc), encoding="utf-8")
            to_path.write_text(json.dumps(to_doc), encoding="utf-8")

            proc = run_cli("diff-policy", str(from_path), str(to_path))
            self.assertEqual(
                proc.returncode, 0, msg=proc.stderr.decode("utf-8", "replace")
            )
            diff = json.loads(proc.stdout.decode("utf-8"))
            self.assertIs(diff["from_effective_eligibility"], True)
            self.assertIs(diff["to_effective_eligibility"], False)
            self.assertEqual(diff["added_obligations"], ["review"])
            self.assertEqual(diff["removed_obligations"], [])
            self.assertEqual(diff["changed_obligations"], [])
            self.assertEqual(diff["missing_evidence"], ["review"])

    def test_bench_reports_all_four_phase_timings(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            input_path = Path(tmp) / "input.json"
            input_path.write_text(json.dumps(make_input()), encoding="utf-8")
            proc = run_cli("bench", str(input_path), "5")
            self.assertEqual(
                proc.returncode, 0, msg=proc.stderr.decode("utf-8", "replace")
            )
            metrics = json.loads(proc.stdout.decode("utf-8"))
            for key in (
                "policy_load_micros",
                "eval_micros",
                "receipt_encode_micros",
                "verify_micros",
            ):
                self.assertIn(key, metrics)
                self.assertIsInstance(metrics[key], (int, float))
                self.assertGreaterEqual(metrics[key], 0)


if __name__ == "__main__":
    unittest.main()
