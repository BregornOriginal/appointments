use std::time::Duration;

use bookflow_backend::{
    application::book,
    clinic::{ClinicId, ProfessionalName},
    domain::{BookingRequest, DomainError},
    global_authority_application::GlobalAuthorityApplicationService,
    identity::UserId,
    persistence::PostgresAppointmentRepository,
    platform_administration::PlatformAdministrationService,
    professional_persistence::GuardedProfessionalService,
};
use chrono::{Datelike, TimeZone, Utc};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn db() -> Db {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!(
        "bookflow_professional_concurrency_{}",
        Uuid::new_v4().simple()
    );
    let admin = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(24)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    sqlx::migrate!().run(&pool).await.unwrap();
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

async fn user(pool: &PgPool) -> UserId {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    UserId::new(id)
}

async fn admin(pool: &PgPool) -> UserId {
    let id = user(pool).await;
    sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('issuer',$1,$2)")
        .bind(format!("subject-{}", id.as_uuid()))
        .bind(id.as_uuid())
        .execute(pool)
        .await
        .unwrap();
    GlobalAuthorityApplicationService::new(pool.clone())
        .grant(id, "concurrency-test")
        .await
        .unwrap();
    id
}

async fn owner_membership(pool: &PgPool, clinic: Uuid, owner: UserId) {
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')")
        .bind(clinic)
        .bind(owner.as_uuid())
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(owner.as_uuid())
    .execute(pool)
    .await
    .unwrap();
}

async fn clinic_fixture(
    pool: &PgPool,
    published: bool,
) -> (Uuid, UserId, UserId, UserId, Uuid, Uuid) {
    let clinic = Uuid::new_v4();
    let first_owner = user(pool).await;
    let second_owner = user(pool).await;
    let patient = user(pool).await;
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Concurrency Clinic','UTC',$3::clinic_publication_status)").bind(clinic).bind(format!("concurrency-{}", clinic.simple())).bind(if published {"published"} else {"draft"}).execute(pool).await.unwrap();
    owner_membership(pool, clinic, first_owner).await;
    owner_membership(pool, clinic, second_owner).await;
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Concurrency Professional',true)").bind(professional).bind(clinic).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Concurrency Service',30,100,true)").bind(service).bind(clinic).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,4,'13:00','17:00')").bind(Uuid::new_v4()).bind(professional).execute(pool).await.unwrap();
    (
        clinic,
        first_owner,
        second_owner,
        patient,
        professional,
        service,
    )
}

async fn hold_clinic(pool: &PgPool, clinic: Uuid) -> (sqlx::Transaction<'_, sqlx::Postgres>, i32) {
    let mut tx = pool.begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
        .bind(clinic)
        .execute(&mut *tx)
        .await
        .unwrap();
    (tx, pid)
}

fn future_thursday(hour: u32) -> chrono::DateTime<Utc> {
    let today = Utc::now().date_naive();
    let days = (4 + 7 - today.weekday().num_days_from_sunday()) % 7 + 7;
    Utc.from_utc_datetime(
        &(today + chrono::Duration::days(i64::from(days)))
            .and_hms_opt(hour, 0, 0)
            .unwrap(),
    )
}
async fn join_with_cleanup<T>(mut handle: tokio::task::JoinHandle<T>, label: &str) -> T {
    match tokio::time::timeout(Duration::from_secs(5), &mut handle).await {
        Ok(result) => result.unwrap_or_else(|_| panic!("{label} task panicked")),
        Err(_) => {
            handle.abort();
            let _ = handle.await;
            panic!("{label} task did not complete within the bounded timeout");
        }
    }
}

async fn clinic_waiters(pool: &PgPool, control_pid: i32, expected: i64) -> Vec<i32> {
    let result = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let pids: Vec<i32> = sqlx::query_scalar("WITH RECURSIVE blocked(pid) AS (SELECT $1::int UNION SELECT a.pid FROM pg_stat_activity AS a JOIN blocked AS b ON b.pid = ANY(pg_blocking_pids(a.pid)) WHERE a.datname=current_database()) SELECT pid FROM blocked WHERE pid <> $1 AND pid IN (SELECT pid FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock') ORDER BY pid")
                .bind(control_pid).fetch_all(pool).await.unwrap();
            if pids.len() as i64 >= expected { return pids; }
            tokio::task::yield_now().await;
        }
    }).await;
    match result {
        Ok(pids) => pids,
        Err(_) => {
            let activity: String = sqlx::query_scalar("SELECT coalesce(json_agg(row_to_json(a))::text, '[]') FROM (SELECT pid, application_name, datname, state, wait_event_type, wait_event, pg_blocking_pids(pid) AS blocking_pids, query FROM pg_stat_activity WHERE datname=current_database() ORDER BY pid) a")
                .fetch_one(pool)
                .await
                .unwrap();
            let locks: String = sqlx::query_scalar("SELECT coalesce(json_agg(row_to_json(l))::text, '[]') FROM (SELECT pid, locktype, mode, granted, relation::regclass::text AS relation, page, tuple, transactionid, virtualxid FROM pg_locks WHERE pid IN (SELECT pid FROM pg_stat_activity WHERE datname=current_database()) ORDER BY pid, locktype, mode) l")
                .fetch_one(pool)
                .await
                .unwrap();
            panic!(
                "clinic lock waiter was not observed; control_pid={control_pid}; activity={activity}; locks={locks}"
            )
        }
    }
}

