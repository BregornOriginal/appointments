use bookflow_backend::{
    application::{book, list_availability},
    clinic::{ClinicId, ProfessionalId, ServiceId},
    clinic_application::ClinicApplicationError,
    domain::{BookingRequest, DomainError},
    identity::UserId,
    persistence::PostgresAppointmentRepository,
    professional_persistence::GuardedProfessionalService,
    professional_service_persistence::GuardedProfessionalServiceAssociationService,
    service_persistence::GuardedServiceService,
};
use chrono::{Datelike, TimeZone, Utc};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();
type AssociationAuditSnapshot = (
    Uuid,
    Uuid,
    Uuid,
    String,
    String,
    Uuid,
    Uuid,
    Option<serde_json::Value>,
    serde_json::Value,
    chrono::DateTime<Utc>,
);
struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}
async fn db() -> Db {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_assoc_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(3)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(12)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    MIGRATOR.run(&pool).await.unwrap();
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
async fn fixture(pool: &PgPool) -> (Uuid, UserId, UserId, UserId, Uuid, Vec<Uuid>) {
    let clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let secretary = Uuid::new_v4();
    let professional_user = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let services = vec![Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2),($3,$4),($5,$6)")
        .bind(owner)
        .bind(format!("owner-{owner}"))
        .bind(secretary)
        .bind(format!("secretary-{secretary}"))
        .bind(professional_user)
        .bind(format!("professional-{professional_user}"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES($1,'Association Clinic',$2,'UTC','published')").bind(clinic).bind(format!("association-{}",clinic.simple())).execute(pool).await.unwrap();
    for (u, r) in [
        (owner, "owner"),
        (secretary, "secretary"),
        (professional_user, "professional"),
    ] {
        sqlx::query(
            "INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')",
        )
        .bind(clinic)
        .bind(u)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,$3::clinic_membership_role)").bind(clinic).bind(u).bind(r).execute(pool).await.unwrap();
    }
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Association Professional',true)").bind(professional).bind(clinic).execute(pool).await.unwrap();
    for (s, n) in services.iter().zip(["A", "B", "C"]) {
        sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,$3,30,100,true)").bind(s).bind(clinic).bind(n).execute(pool).await.unwrap();
    }
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,4,'13:00','18:00')").bind(Uuid::new_v4()).bind(professional).execute(pool).await.unwrap();
    (
        clinic,
        UserId::new(owner),
        UserId::new(secretary),
        UserId::new(professional_user),
        professional,
        services,
    )
}
fn svc(pool: &PgPool) -> GuardedProfessionalServiceAssociationService {
    GuardedProfessionalServiceAssociationService::new(pool.clone())
}
fn pid(v: Uuid) -> ProfessionalId {
    ProfessionalId::new(v)
}
fn sid(v: Uuid) -> ServiceId {
    ServiceId::new(v)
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

async fn association_snapshot(pool: &PgPool, clinic: Uuid) -> Vec<(Uuid, Uuid, Uuid)> {
    sqlx::query_as("SELECT professional_id,clinic_id,service_id FROM professional_services WHERE clinic_id=$1 ORDER BY professional_id,service_id")
        .bind(clinic).fetch_all(pool).await.unwrap()
}

async fn audit_snapshot(pool: &PgPool, clinic: Uuid) -> Vec<AssociationAuditSnapshot> {
    sqlx::query_as("SELECT id,actor_user_id,clinic_id,operation::text,target_type::text,association_professional_id,association_service_id,previous_state,resulting_state,occurred_at FROM clinic_operational_audit WHERE clinic_id=$1 ORDER BY occurred_at,id")
        .bind(clinic).fetch_all(pool).await.unwrap()
}

#[tokio::test]
async fn owner_manages_bidirectional_associations_and_noops() {
    let db = db().await;
    let (clinic, owner, secretary, professional_user, professional, services) =
        fixture(&db.pool).await;
    let s = svc(&db.pool);
    sqlx::query("UPDATE clinics SET publication_status='draft' WHERE id=$1")
        .bind(clinic)
        .execute(&db.pool)
        .await
        .unwrap();
    for service in &services[..3] {
        s.assign(
            owner,
            ClinicId::new(clinic),
            pid(professional),
            sid(*service),
        )
        .await
        .unwrap();
    }
    let second_professional = Uuid::new_v4();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Second Association Professional',true)")
        .bind(second_professional).bind(clinic).execute(&db.pool).await.unwrap();
    s.assign(
        owner,
        ClinicId::new(clinic),
        pid(second_professional),
        sid(services[0]),
    )
    .await
    .unwrap();
    let noop_associations = association_snapshot(&db.pool, clinic).await;
    let noop_audits = audit_snapshot(&db.pool, clinic).await;
    assert!(
        s.assign(
            owner,
            ClinicId::new(clinic),
            pid(professional),
            sid(services[0])
        )
        .await
        .is_ok()
    );
    assert_eq!(
        association_snapshot(&db.pool, clinic).await,
        noop_associations
    );
    assert_eq!(audit_snapshot(&db.pool, clinic).await, noop_audits);
    let page = s
        .list_services(secretary, ClinicId::new(clinic), pid(professional), 2, None)
        .await
        .unwrap();
    assert_eq!(page.items.len(), 2);
    let page2 = s
        .list_services(
            secretary,
            ClinicId::new(clinic),
            pid(professional),
            2,
            Some(page.next_cursor.unwrap()),
        )
        .await
        .unwrap();
    assert_eq!(page2.items.len(), 1);
    let expected_services: Vec<Uuid> = sqlx::query_scalar(
        "SELECT service_id FROM professional_services ps WHERE ps.professional_id=$1 AND ps.clinic_id=$2 ORDER BY service_id",
    )
    .bind(professional)
    .bind(clinic)
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        page.items
            .iter()
            .chain(page2.items.iter())
            .copied()
            .collect::<Vec<_>>(),
        expected_services
    );
    let professionals = s
        .list_professionals(secretary, ClinicId::new(clinic), sid(services[0]), 1, None)
        .await
        .unwrap();
    let mut listed_professionals = professionals.items.clone();
    let mut cursor = professionals.next_cursor;
    while let Some(next) = cursor {
        let page = s
            .list_professionals(
                secretary,
                ClinicId::new(clinic),
                sid(services[0]),
                1,
                Some(next),
            )
            .await
            .unwrap();
        listed_professionals.extend(page.items);
        cursor = page.next_cursor;
    }
    let mut expected_professionals = vec![professional, second_professional];
    expected_professionals.sort();
    assert_eq!(listed_professionals, expected_professionals);
    assert!(matches!(
        s.assign(
            secretary,
            ClinicId::new(clinic),
            pid(professional),
            sid(services[2])
        )
        .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    assert!(matches!(
        s.remove(
            secretary,
            ClinicId::new(clinic),
            pid(professional),
            sid(services[0])
        )
        .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    assert!(matches!(
        s.assign(
            professional_user,
            ClinicId::new(clinic),
            pid(professional),
            sid(services[0])
        )
        .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    let global_without_membership = Uuid::new_v4();
    let missing_membership = Uuid::new_v4();
    let inactive_membership = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2),($3,$4),($5,$6)")
        .bind(global_without_membership)
        .bind(format!("global-{global_without_membership}"))
        .bind(missing_membership)
        .bind(format!("missing-{missing_membership}"))
        .bind(inactive_membership)
        .bind(format!("inactive-{inactive_membership}"))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'inactive')",
    )
    .bind(clinic)
    .bind(inactive_membership)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES($1,'active')")
        .bind(global_without_membership)
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2"
        )
        .bind(clinic)
        .bind(global_without_membership)
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        0
    );
    for user in [
        global_without_membership,
        missing_membership,
        inactive_membership,
    ] {
        assert!(matches!(
            s.list_services(
                UserId::new(user),
                ClinicId::new(clinic),
                pid(professional),
                10,
                None
            )
            .await,
            Err(ClinicApplicationError::NotFound)
        ));
    }
    assert!(matches!(
        s.assign(
            UserId::new(global_without_membership),
            ClinicId::new(clinic),
            pid(professional),
            sid(services[0])
        )
        .await,
        Err(ClinicApplicationError::NotFound)
    ));
    s.remove(
        owner,
        ClinicId::new(clinic),
        pid(professional),
        sid(services[1]),
    )
    .await
    .unwrap();
    s.remove(
        owner,
        ClinicId::new(clinic),
        pid(professional),
        sid(services[1]),
    )
    .await
    .unwrap();
    let a:i64=sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE clinic_id=$1 AND target_type::text='professional_service'").bind(clinic).fetch_one(&db.pool).await.unwrap();
    assert_eq!(a, 5);
    let (operation, previous, resulting):(String,Option<serde_json::Value>,serde_json::Value)=sqlx::query_as("SELECT operation::text,previous_state,resulting_state FROM clinic_operational_audit WHERE clinic_id=$1 AND target_type::text='professional_service' ORDER BY occurred_at DESC,id DESC LIMIT 1").bind(clinic).fetch_one(&db.pool).await.unwrap();
    assert_eq!(operation, "professional_service_remove");
    assert_eq!(previous.unwrap()["associated"], true);
    assert_eq!(resulting["associated"], false);
    let exact: AssociationAuditSnapshot = sqlx::query_as("SELECT id,actor_user_id,clinic_id,operation::text,target_type::text,association_professional_id,association_service_id,previous_state,resulting_state,occurred_at FROM clinic_operational_audit WHERE clinic_id=$1 AND operation='professional_service_remove' ORDER BY occurred_at DESC,id DESC LIMIT 1").bind(clinic).fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        (exact.1, exact.2, exact.3, exact.4, exact.5, exact.6),
        (
            owner.as_uuid().to_owned(),
            clinic,
            "professional_service_remove".into(),
            "professional_service".into(),
            professional,
            services[1]
        )
    );
    assert!(exact.9 <= Utc::now());
    cleanup(db).await;
}

