use std::sync::{Arc, Barrier};
use std::thread;

use super::{
    AuthenticatedOperator, AuthorizationError, DispatchDisposition, DispatchObservation,
    EvidenceReferenceRecord, ReapprovalDecision, ReconciledState, controlled_reapproval,
    test_support,
};
use crate::georef_transaction::test_support::{identity_for_test, other_identity_for_test};

fn fixture() -> (
    AuthenticatedOperator,
    EvidenceReferenceRecord,
    crate::georef_transaction::CandidateIdentity,
) {
    let candidate = identity_for_test();
    let operator = test_support::operator("operator-1", true);
    let evidence = test_support::evidence(
        "evidence-1",
        candidate.clone(),
        "georef-official",
        "test",
        Some("baseline"),
        "producer-1",
    );
    (operator, evidence, candidate)
}

#[test]
fn missing_or_invalid_operator_authentication_is_rejected() {
    let (_, evidence, candidate) = fixture();
    let invalid = test_support::operator("", true);
    assert_eq!(
        test_support::issue(invalid, evidence, &candidate, "georef-official", "test", 10)
            .unwrap_err(),
        AuthorizationError::InvalidOperatorAuthentication
    );
    let inactive = test_support::operator("operator-1", false);
    assert_eq!(
        test_support::issue(
            inactive,
            fixture().1,
            &candidate,
            "georef-official",
            "test",
            10
        )
        .unwrap_err(),
        AuthorizationError::OperatorNotAuthorized
    );
}

#[test]
fn untrusted_producer_and_substituted_evidence_are_rejected() {
    let (operator, _, candidate) = fixture();
    let untrusted = test_support::evidence(
        "evidence-1",
        candidate.clone(),
        "georef-official",
        "test",
        Some("baseline"),
        "attacker",
    );
    assert_eq!(
        test_support::issue(
            operator.clone(),
            untrusted,
            &candidate,
            "georef-official",
            "test",
            10
        )
        .unwrap_err(),
        AuthorizationError::UntrustedProducer
    );
    let revoked = test_support::revoked_evidence(fixture().1);
    assert_eq!(
        test_support::issue(operator, revoked, &candidate, "georef-official", "test", 10)
            .unwrap_err(),
        AuthorizationError::EvidenceReferenceInvalid
    );
}

#[test]
fn candidate_source_and_environment_bindings_are_independent() {
    let (operator, evidence, candidate) = fixture();
    let other_candidate = other_identity_for_test();
    let mismatch = test_support::issue(
        operator.clone(),
        evidence.clone(),
        &other_candidate,
        "georef-official",
        "test",
        10,
    );
    assert!(matches!(
        mismatch,
        Err(AuthorizationError::CandidateMismatch("identity"))
    ));
    assert_eq!(
        test_support::issue(
            operator.clone(),
            evidence.clone(),
            &candidate,
            "different-source",
            "test",
            10,
        )
        .unwrap_err(),
        AuthorizationError::SourceMismatch
    );
    assert_eq!(
        test_support::issue(
            operator,
            evidence,
            &candidate,
            "georef-official",
            "prod",
            10
        )
        .unwrap_err(),
        AuthorizationError::EnvironmentMismatch
    );

    let (operator, evidence, candidate) = fixture();
    assert_eq!(
        test_support::issue_with_observed_state(
            operator,
            evidence,
            &candidate,
            "georef-official",
            "test",
            Some("changed-active"),
            10,
        )
        .unwrap_err(),
        AuthorizationError::ExpectedActiveSnapshotMismatch
    );
}

