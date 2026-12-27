//! Public fixture seeds only. Neither signing key grants actual authority.
use crate::evidence::{
    Candidate, Claim, Input, Request, Rule, Scope, Signed, Witness, bytes, hash, signable,
};
use ring::signature::{Ed25519KeyPair, KeyPair};

#[expect(clippy::expect_used, reason = "constant 32-byte public test seed")]
fn key(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).expect("fixture key")
}
fn sign(c: Claim, w: Witness) -> Signed {
    let k = key(if c.signer == "local" { 1 } else { 2 });
    Signed {
        signature: hex::encode(k.sign(&signable(&c)).as_ref()),
        claim: c,
        witness: Some(w),
    }
}
fn fixture(rule: Rule, results: &[bool]) -> Input {
    let scope = Scope {
        candidate: Candidate {
            repo: "sample/axio".into(),
            target: "main".into(),
            base: "b".repeat(40),
            head: "a".repeat(40),
            integration: "c".repeat(40),
            tree: "d".repeat(40),
        },
        job: hash(b"test:history/1"),
        environment: hash(b"rust-1.100.1 isolated"),
        inputs: hash(b"closed fixture inventory"),
    };
    let tests = vec!["cut".to_owned(), "policy".to_owned()];
    let submitted: Vec<_> = results
        .iter()
        .zip(10_u64..)
        .map(|(&passed, tick)| {
            let w = Witness {
                tests: tests.clone(),
                failed: if passed { vec![] } else { vec!["cut".into()] },
                skipped: 0,
            };
            sign(
                Claim {
                    version: "axio.execution/1".into(),
                    execution: format!("run-{}", tick - 10),
                    scope: scope.clone(),
                    signer: "local".into(),
                    finished: tick,
                    challenge: None,
                    witness_digest: hash(&bytes(&w)),
                    passed,
                },
                w,
            )
        })
        .collect();
    let history = Some(
        submitted
            .iter()
            .map(|s| hash(&signable(&s.claim)))
            .collect(),
    );
    let request = Request {
        evaluation: "request-1".into(),
        at: 20,
        pull: 7,
        policy: format!("policy-{rule:?}"),
        rule,
        scope,
        enrolled: "local".into(),
        roots: [
            ("local".into(), hex::encode(key(1).public_key())),
            ("guest".into(), hex::encode(key(2).public_key())),
        ]
        .into(),
        valid_from: 1,
        expires: 30,
        revoked: false,
        expected_tests: tests,
        challenge: None,
        history,
    };
    Input { request, submitted }
}
#[expect(
    clippy::expect_used,
    reason = "resigning requires a fixture with a witnessed execution"
)]
fn resign(i: &mut Input) {
    let s = i.submitted.first_mut().expect("fixture execution");
    let w = s.witness.clone().expect("fixture witness");
    s.claim.witness_digest = hash(&bytes(&w));
    *s = sign(s.claim.clone(), w);
    i.request.history = Some(vec![hash(&signable(&s.claim))]);
}

type Case = (String, Input, &'static str, usize);

#[expect(
    clippy::expect_used,
    reason = "mutations target fixed nonempty fixtures"
)]
#[expect(
    clippy::unreachable,
    reason = "closed list of fixture names above the match"
)]
fn rejected(pass: &Input, out: &mut Vec<Case>) {
    for what in [
        "integration",
        "head",
        "base",
        "tree",
        "job",
        "environment",
        "inputs",
        "challenge",
        "revoked",
        "expired",
        "guest",
        "tamper",
        "missing",
        "wrong-witness",
        "zero",
        "skipped",
        "selector",
        "root",
        "before-grant",
        "future",
        "version",
    ] {
        let mut i = pass.clone();
        let s = i.submitted.first_mut().expect("fixture execution");
        let r = &mut i.request;
        match what {
            "integration" => r.scope.candidate.integration = "e".repeat(40),
            "base" => r.scope.candidate.base = "e".repeat(40),
            "head" => r.scope.candidate.head = "e".repeat(40),
            "tree" => r.scope.candidate.tree = "e".repeat(40),
            "job" => r.scope.job = hash(b"other"),
            "environment" => r.scope.environment = hash(b"other"),
            "inputs" => r.scope.inputs = hash(b"other"),
            "challenge" => r.challenge = Some("nonce".into()),
            "revoked" => r.revoked = true,
            "expired" => r.at = r.expires,
            "guest" => {
                s.claim.signer = "guest".into();
                resign(&mut i);
            }
            "tamper" => s.claim.execution.push('x'),
            "missing" => s.witness = None,
            "wrong-witness" => s.witness.as_mut().expect("fixture witness").tests.reverse(),
            "zero" => {
                s.witness.as_mut().expect("fixture witness").tests.clear();
                resign(&mut i);
            }
            "skipped" => {
                s.witness.as_mut().expect("fixture witness").skipped = 1;
                resign(&mut i);
            }
            "selector" => {
                s.witness.as_mut().expect("fixture witness").tests.pop();
                resign(&mut i);
            }
            "root" => {
                r.roots.remove("local");
            }
            "before-grant" => r.valid_from = 11,
            "future" => r.at = 9,
            "version" => {
                s.claim.version = "unrecognized".into();
                resign(&mut i);
            }
            _ => unreachable!(),
        }
        out.push((what.into(), i, "unknown", 0));
    }
}

