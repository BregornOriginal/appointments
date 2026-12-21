use std::borrow::Cow;

use serde_json::Value;
use sqlx::{
    PgPool,
    migrate::{Migration, MigrationType, Migrator},
    postgres::PgPoolOptions,
};
use uuid::Uuid;

static ALL_MIGRATIONS: Migrator = sqlx::migrate!();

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

async fn database(version: i64) -> Db {
    let options: sqlx::postgres::PgConnectOptions = std::env::var("TEST_DATABASE_URL")
        .expect("TEST_DATABASE_URL must be configured")
        .parse()
        .unwrap();
    let name = format!("bookflow_m75_audit_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    let server_version: String = sqlx::query_scalar("SELECT current_setting('server_version_num')")
        .fetch_one(&admin)
        .await
        .unwrap();
    assert!(server_version.starts_with("17"));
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

async fn reconnect(db: &mut Db) {
    db.pool.close().await;
    let options: sqlx::postgres::PgConnectOptions = std::env::var("TEST_DATABASE_URL")
        .expect("TEST_DATABASE_URL must be configured")
        .parse()
        .unwrap();
    db.pool = PgPoolOptions::new()
        .max_connections(8)
        .connect_with(options.database(&db.name))
        .await
        .unwrap();
}

async fn seed(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid, Uuid, Uuid) {
    let actor = Uuid::new_v4();
    let clinic = Uuid::new_v4();
    let other_clinic = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let locality = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id, external_subject) VALUES ($1, 'm75-audit-actor')")
        .bind(actor)
        .execute(pool)
        .await
        .unwrap();
    for (id, slug) in [
        (clinic, "m75-audit-clinic"),
        (other_clinic, "m75-audit-other"),
    ] {
        sqlx::query("INSERT INTO clinics(id, slug, name, timezone, publication_status) VALUES ($1, $2, 'Audit Clinic', 'UTC', 'published')")
            .bind(id)
            .bind(slug)
            .execute(pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO professionals(id, clinic_id, display_name, active) VALUES ($1, $2, 'Audit Professional', true)")
        .bind(professional)
        .bind(clinic)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services(id, clinic_id, name, duration_minutes, price_cents, active) VALUES ($1, $2, 'Audit Service', 30, 100, true)")
        .bind(service)
        .bind(clinic)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id, schema_version, admission_sequence, provinces_sha256, localities_sha256) VALUES ('baseline', 1, 1, $1, $2)")
        .bind("1".repeat(64))
        .bind("2".repeat(64))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_provinces(id, name, source, snapshot_id) VALUES ('06', 'Buenos Aires', 'test', 'baseline')")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_localities(id, province_id, name, department_id, department_name, category, source, last_seen_snapshot_id) VALUES ($1, '06', 'Audit Locality', NULL, NULL, 'Localidad simple', 'test', 'baseline')")
        .bind(locality.to_string())
        .execute(pool)
        .await
        .unwrap();
    (actor, clinic, other_clinic, professional, service, locality)
}

fn diagnostic(result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>) -> (String, String) {
    let error = result.expect_err("statement unexpectedly succeeded");
    let database = error.as_database_error().expect("expected database error");
    (
        database.code().unwrap().to_string(),
        database.constraint().unwrap_or_default().to_owned(),
    )
}

async fn insert_profile_audit(
    pool: &PgPool,
    actor: Uuid,
    clinic: Uuid,
    previous: Option<Value>,
    resulting: Value,
) {
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1, $2, 'clinic_directory_profile_replace', 'clinic_directory_profile', $2, $3, $4)")
        .bind(actor)
        .bind(clinic)
        .bind(previous)
        .bind(resulting)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn clean_install_and_upgrade_preserve_history_and_add_two_migrations() {
    let db = database(14).await;
    let (actor, clinic, _, professional, service, _) = seed(&db.pool).await;
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, association_service_id, previous_state, resulting_state) VALUES ($1, $2, 'professional_create', 'professional', $3, NULL, NULL, '{\"name\":\"created\"}'), ($1, $2, 'professional_service_assign', 'professional_service', $3, $4, NULL, '{}')")
        .bind(actor)
        .bind(clinic)
        .bind(professional)
        .bind(service)
        .execute(&db.pool)
        .await
        .unwrap();
    let historical: Vec<Value> =
        sqlx::query_scalar("SELECT to_jsonb(a) FROM clinic_operational_audit a ORDER BY id")
            .fetch_all(&db.pool)
            .await
            .unwrap();

    ALL_MIGRATIONS.run(&db.pool).await.unwrap();
    ALL_MIGRATIONS.run(&db.pool).await.unwrap();

    let current: Vec<Value> = sqlx::query_scalar("SELECT to_jsonb(a) - 'directory_profile_target_clinic_id' FROM clinic_operational_audit a ORDER BY id")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    let historical_without_new_column: Vec<Value> = historical.to_vec();
    assert_eq!(current, historical_without_new_column);
    assert_eq!(current.len(), 2);
    let legacy_typed_targets: Vec<Option<Uuid>> = sqlx::query_scalar(
        "SELECT directory_profile_target_clinic_id FROM clinic_operational_audit ORDER BY id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(legacy_typed_targets, vec![None, None]);
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM pg_enum WHERE enumtypid = 'clinic_operational_audit_operation'::regtype AND enumlabel = 'clinic_directory_profile_replace')")
            .fetch_one(&db.pool)
            .await
            .unwrap()
    );
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_name = 'clinic_operational_audit' AND column_name = 'directory_profile_target_clinic_id')")
            .fetch_one(&db.pool)
            .await
            .unwrap()
    );
    let association_service: Uuid = sqlx::query_scalar("SELECT association_service_id FROM clinic_operational_audit WHERE operation = 'professional_service_assign'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(association_service, service);
    cleanup(db).await;
}

