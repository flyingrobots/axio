"""Read-only GitHub observations for the Axio v1 acceptance shadow pilot."""
import hashlib
import html
import json
import os
import re
import subprocess
from pathlib import Path

REPO = "flyingrobots/axio"
OWNER = 1207477
WORKFLOW = ".github/workflows/acceptance.yml"
KEY = "acceptance_criteria_verified"
PRODUCER = "github-actions/acceptance-shadow"
TAG = re.compile(r"<!-- axio-plan: ([0-9a-f]{64}) -->")


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def pins():
    return {key: hashlib.sha256(Path(path).read_bytes()).hexdigest()
            for key, path in [("workflow", WORKFLOW),
                              ("tests", "experiments/acceptance/test_acceptance.py"),
                              ("history_tests", "tests/history_protocol.rs"),
                              ("history_model", "experiments/history/protocol.rs"),
                              ("adapter", "experiments/acceptance/acceptance.py")]}


def issue_number(body):
    markers = re.findall(
        r"(?i)\b(?:close[sd]?|fix(?:es|ed)?|resolve[sd]?):?\s+"
        r"(?:(?:[\w.-]+/[\w.-]+)?#\d+|https?://github\.com/[^\s/]+/[^\s/]+/issues/\d+)",
        body,
    )
    refs = re.findall(r"(?im)^(?:close[sd]?|fix(?:es|ed)?|resolve[sd]?) +#([1-9][0-9]*) *$",
                      body.replace("\r", ""))
    if len(markers) != 1 or len(refs) != 1:
        raise ValueError("Expected one standalone Closes #N line")
    return int(refs[0])


def criteria(body):
    sections = re.split(r"(?im)^## +Acceptance(?: Criteria)? *$", body.replace("\r", ""))
    if len(sections) != 2:
        return []
    lines = re.split(r"(?m)^#{1,2} ", sections[1], maxsplit=1)[0].splitlines()
    rows = []
    for line in lines:
        if not line.strip():
            continue
        match = re.fullmatch(r"- \[([xX ])\] (.+?)(?: <!-- axio: ([a-z][a-z0-9_-]*) -->)?", line)
        if match:
            mark, text, proof = match.groups()
            rows.append(dict(text=text, checked=mark.lower() == "x", proof=proof))
        else:
            rows.append(dict(text=line, checked=False, proof=None))
    return rows


def plan(body, sources, number):
    # Checkbox transitions attest completion without rewriting the proof specification.
    return row_plan(criteria(body), sources, number)


def row_plan(rows, sources, number):
    return digest([REPO, number, sources, [[r["text"], r["proof"]] for r in rows]])


def assess(subject, number, body, sources, run, jobs):
    rows = criteria(body)
    errors = []
    expected = row_plan(rows, sources, number)
    if not rows:
        errors.append("Missing, empty or ambiguous Acceptance section")
    if TAG.findall(body) != [expected]:
        errors.append("Missing or stale owner plan")
    if (run["repository"]["full_name"] != REPO or run["event"] != "pull_request"
            or run["path"] != WORKFLOW or run["head_sha"] != subject["head"]):
        errors.append("Wrong run provenance")
    check_rows(rows, run, jobs, subject)
    return dict(subject=subject, issue=number, plan=expected, sources=sources, rows=rows,
                run={k: run[k] for k in ("id", "run_attempt", "head_sha", "event", "path")},
                verified=not errors and not any(r["reasons"] for r in rows), errors=errors,
                authorizes_merge=False)


def check_rows(rows, run, jobs, subject):
    for row in rows:
        reasons = []
        key = row["proof"]
        if not row["text"].strip() or "<!--" in row["text"]:
            reasons.append("empty criterion or extra annotation")
        if row["checked"] is not True:
            reasons.append("unchecked")
        if not key or sum(r["proof"] == key for r in rows) != 1:
            reasons.append("missing or reused proof key")
        if sum(r["text"].strip() == row["text"].strip() for r in rows) != 1:
            reasons.append("duplicate criterion")
        matches = [j for j in jobs if key and j["name"] == "proof / " + key]
        if len(matches) != 1:
            reasons.append("expected exactly one named job")
        else:
            job = matches[0]
            if (type(job["id"]) is not int or job["id"] <= 0
                    or sum(candidate["id"] == job["id"] for candidate in jobs) != 1):
                reasons.append("invalid or reused job ID")
            steps = [s for s in job["steps"] if s["name"] == "Run named proof"]
            if (job["run_id"] != run["id"] or job["run_attempt"] != run["run_attempt"]
                    or job["head_sha"] != subject["head"] or job["status"] != "completed"
                    or job["conclusion"] != "success" or len(steps) != 1
                    or steps[0]["status"] != "completed" or steps[0]["conclusion"] != "success"):
                reasons.append("wrong subject, failed or missing proof step")
            row["job"] = {k: job[k] for k in ("id", "head_sha", "run_id", "run_attempt",
                                               "status", "conclusion")}
            row["steps"] = steps
            row["url"] = f"https://github.com/{REPO}/actions/runs/{run['id']}/job/{job['id']}"
        row["reasons"] = reasons


