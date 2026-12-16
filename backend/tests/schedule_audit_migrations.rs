use std::borrow::Cow;

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static ALL_MIGRATIONS: Migrator = sqlx::migrate!();

type ScheduleSnapshot = (Uuid, i16, String, String);
type AppointmentSnapshot = (
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    DateTime<Utc>,
    DateTime<Utc>,
    String,
);
type GlobalAuditSnapshot = (Uuid, Uuid, String, DateTime<Utc>);
#[derive(Debug, PartialEq, Eq, sqlx::FromRow)]
struct OperationalAuditSnapshot {
    id: Uuid,
    actor_user_id: Uuid,
    clinic_id: Uuid,
    operation: String,
    target_type: String,
    target_id: Uuid,
    previous_state: Option<Value>,
    resulting_state: Value,
    occurred_at: DateTime<Utc>,
    professional_target_id: Option<Uuid>,
    service_target_id: Option<Uuid>,
    association_professional_id: Option<Uuid>,
    association_service_id: Option<Uuid>,
}

fn through(version: i64) -> Migrator {
    Migrator {
        migrations: Cow::Owned(
            ALL_MIGRATIONS
                .iter()
                .filter(|migration| migration.version <= version)
                .cloned()
                .collect(),
        ),
        ignore_missing: false,
        locking: true,
        no_tx: false,
    }
}

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn db(version: i64) -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_schedule_migration_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    through(version).run(&pool).await.unwrap();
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

async fn seed(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid, Uuid) {
    let actor = Uuid::new_v4();
    let patient = Uuid::new_v4();
    let clinic = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,'migration-actor'),($2,'migration-patient')").bind(actor).bind(patient).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Migration Clinic','UTC','published')").bind(clinic).bind(format!("migration-{}", clinic.simple())).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')")
        .bind(clinic)
        .bind(actor)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(actor)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Migration Professional',true)").bind(professional).bind(clinic).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Migration Service',30,100,true)").bind(service).bind(clinic).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO patient_profiles(user_id,first_name,last_name) VALUES($1,'Historical','Patient')").bind(patient).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO appointments(id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status) VALUES($1,$2,$3,$4,$5,'2027-01-04 09:00:00+00','2027-01-04 09:30:00+00','confirmed')").bind(Uuid::new_v4()).bind(clinic).bind(patient).bind(professional).bind(service).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO global_authority_audit(actor_type,operator_id,target_user_id,operation_type,previous_state,resulting_state) VALUES('operator','migration-seed',$1,'grant','{}','{}')").bind(actor).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'professional_create','professional',$3,NULL,$4),($1,$2,'professional_rename','professional',$3,$5,$6)")
        .bind(actor)
        .bind(clinic)
        .bind(professional)
        .bind(serde_json::json!({"name":"Migration Professional","active":true}))
        .bind(serde_json::json!({"name":"Migration Professional","active":true}))
        .bind(serde_json::json!({"name":"Renamed Migration Professional","active":true}))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,1,'09:00:00.123456','10:00:00.123456'),($3,$2,1,'10:00:00.123456','11:00:00.123456')").bind(Uuid::new_v4()).bind(professional).bind(Uuid::new_v4()).execute(pool).await.unwrap();
    (actor, patient, clinic, professional, service)
}

fn sqlstate(
    result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>,
) -> (String, Option<String>) {
    let error = result.unwrap_err();
    let db_error = error.as_database_error().unwrap();
    (
        db_error.code().unwrap().to_string(),
        db_error.constraint().map(str::to_owned),
    )
}

