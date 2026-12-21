use std::borrow::Cow;

use chrono::{DateTime, Utc};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static ALL_MIGRATIONS: Migrator = sqlx::migrate!();

type PatientSnapshot = (
    Uuid,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<chrono::NaiveDate>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    DateTime<Utc>,
    DateTime<Utc>,
);

fn migrations_through_0005() -> Migrator {
    Migrator {
        migrations: Cow::Owned(ALL_MIGRATIONS.iter().take(5).cloned().collect()),
        ignore_missing: false,
        locking: true,
        no_tx: false,
    }
}

async fn database() -> (PgPool, PgPool, String) {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_migration_{}", Uuid::new_v4().simple());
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
        .max_connections(4)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    (pool, admin, name)
}

async fn cleanup(pool: PgPool, admin: PgPool, name: String) {
    pool.close().await;
    sqlx::query(&format!("DROP DATABASE {name} WITH (FORCE)"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

async fn migrate_to_0005(pool: &PgPool) {
    migrations_through_0005().run(pool).await.unwrap();
}

#[tokio::test]
async fn migration_0006_succeeds_on_fresh_database() {
    let (pool, admin, name) = database().await;
    ALL_MIGRATIONS.run(&pool).await.unwrap();
    let exists: bool =
        sqlx::query_scalar("SELECT to_regclass('clinic_membership_roles') IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(exists);
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn migration_0006_upgrades_existing_0005_schema() {
    let (pool, admin, name) = database().await;
    migrate_to_0005(&pool).await;
    let clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let admin_user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL), ($2, NULL)")
        .bind(owner)
        .bind(admin_user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1, 'legacy', 'Legacy', 'UTC', 'published')").bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_memberships (clinic_id,user_id,role) VALUES ($1,$2,'owner'),($1,$3,'admin')").bind(clinic).bind(owner).bind(admin_user).execute(&pool).await.unwrap();
    ALL_MIGRATIONS.run(&pool).await.unwrap();
    let owner_state: (String, String) = sqlx::query_as("SELECT m.status::text, r.role::text FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.user_id=$1").bind(owner).fetch_one(&pool).await.unwrap();
    assert_eq!(owner_state, ("active".into(), "owner".into()));
    let admin_state: String =
        sqlx::query_scalar("SELECT status::text FROM clinic_memberships WHERE user_id=$1")
            .bind(admin_user)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(admin_state, "inactive");
    let admin_roles: i64 =
        sqlx::query_scalar("SELECT count(*) FROM clinic_membership_roles WHERE user_id=$1")
            .bind(admin_user)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(admin_roles, 0);
    let memberships_before: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT clinic_id,user_id,status::text FROM clinic_memberships ORDER BY clinic_id,user_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let roles_before: Vec<(Uuid, Uuid, String)> = sqlx::query_as("SELECT clinic_id,user_id,role::text FROM clinic_membership_roles ORDER BY clinic_id,user_id,role").fetch_all(&pool).await.unwrap();
    let provenance_before: Vec<(Uuid, Uuid, String, String, DateTime<Utc>)> = sqlx::query_as("SELECT clinic_id,user_id,legacy_role,source_migration,migrated_at FROM clinic_membership_legacy_roles ORDER BY clinic_id,user_id").fetch_all(&pool).await.unwrap();
    let metadata_before: Vec<(i64, bool, Vec<u8>)> =
        sqlx::query_as("SELECT version,success,checksum FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    ALL_MIGRATIONS.run(&pool).await.unwrap();
    let memberships_after: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT clinic_id,user_id,status::text FROM clinic_memberships ORDER BY clinic_id,user_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let roles_after: Vec<(Uuid, Uuid, String)> = sqlx::query_as("SELECT clinic_id,user_id,role::text FROM clinic_membership_roles ORDER BY clinic_id,user_id,role").fetch_all(&pool).await.unwrap();
    let provenance_after: Vec<(Uuid, Uuid, String, String, DateTime<Utc>)> = sqlx::query_as("SELECT clinic_id,user_id,legacy_role,source_migration,migrated_at FROM clinic_membership_legacy_roles ORDER BY clinic_id,user_id").fetch_all(&pool).await.unwrap();
    let metadata_after: Vec<(i64, bool, Vec<u8>)> =
        sqlx::query_as("SELECT version,success,checksum FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(memberships_after, memberships_before);
    assert_eq!(roles_after, roles_before);
    assert_eq!(provenance_after, provenance_before);
    assert_eq!(metadata_after, metadata_before);
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn migration_0006_preserves_exact_legacy_provenance() {
    let (pool, admin, name) = database().await;
    migrate_to_0005(&pool).await;
    let clinic = Uuid::new_v4();
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL)")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone) VALUES ($1, 'ownerless', 'Ownerless', 'UTC')").bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_memberships (clinic_id,user_id,role) VALUES ($1,$2,'admin')")
        .bind(clinic)
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    ALL_MIGRATIONS.run(&pool).await.unwrap();
    let provenance: (Uuid, Uuid, String) =
        sqlx::query_as("SELECT clinic_id,user_id,legacy_role FROM clinic_membership_legacy_roles")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(provenance, (clinic, user, "admin".into()));
    let owner_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM clinic_membership_roles WHERE role='owner'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(owner_count, 0);
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn migration_0006_records_sqlx_metadata() {
    let (pool, admin, name) = database().await;
    ALL_MIGRATIONS.run(&pool).await.unwrap();
    let metadata: Vec<(i64, String, bool, Vec<u8>)> = sqlx::query_as(
        "SELECT version,description,success,checksum FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let expected_versions = ALL_MIGRATIONS
        .iter()
        .map(|migration| migration.version)
        .collect::<Vec<_>>();
    assert_eq!(metadata.len(), expected_versions.len());
    assert_eq!(
        metadata.iter().map(|row| row.0).collect::<Vec<_>>(),
        expected_versions
    );
    assert!(metadata.iter().all(|row| row.2));
    for (version, description, success, checksum) in metadata {
        let migration = ALL_MIGRATIONS
            .iter()
            .find(|migration| migration.version == version)
            .unwrap();
        assert_eq!(description, migration.description.as_ref());
        assert!(success);
        assert_eq!(checksum, migration.checksum.as_ref());
    }
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn migration_0006_rejects_duplicate_and_orphan_roles() {
    let (pool, admin, name) = database().await;
    ALL_MIGRATIONS.run(&pool).await.unwrap();
    let clinic = Uuid::new_v4();
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL)")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone) VALUES ($1, 'constraints', 'Constraints', 'UTC')").bind(clinic).execute(&pool).await.unwrap();
    sqlx::query(
        "INSERT INTO clinic_memberships (clinic_id,user_id,status) VALUES ($1,$2,'active')",
    )
    .bind(clinic)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    let duplicate = sqlx::query(
        "INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        duplicate.as_database_error().unwrap().code().as_deref(),
        Some("23505")
    );
    let orphan = sqlx::query(
        "INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(Uuid::new_v4())
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        orphan.as_database_error().unwrap().code().as_deref(),
        Some("23503")
    );
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn migration_0006_rolls_back_on_failure() {
    let (pool, admin, name) = database().await;
    migrate_to_0005(&pool).await;

    let clinic = Uuid::new_v4();
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL)")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinics (id, slug, name, timezone) VALUES ($1, 'rollback', 'Rollback', 'UTC')",
    )
    .bind(clinic)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO clinic_memberships (clinic_id,user_id,role) VALUES ($1,$2,'owner')")
        .bind(clinic)
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let original: (Uuid, Uuid, String) = sqlx::query_as(
        "SELECT clinic_id,user_id,role FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(user)
    .fetch_one(&pool)
    .await
    .unwrap();

    // This conflict is deliberately created before migration 0006. The migration
    // reaches CREATE TABLE clinic_membership_roles after renaming the legacy table.
    sqlx::query("CREATE TABLE clinic_membership_roles (sentinel INTEGER NOT NULL)")
        .execute(&pool)
        .await
        .unwrap();

    let failure = ALL_MIGRATIONS.run(&pool).await.unwrap_err();
    let failure_text = failure.to_string();
    assert!(
        failure_text.contains("clinic_membership_roles"),
        "{failure_text}"
    );
    if let sqlx::migrate::MigrateError::ExecuteMigration(error, _) = &failure {
        assert_eq!(
            error.as_database_error().and_then(|e| e.code()).as_deref(),
            Some("42P07")
        );
    }

    let legacy_exists: bool = sqlx::query_scalar(
        "SELECT to_regclass('clinic_memberships') IS NOT NULL AND to_regclass('clinic_memberships_legacy') IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(legacy_exists);
    let after: (Uuid, Uuid, String) = sqlx::query_as(
        "SELECT clinic_id,user_id,role FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(user)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(after, original);
    let new_schema_exists: bool =
        sqlx::query_scalar("SELECT to_regclass('clinic_membership_legacy_roles') IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!new_schema_exists);
    let enum_types: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_type WHERE typname IN ('clinic_membership_status','clinic_membership_role')").fetch_one(&pool).await.unwrap();
    assert_eq!(enum_types, 0);
    let conflict_exists: bool =
        sqlx::query_scalar("SELECT to_regclass('clinic_membership_roles') IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(conflict_exists);
    let sentinel_exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_name='clinic_membership_roles' AND column_name='sentinel')").fetch_one(&pool).await.unwrap();
    assert!(sentinel_exists);
    let applied: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM _sqlx_migrations WHERE version=6)")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!applied);

    // SQLx releases the advisory migration lock when the failed connection is
    // dropped. Reconnect before removing the test conflict and retrying.
    pool.close().await;
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    sqlx::query("DROP TABLE clinic_membership_roles")
        .execute(&pool)
        .await
        .unwrap();
    ALL_MIGRATIONS.run(&pool).await.unwrap();
    let migrated_owner: (String, String) = sqlx::query_as(
        "SELECT m.status::text,r.role::text FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2",
    )
    .bind(clinic)
    .bind(user)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(migrated_owner, ("active".into(), "owner".into()));
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn migration_0006_preserves_appointments_and_patient_profiles() {
    let (pool, admin, name) = database().await;
    migrate_to_0005(&pool).await;

    let clinic = Uuid::from_u128(0x100);
    let owner = Uuid::from_u128(0x101);
    let patient = Uuid::from_u128(0x102);
    let professional = Uuid::from_u128(0x103);
    let service = Uuid::from_u128(0x104);
    let appointment = Uuid::from_u128(0x105);
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL), ($2, NULL)")
        .bind(owner)
        .bind(patient)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO patient_profiles (user_id,first_name,last_name,document_type,document_number,birth_date,contact_email,phone,province,city) VALUES ($1,'Ada','Lovelace','DNI','12345678','1815-12-10','ada@example.test','555-0100','Buenos Aires','La Plata')")
        .bind(patient)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id,slug,name,timezone,publication_status) VALUES ($1,'historical','Historical Clinic','America/Argentina/Buenos_Aires','published')")
        .bind(clinic)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_memberships (clinic_id,user_id,role) VALUES ($1,$2,'owner')")
        .bind(clinic)
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professionals (id,clinic_id,display_name,active) VALUES ($1,$2,'Dr. Historical',true)")
        .bind(professional)
        .bind(clinic)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services (id,clinic_id,name,duration_minutes,price_cents,active) VALUES ($1,$2,'Historical Consultation',45,12500,true)")
        .bind(service)
        .bind(clinic)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professional_services (professional_id,clinic_id,service_id) VALUES ($1,$2,$3)")
        .bind(professional)
        .bind(clinic)
        .bind(service)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO appointments (id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status) VALUES ($1,$2,$3,$4,$5,'2030-01-02T14:00:00Z','2030-01-02T14:45:00Z','completed')")
        .bind(appointment)
        .bind(clinic)
        .bind(patient)
        .bind(professional)
        .bind(service)
        .execute(&pool)
        .await
        .unwrap();

    let users_before: Vec<(Uuid, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id,external_subject,created_at FROM users WHERE id IN ($1,$2) ORDER BY id",
    )
    .bind(owner)
    .bind(patient)
    .fetch_all(&pool)
    .await
    .unwrap();
    let patient_before: PatientSnapshot = sqlx::query_as("SELECT user_id,first_name,last_name,document_type,document_number,birth_date,contact_email,phone,province,city,created_at,updated_at FROM patient_profiles WHERE user_id=$1")
        .bind(patient).fetch_one(&pool).await.unwrap();
    let clinic_before: (Uuid, String, String, String, String, DateTime<Utc>) = sqlx::query_as(
        "SELECT id,slug,name,timezone,publication_status::text,created_at FROM clinics WHERE id=$1",
    )
    .bind(clinic)
    .fetch_one(&pool)
    .await
    .unwrap();
    let professional_before: (Uuid, Uuid, String, bool) =
        sqlx::query_as("SELECT id,clinic_id,display_name,active FROM professionals WHERE id=$1")
            .bind(professional)
            .fetch_one(&pool)
            .await
            .unwrap();
    let service_before: (Uuid, Uuid, String, i32, i32, bool) = sqlx::query_as(
        "SELECT id,clinic_id,name,duration_minutes,price_cents,active FROM services WHERE id=$1",
    )
    .bind(service)
    .fetch_one(&pool)
    .await
    .unwrap();
    let offering_before: (Uuid, Uuid, Uuid) = sqlx::query_as("SELECT professional_id,clinic_id,service_id FROM professional_services WHERE professional_id=$1 AND service_id=$2")
        .bind(professional).bind(service).fetch_one(&pool).await.unwrap();
    let appointment_before: (Uuid, Uuid, Uuid, Uuid, Uuid, DateTime<Utc>, DateTime<Utc>, String) = sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments WHERE id=$1")
        .bind(appointment).fetch_one(&pool).await.unwrap();

    ALL_MIGRATIONS.run(&pool).await.unwrap();

    let users_after: Vec<(Uuid, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id,external_subject,created_at FROM users WHERE id IN ($1,$2) ORDER BY id",
    )
    .bind(owner)
    .bind(patient)
    .fetch_all(&pool)
    .await
    .unwrap();
    let patient_after: PatientSnapshot = sqlx::query_as("SELECT user_id,first_name,last_name,document_type,document_number,birth_date,contact_email,phone,province,city,created_at,updated_at FROM patient_profiles WHERE user_id=$1")
        .bind(patient).fetch_one(&pool).await.unwrap();
    let clinic_after: (Uuid, String, String, String, String, DateTime<Utc>) = sqlx::query_as(
        "SELECT id,slug,name,timezone,publication_status::text,created_at FROM clinics WHERE id=$1",
    )
    .bind(clinic)
    .fetch_one(&pool)
    .await
    .unwrap();
    let professional_after: (Uuid, Uuid, String, bool) =
        sqlx::query_as("SELECT id,clinic_id,display_name,active FROM professionals WHERE id=$1")
            .bind(professional)
            .fetch_one(&pool)
            .await
            .unwrap();
    let service_after: (Uuid, Uuid, String, i32, i32, bool) = sqlx::query_as(
        "SELECT id,clinic_id,name,duration_minutes,price_cents,active FROM services WHERE id=$1",
    )
    .bind(service)
    .fetch_one(&pool)
    .await
    .unwrap();
    let offering_after: (Uuid, Uuid, Uuid) = sqlx::query_as("SELECT professional_id,clinic_id,service_id FROM professional_services WHERE professional_id=$1 AND service_id=$2")
        .bind(professional).bind(service).fetch_one(&pool).await.unwrap();
    let appointment_after: (Uuid, Uuid, Uuid, Uuid, Uuid, DateTime<Utc>, DateTime<Utc>, String) = sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments WHERE id=$1")
        .bind(appointment).fetch_one(&pool).await.unwrap();
    let owner_after: (String, String) = sqlx::query_as("SELECT m.status::text,r.role::text FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2")
        .bind(clinic).bind(owner).fetch_one(&pool).await.unwrap();

    assert_eq!(users_after, users_before);
    assert_eq!(patient_after, patient_before);
    assert_eq!(clinic_after, clinic_before);
    assert_eq!(professional_after, professional_before);
    assert_eq!(service_after, service_before);
    assert_eq!(offering_after, offering_before);
    assert_eq!(appointment_after, appointment_before);
    assert_eq!(owner_after, ("active".into(), "owner".into()));
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn migration_0006_enforces_provenance_deletion_restrictions() {
    let (pool, admin, name) = database().await;
    migrate_to_0005(&pool).await;

    let clinic = Uuid::from_u128(0x200);
    let owner = Uuid::from_u128(0x201);
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, NULL)")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone) VALUES ($1,'provenance','Provenance Clinic','UTC')")
        .bind(clinic)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_memberships (clinic_id,user_id,role) VALUES ($1,$2,'owner')")
        .bind(clinic)
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();

    ALL_MIGRATIONS.run(&pool).await.unwrap();
    let provenance_before: (Uuid, Uuid, String, String, DateTime<Utc>) = sqlx::query_as(
        "SELECT clinic_id,user_id,legacy_role,source_migration,migrated_at FROM clinic_membership_legacy_roles WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    let membership: (String, String) = sqlx::query_as(
        "SELECT m.status::text,r.role::text FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2",
    )
    .bind(clinic)
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(membership, ("active".into(), "owner".into()));

    let deleted = sqlx::query("DELETE FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2")
        .bind(clinic)
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(deleted.rows_affected(), 1);
    let membership_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    let role_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(membership_count, 0);
    assert_eq!(role_count, 0);
    let provenance_after_membership_delete: (Uuid, Uuid, String, String, DateTime<Utc>) =
        sqlx::query_as(
            "SELECT clinic_id,user_id,legacy_role,source_migration,migrated_at FROM clinic_membership_legacy_roles WHERE clinic_id=$1 AND user_id=$2",
        )
        .bind(clinic)
        .bind(owner)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(provenance_after_membership_delete, provenance_before);

    let clinic_error = sqlx::query("DELETE FROM clinics WHERE id=$1")
        .bind(clinic)
        .execute(&pool)
        .await
        .unwrap_err();
    let clinic_db_error = clinic_error.as_database_error().unwrap();
    assert_eq!(clinic_db_error.code().as_deref(), Some("23503"));
    assert_eq!(
        clinic_db_error.constraint(),
        Some("clinic_membership_legacy_roles_clinic_id_fkey")
    );
    let clinic_exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM clinics WHERE id=$1)")
            .bind(clinic)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(clinic_exists);

    let user_error = sqlx::query("DELETE FROM users WHERE id=$1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap_err();
    let user_db_error = user_error.as_database_error().unwrap();
    assert_eq!(user_db_error.code().as_deref(), Some("23503"));
    assert_eq!(
        user_db_error.constraint(),
        Some("clinic_membership_legacy_roles_user_id_fkey")
    );
    let user_exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id=$1)")
        .bind(owner)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(user_exists);
    let provenance_after_restrictions: (Uuid, Uuid, String, String, DateTime<Utc>) =
        sqlx::query_as(
            "SELECT clinic_id,user_id,legacy_role,source_migration,migrated_at FROM clinic_membership_legacy_roles WHERE clinic_id=$1 AND user_id=$2",
        )
        .bind(clinic)
        .bind(owner)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(provenance_after_restrictions, provenance_before);
    cleanup(pool, admin, name).await;
}
