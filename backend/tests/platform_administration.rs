use std::sync::Arc;

use bookflow_backend::{
    clinic::{ClinicMembership, ClinicPublicationStatus, ClinicRole, MembershipStatus},
    clinic_application::ClinicApplicationService,
    clinic_persistence::{
        PostgresClinicMembershipRepository, PostgresClinicRepository,
        PostgresGuardedMembershipMutationAdapter,
    },
    global_authority_application::GlobalAuthorityApplicationService,
    identity::UserId,
    platform_administration::{PlatformAdministrationError, PlatformAdministrationService},
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn db() -> Db {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let (prefix, _) = url.rsplit_once('/').unwrap();
    let name = format!("bookflow_platform_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .connect(&format!("{prefix}/postgres"))
        .await
        .unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&format!("{prefix}/{name}"))
        .await
        .unwrap();
    sqlx::migrate!().run(&pool).await.unwrap();
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES('platform-test',1,1,repeat('a',64),repeat('b',64))").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO geographic_provinces(id,name,source,snapshot_id) VALUES('06','Test Province','test','platform-test')").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO geographic_localities(id,province_id,name,category,source,last_seen_snapshot_id) VALUES('06049050','06','Test Locality','localidad','test','platform-test')").execute(&pool).await.unwrap();
    Db { pool, admin, name }
}

async fn cleanup(db: Db) {
    db.pool.close().await;
    sqlx::query(&format!("DROP DATABASE {} WITH (FORCE)", db.name))
        .execute(&db.admin)
        .await
        .unwrap();
    db.admin.close().await;
}

async fn user(pool: &PgPool, id: u128, linked: bool) -> UserId {
    let id = Uuid::from_u128(id);
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    if linked {
        sqlx::query(
            "INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('issuer',$1,$2)",
        )
        .bind(format!("subject-{id}"))
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    }
    UserId::new(id)
}

async fn administrator(pool: &PgPool, id: UserId) {
    GlobalAuthorityApplicationService::new(pool.clone())
        .grant(id, "bootstrap")
        .await
        .unwrap();
}

async fn hold_coordination(pool: &PgPool) -> (sqlx::Transaction<'_, sqlx::Postgres>, i32) {
    let mut tx = pool.begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
        .execute(&mut *tx)
        .await
        .unwrap();
    (tx, pid)
}

async fn wait_for_waiters(pool: &PgPool, pid: i32, pattern: &str, expected: i64) {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock' AND query LIKE $1 AND $2 = ANY(pg_blocking_pids(pid))")
                .bind(pattern)
                .bind(pid)
                .fetch_one(pool)
                .await
                .unwrap();
            if count >= expected { return; }
            tokio::task::yield_now().await;
        }
    }).await.unwrap();
}

async fn wait_for_tasks<T>(tasks: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(std::time::Duration::from_secs(5), tasks)
        .await
        .expect("concurrent production tasks did not finish")
}