#[tokio::test]
async fn profile_states_targets_fk_and_deletion_history_are_enforced() {
    let db = database(16).await;
    let (actor, clinic, other_clinic, _, _, locality) = seed(&db.pool).await;
    let object = serde_json::json!({
        "locality_id": locality.to_string(),
        "province_id": "06",
        "address_line": "Address",
        "postal_code": "1900",
        "website_url": "https://example.test",
        "short_description": "Description",
        "contact_changes": ["public_email", "public_phone"]
    });
    insert_profile_audit(&db.pool, actor, clinic, None, object.clone()).await;
    insert_profile_audit(
        &db.pool,
        actor,
        clinic,
        Some(object.clone()),
        object.clone(),
    )
    .await;
    insert_profile_audit(&db.pool, actor, clinic, Some(object.clone()), Value::Null).await;
    let typed: Vec<Uuid> = sqlx::query_scalar("SELECT directory_profile_target_clinic_id FROM clinic_operational_audit WHERE target_type = 'clinic_directory_profile' ORDER BY occurred_at, id")
        .fetch_all(&db.pool)
        .await
        .unwrap();
    assert_eq!(typed, vec![clinic, clinic, clinic]);

    sqlx::query("INSERT INTO clinic_directory_profiles(clinic_id, locality_id) VALUES ($1, $2)")
        .bind(clinic)
        .bind(locality.to_string())
        .execute(&db.pool)
        .await
        .unwrap();
    let before_delete: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE target_type = 'clinic_directory_profile'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM clinic_directory_profiles WHERE clinic_id = $1")
        .bind(clinic)
        .execute(&db.pool)
        .await
        .unwrap();
    let after_delete: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit WHERE target_type = 'clinic_directory_profile'")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(after_delete, before_delete);

    let invalid_scalar = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1, $2, 'clinic_directory_profile_replace', 'clinic_directory_profile', $2, '{}', '1')")
        .bind(actor)
        .bind(clinic)
        .execute(&db.pool)
        .await;
    assert_eq!(diagnostic(invalid_scalar).0, "23514");
    let invalid_json_null_previous = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1, $2, 'clinic_directory_profile_replace', 'clinic_directory_profile', $2, 'null', '{}')")
        .bind(actor)
        .bind(clinic)
        .execute(&db.pool)
        .await;
    assert_eq!(diagnostic(invalid_json_null_previous).0, "23514");
    let invalid_array = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1, $2, 'clinic_directory_profile_replace', 'clinic_directory_profile', $2, '[]', '{}')")
        .bind(actor)
        .bind(clinic)
        .execute(&db.pool)
        .await;
    assert_eq!(diagnostic(invalid_array).0, "23514");
    let invalid_sql_null_result = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1, $2, 'clinic_directory_profile_replace', 'clinic_directory_profile', $2, '{}', NULL)")
        .bind(actor)
        .bind(clinic)
        .execute(&db.pool)
        .await;
    assert_eq!(diagnostic(invalid_sql_null_result).0, "23502");
    let invalid_sql_null_previous_json_null_result = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1, $2, 'clinic_directory_profile_replace', 'clinic_directory_profile', $2, NULL, 'null')")
        .bind(actor)
        .bind(clinic)
        .execute(&db.pool)
        .await;
    assert_eq!(
        diagnostic(invalid_sql_null_previous_json_null_result),
        (
            "23514".into(),
            "clinic_operational_audit_state_consistency".into()
        )
    );
    let cross_clinic = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1, $2, 'clinic_directory_profile_replace', 'clinic_directory_profile', $3, NULL, '{}')")
        .bind(actor)
        .bind(clinic)
        .bind(other_clinic)
        .execute(&db.pool)
        .await;
    assert_eq!(diagnostic(cross_clinic).0, "23514");
    let invalid_pair = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1, $2, 'professional_rename', 'clinic_directory_profile', $2, '{}', '{}')")
        .bind(actor)
        .bind(clinic)
        .execute(&db.pool)
        .await;
    assert_eq!(diagnostic(invalid_pair).0, "23514");
    let unknown_target = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1, $2, 'clinic_directory_profile_replace', 'clinic_directory_profile', $3, NULL, '{}')")
        .bind(actor)
        .bind(clinic)
        .bind(Uuid::new_v4())
        .execute(&db.pool)
        .await;
    // The target-consistency CHECK rejects an unknown target before the typed
    // target FK can be evaluated. The FK remains verified structurally below;
    // this direct malformed-row path is not independent FK evidence.
    assert_eq!(
        diagnostic(unknown_target),
        (
            "23514".into(),
            "clinic_operational_audit_target_consistency".into()
        )
    );
    cleanup(db).await;
}

