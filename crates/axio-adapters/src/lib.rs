//! Provider observation adapters for Axio.
//!
//! This crate lives strictly outside the pure `axio-core` evaluation kernel
//! (HEXAGON Law IV: dependencies point inward to `axio-core` only). Adapters
//! normalize provider-specific snapshots into conforming `axio_core::MergeInput`
//! bundles without performing live network I/O or mutating external state.
//!
//! Raw upstream provider snapshot helpers (`parse_github_snapshot`,
//! `parse_taskalisk_snapshot`) enforce `axio_core::MAX_INPUT_BYTES` (`16 MiB`,
//! `16,777,216 bytes`) and deserialize via standard `serde_json::from_slice` so
//! unmodeled upstream provider float metadata does not break snapshot ingestion;
//! strict duplicate-key, no-float, and safe-integer wire decoding applies to
//! `axio-core` v1 contract bundles (`parse_and_validate_input`,
//! `parse_and_validate_policy`, `parse_and_validate_release_input`), while
//! `axio_core::evaluate` enforces all typed structural and safe-integer bounds
//! on normalized `MergeInput` structs.

#![forbid(unsafe_code)]
#![deny(missing_docs, clippy::print_stdout, clippy::print_stderr, clippy::exit)]

pub mod distribution;
pub mod enforce;
pub mod github;
pub mod taskalisk;

pub use enforce::{
    AuthoritativeEnforcementContext, EnforcedDecision, EnforcedGateGuard, EnforcedVerdict,
    EnforcementProfileConfig, GateMode, PolicyAuthoritySource, ProviderCheckStatus, ProviderEvent,
    ProviderEventKind, ReconciledState, RefusalCode, RollbackAuditRecord, RollbackAuthorization,
    RollbackError, StatusPublisher, execute_authorized_rollback, reconcile_events,
};
pub use github::{
    AdapterError, ExpectedCheckMember, GitHubCheckRun, GitHubCheckRunPage,
    GitHubPullRequestSnapshot, GitHubRequiredMembers, GitHubReview, GitHubReviewPage,
    GitHubSnapshot, GitHubThreadPage, github_subject_id, normalize_github_snapshot,
    normalize_github_snapshot_with_members, parse_github_snapshot,
};
pub use taskalisk::{
    LegacyAdmissionOutcome, LegacySubjectCoordinates, ShadowAuditSummary, ShadowAxioResult,
    ShadowComparisonClass, ShadowComparisonExpectations, ShadowComparisonRecord, ShadowConsumer,
    TaskaliskCheckKind, TaskaliskCheckState, TaskaliskHeadCheck, TaskaliskObservationAdapter,
    TaskaliskObservationSnapshot, TaskaliskRequiredMembers, TaskaliskReviewReceipt,
    TaskaliskReviewScope, TaskaliskThreadSummary, normalize_taskalisk_snapshot,
    normalize_taskalisk_snapshot_with_members, parse_taskalisk_snapshot, taskalisk_subject_id,
};