#[test]
fn five_minute_expiration_has_an_exact_boundary() {
    let (operator, evidence, candidate) = fixture();
    let (capability, _) = test_support::issue(
        operator,
        evidence,
        &candidate,
        "georef-official",
        "test",
        100,
    )
    .unwrap();
    assert!(test_support::consume_at(&capability, 399).is_ok());

    let (operator, evidence, candidate) = fixture();
    let (expired, _) = test_support::issue(
        operator,
        evidence,
        &candidate,
        "georef-official",
        "test",
        100,
    )
    .unwrap();
    assert_eq!(
        test_support::consume_at(&expired, 400).unwrap_err(),
        AuthorizationError::Expired
    );

    let (operator, evidence, candidate) = fixture();
    let (regressed, _) = test_support::issue(
        operator,
        evidence,
        &candidate,
        "georef-official",
        "test",
        100,
    )
    .unwrap();
    assert_eq!(
        test_support::consume_at(&regressed, 99).unwrap_err(),
        AuthorizationError::BeforeIssuance
    );
    assert_eq!(
        test_support::consume_at(&regressed, 400).unwrap_err(),
        AuthorizationError::Expired
    );
    assert_eq!(
        test_support::consume_at(&regressed, 399).unwrap_err(),
        AuthorizationError::Expired
    );
}

#[test]
fn revocation_and_cancellation_linearize_before_consumption() {
    let (operator, evidence, candidate) = fixture();
    let (revoked, _) = test_support::issue(
        operator,
        evidence,
        &candidate,
        "georef-official",
        "test",
        10,
    )
    .unwrap();
    revoked.revoke().unwrap();
    assert_eq!(
        test_support::consume_at(&revoked, 11).unwrap_err(),
        AuthorizationError::Revoked
    );

    let (operator, evidence, candidate) = fixture();
    let (cancelled, _) = test_support::issue(
        operator,
        evidence,
        &candidate,
        "georef-official",
        "test",
        10,
    )
    .unwrap();
    cancelled.cancel().unwrap();
    assert_eq!(
        test_support::consume_at(&cancelled, 11).unwrap_err(),
        AuthorizationError::Cancelled
    );
}

#[test]
fn concurrent_consumption_has_exactly_one_winner() {
    let (operator, evidence, candidate) = fixture();
    let (capability, _) = test_support::issue(
        operator,
        evidence,
        &candidate,
        "georef-official",
        "test",
        10,
    )
    .unwrap();
    let capability = Arc::new(capability);
    let barrier = Arc::new(Barrier::new(3));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let capability = Arc::clone(&capability);
        let barrier = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            barrier.wait();
            test_support::consume_at(&capability, 11).is_ok()
        }));
    }
    barrier.wait();
    let winners = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .filter(|won| *won)
        .count();
    assert_eq!(winners, 1);
}

#[test]
fn clones_share_consumption_and_uncertain_commit_cannot_be_reused() {
    let (operator, evidence, candidate) = fixture();
    let (capability, _) = test_support::issue(
        operator,
        evidence,
        &candidate,
        "georef-official",
        "test",
        10,
    )
    .unwrap();
    let clone = capability.clone();
    let permit = test_support::consume_at(&capability, 11).unwrap();
    assert_eq!(
        test_support::consume_at(&clone, 12).unwrap_err(),
        AuthorizationError::AlreadyConsumed
    );
    assert_eq!(
        permit.classify_dispatch(DispatchObservation::Uncertain),
        DispatchDisposition::Uncertain
    );
    assert_eq!(
        test_support::consume_at(&clone, 13).unwrap_err(),
        AuthorizationError::AlreadyConsumed
    );
}

#[test]
fn consumed_permit_retains_the_complete_authorization_binding() {
    let (operator, evidence, candidate) = fixture();
    let (capability, _) = test_support::issue(
        operator,
        evidence,
        &candidate,
        "georef-official",
        "test",
        10,
    )
    .unwrap();
    let permit = test_support::consume_at(&capability, 11).unwrap();
    assert_eq!(permit.candidate(), &candidate);
    assert_eq!(permit.record_counts(), (24, 4028));
    assert_eq!(permit.source(), "georef-official");
    assert_eq!(permit.environment(), "test");
    assert_eq!(permit.operator_id(), "operator-1");
    assert_eq!(permit.producer_id(), "producer-1");
    assert_eq!(permit.evidence_id(), "evidence-1");
    assert_eq!(
        permit.expected_catalog_state().active_snapshot_id(),
        Some("baseline")
    );
}