async fn blocking_relationships(pool: &PgPool, pids: &[i32]) -> Vec<(i32, Vec<i32>)> {
    let mut relationships = Vec::with_capacity(pids.len());
    for pid in pids {
        let blockers: Vec<i32> = sqlx::query_scalar("SELECT pg_blocking_pids($1)")
            .bind(pid)
            .fetch_one(pool)
            .await
            .unwrap();
        relationships.push((*pid, blockers));
    }
    relationships
}

#[tokio::test]
async fn revoked_owner_cannot_execute_waiting_professional_mutation() {
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, revoked_owner, remaining_owner, _, professional, _) =
            clinic_fixture(&db.pool, false).await;
        let platform_admin = admin(&db.pool).await;
        let control_pool = db.pool.clone();
        let (control, control_pid) = hold_clinic(&control_pool, clinic).await;
        let platform = PlatformAdministrationService::new(db.pool.clone());
        let platform_task = tokio::spawn({
            let platform = platform.clone();
            async move {
                platform
                    .revoke_owner(platform_admin, ClinicId::new(clinic), revoked_owner)
                    .await
            }
        });
        let first_waiter = clinic_waiters(&db.pool, control_pid, 1).await;
        let mutation = GuardedProfessionalService::new(db.pool.clone());
        let mutation_task = tokio::spawn(async move {
            mutation
                .rename(
                    revoked_owner,
                    ClinicId::new(clinic),
                    bookflow_backend::clinic::ProfessionalId::new(professional),
                    ProfessionalName::try_from("Should Not Persist").unwrap(),
                )
                .await
        });
        let waiters = clinic_waiters(&db.pool, control_pid, 2).await;
        assert_eq!(first_waiter.len(), 1);
        assert_eq!(waiters.len(), 2);
        let relationships = blocking_relationships(&db.pool, &waiters).await;
        drop(control);
        join_with_cleanup(platform_task, "platform owner revocation")
            .await
            .unwrap();
        assert!(matches!(
            join_with_cleanup(mutation_task, "professional rename").await,
            Err(bookflow_backend::clinic_application::ClinicApplicationError::NotFound)
        ));
        let status: String = sqlx::query_scalar(
            "SELECT status::text FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2",
        )
        .bind(clinic)
        .bind(revoked_owner.as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(status, "inactive");
        let owners: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=$1 AND role='owner'",
        )
        .bind(clinic)
        .fetch_one(&db.pool)
        .await
        .unwrap();
        assert_eq!(owners, 1);
        let name: String = sqlx::query_scalar("SELECT display_name FROM professionals WHERE id=$1")
            .bind(professional)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!(name, "Concurrency Professional");
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1"
            )
            .bind(clinic)
            .fetch_one(&db.pool)
            .await
            .unwrap(),
            0
        );
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_authority_audit WHERE operation_type='owner_revoke' AND target_clinic_id=$1 AND target_user_id=$2").bind(clinic).bind(revoked_owner.as_uuid()).fetch_one(&db.pool).await.unwrap(), 1);
        eprintln!(
            "revoked_owner iteration={iteration} control_pid={control_pid} first_waiter={first_waiter:?} waiters={waiters:?} blocking={relationships:?} outcome=owner_revoked_then_professional_not_found membership=inactive owners={owners} professional_name={name:?} operational_audit=0 owner_revoke_audit=1"
        );
        let _ = remaining_owner;
    }
    cleanup(db).await;
}