#[tokio::test]
async fn missing_typed_target_is_rejected_when_trigger_is_bypassed() {
    let db = database(16).await;
    let (actor, clinic, _, _, _, _) = seed(&db.pool).await;
    sqlx::query("ALTER TABLE clinic_operational_audit DISABLE TRIGGER clinic_operational_audit_typed_target_trigger")
        .execute(&db.pool)
        .await
        .unwrap();
    let missing = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id, clinic_id, operation, target_type, target_id, directory_profile_target_clinic_id, previous_state, resulting_state) VALUES ($1, $2, 'clinic_directory_profile_replace', 'clinic_directory_profile', $2, NULL, NULL, '{}')")
        .bind(actor)
        .bind(clinic)
        .execute(&db.pool)
        .await;
    assert_eq!(diagnostic(missing).0, "23514");
    sqlx::query("ALTER TABLE clinic_operational_audit ENABLE TRIGGER clinic_operational_audit_typed_target_trigger")
        .execute(&db.pool)
        .await
        .unwrap();
    cleanup(db).await;
}

#[tokio::test]
async fn migration_a_and_b_fail_atomically_and_recover_without_history_edits() {
    let mut db = database(14).await;
    let failing_a = Migration::new(
        15,
        Cow::Borrowed("clinic directory enum failure"),
        MigrationType::Simple,
        Cow::Borrowed(
            "ALTER TYPE clinic_operational_audit_operation ADD VALUE 'clinic_directory_profile_replace'; ALTER TYPE clinic_operational_audit_target ADD VALUE 'clinic_directory_profile'; SELECT 1 / 0;",
        ),
        false,
    );
    let mut migrations: Vec<_> = through(14).iter().cloned().collect();
    migrations.push(failing_a);
    let failed_a = (Migrator {
        migrations: Cow::Owned(migrations),
        ignore_missing: false,
        locking: true,
        no_tx: false,
    })
    .run(&db.pool)
    .await;
    assert!(matches!(
        failed_a,
        Err(sqlx::migrate::MigrateError::ExecuteMigration(_, 15))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM _sqlx_migrations WHERE version = 15")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );
    assert!(!sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM pg_enum WHERE enumtypid = 'clinic_operational_audit_operation'::regtype AND enumlabel = 'clinic_directory_profile_replace')").fetch_one(&db.pool).await.unwrap());

    reconnect(&mut db).await;
    through(15).run(&db.pool).await.unwrap();
    let failing_b_sql = format!(
        "{}\nSELECT 1 / 0;",
        include_str!("../migrations/0016_clinic_directory_profile_audit_constraints.sql")
    );
    let failing_b = Migration::new(
        16,
        Cow::Borrowed("clinic directory constraint failure"),
        MigrationType::Simple,
        Cow::Owned(failing_b_sql),
        false,
    );
    let mut migrations: Vec<_> = through(15).iter().cloned().collect();
    migrations.push(failing_b);
    let failed_b = (Migrator {
        migrations: Cow::Owned(migrations),
        ignore_missing: false,
        locking: true,
        no_tx: false,
    })
    .run(&db.pool)
    .await;
    assert!(matches!(
        failed_b,
        Err(sqlx::migrate::MigrateError::ExecuteMigration(_, 16))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM _sqlx_migrations WHERE version = 16")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );
    assert!(!sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_name = 'clinic_operational_audit' AND column_name = 'directory_profile_target_clinic_id')").fetch_one(&db.pool).await.unwrap());
    reconnect(&mut db).await;
    ALL_MIGRATIONS.run(&db.pool).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM _sqlx_migrations WHERE version BETWEEN 15 AND 16 AND success"
        )
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        2
    );
    cleanup(db).await;
}

#[tokio::test]
async fn directory_profile_audit_foreign_key_is_structurally_validated() {
    let db = database(16).await;
    let row: (bool, String, String, String, i16, String) = sqlx::query_as(
        "SELECT c.convalidated, c.confdeltype::text, c.confrelid::regclass::text, a.attname, c.confkey[1], referenced.attname FROM pg_constraint c JOIN pg_attribute a ON a.attrelid=c.conrelid AND a.attnum=c.conkey[1] JOIN pg_attribute referenced ON referenced.attrelid=c.confrelid AND referenced.attnum=c.confkey[1] WHERE c.conrelid='clinic_operational_audit'::regclass AND c.contype='f' AND a.attname='directory_profile_target_clinic_id'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(row.0);
    assert_eq!(row.1, "r");
    assert_eq!(row.2, "clinics");
    assert_eq!(row.3, "directory_profile_target_clinic_id");
    assert!(row.4 > 0);
    assert_eq!(row.5, "id");
    let references_profile_table: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_constraint c WHERE c.conrelid='clinic_operational_audit'::regclass AND c.contype='f' AND c.confrelid='clinic_directory_profiles'::regclass AND c.conkey @> ARRAY[(SELECT attnum FROM pg_attribute WHERE attrelid='clinic_operational_audit'::regclass AND attname='directory_profile_target_clinic_id')]::smallint[])",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(!references_profile_table);
    cleanup(db).await;
}