def summary(report):
    result = "Verified" if report["verified"] else "Unverified"
    source = (f"[issue #{report['issue']}](https://github.com/{REPO}/issues/{report['issue']})"
              if report["issue"] else "No unambiguous closing issue")
    lines = [f"## {result} · acceptance evidence (shadow only)",
             f"Head `{report['subject']['head']}` · {source}",
             *report["errors"], "", "| Criterion | Evidence | Result |", "|---|---|---|"]
    for row in report["rows"]:
        text = html.escape(row["text"]).replace("|", "&#124;").replace("`", "&#96;")
        link = f"[{row['proof']}]({row['url']})" if "url" in row else "Missing"
        status = ", ".join(row["reasons"] + report["errors"]) or "Verified"
        lines.append(f"| <code>{text}</code> | {link} | {status} |")
    return "\n".join(lines) + "\n"


def bundle(report):
    subject = report["subject"]
    observation = dict(subject, identity="report-" + digest(report), producer=PRODUCER,
                       obligation=KEY, outcome="verified" if report["verified"] else "unverified",
                       attempt=1, tick=1, collection="complete")
    return {
        "schema": "axio.merge.input/1",
        "subject": dict(subject, id=f"{REPO}#{subject['pull_request']}"),
        "context": dict(evaluation_tick=1, window_start_tick=0, window_end_tick=1,
                        trusted_producers={KEY: [PRODUCER]}, trusted_grant_issuers=[]),
        "policy": dict(id="acceptance-shadow-v1", semantics="axio.merge.eval/1",
                       required=[KEY], nonwaivable=[KEY], exception_allowed=False,
                       dependencies={}, obligation_specs={
                           KEY: dict(positive_outcomes=["verified"], adverse_outcomes=["unverified"])}),
        "observations": [observation], "grant": None,
    }


def verify(directory, binary):
    subprocess.run([binary, "verify", "--bundle", "bundle.json", "--receipt", "receipt.json"],
                   cwd=directory, check=True, timeout=60)


def evaluate(data, directory, binary):
    (directory / "bundle.json").write_text(json.dumps(data, indent=2) + "\n")
    result = subprocess.run([binary, "evaluate", "--bundle", "bundle.json", "--out", "receipt.json"],
                            cwd=directory, timeout=60)
    if result.returncode not in (0, 1):
        raise ValueError("Axio evaluation failed")
    verify(directory, binary)
    receipt = json.loads((directory / "receipt.json").read_text())
    expected = data["observations"][0]["outcome"] == "verified"
    if receipt["effective_eligibility"] is not expected or (result.returncode == 0) != expected:
        raise ValueError("Unexpected Axio verdict")


def get(path):
    return json.loads(subprocess.check_output(
        ["gh", "api", "--hostname", "github.com", "--method", "GET", f"repos/{REPO}/{path}"],
        timeout=45))


def capture(event):
    number = event["number"]
    pr = get(f"pulls/{number}")
    if (event["repository"]["full_name"] != REPO or pr["number"] != number
            or pr["state"] != "open" or pr["base"]["ref"] != "main"
            or any(pr[k]["sha"] != event["pull_request"][k]["sha"] for k in ("head", "base"))
            or not pr["merge_commit_sha"] or pr["mergeable"] is not True):
        raise ValueError("No stable PR candidate")
    subject = dict(repository=REPO, pull_request=number, target="main", head=pr["head"]["sha"],
                   base=pr["base"]["sha"], integration=pr["merge_commit_sha"])
    run_id = int(os.environ["GITHUB_RUN_ID"])
    attempt = int(os.environ["GITHUB_RUN_ATTEMPT"])
    endpoint = f"actions/runs/{run_id}/attempts/{attempt}"
    run = get(endpoint)
    if run["id"] != run_id or run["run_attempt"] != attempt:
        raise ValueError("Unexpected workflow attempt")
    page = get(endpoint + "/jobs?per_page=100")
    if len(page["jobs"]) != page["total_count"]:
        raise ValueError("Incomplete job listing")
    try:
        issue = issue_number(pr["body"] or "")
    except ValueError:
        report = assess(subject, 0, "", pins(), run, [])
        report["errors"].append("Expected one standalone Closes #N line")
        return report
    source = get(f"issues/{issue}")
    body = source["body"] or ""
    report = assess(subject, issue, body, pins(), run, page["jobs"])
    if "pull_request" in source or source["user"]["id"] != OWNER or source["number"] != issue:
        report["errors"].append("Expected an owner-authored Axio issue")
        report["verified"] = False
    report["issue_body_sha256"] = hashlib.sha256(body.encode()).hexdigest()
    return report


def main():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    report = capture(event)
    directory = Path("sample")
    directory.mkdir()
    (directory / "report.json").write_text(json.dumps(report, indent=2) + "\n")
    evaluate(bundle(report), directory, os.environ["AXIO_BIN"])
    if capture(event) != report:
        raise ValueError("Observation changed during replay")
    markdown = summary(report)
    (directory / "report.md").write_text(markdown)
    Path(os.environ["GITHUB_STEP_SUMMARY"]).write_text(markdown)


if __name__ == "__main__":
    main()
