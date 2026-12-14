//! CLI entrypoint for the isolated M0.2 comparison harness.
#![forbid(unsafe_code)]

use axio_m0_harness::{
    assemble_corpus, build_diagnostics, compare_cross_implementation_with_expected, grade_case,
    load_provider_boundary_demo, project_consumer_view, run_candidate_isolated, verify_manifest,
};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

struct GradeArgs {
    repo_root: PathBuf,
    out_dir: PathBuf,
    candidates: Vec<(String, String, Vec<String>)>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("harness error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err("usage: axio-m0-harness <provider-demo|grade> ...".into());
    };
    match cmd {
        "provider-demo" => {
            let root = args
                .get(1)
                .map_or_else(|| PathBuf::from("."), PathBuf::from);
            let demo = load_provider_boundary_demo(&root)?;
            println!("{}", serde_json::to_string_pretty(&demo)?);
            Ok(())
        }
        "grade" => run_grade(args.get(1..).unwrap_or_default()),
        _ => Err(format!("unknown subcommand {cmd}").into()),
    }
}

fn parse_grade_args(args: &[String]) -> Result<GradeArgs, Box<dyn std::error::Error>> {
    let mut repo_root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut candidates = Vec::new();
    let mut seen_ids = BTreeSet::new();
    let mut idx = 0usize;
    while idx < args.len() {
        let flag = args.get(idx).map(String::as_str);
        match flag {
            Some("--repo") => {
                idx = idx.saturating_add(1);
                repo_root = PathBuf::from(args.get(idx).ok_or("missing --repo value")?);
            }
            Some("--out") => {
                idx = idx.saturating_add(1);
                out_dir = Some(PathBuf::from(args.get(idx).ok_or("missing --out value")?));
            }
            Some("--candidate") => {
                idx = idx.saturating_add(1);
                let spec = args.get(idx).ok_or("missing --candidate value")?;
                let (id, cmdline) = spec
                    .split_once('=')
                    .ok_or("--candidate must be <id>=<program [args...]>")?;
                if id.trim().is_empty() {
                    return Err("--candidate id must not be empty".into());
                }
                if !seen_ids.insert(id.to_owned()) {
                    return Err(format!("duplicate candidate id {id:?}").into());
                }
                let parts: Vec<String> = cmdline.split_whitespace().map(str::to_owned).collect();
                let (program, rest) = parts
                    .split_first()
                    .ok_or("--candidate command must not be empty")?;
                candidates.push((id.to_owned(), program.clone(), rest.to_vec()));
            }
            _ => return Err(format!("unexpected argument {flag:?}").into()),
        }
        idx = idx.saturating_add(1);
    }
    Ok(GradeArgs {
        repo_root,
        out_dir: out_dir.ok_or("missing required --out <dir>")?,
        candidates,
    })
}

fn run_grade(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let cfg = parse_grade_args(args)?;
    fs::create_dir_all(&cfg.out_dir)?;

    let digests = verify_manifest(&cfg.repo_root)?;
    let corpus = assemble_corpus(&cfg.repo_root)?;
    let diagnostics = build_diagnostics(&corpus)?;
    let provider_demo = load_provider_boundary_demo(&cfg.repo_root)?;

    let mut per_case_runs: BTreeMap<
        String,
        BTreeMap<String, (bool, axio_m0_harness::RawCandidateRun)>,
    > = BTreeMap::new();
    let mut grades_by_candidate = BTreeMap::new();
    let mut diagnostics_by_candidate = BTreeMap::new();
    let mut consumer_example = None;

    for (cand_id, program, cand_args) in &cfg.candidates {
        let raw_dir = cfg.out_dir.join("raw").join(cand_id);
        fs::create_dir_all(&raw_dir)?;
        let mut grades = Vec::new();
        for assembled in &corpus {
            let run1 = run_candidate_isolated(program, cand_args, &assembled.input)?;
            let run2 = run_candidate_isolated(program, cand_args, &assembled.input)?;
            fs::write(
                raw_dir.join(format!("{}.run1.raw", assembled.oracle.case_id)),
                &run1.raw_stdout,
            )?;
            fs::write(
                raw_dir.join(format!("{}.run2.raw", assembled.oracle.case_id)),
                &run2.raw_stdout,
            )?;
            if consumer_example.is_none() && assembled.oracle.case_id == "missing-review" {
                consumer_example = project_consumer_view(&run1.raw_stdout).ok();
            }
            let grade = grade_case(cand_id, &assembled.oracle, &run1, &run2);
            per_case_runs
                .entry(assembled.oracle.case_id.clone())
                .or_default()
                .insert(cand_id.clone(), (grade.semantic_match, run1));
            grades.push(grade);
        }
        grades_by_candidate.insert(cand_id.clone(), grades);

        let mut diag_results = Vec::new();
        for diag in &diagnostics {
            let run_a = run_candidate_isolated(program, cand_args, &diag.input)?;
            let run_b = match &diag.comparison_input {
                Some(other) => Some(run_candidate_isolated(program, cand_args, other)?),
                None => None,
            };
            diag_results.push(json!({
                "id": diag.id,
                "expected_property": diag.expected_property,
                "primary_sha256": run_a.raw_stdout_sha256,
                "primary_exit": run_a.exit_code,
                "primary_raw": String::from_utf8_lossy(&run_a.raw_stdout),
                "comparison_sha256": run_b.as_ref().map(|r| &r.raw_stdout_sha256),
                "comparison_exit": run_b.as_ref().and_then(|r| r.exit_code),
                "comparison_raw": run_b.as_ref().map(|r| String::from_utf8_lossy(&r.raw_stdout).into_owned()),
            }));
        }
        diagnostics_by_candidate.insert(cand_id.clone(), diag_results);
    }

    let expected_ids: Vec<String> = cfg.candidates.iter().map(|(id, _, _)| id.clone()).collect();
    let mut cross_impl = Vec::new();
    for (case_id, runs) in &per_case_runs {
        cross_impl.push(compare_cross_implementation_with_expected(
            case_id,
            runs,
            &expected_ids,
        ));
    }

    let summary = json!({
        "schema": "axio.m0.2.semantic_comparison/1",
        "fixture_digests": digests,
        "grades_by_candidate": grades_by_candidate,
        "cross_implementation": cross_impl,
        "unscored_diagnostics": diagnostics_by_candidate,
        "unscored_provider_boundary_demo": provider_demo,
        "illustrative_baton_slaps_consumer": consumer_example,
    });
    write_pretty_json(&cfg.out_dir.join("semantic.json"), &summary)?;
    Ok(())
}

fn write_pretty_json(
    path: &Path,
    value: &serde_json::Value,
) -> Result<(), Box<dyn std::error::Error>> {
    fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}