#[test]
fn expiration_after_dispatch_does_not_change_dispatch_observation() {
    let (operator, evidence, candidate) = fixture();
    let (capability, _) = test_support::issue(
        operator,
        evidence,
        &candidate,
        "georef-official",
        "test",
        10,
    )
    .unwrap();
    let permit = test_support::consume_at(&capability, 11).unwrap();
    assert_eq!(
        permit.classify_dispatch(DispatchObservation::ConfirmedCommit),
        DispatchDisposition::ConfirmedCommit
    );
}

#[test]
fn controlled_reapproval_requires_fresh_authorization_and_unchanged_state() {
    let unchanged = ReconciledState {
        candidate_present: false,
        active_snapshot_id: Some("baseline".into()),
        maximum_sequence: Some(4),
        geographic_state_digest: "geo-1".into(),
    };
    let context = crate::georef_transaction::ReconciliationContext::for_test(
        "capability-1",
        "evidence-1",
        "attempt-1",
        Some("baseline"),
        Some(4),
        "geo-1",
    );
    let unchanged_evidence = test_support::reconciliation(
        "attempt-1",
        "evidence-1",
        unchanged.clone(),
        super::ReconciliationObservationOutcome::CandidateAbsentUnchanged,
    );
    let not_authorized = test_support::reapproval_authorization("attempt-1", "evidence-1", false);
    let authorized = test_support::reapproval_authorization("attempt-1", "evidence-1", true);
    assert_eq!(
        controlled_reapproval(&context, &unchanged_evidence, &not_authorized),
        ReapprovalDecision::AuthorizationMissing
    );
    assert_eq!(
        controlled_reapproval(&context, &unchanged_evidence, &authorized),
        ReapprovalDecision::EligibleWithFreshAuthorization
    );
    let mut changed = unchanged.clone();
    changed.maximum_sequence = Some(5);
    let changed_evidence = test_support::reconciliation("attempt-1", "evidence-1", changed, true);
    assert_eq!(
        controlled_reapproval(&context, &changed_evidence, &authorized),
        ReapprovalDecision::StateChanged
    );
    let mut present = unchanged;
    present.candidate_present = true;
    let present_evidence = test_support::reconciliation(
        "attempt-1",
        "evidence-1",
        present,
        super::ReconciliationObservationOutcome::CandidatePresent,
    );
    assert_eq!(
        controlled_reapproval(&context, &present_evidence, &authorized),
        ReapprovalDecision::CandidateExists
    );
}

#[test]
fn explicitly_authorized_identical_reimport_gets_a_new_capability_for_t005_noop() {
    let (operator, evidence, candidate) = fixture();
    let (first, _) = test_support::issue(
        operator.clone(),
        evidence.clone(),
        &candidate,
        "georef-official",
        "test",
        10,
    )
    .unwrap();
    test_support::consume_at(&first, 11).unwrap();
    assert_eq!(
        test_support::consume_at(&first, 12).unwrap_err(),
        AuthorizationError::AlreadyConsumed
    );

    let (second, _) = test_support::issue(
        operator,
        evidence,
        &candidate,
        "georef-official",
        "test",
        13,
    )
    .unwrap();
    assert!(test_support::consume_at(&second, 14).is_ok());
}

#[test]
fn missing_expected_catalog_state_cannot_issue_a_capability() {
    let (operator, evidence, candidate) = fixture();
    assert_eq!(
        test_support::issue_with_missing_expected_state(
            operator,
            evidence,
            &candidate,
            "georef-official",
            "test",
            10,
        )
        .unwrap_err(),
        AuthorizationError::ExpectedActiveSnapshotMismatch
    );
}
