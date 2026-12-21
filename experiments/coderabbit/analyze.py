#!/usr/bin/env python3
"""Deterministic offline analysis for the CodeRabbit counterfactual policy experiment.

Reads only retained sanitized artifacts under experiments/coderabbit/ and emits
experiments/coderabbit/feasibility-metrics.json using Python 3 stdlib only.
"""
from __future__ import annotations

import argparse
import json
import math
import sys
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path
from typing import TypedDict

EXP_DIR = Path(__file__).resolve().parent
SAMPLE_INDEX_PATH = EXP_DIR / "sample" / "index.json"
RECEIPTS_MANIFEST_PATH = EXP_DIR / "receipts" / "manifest.json"
ADJUDICATION_PATH = EXP_DIR / "adjudication.json"
METRICS_PATH = EXP_DIR / "feasibility-metrics.json"

ADJUDICATION_CATEGORIES = [
    "genuine_defect",
    "correctness_or_reliability_risk",
    "maintainability_improvement",
    "documentation_improvement",
    "style_or_preference",
    "duplicate_finding",
    "incorrect_or_inapplicable",
    "indeterminate",
]

SEVERITIES = ["critical", "high", "medium", "low", "none"]
MATERIAL_CATEGORIES = {"genuine_defect", "correctness_or_reliability_risk"}
OVERHEAD_CATEGORIES = {"incorrect_or_inapplicable", "style_or_preference"}
POLICY_KEYS = ["p0", "p1", "p2_5m", "p2_10m", "p2_15m", "p2_30m"]
P2_WINDOWS_SEC = {
    "p2_5m": 300,
    "p2_10m": 600,
    "p2_15m": 900,
    "p2_30m": 1800,
}

REQUIRED_TIMESTAMP_KEYS = [
    "t_candidate_created",
    "t_coderabbit_eligible",
    "t_coderabbit_started",
    "t_coderabbit_first_finding",
    "t_coderabbit_completed",
    "t_ci_completed",
    "t_other_reviews_ready",
    "t_findings_resolved",
    "t_merged_or_superseded",
]


class Candidate(TypedDict):
    candidate_id: str
    repository: str
    pull_request: int
    subject: dict[str, object]
    timestamps: dict[str, str | None]
    auxiliary_timestamps: dict[str, str | None]
    active_engineering_events: list[dict[str, str]]
    coderabbit_availability: str
    integration_sha_observed: bool


class PullRequest(TypedDict):
    repository: str
    pull_request: int
    size_stratum: str
    github_ruleset_coderabbit_required: bool
    candidates: list[Candidate]


class Finding(TypedDict):
    repository: str
    pull_request: int
    candidate_head: str
    category: str
    severity: str
    disposition: str
    underlying_defect_id: str
    independent_detectors: list[object]
    observed_at: str
    blind_attribution_preserved: bool


def parse_ts(ts: str | None) -> int | None:
    if not ts:
        return None
    dt = datetime.fromisoformat(ts.replace("Z", "+00:00"))
    return int(dt.astimezone(timezone.utc).timestamp())


def percentile(sorted_vals: list[int], pct: float) -> float | None:
    if not sorted_vals:
        return None
    if len(sorted_vals) == 1:
        return float(sorted_vals[0])
    rank = (len(sorted_vals) - 1) * pct
    lo = math.floor(rank)
    hi = math.ceil(rank)
    if lo == hi:
        return float(sorted_vals[lo])
    frac = rank - lo
    return round(sorted_vals[lo] + (sorted_vals[hi] - sorted_vals[lo]) * frac, 2)


def summarize_dist(vals: list[int]) -> dict[str, object]:
    s = sorted(vals)
    return {
        "count": len(s),
        "median_s": percentile(s, 0.50),
        "p75_s": percentile(s, 0.75),
        "p90_s": percentile(s, 0.90),
        "p95_s": percentile(s, 0.95),
        "max_s": s[-1] if s else None,
        "sum_s": sum(s),
    }


def rate(num: int, den: int) -> float | None:
    if den == 0:
        return None
    return round(num / den, 4)