#[expect(
    clippy::expect_used,
    reason = "mutations target fixed nonempty fixtures"
)]
pub(crate) fn cases() -> Vec<Case> {
    use Rule::{All, Any, LastThree, Latest};
    let mut out = vec![];
    for (rule, full, partial) in [
        (Any, "met", "met"),
        (Latest, "failed", "unknown"),
        (All, "failed", "unknown"),
        (LastThree, "failed", "unknown"),
    ] {
        let mut i = fixture(rule, &[true, false, false]);
        out.push((format!("full-{rule:?}"), i.clone(), full, 2));
        i.submitted.truncate(1);
        out.push((format!("omitted-{rule:?}"), i.clone(), partial, 0));
        i.request.history = None;
        out.push((format!("uncovered-{rule:?}"), i, partial, 0));
    }
    let pass = fixture(Any, &[true]);
    out.push(("preemptive".into(), pass.clone(), "met", 0));
    rejected(&pass, &mut out);
    let mut issued = pass.clone();
    issued.request.challenge = Some("nonce".into());
    issued
        .submitted
        .first_mut()
        .expect("fixture execution")
        .claim
        .challenge
        .clone_from(&issued.request.challenge);
    resign(&mut issued);
    out.push(("bound".into(), issued, "met", 0));
    let mut later = pass.clone();
    later.request.evaluation = "request-2".into();
    later.request.at = 21;
    later.request.rule = Latest;
    later.request.policy = "policy-v2".into();
    out.push(("reassessed".into(), later, "met", 0));
    let mut reverse = fixture(Latest, &[false, true]);
    reverse.submitted.reverse();
    out.push(("ordered-by-authority".into(), reverse, "met", 1));
    out.push((
        "short".into(),
        fixture(LastThree, &[true, true]),
        "unknown",
        0,
    ));
    out.push((
        "three".into(),
        fixture(LastThree, &[false, true, true, true]),
        "met",
        1,
    ));
    out.push(("adverse".into(), fixture(Any, &[false]), "failed", 1));
    out.push(("empty".into(), fixture(All, &[]), "unknown", 0));
    let mut duplicate = fixture(LastThree, &[true]);
    duplicate.submitted = vec![
        duplicate
            .submitted
            .first()
            .expect("fixture execution")
            .clone();
        3
    ];
    out.push(("duplicate".into(), duplicate, "unknown", 0));
    let mut counterexample = fixture(All, &[true, false, false]);
    counterexample.submitted.remove(0);
    out.push(("partial-counterexample".into(), counterexample, "failed", 2));
    let mut outside = fixture(Latest, &[true, false]);
    outside
        .submitted
        .last_mut()
        .expect("fixture execution")
        .signature
        .clear();
    out.push(("unverified-latest".into(), outside, "unknown", 0));
    let mut stale = pass.clone();
    stale.request.at = 31;
    stale.request.evaluation = "request-3".into();
    out.push(("reevaluated-expired".into(), stale, "unknown", 0));
    let mut denied = pass.clone();
    denied.request.enrolled = "replacement".into();
    denied.request.evaluation = "request-4".into();
    out.push(("reevaluated-denied".into(), denied, "unknown", 0));
    let mut mutated = fixture(Any, &[false]);
    mutated
        .submitted
        .first_mut()
        .expect("fixture execution")
        .claim
        .passed = true;
    out.push(("altered-outcome".into(), mutated, "unknown", 0));
    let mut conflict = pass;
    conflict
        .submitted
        .push(fixture(Any, &[false]).submitted.remove(0));
    out.push(("conflict".into(), conflict, "unknown", 1));
    out
}
