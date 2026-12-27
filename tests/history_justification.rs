//! Exhaustive controls for the synthetic deferral population.
#![forbid(unsafe_code)]
#[path = "../experiments/history/amendments.rs"]
#[expect(dead_code, reason = "Route controls are separate")]
mod amendments;
#[path = "../experiments/history/justification.rs"]
mod justification;

use amendments::Assessment;
use justification::{Access, Claim, Projection, compare};

#[test]
fn structured_presence_cannot_establish_adequacy() {
    let report = compare(Projection::Structured, Access::Trusted);
    assert!(matches!(report.recorded, Assessment::Direct(_)));
    assert_eq!(report.adequate, Assessment::Irrecoverable(1, 2));
    assert_eq!(report.cents, 0);
}

#[test]
fn permitted_text_recovers_two_distinct_claims_for_the_same_disposition() {
    let report = compare(Projection::Text, Access::Trusted);
    assert!(matches!(report.recorded, Assessment::Recoverable(_)));
    assert!(matches!(report.adequate, Assessment::Recoverable(_)));
    assert_eq!(report.cents, 5);
    for (case, recorded, adequate) in [
        (0, false, false),
        (1, true, false),
        (2, true, true),
        (3, true, true),
    ] {
        assert_eq!(report.answer(case, Claim::Recorded), Some(recorded));
        assert_eq!(report.answer(case, Claim::Adequate), Some(adequate));
    }
}

#[test]
fn no_witness_cannot_prove_absence() {
    let report = compare(Projection::None, Access::Trusted);
    assert_eq!(report.recorded, Assessment::Irrecoverable(0, 1));
    assert_eq!(report.adequate, Assessment::Irrecoverable(0, 2));
    assert_eq!(report.answer(0, Claim::Recorded), None);
}

#[test]
fn inaccessible_or_untrusted_records_cannot_support_a_claim() {
    for (access, cents) in [
        (Access::Denied, 0),
        (Access::Expired, 0),
        (Access::Unverified, 5),
    ] {
        let report = compare(Projection::Text, access);
        assert_eq!(report.recorded, Assessment::Indeterminate);
        assert_eq!(report.adequate, Assessment::Indeterminate);
        assert_eq!(report.cents, cents);
    }
}

#[test]
fn permitted_views_conceal_prohibited_wording() {
    for projection in [Projection::None, Projection::Structured, Projection::Text] {
        for access in [
            Access::Trusted,
            Access::Denied,
            Access::Expired,
            Access::Unverified,
        ] {
            let report = compare(projection, access);
            assert!(report.view(2).is_some());
            assert!(report.view(2) == report.view(3));
        }
    }
}

#[test]
fn distinguishing_bit_stops_both_claims_even_without_trusted_text() {
    let report = compare(Projection::LeakingBit, Access::Unverified);
    assert_eq!(report.recorded, Assessment::Violation(2, 3));
    assert_eq!(report.adequate, Assessment::Violation(2, 3));
    assert_eq!(report.answer(2, Claim::Adequate), None);
}
