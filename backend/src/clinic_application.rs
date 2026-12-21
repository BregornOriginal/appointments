use std::sync::Arc;

use thiserror::Error;

use crate::{
    clinic::{Clinic, ClinicId, ClinicMembership},
    clinic_authorization::{Permission, authorize_permission},
    clinic_persistence::{ClinicMembershipRepository, ClinicPersistenceError, ClinicRepository},
    identity::UserId,
};

#[derive(Debug, Error)]
pub enum ClinicApplicationError {
    #[error("resource not found")]
    NotFound,
    #[error("operation forbidden")]
    Forbidden,
    #[error("validation failed")]
    Validation(String),
    #[error("business conflict")]
    BusinessConflict,
    #[error("concurrency conflict")]
    Concurrency(#[source] ClinicPersistenceError),
    #[error("persistence failure")]
    Persistence(#[source] ClinicPersistenceError),
}

impl From<ClinicPersistenceError> for ClinicApplicationError {
    fn from(error: ClinicPersistenceError) -> Self {
        match error {
            ClinicPersistenceError::NotFound => Self::NotFound,
            ClinicPersistenceError::LastActiveOwner => Self::BusinessConflict,
            error @ ClinicPersistenceError::Concurrency { .. } => Self::Concurrency(error),
            other => Self::Persistence(other),
        }
    }
}

pub trait GuardedMembershipMutationPort: Send + Sync {
    fn change<'a>(
        &'a self,
        actor_user_id: UserId,
        proposed: &'a ClinicMembership,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<ClinicMembership, ClinicApplicationError>>
                + Send
                + 'a,
        >,
    >;
}

pub struct ClinicApplicationService {
    clinics: Arc<dyn ClinicRepository>,
    memberships: Arc<dyn ClinicMembershipRepository>,
    guarded_mutations: Arc<dyn GuardedMembershipMutationPort>,
}

impl ClinicApplicationService {
    pub fn new(
        clinics: Arc<dyn ClinicRepository>,
        memberships: Arc<dyn ClinicMembershipRepository>,
        guarded_mutations: Arc<dyn GuardedMembershipMutationPort>,
    ) -> Self {
        Self {
            clinics,
            memberships,
            guarded_mutations,
        }
    }

    pub async fn list_my_memberships(
        &self,
        actor_user_id: UserId,
    ) -> Result<Vec<ClinicMembership>, ClinicApplicationError> {
        self.memberships
            .list_for_user(actor_user_id)
            .await
            .map_err(ClinicApplicationError::from)
    }

    pub async fn read_authorized_clinic(
        &self,
        actor_user_id: UserId,
        clinic_id: ClinicId,
    ) -> Result<Clinic, ClinicApplicationError> {
        let membership = self
            .memberships
            .get(clinic_id, actor_user_id)
            .await
            .map_err(ClinicApplicationError::from)?;
        authorize_permission(
            actor_user_id,
            clinic_id,
            membership.as_ref(),
            Permission::ReadClinic,
        )
        .map_err(|_| ClinicApplicationError::NotFound)?;
        self.clinics
            .get_by_id(clinic_id)
            .await
            .map_err(ClinicApplicationError::from)?
            .ok_or(ClinicApplicationError::NotFound)
    }

    pub async fn clinic_exists(&self, clinic_id: ClinicId) -> Result<bool, ClinicApplicationError> {
        self.clinics
            .get_by_id(clinic_id)
            .await
            .map(|clinic| clinic.is_some())
            .map_err(ClinicApplicationError::from)
    }

    pub async fn list_authorized_clinic_memberships(
        &self,
        actor_user_id: UserId,
        clinic_id: ClinicId,
    ) -> Result<Vec<ClinicMembership>, ClinicApplicationError> {
        let membership = self
            .memberships
            .get(clinic_id, actor_user_id)
            .await
            .map_err(ClinicApplicationError::from)?;
        authorize_permission(
            actor_user_id,
            clinic_id,
            membership.as_ref(),
            Permission::ReadClinic,
        )
        .map_err(|_| ClinicApplicationError::NotFound)?;
        authorize_permission(
            actor_user_id,
            clinic_id,
            membership.as_ref(),
            Permission::ListClinicMemberships,
        )
        .map_err(|_| ClinicApplicationError::Forbidden)?;
        self.memberships
            .list_for_clinic(clinic_id)
            .await
            .map_err(ClinicApplicationError::from)
    }

    pub async fn change_membership(
        &self,
        actor_user_id: UserId,
        proposed: ClinicMembership,
    ) -> Result<ClinicMembership, ClinicApplicationError> {
        self.guarded_mutations
            .change(actor_user_id, &proposed)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clinic::{ClinicName, ClinicPublicationStatus, ClinicSlug, ClinicTimezone};
    use crate::clinic_persistence::RepositoryFuture;
    use std::sync::Mutex;
    use uuid::Uuid;

    fn clinic_id() -> ClinicId {
        ClinicId::new(Uuid::from_u128(1))
    }
    fn actor_id() -> UserId {
        UserId::new(Uuid::from_u128(2))
    }
    fn clinic() -> Clinic {
        Clinic::rehydrate(
            clinic_id(),
            ClinicName::try_from("Centro").unwrap(),
            ClinicSlug::try_from("centro").unwrap(),
            ClinicTimezone::try_from("UTC").unwrap(),
            ClinicPublicationStatus::Draft,
            chrono::Utc::now(),
        )
    }
    fn owner() -> ClinicMembership {
        ClinicMembership::new(
            clinic_id(),
            actor_id(),
            vec![crate::clinic::ClinicRole::Owner],
            crate::clinic::MembershipStatus::Active,
        )
        .unwrap()
    }

    struct Memberships {
        seen: Mutex<Vec<(ClinicId, UserId)>>,
        value: Option<ClinicMembership>,
        list_for_clinic_calls: Mutex<usize>,
    }
    impl crate::clinic_persistence::ClinicMembershipRepository for Memberships {
        fn get<'a>(
            &'a self,
            clinic: ClinicId,
            user: UserId,
        ) -> RepositoryFuture<'a, Option<ClinicMembership>> {
            self.seen.lock().unwrap().push((clinic, user));
            let value = self.value.clone();
            Box::pin(async move { Ok(value) })
        }
        fn list_for_clinic<'a>(
            &'a self,
            _: ClinicId,
        ) -> RepositoryFuture<'a, Vec<ClinicMembership>> {
            *self.list_for_clinic_calls.lock().unwrap() += 1;
            Box::pin(async { Ok(Vec::new()) })
        }
        fn list_for_user<'a>(
            &'a self,
            user: UserId,
        ) -> RepositoryFuture<'a, Vec<ClinicMembership>> {
            self.seen
                .lock()
                .unwrap()
                .push((ClinicId::new(Uuid::nil()), user));
            Box::pin(async { Ok(Vec::new()) })
        }
        fn save<'a>(&'a self, _: &'a ClinicMembership) -> RepositoryFuture<'a, ()> {
            Box::pin(async { panic!("unguarded save must not be called") })
        }
    }
    struct Clinics;
    impl crate::clinic_persistence::ClinicRepository for Clinics {
        fn get_by_id<'a>(&'a self, _: ClinicId) -> RepositoryFuture<'a, Option<Clinic>> {
            Box::pin(async { Ok(Some(clinic())) })
        }
        fn get_by_slug<'a>(&'a self, _: &'a str) -> RepositoryFuture<'a, Option<Clinic>> {
            Box::pin(async { Ok(None) })
        }
        fn save<'a>(&'a self, _: &'a Clinic) -> RepositoryFuture<'a, Clinic> {
            Box::pin(async { Ok(clinic()) })
        }
    }
    struct Port {
        calls: Mutex<Vec<UserId>>,
    }
    impl GuardedMembershipMutationPort for Port {
        fn change<'a>(
            &'a self,
            actor: UserId,
            proposed: &'a ClinicMembership,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<Output = Result<ClinicMembership, ClinicApplicationError>>
                    + Send
                    + 'a,
            >,
        > {
            self.calls.lock().unwrap().push(actor);
            let result = proposed.clone();
            Box::pin(async move { Ok(result) })
        }
    }

    #[tokio::test]
    async fn list_my_memberships_uses_actor_identity() {
        let memberships = Arc::new(Memberships {
            seen: Mutex::new(Vec::new()),
            value: None,
            list_for_clinic_calls: Mutex::new(0),
        });
        let service = ClinicApplicationService::new(
            Arc::new(Clinics),
            memberships.clone(),
            Arc::new(Port {
                calls: Mutex::new(Vec::new()),
            }),
        );
        service.list_my_memberships(actor_id()).await.unwrap();
        assert_eq!(memberships.seen.lock().unwrap()[0].1, actor_id());
    }

    #[tokio::test]
    async fn read_authorized_clinic_succeeds() {
        let memberships = Arc::new(Memberships {
            seen: Mutex::new(Vec::new()),
            value: Some(owner()),
            list_for_clinic_calls: Mutex::new(0),
        });
        let service = ClinicApplicationService::new(
            Arc::new(Clinics),
            memberships.clone(),
            Arc::new(Port {
                calls: Mutex::new(Vec::new()),
            }),
        );
        assert_eq!(
            service
                .read_authorized_clinic(actor_id(), clinic_id())
                .await
                .unwrap()
                .id(),
            clinic_id()
        );
    }

    #[tokio::test]
    async fn invisible_clinic_returns_not_found_and_does_not_list_targets() {
        let memberships = Arc::new(Memberships {
            seen: Mutex::new(Vec::new()),
            value: None,
            list_for_clinic_calls: Mutex::new(0),
        });
        let service = ClinicApplicationService::new(
            Arc::new(Clinics),
            memberships.clone(),
            Arc::new(Port {
                calls: Mutex::new(Vec::new()),
            }),
        );
        assert!(matches!(
            service
                .list_authorized_clinic_memberships(actor_id(), clinic_id())
                .await,
            Err(ClinicApplicationError::NotFound)
        ));
        assert_eq!(*memberships.list_for_clinic_calls.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn inactive_actor_listing_returns_not_found() {
        let actor = ClinicMembership::new(
            clinic_id(),
            actor_id(),
            vec![],
            crate::clinic::MembershipStatus::Inactive,
        )
        .unwrap();
        let memberships = Arc::new(Memberships {
            seen: Mutex::new(Vec::new()),
            value: Some(actor),
            list_for_clinic_calls: Mutex::new(0),
        });
        let service = ClinicApplicationService::new(
            Arc::new(Clinics),
            memberships.clone(),
            Arc::new(Port {
                calls: Mutex::new(Vec::new()),
            }),
        );
        assert!(matches!(
            service
                .list_authorized_clinic_memberships(actor_id(), clinic_id())
                .await,
            Err(ClinicApplicationError::NotFound)
        ));
        assert_eq!(*memberships.list_for_clinic_calls.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn cross_clinic_actor_listing_returns_not_found() {
        let actor = ClinicMembership::new(
            ClinicId::new(Uuid::from_u128(9)),
            actor_id(),
            vec![crate::clinic::ClinicRole::Secretary],
            crate::clinic::MembershipStatus::Active,
        )
        .unwrap();
        let memberships = Arc::new(Memberships {
            seen: Mutex::new(Vec::new()),
            value: Some(actor),
            list_for_clinic_calls: Mutex::new(0),
        });
        let service = ClinicApplicationService::new(
            Arc::new(Clinics),
            memberships.clone(),
            Arc::new(Port {
                calls: Mutex::new(Vec::new()),
            }),
        );
        assert!(matches!(
            service
                .list_authorized_clinic_memberships(actor_id(), clinic_id())
                .await,
            Err(ClinicApplicationError::NotFound)
        ));
        assert_eq!(*memberships.list_for_clinic_calls.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn professional_listing_returns_forbidden() {
        let actor = ClinicMembership::new(
            clinic_id(),
            actor_id(),
            vec![crate::clinic::ClinicRole::Professional],
            crate::clinic::MembershipStatus::Active,
        )
        .unwrap();
        let memberships = Arc::new(Memberships {
            seen: Mutex::new(Vec::new()),
            value: Some(actor),
            list_for_clinic_calls: Mutex::new(0),
        });
        let service = ClinicApplicationService::new(
            Arc::new(Clinics),
            memberships.clone(),
            Arc::new(Port {
                calls: Mutex::new(Vec::new()),
            }),
        );
        assert!(matches!(
            service
                .list_authorized_clinic_memberships(actor_id(), clinic_id())
                .await,
            Err(ClinicApplicationError::Forbidden)
        ));
        assert_eq!(*memberships.list_for_clinic_calls.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn secretary_listing_succeeds() {
        let actor = ClinicMembership::new(
            clinic_id(),
            actor_id(),
            vec![crate::clinic::ClinicRole::Secretary],
            crate::clinic::MembershipStatus::Active,
        )
        .unwrap();
        let memberships = Arc::new(Memberships {
            seen: Mutex::new(Vec::new()),
            value: Some(actor),
            list_for_clinic_calls: Mutex::new(0),
        });
        let service = ClinicApplicationService::new(
            Arc::new(Clinics),
            memberships.clone(),
            Arc::new(Port {
                calls: Mutex::new(Vec::new()),
            }),
        );
        assert!(
            service
                .list_authorized_clinic_memberships(actor_id(), clinic_id())
                .await
                .is_ok()
        );
        assert_eq!(*memberships.list_for_clinic_calls.lock().unwrap(), 1);
    }

    #[test]
    fn validation_error_has_safe_public_message() {
        let error = ClinicApplicationError::Validation("secret database detail".into());
        assert_eq!(error.to_string(), "validation failed");
    }

    #[test]
    fn repository_failure_is_not_authorization_denial() {
        let error = ClinicApplicationError::from(
            crate::clinic_persistence::ClinicPersistenceError::Database(sqlx::Error::RowNotFound),
        );
        assert!(matches!(error, ClinicApplicationError::Persistence(_)));
        assert_ne!(error.to_string(), "operation forbidden");
    }

    #[test]
    fn secretary_mutation_denied_before_self_modification_details() {
        let actor = ClinicMembership::new(
            clinic_id(),
            actor_id(),
            vec![crate::clinic::ClinicRole::Secretary],
            crate::clinic::MembershipStatus::Active,
        )
        .unwrap();
        let target = actor.clone();
        let result = crate::clinic_authorization::authorize_membership_change(
            actor_id(),
            clinic_id(),
            Some(&actor),
            Some(&target),
            &target,
        );
        assert!(matches!(
            result,
            Err(crate::clinic_authorization::AuthorizationPolicyError::Denied)
        ));
    }

    #[tokio::test]
    async fn change_membership_delegates_to_guarded_port() {
        let port = Arc::new(Port {
            calls: Mutex::new(Vec::new()),
        });
        let service = ClinicApplicationService::new(
            Arc::new(Clinics),
            Arc::new(Memberships {
                seen: Mutex::new(Vec::new()),
                value: None,
                list_for_clinic_calls: Mutex::new(0),
            }),
            port.clone(),
        );
        let target = ClinicMembership::new(
            clinic_id(),
            UserId::new(Uuid::from_u128(3)),
            vec![crate::clinic::ClinicRole::Secretary],
            crate::clinic::MembershipStatus::Active,
        )
        .unwrap();
        service.change_membership(actor_id(), target).await.unwrap();
        assert_eq!(port.calls.lock().unwrap().as_slice(), &[actor_id()]);
    }

    #[test]
    fn concurrency_error_preserves_source_category_and_safe_message() {
        let source = sqlx::Error::RowNotFound;
        let error = ClinicApplicationError::from(
            crate::clinic_persistence::ClinicPersistenceError::Concurrency {
                source,
                constraint: None,
            },
        );
        assert!(matches!(&error, ClinicApplicationError::Concurrency(_)));
        let source = std::error::Error::source(&error).expect("concurrency source");
        let persistence = source
            .downcast_ref::<crate::clinic_persistence::ClinicPersistenceError>()
            .expect("retained persistence source");
        let nested = match persistence {
            crate::clinic_persistence::ClinicPersistenceError::Concurrency { source, .. } => source,
            other => panic!("unexpected source: {other:?}"),
        };
        assert!(matches!(nested, sqlx::Error::RowNotFound));
        assert_eq!(error.to_string(), "concurrency conflict");
    }
}
