---
title: Check Axio acceptance evidence
summary: Bind each issue criterion to a named proof on a pull request and replay the shadow decision.
type: how-to
visibility: public
authors: [Codex]
created: 2026-12-22T11:15:00Z
---

# Check Axio acceptance evidence

This pilot is ready for human review. The [workflow](../../.github/workflows/acceptance.yml) runs on pull requests to main. A verified sample describes the issue and head at collection time. It grants no merge authority.

## Set up a proof

1. Start with one owner-authored Axio issue. Put a standalone line such as `Closes #90` in the pull request body. The pilot supports one issue per PR. Multiple closing lines require a human to split the work.
2. Under a single `## Acceptance` heading, use one checkbox per line. Append a distinct proof key to each line, for example `- [ ] The refund receipt matches the expected amount and currency. <!-- axio: refund -->`. The next level-two heading ends the list.
3. Add the key to the workflow matrix and implement its matching test, such as `Evidence.test_refund` in [the proof suite](test_acceptance.py). Use assertions against an independently chosen expected result. A payment test should compare the actual receipt to a sanitized fixture and show safe expected and observed fields in the job log. Never publish real customer data. A green unrelated test is insufficient.
4. Review the exact workflow, adapter, test and criterion text on a trusted checkout. From the repository root, save the issue body as `issue.txt` outside version control. Run `PYTHONPATH=experiments/acceptance python3 -c 'import acceptance as a, pathlib; print(a.plan(pathlib.Path("issue.txt").read_text(), a.pins(), 90))'` with your issue number. Put the result under a separate heading in the issue as `<!-- axio-plan: DIGEST -->`. The owner should inspect the code before recording the digest. Updating a checkbox leaves the digest unchanged.
5. Read each proof log before marking its criterion complete. Leave a failed or unproved item open. Issue edits alone do not fire the PR workflow. Use **Re-run all jobs** to capture the updated issue and fresh jobs in a single attempt.

## Review a sample

Open the Acceptance evidence run summary. The [adapter](acceptance.py) reports a row for each criterion, its job link and refusal reasons. It requires a successful named step in the correct job, attempt, workflow, repository and head. The full report digest becomes the observation identity for the nonwaivable `acceptance_criteria_verified` obligation. A negative receipt is valid evidence of an unmet obligation. Collection errors and failed replay produce no trusted sample.

Download the artifact within 30 days. From its extracted directory, run `axio verify --bundle bundle.json --receipt receipt.json` with Axio revision `1897c00fcff20c6a11cd67773a605071e100749f`. Compare the observation identity to `report-` followed by the SHA-256 digest of report.json parsed and reserialized with Python's `json.dumps(report, sort_keys=True, separators=(",", ":"))` encoded as UTF-8. Open the job links to check the provider records.

## Trust boundary

The PR can modify its own observer. A digest in an editable issue records a plan but does not establish who approved that revision. Replay verifies a decision from its inputs. It cannot prove that a test measured the right behavior or that a provider assertion remains current. Inspect changes to proof code and supporting fixtures. Before enforcement, isolate the observer outside the candidate, authenticate the approved plan, recheck edits and merge groups, and follow the [promotion gate](../../docs/profiles/github-merge-v1.md#promotion-gate).