#[tokio::test]
async fn platform_administration_authorizes_and_transacts_clinic_lifecycle_and_ownership() {
    let db = db().await;
    let admin = user(&db.pool, 1, true).await;
    let owner = user(&db.pool, 2, true).await;
    let clinic_owner_only = user(&db.pool, 3, true).await;
    administrator(&db.pool, admin).await;
    let service = PlatformAdministrationService::new(db.pool.clone());
    assert!(matches!(
        service.list_clinics(owner).await,
        Err(PlatformAdministrationError::Forbidden)
    ));
    let clinic = service
        .create_clinic(
            admin,
            "Transactional Clinic",
            "transactional-clinic",
            "UTC",
            "06",
            "06049050",
        )
        .await
        .unwrap();
    assert_eq!(clinic.publication_status(), ClinicPublicationStatus::Draft);
    let locality: String =
        sqlx::query_scalar("SELECT locality_id FROM clinic_directory_profiles WHERE clinic_id=$1")
            .bind(clinic.id().as_uuid())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(locality, "06049050");
    let profile_audits: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND operation='clinic_directory_profile_replace'")
        .bind(clinic.id().as_uuid()).fetch_one(&db.pool).await.unwrap();
    assert_eq!(profile_audits, 1);
    let profile_state: serde_json::Value = sqlx::query_scalar("SELECT resulting_state FROM clinic_operational_audit WHERE clinic_id=$1 AND operation='clinic_directory_profile_replace'")
        .bind(clinic.id().as_uuid()).fetch_one(&db.pool).await.unwrap();
    assert_eq!(profile_state["locality_id"], "06049050");
    assert_eq!(profile_state["province_id"], "06");
    let creation_audits: i64 = sqlx::query_scalar("SELECT count(*) FROM global_authority_audit WHERE target_clinic_id=$1 AND operation_type='clinic_create'")
        .bind(clinic.id().as_uuid()).fetch_one(&db.pool).await.unwrap();
    assert_eq!(creation_audits, 1);
    assert!(matches!(
        service.publish_clinic(admin, clinic.id()).await,
        Err(PlatformAdministrationError::BusinessConflict(_))
    ));
    assert!(matches!(
        service
            .create_clinic(
                admin,
                "Duplicate",
                "transactional-clinic",
                "UTC",
                "06",
                "06049050"
            )
            .await,
        Err(PlatformAdministrationError::BusinessConflict(_))
    ));
    let assigned = service
        .assign_owner(admin, clinic.id(), owner)
        .await
        .unwrap()
        .unwrap();
    assert!(assigned.roles.contains(&ClinicRole::Owner));
    assert!(
        service
            .assign_owner(admin, clinic.id(), owner)
            .await
            .unwrap()
            .is_none()
    );
    let published = service
        .publish_clinic(admin, clinic.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        published.publication_status(),
        ClinicPublicationStatus::Published
    );
    assert!(
        service
            .publish_clinic(admin, clinic.id())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        service
            .unpublish_clinic(admin, clinic.id())
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        service
            .unpublish_clinic(admin, clinic.id())
            .await
            .unwrap()
            .is_none()
    );
    let owners = service.list_owners(admin, clinic.id()).await.unwrap();
    assert_eq!(owners.len(), 1);
    assert!(
        service
            .assign_owner(admin, clinic.id(), clinic_owner_only)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        service
            .revoke_owner(admin, clinic.id(), owner)
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2 AND status='inactive'").bind(clinic.id().as_uuid()).bind(owner.as_uuid()).fetch_one(&db.pool).await.unwrap(), 1);
    assert!(matches!(
        service
            .revoke_owner(admin, clinic.id(), clinic_owner_only)
            .await,
        Err(PlatformAdministrationError::BusinessConflict(_))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM global_authority_audit WHERE target_clinic_id=$1"
        )
        .bind(clinic.id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        6
    );
    cleanup(db).await;
}

#[tokio::test]
async fn clinic_creation_rejects_invalid_geography_without_writes() {
    let db = db().await;
    let admin = user(&db.pool, 91, true).await;
    let outsider = user(&db.pool, 92, true).await;
    administrator(&db.pool, admin).await;
    let service = PlatformAdministrationService::new(db.pool.clone());
    for (province, locality) in [
        ("", "06049050"),
        ("06", ""),
        ("99", "06049050"),
        ("06", "missing"),
    ] {
        assert!(matches!(
            service
                .create_clinic(admin, "Invalid", "invalid-geo", "UTC", province, locality)
                .await,
            Err(PlatformAdministrationError::Validation(_))
        ));
    }
    assert!(matches!(
        service
            .create_clinic(
                outsider,
                "Forbidden",
                "forbidden-geo",
                "UTC",
                "06",
                "06049050"
            )
            .await,
        Err(PlatformAdministrationError::Forbidden)
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM clinics WHERE slug IN ('invalid-geo','forbidden-geo')"
        )
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        0
    );
    cleanup(db).await;
}

#[tokio::test]
async fn publication_requires_available_assigned_locality() {
    let db = db().await;
    let admin = user(&db.pool, 93, true).await;
    let owner = user(&db.pool, 94, true).await;
    administrator(&db.pool, admin).await;
    let service = PlatformAdministrationService::new(db.pool.clone());
    let clinic = service
        .create_clinic(
            admin,
            "Publish Geography",
            "publish-geography",
            "UTC",
            "06",
            "06049050",
        )
        .await
        .unwrap();
    service
        .assign_owner(admin, clinic.id(), owner)
        .await
        .unwrap();
    sqlx::query("DELETE FROM clinic_directory_profiles WHERE clinic_id=$1")
        .bind(clinic.id().as_uuid())
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(matches!(
        service.publish_clinic(admin, clinic.id()).await,
        Err(PlatformAdministrationError::BusinessConflict(_))
    ));
    sqlx::query(
        "INSERT INTO clinic_directory_profiles(clinic_id,locality_id) VALUES($1,'06049050')",
    )
    .bind(clinic.id().as_uuid())
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) VALUES('platform-retirement',1,2,repeat('c',64),repeat('d',64))").execute(&db.pool).await.unwrap();
    sqlx::query("UPDATE geographic_localities SET available=FALSE, retired_in_snapshot_id='platform-retirement' WHERE id='06049050'").execute(&db.pool).await.unwrap();
    assert!(matches!(
        service
            .create_clinic(
                admin,
                "Retired",
                "retired-geography",
                "UTC",
                "06",
                "06049050"
            )
            .await,
        Err(PlatformAdministrationError::Validation(_))
    ));
    assert!(matches!(
        service.publish_clinic(admin, clinic.id()).await,
        Err(PlatformAdministrationError::BusinessConflict(_))
    ));
    let status: String =
        sqlx::query_scalar("SELECT publication_status::text FROM clinics WHERE id=$1")
            .bind(clinic.id().as_uuid())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(status, "draft");
    cleanup(db).await;
}

#[tokio::test]
async fn platform_audit_failure_rolls_back_creation_and_membership_mutation() {
    let db = db().await;
    let admin = user(&db.pool, 10, true).await;
    let target = user(&db.pool, 11, true).await;
    administrator(&db.pool, admin).await;
    let service = PlatformAdministrationService::new(db.pool.clone());
    sqlx::query("CREATE FUNCTION fail_platform_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION USING ERRCODE='23514', CONSTRAINT='platform_audit_failure'; END; $$;").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_platform_audit_trigger BEFORE INSERT ON global_authority_audit FOR EACH ROW EXECUTE FUNCTION fail_platform_audit();").execute(&db.pool).await.unwrap();
    assert!(matches!(
        service
            .create_clinic(
                admin,
                "Rollback Clinic",
                "rollback-platform",
                "UTC",
                "06",
                "06049050"
            )
            .await,
        Err(PlatformAdministrationError::Persistence(_))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinics WHERE slug='rollback-platform'")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_directory_profiles")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation='clinic_directory_profile_replace'").fetch_one(&db.pool).await.unwrap(), 0);
    sqlx::query("DROP TRIGGER fail_platform_audit_trigger ON global_authority_audit")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_platform_audit()")
        .execute(&db.pool)
        .await
        .unwrap();
    let clinic = service
        .create_clinic(
            admin,
            "Rollback Clinic",
            "rollback-platform",
            "UTC",
            "06",
            "06049050",
        )
        .await
        .unwrap();
    sqlx::query("CREATE FUNCTION fail_platform_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION USING ERRCODE='23514', CONSTRAINT='platform_audit_failure'; END; $$;").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_platform_audit_trigger BEFORE INSERT ON global_authority_audit FOR EACH ROW EXECUTE FUNCTION fail_platform_audit();").execute(&db.pool).await.unwrap();
    assert!(matches!(
        service.assign_owner(admin, clinic.id(), target).await,
        Err(PlatformAdministrationError::Persistence(_))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2"
        )
        .bind(clinic.id().as_uuid())
        .bind(target.as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        0
    );
    sqlx::query("DROP TRIGGER fail_platform_audit_trigger ON global_authority_audit")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_platform_audit()")
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(
        service
            .assign_owner(admin, clinic.id(), target)
            .await
            .unwrap()
            .is_some()
    );
    cleanup(db).await;
}

#[tokio::test]
async fn historical_published_ownerless_clinic_can_be_read_and_unpublished() {
    let db = db().await;
    let admin = user(&db.pool, 20, true).await;
    administrator(&db.pool, admin).await;
    let clinic = Uuid::from_u128(21);
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES($1,'Historical','historical-platform','UTC','published')").bind(clinic).execute(&db.pool).await.unwrap();
    let service = PlatformAdministrationService::new(db.pool.clone());
    let read = service
        .read_clinic(admin, bookflow_backend::clinic::ClinicId::new(clinic))
        .await
        .unwrap();
    assert_eq!(
        read.publication_status(),
        ClinicPublicationStatus::Published
    );
    let updated = service
        .unpublish_clinic(admin, read.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated.publication_status(), ClinicPublicationStatus::Draft);
    cleanup(db).await;
}

#[tokio::test]
async fn platform_owner_lifecycle_preserves_canonical_roles_and_provenance() {
    let db = db().await;
    let admin = user(&db.pool, 30, true).await;
    let target = user(&db.pool, 31, true).await;
    let other_owner = user(&db.pool, 32, true).await;
    let inactive_target = user(&db.pool, 33, true).await;
    administrator(&db.pool, admin).await;
    let service = PlatformAdministrationService::new(db.pool.clone());
    let clinic = service
        .create_clinic(
            admin,
            "Roles Clinic",
            "roles-platform",
            "UTC",
            "06",
            "06049050",
        )
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active'),($1,$3,'active'),($1,$4,'inactive')")
        .bind(clinic.id().as_uuid()).bind(target.as_uuid()).bind(other_owner.as_uuid()).bind(inactive_target.as_uuid()).execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'secretary'),($1,$2,'professional'),($1,$3,'owner')")
        .bind(clinic.id().as_uuid()).bind(target.as_uuid()).bind(other_owner.as_uuid()).execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_membership_legacy_roles(clinic_id,user_id,legacy_role,source_migration) VALUES($1,$2,'admin','test')")
        .bind(clinic.id().as_uuid()).bind(inactive_target.as_uuid()).execute(&db.pool).await.unwrap();
    let assigned = service
        .assign_owner(admin, clinic.id(), target)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        assigned.roles,
        vec![
            ClinicRole::Owner,
            ClinicRole::Secretary,
            ClinicRole::Professional
        ]
    );
    let revoked = service
        .revoke_owner(admin, clinic.id(), target)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        revoked.roles,
        vec![ClinicRole::Secretary, ClinicRole::Professional]
    );
    let reactivated = service
        .assign_owner(admin, clinic.id(), inactive_target)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reactivated.roles, vec![ClinicRole::Owner]);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM clinic_membership_legacy_roles WHERE clinic_id=$1 AND user_id=$2"
        )
        .bind(clinic.id().as_uuid())
        .bind(inactive_target.as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        1
    );
    cleanup(db).await;
}

