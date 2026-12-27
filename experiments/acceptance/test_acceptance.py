"""Offline controls for the Axio acceptance shadow adapter."""
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import acceptance as a
import verify_sample


class Evidence(unittest.TestCase):
    def setUp(self):
        self.subject = dict(repository=a.REPO, pull_request=91, target="main",
                            head="a"*40, base="b"*40, integration="c"*40)
        self.run = dict(id=300, run_attempt=1, head_sha=self.subject["head"],
                        event="pull_request", path=a.WORKFLOW,
                        repository={"full_name": a.REPO})
        self.job = dict(name="proof / coverage", id=400, run_id=300, run_attempt=1,
                        head_sha=self.subject["head"], status="completed", conclusion="success",
                        steps=[dict(name="Run named proof", status="completed", conclusion="success")])
        self.body = "## Acceptance\n- [x] Check output. <!-- axio: coverage -->"
        self.pins = dict(workflow="1"*64, tests="2"*64)
        self.body += "\n\n## Proof\n<!-- axio-plan: " + a.plan(self.body, self.pins, 90) + " -->"

    def report(self, jobs=None):
        return a.assess(self.subject, 90, self.body, self.pins, self.run,
                        [self.job] if jobs is None else jobs)

    def test_history(self):
        """Require the named Rust controls, including both refusals from #108."""
        expected = {
            "only_exact_cut_replays",
            "a_proposal_cannot_supply_even_an_identical_policy",
            "policy_and_effective_interval_are_bound",
            "a_different_attempt_cannot_reuse_the_snapshot",
            "absence_requires_positive_coverage",
        }
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "history"
            subprocess.run(
                ["rustc", "--edition=2024", "--test", "tests/history_protocol.rs", "-o", str(binary)],
                check=True, timeout=90,
            )
            result = subprocess.run(
                [str(binary), "--format", "pretty", "--color", "never"],
                stdout=subprocess.PIPE, text=True, timeout=30, check=False,
            )
        print(result.stdout, flush=True)
        self.assertEqual(result.returncode, 0)
        passed = {line.removeprefix("test ").removesuffix(" ... ok") for line in result.stdout.splitlines()
                  if line.startswith("test ") and line.endswith(" ... ok")}
        self.assertEqual(passed, expected)

    def test_coverage(self):
        self.assertTrue(self.report()["verified"])
        for text in [" ", "Check output. <!-- axio: isolation -->"]:
            with self.subTest(text=text):
                body = f"## Acceptance\n- [x] {text} <!-- axio: coverage -->"
                body += "\n## Proof\n<!-- axio-plan: " + a.plan(body, self.pins, 90) + " -->"
                report = a.assess(self.subject, 90, body, self.pins, self.run, [self.job])
                self.assertEqual(report["errors"], [])
                self.assertFalse(report["verified"])
        self.assertFalse(self.report([])["verified"])
        self.assertFalse(self.report([self.job, self.job])["verified"])
        for changed in ["", "## Acceptance", self.body + "\n## Acceptance",
                        self.body.replace("Check output.", "Changed."),
                        self.body.replace("[x]", "[ ]"),
                        self.body.replace("## Proof", "- [x] Unmapped\n## Proof")]:
            with self.subTest(body=changed):
                self.assertFalse(a.assess(self.subject, 90, changed, self.pins,
                                          self.run, [self.job])["verified"])

    def test_provenance(self):
        body = self.body.split("## Proof")[0] + "- [x] Check input. <!-- axio: input -->"
        body += "\n## Proof\n<!-- axio-plan: " + a.plan(body, self.pins, 90) + " -->"
        for job_id, expected in [(401, True), (400, False)]:
            with self.subTest(job_id=job_id):
                jobs = [self.job, dict(self.job, name="proof / input", id=job_id)]
                report = a.assess(self.subject, 90, body, self.pins, self.run, jobs)
                self.assertIs(report["verified"], expected)
        for field, value in dict(head_sha="d"*40, run_id=301, run_attempt=2,
                                 status="queued", conclusion="failure", steps=[]).items():
            with self.subTest(field=field):
                self.assertFalse(self.report([dict(self.job, **{field: value})])["verified"])
        for field, value in dict(path="other.yml", event="push", head_sha="e"*40,
                                 repository={"full_name": "other/repo"}).items():
            with self.subTest(field=field):
                self.assertFalse(a.assess(self.subject, 90, self.body, self.pins,
                                          dict(self.run, **{field: value}), [self.job])["verified"])
        self.pins["tests"] = "9"*64
        self.assertFalse(self.report()["verified"])

    def test_replay(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "report.json").write_text("[" * 1500 + "0" + "]" * 1500)
            result = subprocess.run(
                [sys.executable, "-I", verify_sample.__file__, tmp, "--plan", "a" * 64],
                capture_output=True, text=True, timeout=15, check=False,
            )
            self.assertEqual(result.returncode, 2, result.stderr)
            self.assertIn("No verified decision", result.stderr)
            self.assertNotIn("Traceback", result.stderr)
        sources = a.pins()
        plan = a.plan(self.body, sources, 90)
        body = self.body.replace(a.plan(self.body, self.pins, 90), plan)
        for change in [{}, {"text": "Different requirement."}, {"checked": False}]:
            with self.subTest(change=change), tempfile.TemporaryDirectory() as tmp:
                directory = Path(tmp)
                report = a.assess(self.subject, 90, body, sources, self.run, [self.job])
                report["rows"][0].update(change)
                for name, data in [("report", report), ("bundle", a.bundle(report))]:
                    (directory / f"{name}.json").write_text(json.dumps(data, indent=2) + "\n")
                (directory / "report.md").write_text(a.summary(report))
                if change:
                    with self.assertRaises(ValueError):
                        verify_sample.check_report(directory, plan)
                else:
                    self.assertEqual(verify_sample.check_report(directory, plan)[0], report)
        for expected in [True, False]:
            report = self.report(None if expected else [])
            self.assertIn("Check output.", a.summary(report))
            if expected:
                self.assertIn("/actions/runs/300/job/400", a.summary(report))
            bundle = a.bundle(report)
            self.assertIn("acceptance_criteria_verified", bundle["policy"]["nonwaivable"])
            if os.getenv("AXIO_BIN"):
                with tempfile.TemporaryDirectory() as tmp:
                    a.evaluate(bundle, Path(tmp), os.environ["AXIO_BIN"])
                    receipt = json.loads((Path(tmp) / "receipt.json").read_text())
                    self.assertIs(receipt["effective_eligibility"], expected)
                    bundle["observations"][0]["identity"] += "-changed"
                    (Path(tmp) / "bundle.json").write_text(json.dumps(bundle))
                    with self.assertRaises(subprocess.CalledProcessError):
                        a.verify(Path(tmp), os.environ["AXIO_BIN"])

    def test_isolation(self):
        self.assertFalse(self.report()["authorizes_merge"])
        for body in ["", "Refs #90", "Closes #90\nFixes #99", "Closes other/repo#90",
                     "Closes #90\nFixes other/repo#99",
                     "Closes #90\nResolves https://github.com/other/repo/issues/99"]:
            with self.assertRaises(ValueError):
                a.issue_number(body)
        self.assertEqual(a.issue_number("Closes #90\n"), 90)
        self.assertEqual(a.issue_number("This fixes incorrect receipt rendering.\n\nCloses #90"), 90)
        workflow = Path(a.WORKFLOW).read_text()
        self.assertIn("pull-requests: read", workflow)
        self.assertNotIn(": write", workflow)
        self.assertIn("continue-on-error: true", workflow)
        self.assertNotIn("pull_request_target:", workflow)
        self.assertIn("if-no-files-found: error", workflow)


if __name__ == "__main__":
    unittest.main()
