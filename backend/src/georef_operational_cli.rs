//! Narrow operational facade for the separate `bookflow-georef` binary target.
use std::{future::Future, path::Path};

use sqlx::PgPool;
use sqlx::Row;
use uuid::Uuid;

use crate::{
    auth::AuthConfig,
    georef_academic_evidence::{self, ApprovedAcademicBaselineEvidence},
    georef_cli_auth,
    georef_provisioning_persistence::{self, LocalTarget},
    georef_transaction::{AdmissionResult, TransactionOutcome, TransactionPhase},
    georef_transaction_sqlx::{self, AcademicRecoveryError, SqlxExecutionBoundary},
    georef_validation::INITIAL_SNAPSHOT_ID,
    identity::IdentityRepository,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationalOutcome {
    PlanValidated {
        active_snapshot_id: Option<String>,
        maximum_sequence: Option<i64>,
    },
    AdmissionCommitted,
    AdmissionNoOp,
    RecoveryCommitted,
    RecoveryNoOp,
    RecoveryNotCommitted,
    RecoveryInconclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationalFailure {
    InvalidInput,
    Evidence,
    Target,
    Authentication,
    Authorization,
    Inconclusive,
    IssuanceUnresolved,
    ConsumptionUncertain { attempt_id: Uuid },
    DispatchUncertain { attempt_id: Uuid },
    ReconciliationUncertain { attempt_id: Uuid },
    Technical,
}

pub struct OperationalRequest<'a> {
    pub pool: &'a PgPool,
    pub root: &'a Path,
    pub alias: &'a str,
    pub snapshot: &'a str,
    pub database_url: &'a str,
}

async fn complete_apply<I, C, Consume, ConsumeFuture, Dispatch, DispatchFuture>(
    issued: Result<I, OperationalFailure>,
    identifier: impl FnOnce(&I) -> Uuid,
    report_attempt: impl FnOnce(Uuid),
    consume: Consume,
    dispatch: Dispatch,
) -> Result<OperationalOutcome, OperationalFailure>
where
    Consume: FnOnce(I, Uuid) -> ConsumeFuture,
    ConsumeFuture: Future<Output = Result<C, OperationalFailure>>,
    Dispatch: FnOnce(C, Uuid) -> DispatchFuture,
    DispatchFuture: Future<Output = Result<OperationalOutcome, OperationalFailure>>,
{
    let issued = issued?;
    let attempt_id = identifier(&issued);
    report_attempt(attempt_id);
    let consumed = consume(issued, attempt_id).await?;
    dispatch(consumed, attempt_id).await
}

async fn prepare_apply<
    A,
    W,
    I,
    Authenticate,
    AuthenticateFuture,
    Authorize,
    AuthorizeFuture,
    Capture,
    CaptureFuture,
    Issue,
    IssueFuture,
>(
    authenticate: Authenticate,
    authorize: Authorize,
    capture: Capture,
    issue: Issue,
) -> Result<I, OperationalFailure>
where
    Authenticate: FnOnce() -> AuthenticateFuture,
    AuthenticateFuture: Future<Output = Result<A, OperationalFailure>>,
    Authorize: FnOnce(A) -> AuthorizeFuture,
    AuthorizeFuture: Future<Output = Result<A, OperationalFailure>>,
    Capture: FnOnce() -> CaptureFuture,
    CaptureFuture: Future<Output = Result<W, OperationalFailure>>,
    Issue: FnOnce(A, W) -> IssueFuture,
    IssueFuture: Future<Output = Result<I, OperationalFailure>>,
{
    let authorized = authorize(authenticate().await?).await?;
    let witness = capture().await?;
    issue(authorized, witness).await
}

fn evidence(
    root: &Path,
    alias: &str,
    snapshot: &str,
) -> Result<ApprovedAcademicBaselineEvidence, OperationalFailure> {
    if alias != "bookflow-demo" || snapshot != INITIAL_SNAPSHOT_ID {
        return Err(OperationalFailure::InvalidInput);
    }
    georef_academic_evidence::verify_approved_local_baseline(root, alias)
        .map_err(|_| OperationalFailure::Evidence)
}

fn target(alias: &str, database_url: &str) -> Result<LocalTarget, OperationalFailure> {
    LocalTarget::from_configuration(alias, "bookflow-demo", database_url)
        .map_err(|_| OperationalFailure::Target)
}

pub async fn plan(
    pool: &PgPool,
    root: &Path,
    alias: &str,
    snapshot: &str,
    database_url: &str,
) -> Result<OperationalOutcome, OperationalFailure> {
    let _evidence = evidence(root, alias, snapshot)?;
    target(alias, database_url)?
        .verify(pool)
        .await
        .map_err(|_| OperationalFailure::Target)?;
    let row = sqlx::query("SELECT active_snapshot_id,(SELECT max(admission_sequence) FROM georef_snapshots) AS maximum_sequence FROM georef_catalog_state WHERE singleton=TRUE")
        .fetch_one(pool).await.map_err(|_| OperationalFailure::Technical)?;
    Ok(OperationalOutcome::PlanValidated {
        active_snapshot_id: row
            .try_get("active_snapshot_id")
            .map_err(|_| OperationalFailure::Technical)?,
        maximum_sequence: row
            .try_get("maximum_sequence")
            .map_err(|_| OperationalFailure::Technical)?,
    })
}

pub async fn apply(
    request: &OperationalRequest<'_>,
    auth: &AuthConfig,
    identities: &dyn IdentityRepository,
    display_authorization_url: impl FnOnce(&str),
    report_attempt: impl FnOnce(Uuid),
) -> Result<OperationalOutcome, OperationalFailure> {
    let evidence = evidence(request.root, request.alias, request.snapshot)?;
    let target = target(request.alias, request.database_url)?;
    target
        .verify(request.pool)
        .await
        .map_err(|_| OperationalFailure::Target)?;
    let issuance_evidence = &evidence;
    let issuance_target = &target;
    let issued = prepare_apply(
        || async {
            georef_cli_auth::authenticate(auth, identities, display_authorization_url)
                .await
                .map_err(|_| OperationalFailure::Authentication)
        },
        |(authenticated, actor)| async move {
            georef_provisioning_persistence::verify_active_operator(
                request.pool,
                actor,
                &authenticated.external,
            )
            .await
            .map_err(|error| match error {
                georef_provisioning_persistence::ProvisioningError::Forbidden => {
                    OperationalFailure::Authorization
                }
                _ => OperationalFailure::Technical,
            })?;
            Ok((authenticated, actor))
        },
        || async {
            georef_transaction_sqlx::capture_academic_witness(request.pool.clone(), &evidence)
                .await
                .map_err(|_| OperationalFailure::Technical)
        },
        |(authenticated, actor), witness| async move {
            georef_provisioning_persistence::issue(
                request.pool,
                actor,
                &authenticated.external,
                issuance_evidence,
                issuance_target,
                &witness,
            )
            .await
            .map_err(|error| match error {
                georef_provisioning_persistence::ProvisioningError::Forbidden => {
                    OperationalFailure::Authorization
                }
                georef_provisioning_persistence::ProvisioningError::Database => {
                    OperationalFailure::IssuanceUnresolved
                }
                _ => OperationalFailure::Technical,
            })
        },
    )
    .await;
    complete_apply(
        issued,
        |issued| issued.attempt_id(),
        report_attempt,
        |issued, attempt_id| async move {
            georef_provisioning_persistence::consume(request.pool, issued)
                .await
                .map_err(|error| match error {
                    georef_provisioning_persistence::ProvisioningError::Forbidden => {
                        OperationalFailure::Authorization
                    }
                    _ => OperationalFailure::ConsumptionUncertain { attempt_id },
                })
        },
        |consumed, attempt_id| async move {
            let result = SqlxExecutionBoundary::new(request.pool.clone())
                .admit_academic_once(consumed, &evidence, &target)
                .await
                .map_err(|error| {
                    if error.outcome == TransactionOutcome::Uncertain {
                        OperationalFailure::DispatchUncertain { attempt_id }
                    } else {
                        OperationalFailure::Technical
                    }
                })?;
            match result {
                AdmissionResult::Confirmed(confirmed) => match confirmed.decision {
                    crate::georef_admission::AdmissionDecision::NoOp => {
                        Ok(OperationalOutcome::AdmissionNoOp)
                    }
                    _ => Ok(OperationalOutcome::AdmissionCommitted),
                },
            }
        },
    )
    .await
}

pub async fn reconcile(
    request: &OperationalRequest<'_>,
    attempt_id: Uuid,
    auth: &AuthConfig,
    identities: &dyn IdentityRepository,
    display_authorization_url: impl FnOnce(&str),
) -> Result<OperationalOutcome, OperationalFailure> {
    let evidence = evidence(request.root, request.alias, request.snapshot)?;
    let target = target(request.alias, request.database_url)?;
    target
        .verify(request.pool)
        .await
        .map_err(|_| OperationalFailure::Target)?;
    let classification = SqlxExecutionBoundary::new(request.pool.clone())
        .reconcile_academic_once(
            attempt_id,
            &evidence,
            &target,
            auth,
            identities,
            display_authorization_url,
        )
        .await
        .map_err(|error| recovery_failure(error, attempt_id))?;
    Ok(match classification {
        georef_provisioning_persistence::RecoveryClassification::ConfirmedCommit => {
            OperationalOutcome::RecoveryCommitted
        }
        georef_provisioning_persistence::RecoveryClassification::ConfirmedNoOp => {
            OperationalOutcome::RecoveryNoOp
        }
        georef_provisioning_persistence::RecoveryClassification::ConfirmedNotCommitted => {
            OperationalOutcome::RecoveryNotCommitted
        }
        georef_provisioning_persistence::RecoveryClassification::Inconclusive => {
            OperationalOutcome::RecoveryInconclusive
        }
    })
}

fn recovery_failure(error: AcademicRecoveryError, attempt_id: Uuid) -> OperationalFailure {
    match error {
        AcademicRecoveryError::Authentication(_) => OperationalFailure::Authentication,
        AcademicRecoveryError::Provisioning(
            georef_provisioning_persistence::ProvisioningError::Forbidden,
        ) => OperationalFailure::Authorization,
        AcademicRecoveryError::Provisioning(
            georef_provisioning_persistence::ProvisioningError::Target,
        ) => OperationalFailure::Target,
        AcademicRecoveryError::Provisioning(
            georef_provisioning_persistence::ProvisioningError::Witness,
        ) => OperationalFailure::Inconclusive,
        AcademicRecoveryError::Uncertain { attempt_id } => {
            OperationalFailure::ReconciliationUncertain { attempt_id }
        }
        AcademicRecoveryError::Technical(failure)
            if failure.phase == TransactionPhase::ConnectionDisposal =>
        {
            OperationalFailure::ReconciliationUncertain { attempt_id }
        }
        _ => OperationalFailure::Technical,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{ExternalIdentity, IdentityError, ProvisionedIdentity, UserId};
    use std::sync::{Arc, Mutex};
    use std::{collections::HashMap, future::Future, pin::Pin};

    struct NoIdentityCalls;
    impl IdentityRepository for NoIdentityCalls {
        fn find_user_id<'a>(
            &'a self,
            _identity: &'a ExternalIdentity,
        ) -> Pin<Box<dyn Future<Output = Result<Option<UserId>, IdentityError>> + Send + 'a>>
        {
            panic!("invalid preflight reached identity mapping")
        }
        fn provision_identity<'a>(
            &'a self,
            _identity: &'a ExternalIdentity,
        ) -> Pin<Box<dyn Future<Output = Result<ProvisionedIdentity, IdentityError>> + Send + 'a>>
        {
            panic!("provisioning must never be reached")
        }
    }

    #[tokio::test]
    async fn invalid_preflight_does_not_reach_authentication_or_issuance() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@127.0.0.1:1/unused")
            .unwrap();
        let auth = AuthConfig {
            keys: Arc::new(HashMap::new()),
            issuer: String::new(),
            audience: String::new(),
            discovery_url: String::new(),
            provider: None,
            auth_allow_http: false,
            auth_allowed_jwks_origin: None,
        };
        let root = Path::new("missing-approved-artifacts");
        let request = OperationalRequest {
            pool: &pool,
            root,
            alias: "bookflow-demo",
            snapshot: INITIAL_SNAPSHOT_ID,
            database_url: "postgres://unused:unused@127.0.0.1:1/unused",
        };
        assert_eq!(
            plan(
                &pool,
                root,
                request.alias,
                request.snapshot,
                request.database_url
            )
            .await,
            Err(OperationalFailure::Evidence)
        );
        assert_eq!(
            apply(
                &request,
                &auth,
                &NoIdentityCalls,
                |_| panic!("authentication must not start"),
                |_| panic!("attempt must not be issued")
            )
            .await,
            Err(OperationalFailure::Evidence)
        );
        let wrong_target = OperationalRequest {
            alias: "other",
            root: Path::new("data/georef"),
            ..request
        };
        assert_eq!(
            apply(
                &wrong_target,
                &auth,
                &NoIdentityCalls,
                |_| panic!("authentication must not start"),
                |_| panic!("attempt must not be issued")
            )
            .await,
            Err(OperationalFailure::InvalidInput)
        );
    }

    #[tokio::test]
    async fn authentication_and_authorization_failures_stop_issuance() {
        for failure in [
            OperationalFailure::Authentication,
            OperationalFailure::Authorization,
        ] {
            let events = Arc::new(Mutex::new(Vec::new()));
            let authenticating = Arc::clone(&events);
            let authorizing = Arc::clone(&events);
            let capturing = Arc::clone(&events);
            let issuing = Arc::clone(&events);
            let result = prepare_apply(
                move || async move {
                    authenticating.lock().unwrap().push("authenticated");
                    if failure == OperationalFailure::Authentication {
                        Err(failure)
                    } else {
                        Ok(())
                    }
                },
                move |_| async move {
                    authorizing.lock().unwrap().push("authorized");
                    Err::<(), _>(failure)
                },
                move || async move {
                    capturing.lock().unwrap().push("captured");
                    Ok(())
                },
                move |_, _| async move {
                    issuing.lock().unwrap().push("issued");
                    Ok(())
                },
            )
            .await;
            assert_eq!(result, Err(failure));
            assert_eq!(
                *events.lock().unwrap(),
                if failure == OperationalFailure::Authentication {
                    &["authenticated"][..]
                } else {
                    &["authenticated", "authorized"][..]
                }
            );
        }
    }

    #[tokio::test]
    async fn successful_preparation_authenticates_authorizes_captures_then_issues() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let authenticating = Arc::clone(&events);
        let authorizing = Arc::clone(&events);
        let capturing = Arc::clone(&events);
        let issuing = Arc::clone(&events);
        let result = prepare_apply(
            move || async move {
                authenticating.lock().unwrap().push("authenticated");
                Ok(())
            },
            move |_| async move {
                authorizing.lock().unwrap().push("authorized");
                Ok(())
            },
            move || async move {
                capturing.lock().unwrap().push("captured");
                Ok(())
            },
            move |_, _| async move {
                issuing.lock().unwrap().push("issued");
                Ok(())
            },
        )
        .await;
        assert_eq!(result, Ok(()));
        assert_eq!(
            *events.lock().unwrap(),
            ["authenticated", "authorized", "captured", "issued"]
        );
    }

    #[tokio::test]
    async fn apply_reports_before_single_consume_and_dispatch() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let id = Uuid::new_v4();
        let reported = Arc::clone(&events);
        let consuming = Arc::clone(&events);
        let dispatching = Arc::clone(&events);
        let result = complete_apply(
            Ok(id),
            |value| *value,
            move |_| reported.lock().unwrap().push("reported"),
            move |_, _| async move {
                consuming.lock().unwrap().push("consumed");
                Ok(())
            },
            move |_, _| async move {
                dispatching.lock().unwrap().push("dispatched");
                Ok(OperationalOutcome::AdmissionCommitted)
            },
        )
        .await;
        assert_eq!(result, Ok(OperationalOutcome::AdmissionCommitted));
        assert_eq!(
            *events.lock().unwrap(),
            ["reported", "consumed", "dispatched"]
        );
    }

    #[tokio::test]
    async fn uncertain_issuance_and_consumption_do_not_dispatch() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let reporting = Arc::clone(&calls);
        let consuming = Arc::clone(&calls);
        let dispatching = Arc::clone(&calls);
        let result = complete_apply::<Uuid, (), _, _, _, _>(
            Err(OperationalFailure::IssuanceUnresolved),
            |value| *value,
            move |_| reporting.lock().unwrap().push("reported"),
            move |_, _| async move {
                consuming.lock().unwrap().push("consumed");
                Ok(())
            },
            move |_, _| async move {
                dispatching.lock().unwrap().push("dispatched");
                Ok(OperationalOutcome::AdmissionCommitted)
            },
        )
        .await;
        assert_eq!(result, Err(OperationalFailure::IssuanceUnresolved));
        assert!(calls.lock().unwrap().is_empty());
        let id = Uuid::new_v4();
        let reporting = Arc::clone(&calls);
        let consuming = Arc::clone(&calls);
        let dispatching = Arc::clone(&calls);
        let result = complete_apply::<Uuid, (), _, _, _, _>(
            Ok(id),
            |value| *value,
            move |_| reporting.lock().unwrap().push("reported"),
            move |_, _| async move {
                consuming.lock().unwrap().push("consumed");
                Err(OperationalFailure::ConsumptionUncertain { attempt_id: id })
            },
            move |_, _| async move {
                dispatching.lock().unwrap().push("dispatched");
                Ok(OperationalOutcome::AdmissionCommitted)
            },
        )
        .await;
        assert_eq!(
            result,
            Err(OperationalFailure::ConsumptionUncertain { attempt_id: id })
        );
        assert_eq!(*calls.lock().unwrap(), ["reported", "consumed"]);
    }

    #[tokio::test]
    async fn uncertain_dispatch_retains_the_original_attempt_without_retry() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let id = Uuid::new_v4();
        let reporting = Arc::clone(&calls);
        let consuming = Arc::clone(&calls);
        let dispatching = Arc::clone(&calls);
        let result = complete_apply(
            Ok(id),
            |value| *value,
            move |_| reporting.lock().unwrap().push("reported"),
            move |_, _| async move {
                consuming.lock().unwrap().push("consumed");
                Ok(())
            },
            move |_, _| async move {
                dispatching.lock().unwrap().push("dispatched");
                Err(OperationalFailure::DispatchUncertain { attempt_id: id })
            },
        )
        .await;
        assert_eq!(
            result,
            Err(OperationalFailure::DispatchUncertain { attempt_id: id })
        );
        assert_eq!(
            *calls.lock().unwrap(),
            ["reported", "consumed", "dispatched"]
        );
    }

    #[test]
    fn inconsistent_recovery_witness_never_maps_to_confirmed_rollback() {
        let id = Uuid::new_v4();
        assert_eq!(
            recovery_failure(
                AcademicRecoveryError::Provisioning(
                    georef_provisioning_persistence::ProvisioningError::Witness
                ),
                id
            ),
            OperationalFailure::Inconclusive
        );
        assert_eq!(
            recovery_failure(AcademicRecoveryError::Uncertain { attempt_id: id }, id),
            OperationalFailure::ReconciliationUncertain { attempt_id: id }
        );
    }

    #[test]
    fn evidence_scope_and_artifacts_are_bound_before_operations() {
        let root = Path::new("data/georef");
        assert!(evidence(root, "bookflow-demo", INITIAL_SNAPSHOT_ID).is_ok());
        assert_eq!(
            evidence(root, "other", INITIAL_SNAPSHOT_ID).err(),
            Some(OperationalFailure::InvalidInput)
        );
        assert_eq!(
            evidence(root, "bookflow-demo", "other").err(),
            Some(OperationalFailure::InvalidInput)
        );
        assert_eq!(
            evidence(
                Path::new("missing-approved-artifacts"),
                "bookflow-demo",
                INITIAL_SNAPSHOT_ID
            )
            .err(),
            Some(OperationalFailure::Evidence)
        );
    }
}