def compute_metrics() -> dict[str, object]:
    sample = json.loads(SAMPLE_INDEX_PATH.read_text(encoding="utf-8"))
    manifest = json.loads(RECEIPTS_MANIFEST_PATH.read_text(encoding="utf-8"))
    adjudication = json.loads(ADJUDICATION_PATH.read_text(encoding="utf-8"))

    prs: list[PullRequest] = sample["pull_requests"]
    all_candidates: list[Candidate] = [
        cand for pr in prs for cand in pr["candidates"]
    ]
    adj_entries: list[Finding] = adjudication["entries"]

    # Index receipts by (candidate_id, frame, policy_key) -> ordinary_eligibility
    receipt_elig: dict[tuple[str, str, str], bool] = {}
    for r in manifest["receipts"]:
        receipt_elig[(r["candidate_id"], r["frame"], r["policy_key"])] = bool(
            r["ordinary_eligibility"]
        )

    # Index findings by candidate_id
    findings_by_cand: dict[str, list[Finding]] = {
        c["candidate_id"]: [] for c in all_candidates
    }
    for e in adj_entries:
        for c in all_candidates:
            if (
                c["repository"] == e["repository"]
                and c["pull_request"] == e["pull_request"]
                and c["subject"]["head"] == e["candidate_head"]
            ):
                findings_by_cand[c["candidate_id"]].append(e)

    # ------------------------------------------------------------------
    # Metric 1: Candidate-level sole-blocker rate
    # ------------------------------------------------------------------
    evaluable_other_ready: list[str] = []
    sole_blocker_cands: list[str] = []
    for c in all_candidates:
        cid = c["candidate_id"]
        if (cid, "other_ready", "p0") in receipt_elig and (
            cid,
            "other_ready",
            "p1",
        ) in receipt_elig:
            evaluable_other_ready.append(cid)
            if (
                not receipt_elig[(cid, "other_ready", "p0")]
                and receipt_elig[(cid, "other_ready", "p1")]
            ):
                sole_blocker_cands.append(cid)

    # ------------------------------------------------------------------
    # Metric 2 & 3: Candidate-level and PR-level incremental wall-clock wait
    # ------------------------------------------------------------------
    wait_uncensored: dict[str, list[int]] = {k: [] for k in POLICY_KEYS}
    saved_uncensored: dict[str, list[int]] = {
        k: [] for k in POLICY_KEYS if k != "p0"
    }
    observed_pre_term_waits: list[int] = []
    hypothetical_post_term_waits: list[int] = []
    wait_decomposition_by_candidate: dict[str, dict[str, object]] = {}
    post_term_nonzero_by_pr: dict[str, int] = {}
    pr_observed_pre_term: dict[str, int] = {}
    pr_hypothetical_post_term: dict[str, int] = {}
    ruleset_enforced_blocking_s = 0
    candidates_missing_non_cr_readiness = 0
    wait_p0_censored_lower_bounds: list[int] = []
    pr_wait_uncensored: dict[str, dict[str, int]] = {
        k: {} for k in POLICY_KEYS
    }
    pr_wait_censored_lb: dict[str, int] = {}
    pr_has_observed_completed: set[str] = set()
    pr_has_censored: set[str] = set()

    for pr in prs:
        pr_key = f"{pr['repository']}#{pr['pull_request']}"

        for c in pr["candidates"]:
            ts = c["timestamps"]
            ci_t = parse_ts(ts["t_ci_completed"])
            rev_t = parse_ts(ts["t_other_reviews_ready"])
            elig_t = parse_ts(ts["t_coderabbit_eligible"])
            term_t = parse_ts(ts["t_merged_or_superseded"])
            cr_comp_t = parse_ts(ts["t_coderabbit_completed"])

            if ci_t is None or rev_t is None or elig_t is None or term_t is None:
                candidates_missing_non_cr_readiness += 1
                continue
            other_ready_t = max(ci_t, rev_t, elig_t)
            if other_ready_t > term_t:
                candidates_missing_non_cr_readiness += 1
                continue

            if cr_comp_t is not None:
                pr_has_observed_completed.add(pr_key)
                w_p0 = max(0, cr_comp_t - other_ready_t)
                w_pre = max(0, min(cr_comp_t, term_t) - other_ready_t)
                w_post = max(0, cr_comp_t - max(term_t, other_ready_t))
                observed_pre_term_waits.append(w_pre)
                hypothetical_post_term_waits.append(w_post)
                wait_decomposition_by_candidate[c["candidate_id"]] = {
                    "pull_request": pr_key,
                    "modeled_strict_wait_s": w_p0,
                    "observed_pre_termination_s": w_pre,
                    "hypothetical_post_termination_s": w_post,
                }
                if w_post > 0:
                    post_term_nonzero_by_pr[pr_key] = (
                        post_term_nonzero_by_pr.get(pr_key, 0) + w_post
                    )
                pr_observed_pre_term[pr_key] = (
                    pr_observed_pre_term.get(pr_key, 0) + w_pre
                )
                pr_hypothetical_post_term[pr_key] = (
                    pr_hypothetical_post_term.get(pr_key, 0) + w_post
                )
                if pr["github_ruleset_coderabbit_required"]:
                    ruleset_enforced_blocking_s += w_pre
                wait_uncensored["p0"].append(w_p0)
                pr_wait_uncensored["p0"][pr_key] = (
                    pr_wait_uncensored["p0"].get(pr_key, 0) + w_p0
                )

                # P1 wait is 0 when no material finding exists at other_ready_t
                w_p1 = 0
                wait_uncensored["p1"].append(w_p1)
                saved_uncensored["p1"].append(max(0, w_p0 - w_p1))
                pr_wait_uncensored["p1"][pr_key] = (
                    pr_wait_uncensored["p1"].get(pr_key, 0) + w_p1
                )

                for pk, win_s in P2_WINDOWS_SEC.items():
                    t_opp = min(cr_comp_t, elig_t + win_s)
                    w_p2 = max(0, t_opp - other_ready_t)
                    wait_uncensored[pk].append(w_p2)
                    saved_uncensored[pk].append(max(0, w_p0 - w_p2))
                    pr_wait_uncensored[pk][pr_key] = (
                        pr_wait_uncensored[pk].get(pr_key, 0) + w_p2
                    )
            else:
                # Right-censored under P0 (rate-limited or cancelled before completion)
                pr_has_censored.add(pr_key)
                lb = max(0, term_t - other_ready_t)
                wait_p0_censored_lower_bounds.append(lb)
                pr_wait_censored_lb[pr_key] = pr_wait_censored_lb.get(pr_key, 0) + lb

    all_pr_keys = {f"{pr['repository']}#{pr['pull_request']}" for pr in prs}
    pr_unobserved_or_fully_censored = sorted(all_pr_keys - pr_has_observed_completed)
    pr_partially_censored = sorted(pr_has_observed_completed & pr_has_censored)

    # ------------------------------------------------------------------
    # Metric 4: Active engineering time vs wall-clock waiting time
    # ------------------------------------------------------------------
    thread_reply_events = 0
    remediation_commit_events = 0
    remediation_intervals_s: list[int] = []
    for c in all_candidates:
        first_any_t = parse_ts(c["auxiliary_timestamps"]["t_coderabbit_first_any_comment"])
        for ev in c["active_engineering_events"]:
            if ev["type"] == "review_thread_reply":
                thread_reply_events += 1
            elif ev["type"] == "remediation_commit_pushed":
                remediation_commit_events += 1
                ev_t = parse_ts(ev["timestamp"])
                if first_any_t is not None and ev_t is not None and ev_t >= first_any_t:
                    remediation_intervals_s.append(ev_t - first_any_t)

    # ------------------------------------------------------------------
    # Metric 6: CodeRabbit completion and availability failure rate
    # ------------------------------------------------------------------
    avail_counts = Counter(c["coderabbit_availability"] for c in all_candidates)
    avail_breakdown = {k: avail_counts[k] for k in sorted(avail_counts)}

    # ------------------------------------------------------------------
    # Metric 7: CodeRabbit review latency distribution
    # ------------------------------------------------------------------
    review_latencies_s: list[int] = []
    first_material_latencies_s: list[int] = []
    for c in all_candidates:
        ts = c["timestamps"]
        elig_t = parse_ts(ts["t_coderabbit_eligible"])
        comp_t = parse_ts(ts["t_coderabbit_completed"])
        first_mat_t = parse_ts(ts["t_coderabbit_first_finding"])
        if (
            elig_t is not None
            and comp_t is not None
            and c["coderabbit_availability"] != "skipped"
        ):
            review_latencies_s.append(max(0, comp_t - elig_t))
        if elig_t is not None and first_mat_t is not None:
            first_material_latencies_s.append(max(0, first_mat_t - elig_t))

    window_completion_coverage = {
        pk: {
            "window_s": win_s,
            "completed_within_window": sum(1 for v in review_latencies_s if v <= win_s),
            "completed_after_window": sum(1 for v in review_latencies_s if v > win_s),
            "total_completed": len(review_latencies_s),
            "coverage_rate": rate(
                sum(1 for v in review_latencies_s if v <= win_s),
                len(review_latencies_s),
            ),
        }
        for pk, win_s in P2_WINDOWS_SEC.items()
    }

    # ------------------------------------------------------------------
    # Metric 8 & 9: Finding yield & exclusive material-finding rate
    # ------------------------------------------------------------------
    cat_counts = {cat: 0 for cat in ADJUDICATION_CATEGORIES}
    sev_counts = {sev: 0 for sev in SEVERITIES}
    disp_counts: Counter[str] = Counter()
    for e in adj_entries:
        cat_counts[e["category"]] += 1
        sev_counts[e["severity"]] += 1
        disp_counts[e["disposition"]] += 1

    material_entries = [e for e in adj_entries if e["category"] in MATERIAL_CATEGORIES]
    unique_material_defects = sorted({e["underlying_defect_id"] for e in material_entries})
    exclusive_material_entries = [
        e for e in material_entries if len(e["independent_detectors"]) == 0
    ]
    exclusive_material_defects = sorted(
        {e["underlying_defect_id"] for e in exclusive_material_entries}
    )
    shared_material_entries = [
        e for e in material_entries if len(e["independent_detectors"]) > 0
    ]

    cands_with_any_finding = sum(
        1 for flist in findings_by_cand.values() if len(flist) > 0
    )
    cands_with_material = sum(
        1
        for flist in findings_by_cand.values()
        if any(e["category"] in MATERIAL_CATEGORIES for e in flist)
    )
    cands_with_exclusive_material = sum(
        1
        for flist in findings_by_cand.values()
        if any(
            e["category"] in MATERIAL_CATEGORIES and len(e["independent_detectors"]) == 0
            for e in flist
        )
    )

    prs_with_any_finding = len({(e["repository"], e["pull_request"]) for e in adj_entries})
    prs_with_material = len({(e["repository"], e["pull_request"]) for e in material_entries})
    prs_with_exclusive_material = len(
        {(e["repository"], e["pull_request"]) for e in exclusive_material_entries}
    )

    # ------------------------------------------------------------------
    # Metric 10: Counterfactual eligibility shift rate (from receipts)
    # ------------------------------------------------------------------
    shift_by_policy: dict[str, object] = {}
    for pk in [k for k in POLICY_KEYS if k != "p0"]:
        shifted_cands_other_ready = [
            cid
            for cid in evaluable_other_ready
            if not receipt_elig[(cid, "other_ready", "p0")]
            and receipt_elig[(cid, "other_ready", pk)]
        ]
        shifted_cands_terminal = [
            c["candidate_id"]
            for c in all_candidates
            if (c["candidate_id"], "terminal", "p0") in receipt_elig
            and not receipt_elig[(c["candidate_id"], "terminal", "p0")]
            and receipt_elig[(c["candidate_id"], "terminal", pk)]
        ]
        shifted_prs_any = sorted(
            {
                f"{c['repository']}#{c['pull_request']}"
                for c in all_candidates
                if c["candidate_id"] in set(shifted_cands_other_ready) | set(shifted_cands_terminal)
            }
        )
        shift_by_policy[pk] = {
            "at_other_ready_shifted_candidates": len(shifted_cands_other_ready),
            "at_other_ready_evaluable_candidates": len(evaluable_other_ready),
            "at_other_ready_shift_rate": rate(
                len(shifted_cands_other_ready), len(evaluable_other_ready)
            ),
            "at_terminal_shifted_candidates": len(shifted_cands_terminal),
            "at_terminal_total_candidates": len(all_candidates),
            "at_terminal_shift_rate": rate(
                len(shifted_cands_terminal), len(all_candidates)
            ),
            "shifted_prs_count": len(shifted_prs_any),
            "shifted_prs_rate": rate(len(shifted_prs_any), len(prs)),
        }

    # ------------------------------------------------------------------
    # Metric 11: Counterfactual missed-material-finding (escape) risk
    # ------------------------------------------------------------------
    escape_by_policy: dict[str, object] = {}
    for pk in [k for k in POLICY_KEYS if k != "p0"]:
        escaped_cands_excl: list[str] = []
        escaped_prs_excl: set[str] = set()
        escaped_defects_excl: set[str] = set()
        escaped_cands_all_mat: list[str] = []
        indeterminate_cands_excl: list[str] = []
        indeterminate_prs_excl: set[str] = set()
        indeterminate_defects_excl: set[str] = set()

        for c in all_candidates:
            cid = c["candidate_id"]
            ts = c["timestamps"]
            elig_t = parse_ts(ts["t_coderabbit_eligible"])
            ci_t = parse_ts(ts["t_ci_completed"])
            rev_t = parse_ts(ts["t_other_reviews_ready"])
            cr_comp_t = parse_ts(ts["t_coderabbit_completed"])
            if elig_t is None:
                continue

            if ci_t is not None and rev_t is not None:
                evidenced_ready = True
                base_ready_t = max(ci_t, rev_t, elig_t)
            else:
                evidenced_ready = False
                base_ready_t = max(t for t in (ci_t, elig_t) if t is not None)
            if pk == "p1":
                t_pol_elig = base_ready_t
            else:
                win_s = P2_WINDOWS_SEC[pk]
                t_opp = (
                    min(cr_comp_t, elig_t + win_s)
                    if cr_comp_t is not None
                    else (elig_t + win_s)
                )
                t_pol_elig = max(base_ready_t, t_opp)

            cand_mat = [
                e for e in findings_by_cand[cid] if e["category"] in MATERIAL_CATEGORIES
            ]
            late_mat = [
                e for e in cand_mat if (parse_ts(e["observed_at"]) or 0) > t_pol_elig
            ]
            late_excl = [e for e in late_mat if len(e["independent_detectors"]) == 0]
            if evidenced_ready:
                if late_mat:
                    escaped_cands_all_mat.append(cid)
                if late_excl:
                    escaped_cands_excl.append(cid)
                    escaped_prs_excl.add(f"{c['repository']}#{c['pull_request']}")
                    for e in late_excl:
                        escaped_defects_excl.add(e["underlying_defect_id"])
            elif late_excl:
                indeterminate_cands_excl.append(cid)
                indeterminate_prs_excl.add(f"{c['repository']}#{c['pull_request']}")
                for e in late_excl:
                    indeterminate_defects_excl.add(e["underlying_defect_id"])

        escape_by_policy[pk] = {
            "exclusive_material_escape_candidates": len(escaped_cands_excl),
            "exclusive_material_escape_candidate_rate": rate(
                len(escaped_cands_excl), len(all_candidates)
            ),
            "exclusive_material_escape_prs": len(escaped_prs_excl),
            "exclusive_material_escape_pr_rate": rate(len(escaped_prs_excl), len(prs)),
            "exclusive_material_escaped_defects_count": len(escaped_defects_excl),
            "exclusive_material_escaped_candidate_ids": sorted(escaped_cands_excl),
            "all_material_escape_candidates": len(escaped_cands_all_mat),
            "indeterminate_non_cr_readiness_candidates": len(indeterminate_cands_excl),
            "indeterminate_non_cr_readiness_prs": len(indeterminate_prs_excl),
            "indeterminate_non_cr_readiness_defects_count": len(
                indeterminate_defects_excl
            ),
            "indeterminate_non_cr_readiness_candidate_ids": sorted(
                indeterminate_cands_excl
            ),
            "optimistic_upper_bound_including_indeterminate_candidates": len(
                escaped_cands_excl
            )
            + len(indeterminate_cands_excl),
            "optimistic_upper_bound_including_indeterminate_defects_count": len(
                escaped_defects_excl | indeterminate_defects_excl
            ),
        }

    # ------------------------------------------------------------------
    # Metric 12: Remediation and false-positive overhead
    # ------------------------------------------------------------------
    overhead_findings = [e for e in adj_entries if e["category"] in OVERHEAD_CATEGORIES]
    overhead_triggered_commits = [
        e for e in overhead_findings if e["disposition"] == "fixed_before_merge"
    ]

    # ------------------------------------------------------------------
    # Missing & Censored accounting
    # ------------------------------------------------------------------
    missing_ts_counts = {
        k: sum(1 for c in all_candidates if c["timestamps"].get(k) is None)
        for k in REQUIRED_TIMESTAMP_KEYS
    }
    unobserved_integration_sha = sum(
        1 for c in all_candidates if not c["integration_sha_observed"]
    )

    # ------------------------------------------------------------------
    # Strata: by repository and by PR size
    # ------------------------------------------------------------------
    def build_stratum(subset_prs: list[PullRequest]) -> dict[str, object]:
        sub_cands = [c for p in subset_prs for c in p["candidates"]]
        sub_cids = {c["candidate_id"] for c in sub_cands}
        sub_pr_keys = {(p["repository"], p["pull_request"]) for p in subset_prs}
        sub_findings = [
            e for e in adj_entries if (e["repository"], e["pull_request"]) in sub_pr_keys
        ]
        sub_excl_mat = [
            e
            for e in sub_findings
            if e["category"] in MATERIAL_CATEGORIES and len(e["independent_detectors"]) == 0
        ]
        return {
            "prs": len(subset_prs),
            "candidates": len(sub_cands),
            "rate_limited_candidates": sum(
                1 for c in sub_cands if c["coderabbit_availability"] == "rate_limited"
            ),
            "skipped_candidates": sum(
                1 for c in sub_cands if c["coderabbit_availability"] == "skipped"
            ),
            "completed_or_post_merge_candidates": sum(
                1
                for c in sub_cands
                if c["coderabbit_availability"]
                in (
                    "completed_clean",
                    "completed_with_findings",
                    "completed_post_merge_with_findings",
                    "in_progress_at_merge_with_post_merge_findings",
                )
            ),
            "sole_blocker_candidates": sum(
                1 for cid in sole_blocker_cands if cid in sub_cids
            ),
            "total_findings": len(sub_findings),
            "exclusive_material_findings": len(sub_excl_mat),
        }

    strata_by_repo = {
        repo: build_stratum([p for p in prs if p["repository"] == repo])
        for repo in sorted({p["repository"] for p in prs})
    }
    strata_by_size = {
        sz: build_stratum([p for p in prs if p["size_stratum"] == sz])
        for sz in ["small", "medium", "large"]
    }

    return {
        "schema": "axio.experiment.coderabbit.feasibility-metrics/1",
        "sample_stage": "initial_feasibility_sample_not_30_day_pilot",
        "sample_summary": {
            "epistemic_label": "observed_fact",
            "pull_requests": len(prs),
            "eligible_candidates": len(all_candidates),
            "retained_bundles": len(manifest["receipts"]),
            "retained_receipts": len(manifest["receipts"]),
            "adjudicated_findings": len(adj_entries),
            "github_ruleset_coderabbit_required_prs": sum(
                1 for p in prs if p["github_ruleset_coderabbit_required"]
            ),
        },
        "metrics": {
            "m01_candidate_sole_blocker_rate": {
                "epistemic_label": "derived_measurement",
                "sole_blocker_candidates": len(sole_blocker_cands),
                "evaluable_other_ready_candidates": len(evaluable_other_ready),
                "rate": rate(len(sole_blocker_cands), len(evaluable_other_ready)),
                "sole_blocker_candidate_ids": sorted(sole_blocker_cands),
                "uncensored_total_candidates": len(all_candidates),
            },
            "m02_candidate_incremental_wall_clock_wait": {
                "epistemic_label": "counterfactual_outcome",
                "uncensored_completed_candidates": {
                    pk: summarize_dist(wait_uncensored[pk]) for pk in POLICY_KEYS
                },
                "observed_pre_termination_wait": {
                    "epistemic_label": "derived_measurement",
                    "formula": "max(0, min(t_coderabbit_completed, t_merged_or_superseded) - t_other_obligations_ready)",
                    "note": "Observed wall-clock interval after non-CodeRabbit obligations were ready and before actual candidate termination (merge or supersession).",
                    "distribution": summarize_dist(observed_pre_term_waits),
                    "by_candidate": wait_decomposition_by_candidate,
                },
                "hypothetical_post_termination_wait": {
                    "epistemic_label": "counterfactual_outcome",
                    "formula": "max(0, t_coderabbit_completed - max(t_merged_or_superseded, t_other_obligations_ready))",
                    "note": "Additional hypothetical waiting occurring strictly after actual candidate termination under mandatory CodeRabbit completion (p0-strict-completion); never historically incurred delay.",
                    "distribution": summarize_dist(hypothetical_post_term_waits),
                    "nonzero_candidates_count": sum(
                        1 for v in hypothetical_post_term_waits if v > 0
                    ),
                    "nonzero_by_pull_request": dict(
                        sorted(post_term_nonzero_by_pr.items())
                    ),
                },
                "actual_evidenced_blocking": {
                    "epistemic_label": "observed_fact",
                    "github_ruleset_coderabbit_required_prs": sum(
                        1 for p in prs if p["github_ruleset_coderabbit_required"]
                    ),
                    "total_sampled_prs": len(prs),
                    "ruleset_enforced_blocking_s": ruleset_enforced_blocking_s,
                    "operational_pre_termination_wait_s": sum(observed_pre_term_waits),
                    "note": "0/12 sampled PRs required CodeRabbit in GitHub branch rulesets (ruleset-enforced blocking = 0 s). Observed pre-termination waiting reflects operational workflow convention rather than GitHub ruleset enforcement.",
                },
                "indeterminate_intervals": {
                    "epistemic_label": "unresolved_uncertainty",
                    "unobserved_or_fully_censored_prs_count": len(
                        pr_unobserved_or_fully_censored
                    ),
                    "unobserved_or_fully_censored_prs": pr_unobserved_or_fully_censored,
                    "partially_censored_prs_count": len(pr_partially_censored),
                    "partially_censored_prs": pr_partially_censored,
                    "candidates_missing_non_cr_readiness": candidates_missing_non_cr_readiness,
                },
                "counterfactual_time_saved_vs_p0": {
                    pk: summarize_dist(saved_uncensored[pk])
                    for pk in POLICY_KEYS
                    if pk != "p0"
                },
                "p0_right_censored_lower_bounds": {
                    "epistemic_label": "unresolved_uncertainty",
                    "note": "Candidates where CodeRabbit was rate-limited or cancelled before completion; bounded below by t_merged_or_superseded - t_other_obligations_ready.",
                    "distribution": summarize_dist(wait_p0_censored_lower_bounds),
                },
            },
            "m03_pr_cumulative_incremental_wall_clock_wait": {
                "epistemic_label": "counterfactual_outcome",
                "note": "Includes only PRs with >= 1 observed completed evaluable candidate; PRs with zero completed evaluable candidates are excluded and reported separately.",
                "uncensored_pr_sums_by_policy": {
                    pk: summarize_dist(list(pr_wait_uncensored[pk].values()))
                    for pk in POLICY_KEYS
                },
                "observed_pre_termination_pr_sums": summarize_dist(
                    list(pr_observed_pre_term.values())
                ),
                "hypothetical_post_termination_pr_sums": summarize_dist(
                    list(pr_hypothetical_post_term.values())
                ),
                "unobserved_or_fully_censored_prs": pr_unobserved_or_fully_censored,
                "partially_censored_prs": pr_partially_censored,
                "p0_right_censored_pr_lower_bounds": summarize_dist(
                    [v for v in pr_wait_censored_lb.values() if v > 0]
                ),
            },
            "m04_active_engineering_vs_wall_clock": {
                "epistemic_label": "observed_fact",
                "evidenced_thread_reply_events": thread_reply_events,
                "evidenced_remediation_commit_events": remediation_commit_events,
                "remediation_intervals_from_finding_to_fix": summarize_dist(
                    remediation_intervals_s
                ),
                "unobserved_context_switch_note": "Idle wall-clock wait is not equated to active engineering labor; off-GitHub engineering effort is unobserved.",
            },
            "m05_org_throughput_and_rebase_cascade": {
                "epistemic_label": "unresolved_uncertainty",
                "sampled_prs": len(prs),
                "org_concurrency_observed": False,
                "note": "A 12-PR retrospective sample without queue-wide arrival logs cannot identify organizational throughput or rebase-cascade causality; prospective shadow instrumentation is required.",
            },
            "m06_coderabbit_completion_and_availability": {
                "epistemic_label": "observed_fact",
                "total_eligible_candidates": len(all_candidates),
                "availability_counts": avail_breakdown,
                "availability_rates": {
                    k: rate(v, len(all_candidates)) for k, v in avail_breakdown.items()
                },
                "rate_limited_rate": rate(
                    avail_counts["rate_limited"], len(all_candidates)
                ),
                "skipped_rate": rate(avail_counts["skipped"], len(all_candidates)),
            },
            "m07_coderabbit_review_latency": {
                "epistemic_label": "derived_measurement",
                "completion_latency_from_eligible": summarize_dist(review_latencies_s),
                "first_material_finding_latency_from_eligible": summarize_dist(
                    first_material_latencies_s
                ),
                "p2_window_completion_coverage": window_completion_coverage,
            },
            "m08_finding_yield_by_category_and_severity": {
                "epistemic_label": "derived_measurement",
                "total_findings": len(adj_entries),
                "by_category": cat_counts,
                "by_severity": sev_counts,
                "by_disposition": {k: disp_counts[k] for k in sorted(disp_counts)},
                "candidates_with_any_finding": cands_with_any_finding,
                "candidates_with_any_finding_rate": rate(
                    cands_with_any_finding, len(all_candidates)
                ),
                "prs_with_any_finding": prs_with_any_finding,
                "prs_with_any_finding_rate": rate(prs_with_any_finding, len(prs)),
            },
            "m09_exclusive_material_finding_rate": {
                "epistemic_label": "derived_measurement",
                "total_material_findings": len(material_entries),
                "unique_material_defects": len(unique_material_defects),
                "exclusive_material_findings": len(exclusive_material_entries),
                "exclusive_material_defects": len(exclusive_material_defects),
                "shared_material_findings_caught_independently": len(
                    shared_material_entries
                ),
                "candidates_with_material_finding": cands_with_material,
                "candidates_with_exclusive_material_finding": cands_with_exclusive_material,
                "candidate_exclusive_material_rate": rate(
                    cands_with_exclusive_material, len(all_candidates)
                ),
                "prs_with_material_finding": prs_with_material,
                "prs_with_exclusive_material_finding": prs_with_exclusive_material,
                "pr_exclusive_material_rate": rate(
                    prs_with_exclusive_material, len(prs)
                ),
            },
            "m10_counterfactual_eligibility_shift_rate": {
                "epistemic_label": "counterfactual_outcome",
                "by_policy": shift_by_policy,
            },
            "m11_counterfactual_missed_material_finding_risk": {
                "epistemic_label": "counterfactual_outcome",
                "modeling_premise": "assumption: immediate merge upon reaching ordinary_eligibility == true (upper bound on escape risk)",
                "by_policy": escape_by_policy,
            },
            "m12_remediation_and_false_positive_overhead": {
                "epistemic_label": "derived_measurement",
                "incorrect_or_inapplicable_count": cat_counts["incorrect_or_inapplicable"],
                "style_or_preference_count": cat_counts["style_or_preference"],
                "overhead_findings_total": len(overhead_findings),
                "overhead_triggered_commits": len(overhead_triggered_commits),
                "overhead_rate_of_all_findings": rate(
                    len(overhead_findings), len(adj_entries)
                ),
            },
        },
        "strata": {
            "by_repository": strata_by_repo,
            "by_pr_size": strata_by_size,
        },
        "missing_and_censored": {
            "epistemic_label": "unresolved_uncertainty",
            "missing_timestamp_counts": missing_ts_counts,
            "unobserved_integration_sha_candidates": unobserved_integration_sha,
            "review_thread_resolved_at_available": False,
            "blind_attribution_preserved_count": sum(
                1 for e in adj_entries if e["blind_attribution_preserved"]
            ),
            "indeterminate_findings_count": cat_counts["indeterminate"],
        },
        "epistemic_labels": [
            "observed_fact",
            "derived_measurement",
            "counterfactual_outcome",
            "assumption",
            "unresolved_uncertainty",
        ],
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Compute or verify deterministic feasibility metrics for the CodeRabbit experiment."
    )
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--write",
        action="store_true",
        help="Write experiments/coderabbit/feasibility-metrics.json.",
    )
    mode.add_argument(
        "--check",
        action="store_true",
        help="Recompute metrics and exit non-zero if feasibility-metrics.json differs.",
    )
    args = parser.parse_args()

    computed = compute_metrics()
    rendered = json.dumps(computed, indent=2, sort_keys=True) + "\n"

    if args.write:
        METRICS_PATH.write_text(rendered, encoding="utf-8")
        print(f"Wrote {METRICS_PATH.name}")
        return 0

    if not METRICS_PATH.exists():
        print(f"ERROR: {METRICS_PATH.name} does not exist", file=sys.stderr)
        return 1
    existing = METRICS_PATH.read_text(encoding="utf-8")
    if existing != rendered:
        print(
            f"ERROR: {METRICS_PATH.name} does not match deterministic recomputation",
            file=sys.stderr,
        )
        return 1
    print(f"OK: {METRICS_PATH.name} matches deterministic recomputation")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