#[tokio::test]
async fn revoked_global_administrator_cannot_execute_waiting_platform_mutation() {
    let db = db().await;
    let administrator_a = user(&db.pool, 40, true).await;
    let administrator_b = user(&db.pool, 41, true).await;
    administrator(&db.pool, administrator_a).await;
    administrator(&db.pool, administrator_b).await;
    let service = PlatformAdministrationService::new(db.pool.clone());
    let (control, control_pid) = hold_coordination(&db.pool).await;
    let revoke = tokio::spawn({
        let pool = db.pool.clone();
        async move {
            GlobalAuthorityApplicationService::new(pool)
                .revoke(administrator_a, "concurrency-test")
                .await
        }
    });
    wait_for_waiters(
        &db.pool,
        control_pid,
        "%platform_authority_coordination%",
        1,
    )
    .await;
    let create = tokio::spawn({
        let service = service.clone();
        async move {
            service
                .create_clinic(
                    administrator_a,
                    "Blocked",
                    "blocked-revocation",
                    "UTC",
                    "06",
                    "06049050",
                )
                .await
        }
    });
    wait_for_waiters(
        &db.pool,
        control_pid,
        "%platform_authority_coordination%",
        1,
    )
    .await;
    drop(control);
    let revoke_result = wait_for_tasks(revoke).await.unwrap();
    let create_result = wait_for_tasks(create).await.unwrap();
    assert!(revoke_result.unwrap().is_some());
    assert!(matches!(
        create_result,
        Err(PlatformAdministrationError::Forbidden)
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM global_administrators WHERE user_id=$1 AND status='active'"
        )
        .bind(administrator_b.as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM clinics WHERE slug='blocked-revocation'"
        )
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM global_authority_audit WHERE operation_type='revoke'"
        )
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_authority_audit WHERE operation_type='clinic_create' AND target_clinic_id IS NOT NULL").fetch_one(&db.pool).await.unwrap(), 0);
    cleanup(db).await;
}

