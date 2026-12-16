use std::borrow::Cow;

use chrono::{DateTime, Utc};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static ALL_MIGRATIONS: Migrator = sqlx::migrate!();

type ClinicSnapshot = (Uuid, String, String, String, String, DateTime<Utc>);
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
type ProfessionalSnapshot = (Uuid, Uuid, String, String);
type GlobalAuditSnapshot = (
    Uuid,
    String,
    Option<String>,
    String,
    Option<Uuid>,
    Option<Uuid>,
    serde_json::Value,
    serde_json::Value,
    DateTime<Utc>,
);

fn migrations_through(version: i64) -> Migrator {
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

async fn db() -> Db {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_professional_audit_{}", Uuid::new_v4().simple());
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
        .max_connections(8)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    migrations_through(8).run(&pool).await.unwrap();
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

async fn seed_historical_data(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid, Uuid) {
    let actor = Uuid::from_u128(1);
    let patient = Uuid::from_u128(2);
    let clinic = Uuid::from_u128(3);
    let professional = Uuid::from_u128(4);
    let service = Uuid::from_u128(5);
    let appointment = Uuid::from_u128(6);
    let clinic_two = Uuid::from_u128(7);
    let professional_two = Uuid::from_u128(8);

    sqlx::query("INSERT INTO users(id,external_subject) VALUES ($1,'historical-actor'),($2,'historical-patient')")
        .bind(actor)
        .bind(patient)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES ($1,'Historical Clinic','historical-clinic','UTC','published'),($2,'Second Clinic','second-clinic','UTC','published')")
        .bind(clinic)
        .bind(clinic_two)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES ($1,$2,'active')")
        .bind(clinic)
        .bind(actor)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES ($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(actor)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES ($1,$2,'Historical Professional',true),($3,$4,'Other Professional',true)")
        .bind(professional)
        .bind(clinic)
        .bind(professional_two)
        .bind(clinic_two)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES ($1,$2,'Historical Service',30,100,true)")
        .bind(service)
        .bind(clinic)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES ($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO appointments(id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status) VALUES ($1,$2,$3,$4,$5,'2027-01-07 14:00:00+00','2027-01-07 14:30:00+00','confirmed')")
        .bind(appointment)
        .bind(clinic)
        .bind(patient)
        .bind(professional)
        .bind(service)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO global_authority_audit(actor_type,operator_id,operation_type,target_user_id,previous_state,resulting_state) VALUES ('operator','historical-seed','grant',$1,'{}','{}')")
        .bind(actor)
        .execute(pool)
        .await
        .unwrap();
    (actor, clinic, professional, appointment, clinic_two)
}

#[tokio::test]
async fn migration_0009_preserves_history_and_enforces_operational_audit_constraints() {
    let db = db().await;
    let (actor, clinic, professional, appointment, clinic_two) =
        seed_historical_data(&db.pool).await;
    let memberships_before: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT clinic_id,user_id,status::text FROM clinic_memberships ORDER BY clinic_id,user_id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let roles_before: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT clinic_id,user_id,role::text FROM clinic_membership_roles ORDER BY clinic_id,user_id,role",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let historical_before: (
        Vec<ClinicSnapshot>,
        Vec<AppointmentSnapshot>,
        Vec<ProfessionalSnapshot>,
        Vec<GlobalAuditSnapshot>,
    ) = (
        sqlx::query_as("SELECT id,slug,name,timezone,publication_status::text,created_at FROM clinics ORDER BY id")
            .fetch_all(&db.pool)
            .await
            .unwrap(),
        sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments ORDER BY id")
            .fetch_all(&db.pool)
            .await
            .unwrap(),
        sqlx::query_as("SELECT id,clinic_id,display_name,active::text FROM professionals ORDER BY id")
            .fetch_all(&db.pool)
            .await
            .unwrap(),
        sqlx::query_as("SELECT id,actor_type::text,operator_id,operation_type,target_user_id,target_clinic_id,previous_state,resulting_state,created_at FROM global_authority_audit ORDER BY id")
            .fetch_all(&db.pool)
            .await
            .unwrap(),
    );
    migrations_through(9).run(&db.pool).await.unwrap();
    let historical_after: (
        Vec<ClinicSnapshot>,
        Vec<AppointmentSnapshot>,
        Vec<ProfessionalSnapshot>,
        Vec<GlobalAuditSnapshot>,
    ) = (
        sqlx::query_as("SELECT id,slug,name,timezone,publication_status::text,created_at FROM clinics ORDER BY id")
            .fetch_all(&db.pool)
            .await
            .unwrap(),
        sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments ORDER BY id")
            .fetch_all(&db.pool)
            .await
            .unwrap(),
        sqlx::query_as("SELECT id,clinic_id,display_name,active::text FROM professionals ORDER BY id")
            .fetch_all(&db.pool)
            .await
            .unwrap(),
        sqlx::query_as("SELECT id,actor_type::text,operator_id,operation_type,target_user_id,target_clinic_id,previous_state,resulting_state,created_at FROM global_authority_audit ORDER BY id")
            .fetch_all(&db.pool)
            .await
            .unwrap(),
    );
    assert_eq!(historical_after, historical_before);
    let memberships_after: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT clinic_id,user_id,status::text FROM clinic_memberships ORDER BY clinic_id,user_id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let roles_after: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT clinic_id,user_id,role::text FROM clinic_membership_roles ORDER BY clinic_id,user_id,role",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(memberships_after, memberships_before);
    assert_eq!(roles_after, roles_before);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );

    let migration = ALL_MIGRATIONS
        .iter()
        .find(|item| item.version == 9)
        .unwrap();
    let stored_checksum: Vec<u8> =
        sqlx::query_scalar("SELECT checksum FROM _sqlx_migrations WHERE version=9")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(stored_checksum, migration.checksum.as_ref());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT version FROM _sqlx_migrations WHERE version=9")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        9
    );
    ALL_MIGRATIONS.run(&db.pool).await.unwrap();

    let nonexistent_actor = Uuid::from_u128(99);
    let (code, constraint) = sqlstate(sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES ($1,$2,'professional_create','professional',$3,NULL,'{}')")
        .bind(nonexistent_actor).bind(clinic).bind(professional).execute(&db.pool).await);
    assert_eq!(code, "23503");
    assert_eq!(
        constraint.as_deref(),
        Some("clinic_operational_audit_actor_user_id_fkey")
    );

    let nonexistent_clinic = Uuid::from_u128(100);
    let (code, constraint) = sqlstate(sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES ($1,$2,'professional_create','professional',$3,NULL,'{}')")
        .bind(actor).bind(nonexistent_clinic).bind(professional).execute(&db.pool).await);
    assert_eq!(code, "23503");
    assert_eq!(
        constraint.as_deref(),
        Some("clinic_operational_audit_clinic_id_fkey")
    );

    let nonexistent_professional = Uuid::from_u128(101);
    let (code, constraint) = sqlstate(sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES ($1,$2,'professional_create','professional',$3,NULL,'{}')")
        .bind(actor).bind(clinic).bind(nonexistent_professional).execute(&db.pool).await);
    assert_eq!(code, "23503");
    assert_eq!(
        constraint.as_deref(),
        Some("clinic_operational_audit_target_id_clinic_id_fkey")
    );

    let (code, constraint) = sqlstate(sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES ($1,$2,'professional_create','professional',$3,NULL,'{}')")
        .bind(actor).bind(clinic).bind(Uuid::from_u128(8)).execute(&db.pool).await);
    assert_eq!(code, "23503");
    assert_eq!(
        constraint.as_deref(),
        Some("clinic_operational_audit_target_id_clinic_id_fkey")
    );

    let (code, _) = sqlstate(sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES ($1,$2,'invalid'::clinic_operational_audit_operation,'professional',$3,NULL,'{}')")
        .bind(actor).bind(clinic).bind(professional).execute(&db.pool).await);
    assert_eq!(code, "22P02");
    let (code, _) = sqlstate(sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES ($1,$2,'professional_create','invalid'::clinic_operational_audit_target,$3,NULL,'{}')")
        .bind(actor).bind(clinic).bind(professional).execute(&db.pool).await);
    assert_eq!(code, "22P02");
    let (code, constraint) = sqlstate(sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES ($1,$2,'professional_rename','professional',$3,NULL,'{}')")
        .bind(actor).bind(clinic).bind(professional).execute(&db.pool).await);
    assert_eq!(code, "23514");
    assert_eq!(
        constraint.as_deref(),
        Some("clinic_operational_audit_state_consistency")
    );

    assert_eq!(appointment, Uuid::from_u128(6));
    assert_eq!(clinic_two, Uuid::from_u128(7));
    cleanup(db).await;
}
