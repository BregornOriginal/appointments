use bookflow_backend::{
    clinic::{ClinicId, ServiceName},
    clinic_application::ClinicApplicationError,
    identity::UserId,
    service_persistence::{GuardedServiceService, ServiceCursor},
};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}
async fn db() -> Db {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_service_{}", Uuid::new_v4().simple());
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
async fn fixture(pool: &PgPool) -> (Uuid, UserId, UserId, UserId, UserId) {
    let clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let secretary = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let global = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2),($3,$4),($5,$6),($7,$8)")
        .bind(owner)
        .bind(format!("owner-{owner}"))
        .bind(secretary)
        .bind(format!("secretary-{secretary}"))
        .bind(professional)
        .bind(format!("professional-{professional}"))
        .bind(global)
        .bind(format!("global-{global}"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone) VALUES($1,'Service Clinic',$2,'UTC')")
        .bind(clinic)
        .bind(format!("service-{}", clinic.simple()))
        .execute(pool)
        .await
        .unwrap();
    for (user, role) in [
        (owner, "owner"),
        (secretary, "secretary"),
        (professional, "professional"),
    ] {
        sqlx::query(
            "INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')",
        )
        .bind(clinic)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,$3::clinic_membership_role)").bind(clinic).bind(user).bind(role).execute(pool).await.unwrap();
    }
    (
        clinic,
        UserId::new(owner),
        UserId::new(secretary),
        UserId::new(professional),
        UserId::new(global),
    )
}
fn svc(pool: &PgPool) -> GuardedServiceService {
    GuardedServiceService::new(pool.clone())
}

#[tokio::test]
async fn service_lifecycle_and_audit_are_persisted_in_a_draft_clinic() {
    let db = db().await;
    let (clinic, owner, secretary, professional, global) = fixture(&db.pool).await;
    let s = svc(&db.pool);
    let created = s
        .create(
            owner,
            ClinicId::new(clinic),
            ServiceName::try_from("  Á  Service  ").unwrap(),
            30,
            0,
        )
        .await
        .unwrap();
    assert!(created.is_active());
    assert_eq!(created.name().as_str(), "Á  Service");
    assert_eq!(created.price_cents(), 0);
    assert!(!created.id().as_uuid().is_nil());
    let updated = s
        .update(
            owner,
            ClinicId::new(clinic),
            created.id(),
            ServiceName::try_from("Updated").unwrap(),
            45,
            1250,
        )
        .await
        .unwrap();
    assert_eq!(
        (
            updated.name().as_str(),
            updated.duration_minutes(),
            updated.price_cents()
        ),
        ("Updated", 45, 1250)
    );
    assert!(
        !s.deactivate(owner, ClinicId::new(clinic), created.id())
            .await
            .unwrap()
            .is_active()
    );
    assert!(
        !s.deactivate(owner, ClinicId::new(clinic), created.id())
            .await
            .unwrap()
            .is_active()
    );
    assert!(
        s.reactivate(owner, ClinicId::new(clinic), created.id())
            .await
            .unwrap()
            .is_active()
    );
    assert!(
        s.reactivate(owner, ClinicId::new(clinic), created.id())
            .await
            .unwrap()
            .is_active()
    );
    let audits: Vec<(String,Uuid,Uuid,Option<serde_json::Value>,serde_json::Value)> = sqlx::query_as("SELECT operation::text,actor_user_id,target_id,previous_state,resulting_state FROM clinic_operational_audit WHERE clinic_id=$1 AND target_id=$2 ORDER BY occurred_at,id").bind(clinic).bind(created.id().as_uuid()).fetch_all(&db.pool).await.unwrap();
    assert_eq!(audits.len(), 4);
    assert_eq!(audits[0].0, "service_create");
    assert_eq!(audits[0].1, owner.as_uuid());
    assert!(audits[0].3.is_none());
    assert_eq!(audits[1].4["duration_minutes"], 45);
    assert_eq!(audits[2].0, "service_deactivate");
    assert_eq!(audits[3].0, "service_reactivate");
    assert!(
        s.list(secretary, ClinicId::new(clinic), 1, None)
            .await
            .is_ok()
    );
    assert!(matches!(
        s.list(professional, ClinicId::new(clinic), 1, None).await,
        Err(ClinicApplicationError::Forbidden)
    ));
    assert!(matches!(
        s.read(global, ClinicId::new(clinic), created.id()).await,
        Err(ClinicApplicationError::NotFound | ClinicApplicationError::Forbidden)
    ));
    cleanup(db).await;
}