#[tokio::test]
async fn concurrent_platform_owner_revocations_preserve_last_active_owner() {
    let db = db().await;
    let admin = user(&db.pool, 50, true).await;
    let first = user(&db.pool, 51, true).await;
    let second = user(&db.pool, 52, true).await;
    administrator(&db.pool, admin).await;
    let service = PlatformAdministrationService::new(db.pool.clone());
    let clinic = service
        .create_clinic(
            admin,
            "Concurrent Owners",
            "concurrent-owners",
            "UTC",
            "06",
            "06049050",
        )
        .await
        .unwrap();
    let clinic_id = clinic.id();
    service
        .assign_owner(admin, clinic.id(), first)
        .await
        .unwrap();
    service
        .assign_owner(admin, clinic.id(), second)
        .await
        .unwrap();
    let before_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM global_authority_audit WHERE operation_type='owner_revoke'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let (control, control_pid) = hold_coordination(&db.pool).await;
    let first_task = tokio::spawn({
        let service = service.clone();
        async move { service.revoke_owner(admin, clinic_id, first).await }
    });
    let second_task = tokio::spawn({
        let service = service.clone();
        async move { service.revoke_owner(admin, clinic_id, second).await }
    });
    wait_for_waiters(
        &db.pool,
        control_pid,
        "%platform_authority_coordination%",
        1,
    )
    .await;
    drop(control);
    let (first_result, second_result) =
        wait_for_tasks(async { tokio::join!(first_task, second_task) }).await;
    let first_result = first_result.unwrap();
    let second_result = second_result.unwrap();
    let effective = [(&first, &first_result), (&second, &second_result)];
    assert_eq!(
        effective
            .iter()
            .filter(|(_, result)| matches!(result, Ok(Some(_))))
            .count(),
        1
    );
    assert_eq!(
        effective
            .iter()
            .filter(|(_, result)| matches!(
                result,
                Err(PlatformAdministrationError::BusinessConflict(_))
            ))
            .count(),
        1
    );
    let successful_target = effective
        .iter()
        .find_map(|(target, result)| {
            result
                .as_ref()
                .ok()
                .and_then(|value| value.as_ref().map(|_| **target))
        })
        .unwrap();
    let rejected_target = if successful_target == first {
        second
    } else {
        first
    };
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_memberships m JOIN clinic_membership_roles r USING(clinic_id,user_id) WHERE clinic_id=$1 AND status='active' AND r.role='owner'").bind(clinic.id().as_uuid()).fetch_one(&db.pool).await.unwrap(), 1);
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT status::text FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2"
        )
        .bind(clinic.id().as_uuid())
        .bind(rejected_target.as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        "active"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM global_authority_audit WHERE operation_type='owner_revoke'"
        )
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        before_audits + 1
    );
    let audit_target: Uuid = sqlx::query_scalar("SELECT target_user_id FROM global_authority_audit WHERE operation_type='owner_revoke' ORDER BY created_at DESC LIMIT 1").fetch_one(&db.pool).await.unwrap();
    assert_eq!(audit_target, successful_target.as_uuid());
    cleanup(db).await;
}

