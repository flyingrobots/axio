"""Verify an extracted acceptance sample from a trusted checkout of the proof tools.

python3 -I experiments/acceptance/verify_sample.py SAMPLE --plan OWNER_APPROVED_DIGEST
Add --live-pr 91 to compare with GitHub's current PR, issue and run attempt.
Requires axio on PATH and gh for live mode. Never run code from the sample.
Exit 0 means verified positive, 1 verified negative, 2 invalid or unavailable.
Offline replay establishes consistency only. A plan must come from independent review.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import acceptance as a


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read(directory, name):
    path = directory / name
    require(not path.is_symlink() and path.is_file(), f"invalid sample file {name}")
    with path.open("rb") as stream:
        data = stream.read(16 * 1024 * 1024 + 1)
    require(len(data) <= 16 * 1024 * 1024, "sample file too large")
    return data


def check_report(directory, plan):
    raw = read(directory, "report.json")
    report = json.loads(raw)
    require(raw == (json.dumps(report, indent=2) + "\n").encode(), "unexpected report encoding")
    require(report["sources"] == a.pins(), "use the reviewed proof sources for this sample")
    require(re.fullmatch("[0-9a-f]{64}", plan) and plan == report["plan"], "unexpected plan")
    rows = report["rows"]
    require(plan == a.row_plan(rows, report["sources"], report["issue"]), "plan differs from criteria")
    require(report["authorizes_merge"] is False, "unexpected authority")
    require(type(report["verified"]) is bool, "invalid result")
    require(report["verified"] == bool(rows and not report["errors"]
                                      and all(not row["reasons"] for row in rows)), "inconsistent result")
    if report["verified"]:
        run, subject = report["run"], report["subject"]
        require(subject["repository"] == a.REPO and run["path"] == a.WORKFLOW
                and run["head_sha"] == subject["head"] and run["event"] == "pull_request",
                "inconsistent provenance")
        claims = [{k: row[k] for k in ("text", "checked", "proof")} for row in rows]
        jobs = [dict(row["job"], name="proof / " + row["proof"], steps=row["steps"]) for row in rows]
        a.check_rows(claims, run, jobs, subject)
        require(claims == rows, "inconsistent proof evidence")
    require(read(directory, "report.md") == a.summary(report).encode(), "summary mismatch")
    expected = (json.dumps(a.bundle(report), indent=2) + "\n").encode()
    require(read(directory, "bundle.json") == expected, "report differs from Axio observation")
    return report, expected


def compare_live(report, number):
    subject = report["subject"]
    require(number > 0 and subject["pull_request"] == number, "wrong PR")
    require(subject["repository"] == a.REPO, "wrong repository")
    run = report["run"]
    for field, key in [("GITHUB_RUN_ID", "id"), ("GITHUB_RUN_ATTEMPT", "run_attempt")]:
        require(type(run[key]) is int and run[key] > 0, "invalid run identifier")
        os.environ[field] = str(run[key])
    current = a.get(f"actions/runs/{run['id']}")
    require(current["run_attempt"] == run["run_attempt"], "superseded attempt")
    require([(pr["number"], pr["head"]["sha"]) for pr in current["pull_requests"]]
            == [(number, subject["head"])], "run lacks an unambiguous PR binding")
    event = dict(number=number, repository={"full_name": a.REPO},
                 pull_request={key: {"sha": subject[key]} for key in ("base", "head")})
    require(a.digest(a.capture(event)) == a.digest(report), "provider evidence changed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sample", type=Path)
    parser.add_argument("--plan", required=True)
    parser.add_argument("--live-pr", type=int)
    args = parser.parse_args()
    report, expected = check_report(args.sample, args.plan)
    binary = shutil.which("axio")
    require(binary, "install the reviewed Axio CLI")
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        (directory / "bundle.json").write_bytes(expected)
        (directory / "receipt.json").write_bytes(read(args.sample, "receipt.json"))
        a.verify(directory, str(Path(binary).resolve()))
    if args.live_pr is not None:
        compare_live(report, args.live_pr)
        print("Current GitHub evidence matched.")
    else:
        print("Offline replay only. GitHub state was not checked.")
    print("Acceptance criteria verified:", report["verified"])
    return 0 if report["verified"] else 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError, AttributeError, RecursionError,
            subprocess.SubprocessError) as error:
        print("No verified decision:", error, file=sys.stderr)
        sys.exit(2)