#[tokio::test]
async fn professional_deactivation_precedes_waiting_booking() {
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, owner, _, patient, professional, service) =
            clinic_fixture(&db.pool, true).await;
        let request = BookingRequest {
            clinic_id: clinic,
            patient_id: patient.as_uuid(),
            professional_id: professional,
            service_id: service,
            starts_at: future_thursday(14),
        };
        let (control, control_pid) = hold_clinic(&db.pool, clinic).await;
        let mutation = GuardedProfessionalService::new(db.pool.clone());
        let mutation_task = tokio::spawn({
            let mutation = mutation;
            async move {
                mutation
                    .deactivate(
                        owner,
                        ClinicId::new(clinic),
                        bookflow_backend::clinic::ProfessionalId::new(professional),
                    )
                    .await
            }
        });
        let first = clinic_waiters(&db.pool, control_pid, 1).await;
        let booking_pool = db.pool.clone();
        let booking_task = tokio::spawn(async move {
            book(&PostgresAppointmentRepository::new(booking_pool), request).await
        });
        let second = clinic_waiters(&db.pool, control_pid, 2).await;
        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 2);
        let relationships = blocking_relationships(&db.pool, &second).await;
        drop(control);
        assert!(
            !join_with_cleanup(mutation_task, "professional deactivation")
                .await
                .unwrap()
                .is_active()
        );
        assert!(matches!(
            join_with_cleanup(booking_task, "booking").await,
            Err(DomainError::NotFound)
        ));
        assert!(
            !sqlx::query_scalar::<_, bool>("SELECT active FROM professionals WHERE id=$1")
                .bind(professional)
                .fetch_one(&db.pool)
                .await
                .unwrap()
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM appointments WHERE clinic_id=$1")
                .bind(clinic)
                .fetch_one(&db.pool)
                .await
                .unwrap(),
            0
        );
        let audit_count = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND operation='professional_deactivate'").bind(clinic).fetch_one(&db.pool).await.unwrap();
        let appointment_count =
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM appointments WHERE clinic_id=$1")
                .bind(clinic)
                .fetch_one(&db.pool)
                .await
                .unwrap();
        eprintln!(
            "professional_deactivation iteration={iteration} control_pid={control_pid} waiters={second:?} blocking={relationships:?} outcome=deactivated_then_booking_not_found professional_active=false appointments={appointment_count} operational_audit={audit_count}"
        );
        assert_eq!(audit_count, 1);
    }
    cleanup(db).await;
}

#[tokio::test]
async fn booking_precedes_professional_deactivation_and_is_preserved() {
    let db = db().await;
    for iteration in 1..=5 {
        let (clinic, owner, _, patient, professional, service) =
            clinic_fixture(&db.pool, true).await;
        let request = BookingRequest {
            clinic_id: clinic,
            patient_id: patient.as_uuid(),
            professional_id: professional,
            service_id: service,
            starts_at: future_thursday(14),
        };
        let (control, control_pid) = hold_clinic(&db.pool, clinic).await;
        let booking_task = tokio::spawn({
            let pool = db.pool.clone();
            let request = request.clone();
            async move { book(&PostgresAppointmentRepository::new(pool), request).await }
        });
        let first = clinic_waiters(&db.pool, control_pid, 1).await;
        let mutation = GuardedProfessionalService::new(db.pool.clone());
        let mutation_task = tokio::spawn(async move {
            mutation
                .deactivate(
                    owner,
                    ClinicId::new(clinic),
                    bookflow_backend::clinic::ProfessionalId::new(professional),
                )
                .await
        });
        let second = clinic_waiters(&db.pool, control_pid, 2).await;
        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 2);
        let relationships = blocking_relationships(&db.pool, &second).await;
        drop(control);
        let appointment = join_with_cleanup(booking_task, "booking").await.unwrap();
        assert!(
            !join_with_cleanup(mutation_task, "professional deactivation")
                .await
                .unwrap()
                .is_active()
        );
        let persisted: (Uuid,Uuid,Uuid,Uuid,Uuid,chrono::DateTime<Utc>,chrono::DateTime<Utc>,String) = sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments WHERE id=$1").bind(appointment.id).fetch_one(&db.pool).await.unwrap();
        assert_eq!(
            persisted,
            (
                appointment.id,
                clinic,
                patient.as_uuid(),
                professional,
                service,
                appointment.starts_at,
                appointment.ends_at,
                "confirmed".into()
            )
        );
        let later = BookingRequest {
            starts_at: future_thursday(16),
            ..request
        };
        assert!(matches!(
            book(&PostgresAppointmentRepository::new(db.pool.clone()), later).await,
            Err(DomainError::NotFound)
        ));
        let audit_count = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND operation='professional_deactivate'").bind(clinic).fetch_one(&db.pool).await.unwrap();
        eprintln!(
            "booking_precedes_deactivation iteration={iteration} control_pid={control_pid} waiters={second:?} blocking={relationships:?} outcome=booking_preserved_then_deactivation appointment_id={} later_booking=not_found professional_active=false operational_audit={audit_count}",
            appointment.id
        );
        assert_eq!(audit_count, 1);
    }
    cleanup(db).await;
}