#[tokio::test]
async fn service_listing_has_strict_pagination_and_inactive_records() {
    let db = db().await;
    let (clinic, owner, _, _, _) = fixture(&db.pool).await;
    let s = svc(&db.pool);
    let a = s
        .create(
            owner,
            ClinicId::new(clinic),
            ServiceName::try_from("Same").unwrap(),
            30,
            1,
        )
        .await
        .unwrap();
    let b = s
        .create(
            owner,
            ClinicId::new(clinic),
            ServiceName::try_from("Same").unwrap(),
            30,
            2,
        )
        .await
        .unwrap();
    s.deactivate(owner, ClinicId::new(clinic), b.id())
        .await
        .unwrap();
    let first = s.list(owner, ClinicId::new(clinic), 1, None).await.unwrap();
    assert_eq!(first.items.len(), 1);
    let cursor = first.next_cursor.clone().unwrap();
    let second = s
        .list(owner, ClinicId::new(clinic), 1, Some(cursor))
        .await
        .unwrap();
    let expected_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM services WHERE clinic_id=$1 ORDER BY name,id")
            .bind(clinic)
            .fetch_all(&db.pool)
            .await
            .unwrap();
    assert_eq!(first.items[0].id().as_uuid(), expected_ids[0]);
    assert_eq!(second.items[0].id().as_uuid(), expected_ids[1]);
    assert_ne!(first.items[0].id(), second.items[0].id());
    assert!(matches!(
        s.list(owner, ClinicId::new(clinic), 0, None).await,
        Err(ClinicApplicationError::Validation(_))
    ));
    assert!(matches!(
        s.list(
            owner,
            ClinicId::new(clinic),
            1,
            Some(ServiceCursor {
                name: " bad".into(),
                id: a.id()
            })
        )
        .await,
        Err(ClinicApplicationError::Validation(_))
    ));
    cleanup(db).await;
}

#[tokio::test]
async fn service_audit_failure_rolls_back_creation_and_update() {
    let db = db().await;
    let (clinic, owner, _, _, _) = fixture(&db.pool).await;
    let s = svc(&db.pool);
    sqlx::query("CREATE FUNCTION fail_service_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test service audit failure'; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_service_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_service_audit()").execute(&db.pool).await.unwrap();
    assert!(
        s.create(
            owner,
            ClinicId::new(clinic),
            ServiceName::try_from("Rolled Back").unwrap(),
            30,
            1
        )
        .await
        .is_err()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM services WHERE clinic_id=$1")
            .bind(clinic)
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );
    sqlx::query("DROP TRIGGER fail_service_audit_trigger ON clinic_operational_audit")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_service_audit()")
        .execute(&db.pool)
        .await
        .unwrap();
    let created = s
        .create(
            owner,
            ClinicId::new(clinic),
            ServiceName::try_from("Original").unwrap(),
            30,
            1,
        )
        .await
        .unwrap();
    sqlx::query("CREATE FUNCTION fail_service_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test service audit failure'; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_service_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_service_audit()").execute(&db.pool).await.unwrap();
    assert!(
        s.update(
            owner,
            ClinicId::new(clinic),
            created.id(),
            ServiceName::try_from("Changed").unwrap(),
            45,
            2
        )
        .await
        .is_err()
    );
    let row: (String, i32, i32) =
        sqlx::query_as("SELECT name,duration_minutes,price_cents FROM services WHERE id=$1")
            .bind(created.id().as_uuid())
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(row, ("Original".into(), 30, 1));
    cleanup(db).await;
}

#[tokio::test]
async fn service_audit_target_integrity_is_database_enforced() {
    let db = db().await;
    let (clinic, owner, _, _, _) = fixture(&db.pool).await;
    let other = Uuid::new_v4();
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone) VALUES($1,'Other Clinic',$2,'UTC')")
        .bind(other)
        .bind(format!("other-{}", other.simple()))
        .execute(&db.pool)
        .await
        .unwrap();
    let service = svc(&db.pool)
        .create(
            owner,
            ClinicId::new(clinic),
            ServiceName::try_from("Target").unwrap(),
            30,
            1,
        )
        .await
        .unwrap();
    let error = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'service_update','service',$3,'{}','{}')")
        .bind(owner.as_uuid()).bind(other).bind(service.id().as_uuid()).execute(&db.pool).await.unwrap_err();
    let database = error.as_database_error().unwrap();
    assert_eq!(database.code().as_deref(), Some("23503"));
    assert_eq!(
        database.constraint(),
        Some("clinic_operational_audit_service_target_id_clinic_id_fkey")
    );
    cleanup(db).await;
}