#[tokio::test]
async fn platform_owner_assignment_and_m4_membership_mutation_share_clinic_lock() {
    let db = db().await;
    let administrator_user = user(&db.pool, 60, true).await;
    let clinic_owner = user(&db.pool, 61, true).await;
    let target = user(&db.pool, 62, true).await;
    administrator(&db.pool, administrator_user).await;
    let platform = PlatformAdministrationService::new(db.pool.clone());
    let clinic = platform
        .create_clinic(
            administrator_user,
            "Shared Lock",
            "shared-clinic-lock",
            "UTC",
            "06",
            "06049050",
        )
        .await
        .unwrap();
    let clinic_id = clinic.id();
    platform
        .assign_owner(administrator_user, clinic.id(), clinic_owner)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')")
        .bind(clinic.id().as_uuid())
        .bind(target.as_uuid())
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'secretary')",
    )
    .bind(clinic.id().as_uuid())
    .bind(target.as_uuid())
    .execute(&db.pool)
    .await
    .unwrap();
    let m4 = ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(db.pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(db.pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(
            db.pool.clone(),
        )),
    );
    let proposal = ClinicMembership::new(
        clinic.id(),
        target,
        vec![ClinicRole::Professional],
        MembershipStatus::Active,
    )
    .unwrap();
    let (control, control_pid) = {
        let mut tx = db.pool.begin().await.unwrap();
        let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
            .bind(clinic.id().as_uuid())
            .execute(&mut *tx)
            .await
            .unwrap();
        (tx, pid)
    };
    let platform_task = tokio::spawn({
        let platform = platform.clone();
        async move {
            platform
                .assign_owner(administrator_user, clinic_id, target)
                .await
        }
    });
    wait_for_waiters(
        &db.pool,
        control_pid,
        "%FROM clinics WHERE id%FOR UPDATE%",
        1,
    )
    .await;
    let m4_task = tokio::spawn(async move { m4.change_membership(clinic_owner, proposal).await });
    wait_for_waiters(
        &db.pool,
        control_pid,
        "%FROM clinics WHERE id%FOR UPDATE%",
        1,
    )
    .await;
    drop(control);
    let platform_result = wait_for_tasks(platform_task).await.unwrap();
    let m4_result = wait_for_tasks(m4_task).await.unwrap();
    assert!(platform_result.unwrap().is_some());
    assert!(matches!(
        m4_result,
        Err(bookflow_backend::clinic_application::ClinicApplicationError::Forbidden)
    ));
    let roles: Vec<String> = sqlx::query_scalar("SELECT role::text FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2 ORDER BY role").bind(clinic.id().as_uuid()).bind(target.as_uuid()).fetch_all(&db.pool).await.unwrap();
    assert_eq!(roles, vec!["owner", "secretary"]);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_authority_audit WHERE operation_type='owner_assign' AND target_clinic_id=$1 AND target_user_id=$2").bind(clinic.id().as_uuid()).bind(target.as_uuid()).fetch_one(&db.pool).await.unwrap(), 1);
    cleanup(db).await;
}
