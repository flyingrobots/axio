"""Offline controls for the Axio acceptance shadow adapter."""
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import acceptance as a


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

    def test_coverage(self):
        self.assertTrue(self.report()["verified"])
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
        for body in ["", "Refs #90", "Closes #90\nFixes #99", "Closes other/repo#90"]:
            with self.assertRaises(ValueError):
                a.issue_number(body)
        self.assertEqual(a.issue_number("Closes #90\n"), 90)
        workflow = Path(a.WORKFLOW).read_text()
        self.assertIn("pull-requests: read", workflow)
        self.assertNotIn(": write", workflow)
        self.assertIn("continue-on-error: true", workflow)
        self.assertNotIn("pull_request_target:", workflow)
        self.assertIn("if-no-files-found: error", workflow)


if __name__ == "__main__":
    unittest.main()