#[tokio::test]
async fn migration_0012_preserves_history_checksums_and_schedule_constraints() {
    let db = db(11).await;
    let (actor, patient, clinic, professional, service) = seed(&db.pool).await;
    let schedules_before: Vec<ScheduleSnapshot> = sqlx::query_as("SELECT id,day_of_week,start_time::text,end_time::text FROM professional_schedules ORDER BY id").fetch_all(&db.pool).await.unwrap();
    let appointments_before: Vec<AppointmentSnapshot> = sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments ORDER BY id").fetch_all(&db.pool).await.unwrap();
    let global_audits_before: Vec<GlobalAuditSnapshot> = sqlx::query_as("SELECT id,target_user_id,operation_type,created_at FROM global_authority_audit ORDER BY id").fetch_all(&db.pool).await.unwrap();
    let operational_audits_before: Vec<OperationalAuditSnapshot> = sqlx::query_as("SELECT id,actor_user_id,clinic_id,operation::text,target_type::text,target_id,previous_state,resulting_state,occurred_at,professional_target_id,service_target_id,association_professional_id,association_service_id FROM clinic_operational_audit ORDER BY id").fetch_all(&db.pool).await.unwrap();
    ALL_MIGRATIONS.run(&db.pool).await.unwrap();
    assert_eq!(sqlx::query_as::<_, ScheduleSnapshot>("SELECT id,day_of_week,start_time::text,end_time::text FROM professional_schedules ORDER BY id").fetch_all(&db.pool).await.unwrap(), schedules_before);
    assert_eq!(sqlx::query_as::<_, AppointmentSnapshot>("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments ORDER BY id").fetch_all(&db.pool).await.unwrap(), appointments_before);
    assert_eq!(sqlx::query_as::<_, GlobalAuditSnapshot>("SELECT id,target_user_id,operation_type,created_at FROM global_authority_audit ORDER BY id").fetch_all(&db.pool).await.unwrap(), global_audits_before);
    assert_eq!(sqlx::query_as::<_, OperationalAuditSnapshot>("SELECT id,actor_user_id,clinic_id,operation::text,target_type::text,target_id,previous_state,resulting_state,occurred_at,professional_target_id,service_target_id,association_professional_id,association_service_id FROM clinic_operational_audit ORDER BY id").fetch_all(&db.pool).await.unwrap(), operational_audits_before);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE schedule_professional_id IS NOT NULL").fetch_one(&db.pool).await.unwrap(), 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        operational_audits_before.len() as i64
    );
    let metadata: (i64, bool, Vec<u8>) =
        sqlx::query_as("SELECT version,success,checksum FROM _sqlx_migrations WHERE version=12")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(metadata.0, 12);
    assert!(metadata.1);
    assert!(!metadata.2.is_empty());
    ALL_MIGRATIONS.run(&db.pool).await.unwrap();

    let duplicate = sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,1,'09:00:00.123456','10:00:00.123456')").bind(Uuid::new_v4()).bind(professional).execute(&db.pool).await;
    assert_eq!(sqlstate(duplicate).0, "23505");
    let overlap = sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,1,'09:30:00','10:30:00')").bind(Uuid::new_v4()).bind(professional).execute(&db.pool).await;
    assert_eq!(
        sqlstate(overlap),
        (
            "23P01".into(),
            Some("professional_schedules_no_overlaps".into())
        )
    );
    let invalid_day = sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,7,'12:00','13:00')").bind(Uuid::new_v4()).bind(professional).execute(&db.pool).await;
    assert_eq!(sqlstate(invalid_day).0, "23514");
    let invalid_order = sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,2,'12:00','11:00')").bind(Uuid::new_v4()).bind(professional).execute(&db.pool).await;
    assert_eq!(sqlstate(invalid_order).0, "23514");
    let invalid_end = sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,3,'00:00','24:00')").bind(Uuid::new_v4()).bind(professional).execute(&db.pool).await;
    assert_eq!(sqlstate(invalid_end).0, "23514");
    let adjacent = sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,1,'11:00:00.123456','12:00:00.123456')").bind(Uuid::new_v4()).bind(professional).execute(&db.pool).await;
    assert!(adjacent.is_ok());
    let bad_actor = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,schedule_professional_id,previous_state,resulting_state) VALUES($1,$2,'professional_schedule_replace','professional_schedule',$3,$3,'[]','[]')").bind(Uuid::new_v4()).bind(clinic).bind(professional).execute(&db.pool).await;
    assert_eq!(sqlstate(bad_actor).0, "23503");
    let cross_target = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,schedule_professional_id,previous_state,resulting_state) VALUES($1,$2,'professional_schedule_replace','professional_schedule',$3,$3,'[]','[]')").bind(actor).bind(clinic).bind(Uuid::new_v4()).execute(&db.pool).await;
    assert_eq!(sqlstate(cross_target).0, "23503");
    let invalid_target = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'professional_schedule_replace','professional',$3,'[]','[]')").bind(actor).bind(clinic).bind(professional).execute(&db.pool).await;
    assert_eq!(sqlstate(invalid_target).0, "23514");
    let invalid_previous = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'professional_rename','professional',$3,NULL,'{}')").bind(actor).bind(clinic).bind(professional).execute(&db.pool).await;
    assert_eq!(sqlstate(invalid_previous).0, "23514");
    let invalid_operation = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'not_an_operation','professional',$3,'{}','{}')").bind(actor).bind(clinic).bind(professional).execute(&db.pool).await;
    assert_eq!(sqlstate(invalid_operation).0, "22P02");
    let invalid_type = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'professional_rename','not_a_target',$3,'{}','{}')").bind(actor).bind(clinic).bind(professional).execute(&db.pool).await;
    assert_eq!(sqlstate(invalid_type).0, "22P02");
    let _ = (patient, service);
    cleanup(db).await;
}

#[tokio::test]
async fn migration_0012_fails_safely_on_incompatible_historical_overlap() {
    let db = db(11).await;
    let (_, _, _, professional, _) = seed(&db.pool).await;
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,1,'09:30','10:30')").bind(Uuid::new_v4()).bind(professional).execute(&db.pool).await.unwrap();
    let before: Vec<(Uuid, i16, String, String)> = sqlx::query_as("SELECT id,day_of_week,start_time::text,end_time::text FROM professional_schedules ORDER BY id").fetch_all(&db.pool).await.unwrap();
    assert!(ALL_MIGRATIONS.run(&db.pool).await.is_err());
    assert_eq!(sqlx::query_as::<_, (Uuid, i16, String, String)>("SELECT id,day_of_week,start_time::text,end_time::text FROM professional_schedules ORDER BY id").fetch_all(&db.pool).await.unwrap(), before);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM _sqlx_migrations WHERE version=12")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );
    cleanup(db).await;
}