#[tokio::test]
async fn inactive_and_cross_clinic_lifecycle_rules_are_enforced() {
    let db = db().await;
    let (clinic, owner, _, _, professional, services) = fixture(&db.pool).await;
    let s = svc(&db.pool);
    sqlx::query("UPDATE professionals SET active=false WHERE id=$1")
        .bind(professional)
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(matches!(
        s.assign(
            owner,
            ClinicId::new(clinic),
            pid(professional),
            sid(services[0])
        )
        .await,
        Err(ClinicApplicationError::BusinessConflict)
    ));
    sqlx::query("UPDATE professionals SET active=true WHERE id=$1")
        .bind(professional)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE services SET active=true WHERE id=$1")
        .bind(services[0])
        .execute(&db.pool)
        .await
        .unwrap();
    s.assign(
        owner,
        ClinicId::new(clinic),
        pid(professional),
        sid(services[0]),
    )
    .await
    .unwrap();
    let guarded_service = GuardedServiceService::new(db.pool.clone());
    guarded_service
        .deactivate(owner, ClinicId::new(clinic), ServiceId::new(services[0]))
        .await
        .unwrap();
    s.assign(
        owner,
        ClinicId::new(clinic),
        pid(professional),
        sid(services[0]),
    )
    .await
    .unwrap();
    let inactive_listing = s
        .list_services(owner, ClinicId::new(clinic), pid(professional), 10, None)
        .await
        .unwrap();
    assert!(inactive_listing.items.contains(&services[0]));
    s.remove(
        owner,
        ClinicId::new(clinic),
        pid(professional),
        sid(services[0]),
    )
    .await
    .unwrap();
    guarded_service
        .reactivate(owner, ClinicId::new(clinic), ServiceId::new(services[0]))
        .await
        .unwrap();
    assert!(
        s.list_services(owner, ClinicId::new(clinic), pid(professional), 10, None)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let guarded_professional = GuardedProfessionalService::new(db.pool.clone());
    guarded_professional
        .deactivate(
            owner,
            ClinicId::new(clinic),
            ProfessionalId::new(professional),
        )
        .await
        .unwrap();
    assert!(
        s.list_services(owner, ClinicId::new(clinic), pid(professional), 10, None)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    guarded_professional
        .reactivate(
            owner,
            ClinicId::new(clinic),
            ProfessionalId::new(professional),
        )
        .await
        .unwrap();
    let other = Uuid::new_v4();
    let other_professional = Uuid::new_v4();
    let other_service = Uuid::new_v4();
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone) VALUES($1,'Other',$2,'UTC')")
        .bind(other)
        .bind(format!("other-{}", other.simple()))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Other Professional',true)")
        .bind(other_professional)
        .bind(other)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Other Service',30,100,true)")
        .bind(other_service)
        .bind(other)
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(matches!(
        s.assign(
            owner,
            ClinicId::new(clinic),
            pid(professional),
            sid(other_service)
        )
        .await,
        Err(ClinicApplicationError::NotFound)
    ));
    assert!(matches!(
        s.assign(
            owner,
            ClinicId::new(clinic),
            pid(other_professional),
            sid(services[0])
        )
        .await,
        Err(ClinicApplicationError::NotFound)
    ));
    assert!(matches!(
        s.assign(
            owner,
            ClinicId::new(clinic),
            pid(professional),
            sid(Uuid::new_v4())
        )
        .await,
        Err(ClinicApplicationError::NotFound)
    ));
    assert!(matches!(
        s.list_services(owner, ClinicId::new(clinic), pid(Uuid::new_v4()), 10, None)
            .await,
        Err(ClinicApplicationError::NotFound)
    ));
    cleanup(db).await;
}

#[tokio::test]
async fn association_audit_failure_rolls_back_assignment_and_removal() {
    let db = db().await;
    let (clinic, owner, _, _, professional, services) = fixture(&db.pool).await;
    let s = svc(&db.pool);
    let associations_before_assign = association_snapshot(&db.pool, clinic).await;
    let audits_before_assign = audit_snapshot(&db.pool, clinic).await;
    sqlx::query("CREATE FUNCTION fail_assoc_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test association audit failure'; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_assoc_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_assoc_audit()").execute(&db.pool).await.unwrap();
    assert!(
        s.assign(
            owner,
            ClinicId::new(clinic),
            pid(professional),
            sid(services[0])
        )
        .await
        .is_err()
    );
    assert_eq!(
        association_snapshot(&db.pool, clinic).await,
        associations_before_assign
    );
    assert_eq!(audit_snapshot(&db.pool, clinic).await, audits_before_assign);
    sqlx::query("DROP TRIGGER fail_assoc_audit_trigger ON clinic_operational_audit")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_assoc_audit()")
        .execute(&db.pool)
        .await
        .unwrap();
    s.assign(
        owner,
        ClinicId::new(clinic),
        pid(professional),
        sid(services[0]),
    )
    .await
    .unwrap();
    let associations_before_remove = association_snapshot(&db.pool, clinic).await;
    let audits_before_remove = audit_snapshot(&db.pool, clinic).await;
    sqlx::query("CREATE FUNCTION fail_assoc_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test association audit failure'; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_assoc_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_assoc_audit()").execute(&db.pool).await.unwrap();
    assert!(
        s.remove(
            owner,
            ClinicId::new(clinic),
            pid(professional),
            sid(services[0])
        )
        .await
        .is_err()
    );
    assert_eq!(
        association_snapshot(&db.pool, clinic).await,
        associations_before_remove
    );
    assert_eq!(audit_snapshot(&db.pool, clinic).await, audits_before_remove);
    cleanup(db).await;
}

#[tokio::test]
async fn removing_association_preserves_appointment_and_sequential_booking_requires_reassignment() {
    let db = db().await;
    let (clinic, owner, _, _, professional, services) = fixture(&db.pool).await;
    let patient = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
        .bind(patient)
        .execute(&db.pool)
        .await
        .unwrap();
    let s = svc(&db.pool);
    s.assign(
        owner,
        ClinicId::new(clinic),
        pid(professional),
        sid(services[0]),
    )
    .await
    .unwrap();
    let req = BookingRequest {
        clinic_id: clinic,
        patient_id: patient,
        professional_id: professional,
        service_id: services[0],
        starts_at: future_thursday(14),
    };
    let appointment = book(
        &PostgresAppointmentRepository::new(db.pool.clone()),
        req.clone(),
    )
    .await
    .unwrap();
    let date = req.starts_at.date_naive().to_string();
    let available = list_availability(
        &PostgresAppointmentRepository::new(db.pool.clone()),
        &format!("association-{}", clinic.simple()),
        professional,
        services[0],
        &date,
    )
    .await
    .unwrap();
    assert!(!available.slots.is_empty());
    s.remove(
        owner,
        ClinicId::new(clinic),
        pid(professional),
        sid(services[0]),
    )
    .await
    .unwrap();
    assert!(matches!(
        book(
            &PostgresAppointmentRepository::new(db.pool.clone()),
            BookingRequest {
                starts_at: future_thursday(16),
                ..req.clone()
            }
        )
        .await,
        Err(DomainError::InvalidProfessionalService)
    ));
    assert!(matches!(
        list_availability(
            &PostgresAppointmentRepository::new(db.pool.clone()),
            &format!("association-{}", clinic.simple()),
            professional,
            services[0],
            &date,
        )
        .await,
        Err(DomainError::InvalidProfessionalService)
    ));
    let saved:(Uuid,Uuid,Uuid,Uuid,Uuid,chrono::DateTime<Utc>,chrono::DateTime<Utc>,String)=sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments WHERE id=$1").bind(appointment.id).fetch_one(&db.pool).await.unwrap();
    assert_eq!(
        saved,
        (
            appointment.id,
            clinic,
            patient,
            professional,
            services[0],
            appointment.starts_at,
            appointment.ends_at,
            "confirmed".into()
        )
    );
    s.assign(
        owner,
        ClinicId::new(clinic),
        pid(professional),
        sid(services[0]),
    )
    .await
    .unwrap();
    let restored = list_availability(
        &PostgresAppointmentRepository::new(db.pool.clone()),
        &format!("association-{}", clinic.simple()),
        professional,
        services[0],
        &date,
    )
    .await
    .unwrap();
    assert!(!restored.slots.is_empty());
    let later = book(
        &PostgresAppointmentRepository::new(db.pool.clone()),
        BookingRequest {
            starts_at: future_thursday(16),
            ..req
        },
    )
    .await
    .unwrap();
    assert_eq!(later.service_id, services[0]);
    cleanup(db).await;
}
