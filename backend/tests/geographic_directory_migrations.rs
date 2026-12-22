use std::borrow::Cow;

use sha2::{Digest, Sha384};
use sqlx::{
    PgPool,
    migrate::{Migration, MigrationType, Migrator},
    postgres::PgPoolOptions,
};
use uuid::Uuid;

static ALL: Migrator = sqlx::migrate!();

fn through_0013() -> Migrator {
    Migrator {
        migrations: Cow::Owned(ALL.iter().take(13).cloned().collect()),
        ignore_missing: false,
        locking: true,
        no_tx: false,
    }
}

fn expected_server_version() -> String {
    let version = std::env::var("T004_EXPECTED_SERVER_VERSION")
        .expect("T004_EXPECTED_SERVER_VERSION must be configured");
    assert!(
        version.len() == 6
            && version.starts_with("17")
            && version.bytes().all(|byte| byte.is_ascii_digit()),
        "T004_EXPECTED_SERVER_VERSION must be a six-digit PostgreSQL 17 server_version_num"
    );
    version
}

async fn database() -> (PgPool, PgPool, String) {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    assert_eq!(options.get_host(), "127.0.0.1");
    let expected_port: u16 = std::env::var("T004_EXPECTED_PORT")
        .expect("T004_EXPECTED_PORT must be configured")
        .parse()
        .unwrap();
    assert_eq!(options.get_port(), expected_port);
    let expected_marker =
        std::env::var("T004_EXPECTED_MARKER").expect("T004_EXPECTED_MARKER must be configured");
    let expected_version = expected_server_version();
    let name = format!("bookflow_t004_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .unwrap();
    let server_version: String = sqlx::query_scalar("SELECT current_setting('server_version_num')")
        .fetch_one(&admin)
        .await
        .unwrap();
    assert_eq!(server_version, expected_version);
    let marker: String = sqlx::query_scalar(
        "SELECT marker FROM t004_verification_marker WHERE marker=$1 AND server_version_num=$2",
    )
    .bind(&expected_marker)
    .bind(&server_version)
    .fetch_one(&admin)
    .await
    .unwrap();
    assert_eq!(marker, expected_marker);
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
    let marker = std::env::var("T004_EXPECTED_MARKER").unwrap();
    let expected_version = expected_server_version();
    let marker_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM t004_verification_marker WHERE marker=$1 AND server_version_num=$2",
    )
    .bind(marker)
    .bind(expected_version)
    .fetch_one(&admin)
    .await
    .unwrap();
    assert_eq!(marker_count, 1);
    sqlx::query(&format!("DROP DATABASE {name} WITH (FORCE)"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}

async fn diagnostic(
    result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>,
) -> (String, String) {
    let error = result.expect_err("statement unexpectedly succeeded");
    let database = error.as_database_error().expect("expected database error");
    (
        database.code().unwrap().to_string(),
        database.constraint().unwrap_or_default().to_owned(),
    )
}

fn assert_custom_truncate_diagnostic(actual: (String, String)) {
    assert_eq!(
        actual,
        (
            "55006".into(),
            "geographic_catalog_truncate_protected".into()
        )
    );
}

fn assert_snapshot_truncate_diagnostic(actual: (String, String)) {
    assert!(
        actual == ("0A000".into(), "".into())
            || actual
                == (
                    "55006".into(),
                    "geographic_catalog_truncate_protected".into()
                ),
        "unexpected snapshot TRUNCATE diagnostic: {actual:?}"
    );
}

async fn seed_snapshots(pool: &PgPool) {
    for (id, sequence, byte) in [
        ("s1", 1_i64, '1'),
        ("s2", 2, '2'),
        ("s3", 3, '3'),
        ("s4", 4, '4'),
        ("s5", 5, '5'),
        ("s6", 6, '6'),
    ] {
        let hash = byte.to_string().repeat(64);
        sqlx::query("INSERT INTO georef_snapshots (snapshot_id, schema_version, admission_sequence, provinces_sha256, localities_sha256) VALUES ($1, 1, $2, $3, $4)")
            .bind(id).bind(sequence).bind(&hash).bind(&hash).execute(pool).await.unwrap();
    }
}

#[tokio::test]
async fn clean_install_enforces_relational_and_lifecycle_invariants() {
    let (pool, admin, name) = database().await;
    ALL.run(&pool).await.unwrap();

    let state: (Option<String>, Option<chrono::DateTime<chrono::Utc>>) =
        sqlx::query_as("SELECT active_snapshot_id, activated_at FROM georef_catalog_state")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(state, (None, None));
    seed_snapshots(&pool).await;
    let invalid_hash = sqlx::query("INSERT INTO georef_snapshots (snapshot_id, schema_version, admission_sequence, provinces_sha256, localities_sha256) VALUES ('invalid-hash', 1, 5, $1, $2)")
        .bind("A".repeat(64)).bind("2".repeat(64)).execute(&pool).await;
    assert_eq!(
        diagnostic(invalid_hash).await,
        (
            "23514".into(),
            "georef_snapshots_provinces_sha256_check".into()
        )
    );
    let nonpositive_sequence = sqlx::query("INSERT INTO georef_snapshots (snapshot_id, schema_version, admission_sequence, provinces_sha256, localities_sha256) VALUES ('zero-sequence', 1, 0, $1, $2)")
        .bind("5".repeat(64)).bind("6".repeat(64)).execute(&pool).await;
    assert_eq!(
        diagnostic(nonpositive_sequence).await,
        (
            "23514".into(),
            "georef_snapshots_admission_sequence_check".into()
        )
    );
    let duplicate_sequence = sqlx::query("INSERT INTO georef_snapshots (snapshot_id, schema_version, admission_sequence, provinces_sha256, localities_sha256) VALUES ('duplicate-sequence', 1, 1, $1, $2)")
        .bind("7".repeat(64)).bind("8".repeat(64)).execute(&pool).await;
    assert_eq!(
        diagnostic(duplicate_sequence).await,
        (
            "23505".into(),
            "georef_snapshots_admission_sequence_key".into()
        )
    );
    let duplicate_content = sqlx::query("INSERT INTO georef_snapshots (snapshot_id, schema_version, admission_sequence, provinces_sha256, localities_sha256) VALUES ('alias', 1, 7, $1, $2)")
        .bind("1".repeat(64)).bind("1".repeat(64)).execute(&pool).await;
    assert_eq!(
        diagnostic(duplicate_content).await,
        (
            "23505".into(),
            "georef_snapshots_content_identity_unique".into()
        )
    );
    let snapshot_update =
        sqlx::query("UPDATE georef_snapshots SET imported_at=now() WHERE snapshot_id='s1'")
            .execute(&pool)
            .await;
    assert_eq!(
        diagnostic(snapshot_update).await,
        ("55006".into(), "georef_snapshots_immutable".into())
    );
    let snapshot_delete = sqlx::query("DELETE FROM georef_snapshots WHERE snapshot_id='s1'")
        .execute(&pool)
        .await;
    assert_eq!(
        diagnostic(snapshot_delete).await,
        ("55006".into(), "georef_snapshots_immutable".into())
    );
    let singleton_delete = sqlx::query("DELETE FROM georef_catalog_state")
        .execute(&pool)
        .await;
    assert_eq!(
        diagnostic(singleton_delete).await,
        ("55006".into(), "georef_catalog_state_singleton".into())
    );
    sqlx::query("INSERT INTO geographic_provinces (id, name, source, snapshot_id) VALUES ('02', 'Córdoba', 'test', 's1')")
        .execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO geographic_provinces (id, name, source, snapshot_id) VALUES ('03', 'Corrientes', 'test', 's1')")
        .execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO geographic_localities (id, province_id, name, category, source, last_seen_snapshot_id) VALUES ('0001', '02', 'San José', 'localidad', 'test', 's1')")
        .execute(&pool).await.unwrap();
    let province_update = sqlx::query("UPDATE geographic_provinces SET id='03' WHERE id='02'")
        .execute(&pool)
        .await;
    assert_eq!(
        diagnostic(province_update).await,
        (
            "55006".into(),
            "geographic_provinces_identity_immutable".into()
        )
    );
    let province_delete = sqlx::query("DELETE FROM geographic_provinces WHERE id='02'")
        .execute(&pool)
        .await;
    assert_eq!(
        diagnostic(province_delete).await,
        ("55006".into(), "geographic_provinces_immutable".into())
    );
    sqlx::query("INSERT INTO geographic_localities (id, province_id, name, category, source, last_seen_snapshot_id) VALUES ('0009', '02', 'Delete Me', 'localidad', 'test', 's1')")
        .execute(&pool).await.unwrap();
    let locality_delete = sqlx::query("DELETE FROM geographic_localities WHERE id='0009'")
        .execute(&pool)
        .await;
    assert_eq!(
        diagnostic(locality_delete).await,
        ("55006".into(), "geographic_localities_immutable".into())
    );

    let version = sqlx::query("INSERT INTO georef_snapshots (snapshot_id, schema_version, admission_sequence, provinces_sha256, localities_sha256) VALUES ('bad-version', 2, 5, $1, $2)")
        .bind("a".repeat(64)).bind("b".repeat(64)).execute(&pool).await;
    assert_eq!(
        diagnostic(version).await,
        ("23514".into(), "georef_snapshots_schema_version_v1".into())
    );

    let initial_retired = sqlx::query("INSERT INTO geographic_localities (id, province_id, name, category, source, last_seen_snapshot_id, retired_in_snapshot_id, available) VALUES ('0002', '02', 'New', 'localidad', 'test', 's1', 's3', FALSE)")
        .execute(&pool).await;
    assert_eq!(
        diagnostic(initial_retired).await,
        (
            "55006".into(),
            "geographic_localities_initial_active".into()
        )
    );

    sqlx::query("INSERT INTO geographic_localities (id, province_id, name, category, source, last_seen_snapshot_id) VALUES ('0014', '02', 'Before Retirement', 'localidad', 'test', 's1')")
        .execute(&pool).await.unwrap();
    let combined_retirement_mutation = sqlx::query("UPDATE geographic_localities SET retired_in_snapshot_id='s3', available=FALSE, name='Mutated' WHERE id='0014'")
        .execute(&pool).await;
    assert_eq!(
        diagnostic(combined_retirement_mutation).await,
        (
            "55006".into(),
            "geographic_localities_retirement_immutable".into()
        )
    );

    sqlx::query("UPDATE geographic_localities SET retired_in_snapshot_id='s3', available=FALSE WHERE id='0001'")
        .execute(&pool).await.unwrap();
    let backward =
        sqlx::query("UPDATE geographic_localities SET last_seen_snapshot_id='s2' WHERE id='0001'")
            .execute(&pool)
            .await;
    assert_eq!(
        diagnostic(backward).await,
        (
            "55006".into(),
            "geographic_localities_retired_observation_order".into()
        )
    );
    let same_retirement =
        sqlx::query("UPDATE geographic_localities SET last_seen_snapshot_id='s3' WHERE id='0001'")
            .execute(&pool)
            .await;
    assert_eq!(
        diagnostic(same_retirement).await,
        (
            "55006".into(),
            "geographic_localities_retired_observation_order".into()
        )
    );
    sqlx::query("UPDATE geographic_localities SET last_seen_snapshot_id='s4' WHERE id='0001'")
        .execute(&pool)
        .await
        .unwrap();
    let retained: (String, String, String, String, Option<String>, Option<String>) = sqlx::query_as("SELECT name, category, source, last_seen_snapshot_id, department_id, department_name FROM geographic_localities WHERE id='0001'")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(
        retained,
        (
            "San José".into(),
            "localidad".into(),
            "test".into(),
            "s4".into(),
            None,
            None
        )
    );
    let backward_after_retirement =
        sqlx::query("UPDATE geographic_localities SET last_seen_snapshot_id='s3' WHERE id='0001'")
            .execute(&pool)
            .await;
    assert_eq!(
        diagnostic(backward_after_retirement).await,
        (
            "55006".into(),
            "geographic_localities_retired_observation_order".into()
        )
    );
    sqlx::query("UPDATE geographic_localities SET last_seen_snapshot_id='s5' WHERE id='0001'")
        .execute(&pool)
        .await
        .unwrap();
    let post_retirement: (bool, String) = sqlx::query_as(
        "SELECT available, retired_in_snapshot_id FROM geographic_localities WHERE id='0001'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(post_retirement, (false, "s3".into()));
    sqlx::query("UPDATE geographic_localities SET last_seen_snapshot_id='s6' WHERE id='0001'")
        .execute(&pool)
        .await
        .unwrap();

    let mutation = sqlx::query("UPDATE geographic_localities SET name='changed', department_id='D', department_name='Department' WHERE id='0001'")
        .execute(&pool).await;
    assert_eq!(
        diagnostic(mutation).await,
        (
            "55006".into(),
            "geographic_localities_retired_immutable".into()
        )
    );

    sqlx::query("UPDATE georef_catalog_state SET active_snapshot_id='s1', activated_at=now()")
        .execute(&pool)
        .await
        .unwrap();
    let timestamp = sqlx::query(
        "UPDATE georef_catalog_state SET activated_at=activated_at + interval '1 second'",
    )
    .execute(&pool)
    .await;
    assert_eq!(
        diagnostic(timestamp).await,
        (
            "55006".into(),
            "georef_catalog_state_activation_immutable".into()
        )
    );
    sqlx::query("UPDATE georef_catalog_state SET active_snapshot_id='s3', activated_at=now()")
        .execute(&pool)
        .await
        .unwrap();
    let backward_activation =
        sqlx::query("UPDATE georef_catalog_state SET active_snapshot_id='s2', activated_at=now()")
            .execute(&pool)
            .await;
    assert_eq!(
        diagnostic(backward_activation).await,
        ("55006".into(), "georef_catalog_state_forward_only".into())
    );
    let reset =
        sqlx::query("UPDATE georef_catalog_state SET active_snapshot_id=NULL, activated_at=NULL")
            .execute(&pool)
            .await;
    assert_eq!(
        diagnostic(reset).await,
        ("55006".into(), "georef_catalog_state_initialized".into())
    );

    let locality_reassignment =
        sqlx::query("UPDATE geographic_localities SET province_id='03' WHERE id='0001'")
            .execute(&pool)
            .await;
    assert_eq!(
        diagnostic(locality_reassignment).await,
        (
            "55006".into(),
            "geographic_localities_identity_immutable".into()
        )
    );

    for (id, retirement_snapshot) in [("0010", "s2"), ("0011", "s3")] {
        sqlx::query("INSERT INTO geographic_localities (id, province_id, name, category, source, last_seen_snapshot_id) VALUES ($1, '02', 'Lifecycle', 'localidad', 'test', 's3')")
            .bind(id).execute(&pool).await.unwrap();
        let retirement = sqlx::query("UPDATE geographic_localities SET retired_in_snapshot_id=$1, available=FALSE WHERE id=$2")
            .bind(retirement_snapshot).bind(id).execute(&pool).await;
        assert_eq!(
            diagnostic(retirement).await,
            (
                "55006".into(),
                "geographic_localities_retirement_order".into()
            )
        );
    }
    let retirement_snapshot_mutation =
        sqlx::query("UPDATE geographic_localities SET retired_in_snapshot_id='s4' WHERE id='0001'")
            .execute(&pool)
            .await;
    assert_eq!(
        diagnostic(retirement_snapshot_mutation).await,
        (
            "55006".into(),
            "geographic_localities_retirement_immutable".into()
        )
    );
    let reactivation =
        sqlx::query("UPDATE geographic_localities SET available=TRUE WHERE id='0001'")
            .execute(&pool)
            .await;
    assert_eq!(
        diagnostic(reactivation).await,
        (
            "55006".into(),
            "geographic_localities_retired_immutable".into()
        )
    );

    let blank_department = sqlx::query("INSERT INTO geographic_localities (id, province_id, name, department_id, department_name, category, source, last_seen_snapshot_id) VALUES ('0012', '02', 'Blank Dept', '  ', 'Dept', 'localidad', 'test', 's4')")
        .execute(&pool).await;
    assert_eq!(
        diagnostic(blank_department).await,
        (
            "23514".into(),
            "geographic_localities_department_pair".into()
        )
    );
    sqlx::query("INSERT INTO geographic_localities (id, province_id, name, department_id, department_name, category, source, last_seen_snapshot_id) VALUES ('0013', '02', 'Valid Dept', 'D1', 'Department', 'localidad', 'test', 's4')")
        .execute(&pool).await.unwrap();

    let trigger_enabled: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_trigger WHERE tgname IN ('georef_snapshots_truncate_protected', 'georef_catalog_state_truncate_protected', 'geographic_provinces_truncate_protected', 'geographic_localities_truncate_protected') AND tgenabled='O'")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(trigger_enabled, 4);

    let native_fk = sqlx::query("TRUNCATE georef_snapshots")
        .execute(&pool)
        .await;
    assert_snapshot_truncate_diagnostic(diagnostic(native_fk).await);
    let cascade = sqlx::query("TRUNCATE georef_snapshots CASCADE")
        .execute(&pool)
        .await;
    assert_custom_truncate_diagnostic(diagnostic(cascade).await);
    for trigger in [
        "georef_snapshots_truncate_protected",
        "georef_catalog_state_truncate_protected",
        "geographic_provinces_truncate_protected",
        "geographic_localities_truncate_protected",
    ] {
        assert!(
            sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM pg_trigger WHERE tgname=$1 AND tgenabled='O')"
            )
            .bind(trigger)
            .fetch_one(&pool)
            .await
            .unwrap()
        );
    }
    for (table, statement, custom) in [
        (
            "georef_catalog_state",
            "TRUNCATE georef_catalog_state",
            true,
        ),
        (
            "geographic_provinces",
            "TRUNCATE geographic_provinces CASCADE",
            true,
        ),
        (
            "geographic_localities",
            "TRUNCATE geographic_localities CASCADE",
            true,
        ),
    ] {
        let result = sqlx::query(statement).execute(&pool).await;
        let actual = diagnostic(result).await;
        println!("TRUNCATE {table}: {actual:?}");
        if custom {
            assert_custom_truncate_diagnostic(actual);
        } else {
            assert_eq!(actual, ("0A000".into(), "".into()));
        }
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM geographic_localities")
            .fetch_one(&pool)
            .await
            .unwrap(),
        6
    );

    let clinic = Uuid::new_v4();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone) VALUES ($1, 't004-profile', 'T004 Profile', 'UTC')")
        .bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_directory_profiles (clinic_id, locality_id, address_line, website_url) VALUES ($1, '0001', 'Public address', 'https://user:secret@example.test')")
        .bind(clinic).execute(&pool).await.unwrap();
    let profile_blank = sqlx::query(
        "UPDATE clinic_directory_profiles SET short_description='   ' WHERE clinic_id=$1",
    )
    .bind(clinic)
    .execute(&pool)
    .await;
    assert_eq!(
        diagnostic(profile_blank).await,
        ("23514".into(), "clinic_directory_nonempty_values".into())
    );
    let profile_long = sqlx::query("UPDATE clinic_directory_profiles SET short_description=repeat('x', 1001) WHERE clinic_id=$1")
        .bind(clinic).execute(&pool).await;
    assert_eq!(
        diagnostic(profile_long).await,
        ("23514".into(), "clinic_directory_description_length".into())
    );
    let profile_fk = sqlx::query("DELETE FROM geographic_localities WHERE id='0001'")
        .execute(&pool)
        .await;
    assert_eq!(
        diagnostic(profile_fk).await,
        ("55006".into(), "geographic_localities_immutable".into())
    );

    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn upgrade_preserves_historical_rows_and_migration_records() {
    let (pool, admin, name) = database().await;
    through_0013().run(&pool).await.unwrap();
    let user = Uuid::new_v4();
    let clinic = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, 't004-user')")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone) VALUES ($1, 't004-clinic', 'T004 Clinic', 'UTC')")
        .bind(clinic)
        .execute(&pool)
        .await
        .unwrap();
    let migrations_before: Vec<(i64, Vec<u8>)> = sqlx::query_as(
        "SELECT version, checksum FROM _sqlx_migrations WHERE version BETWEEN 1 AND 13 ORDER BY version",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let historical_constraints_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_constraint WHERE conrelid IN ('users'::regclass, 'clinics'::regclass, 'appointments'::regclass)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let historical_triggers_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_trigger WHERE NOT tgisinternal AND tgrelid IN ('users'::regclass, 'clinics'::regclass, 'appointments'::regclass)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let historical_indexes_before: Vec<String> = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes WHERE schemaname='public' AND tablename IN ('users','clinics','appointments') ORDER BY indexname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let historical_constraint_defs_before: Vec<String> = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid IN ('users'::regclass, 'clinics'::regclass, 'appointments'::regclass) ORDER BY conname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let historical_trigger_defs_before: Vec<String> = sqlx::query_scalar(
        "SELECT pg_get_triggerdef(oid) FROM pg_trigger WHERE NOT tgisinternal AND tgrelid IN ('users'::regclass, 'clinics'::regclass, 'appointments'::regclass) ORDER BY tgname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    ALL.run(&pool).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users WHERE id=$1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    let user_values: (Uuid, String) =
        sqlx::query_as("SELECT id, external_subject FROM users WHERE id=$1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(user_values, (user, "t004-user".into()));
    let clinic_values: (Uuid, String, String, String) =
        sqlx::query_as("SELECT id, slug, name, timezone FROM clinics WHERE id=$1")
            .bind(clinic)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        clinic_values,
        (
            clinic,
            "t004-clinic".into(),
            "T004 Clinic".into(),
            "UTC".into()
        )
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinics WHERE id=$1")
            .bind(clinic)
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    let migrations_after: Vec<(i64, Vec<u8>)> = sqlx::query_as(
        "SELECT version, checksum FROM _sqlx_migrations WHERE version BETWEEN 1 AND 13 ORDER BY version",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(migrations_after, migrations_before);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM _sqlx_migrations WHERE version BETWEEN 1 AND 13 AND success",
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        13
    );
    let migration_14_checksum: Vec<u8> =
        sqlx::query_scalar("SELECT checksum FROM _sqlx_migrations WHERE version=14")
            .fetch_one(&pool)
            .await
            .unwrap();
    let mut checksum = Sha384::new();
    checksum.update(include_bytes!(
        "../migrations/0014_geographic_directory.sql"
    ));
    assert_eq!(migration_14_checksum, checksum.finalize().to_vec());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM _sqlx_migrations WHERE version BETWEEN 1 AND 14"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        14
    );
    assert_eq!(
        sqlx::query_scalar::<_, i32>(
            "SELECT octet_length(checksum) FROM _sqlx_migrations WHERE version=14"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        48
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM pg_constraint WHERE conrelid IN ('users'::regclass, 'clinics'::regclass, 'appointments'::regclass)"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        historical_constraints_before
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM pg_trigger WHERE NOT tgisinternal AND tgrelid IN ('users'::regclass, 'clinics'::regclass, 'appointments'::regclass)"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        historical_triggers_before
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM pg_indexes WHERE schemaname='public' AND tablename IN ('users','clinics','appointments')",
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        historical_indexes_before.len() as i64
    );
    let historical_indexes_after: Vec<String> = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes WHERE schemaname='public' AND tablename IN ('users','clinics','appointments') ORDER BY indexname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let historical_constraint_defs_after: Vec<String> = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid IN ('users'::regclass, 'clinics'::regclass, 'appointments'::regclass) ORDER BY conname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let historical_trigger_defs_after: Vec<String> = sqlx::query_scalar(
        "SELECT pg_get_triggerdef(oid) FROM pg_trigger WHERE NOT tgisinternal AND tgrelid IN ('users'::regclass, 'clinics'::regclass, 'appointments'::regclass) ORDER BY tgname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(historical_indexes_after, historical_indexes_before);
    assert_eq!(
        historical_constraint_defs_after,
        historical_constraint_defs_before
    );
    assert_eq!(
        historical_trigger_defs_after,
        historical_trigger_defs_before
    );
    assert!(sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM pg_indexes WHERE indexname='geographic_localities_province_name_idx')").fetch_one(&pool).await.unwrap());
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM pg_trigger WHERE tgname='geographic_localities_guard')"
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    );
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn failed_transaction_rolls_back_schema_changes() {
    let (pool, admin, name) = database().await;
    let failing = Migration::new(
        99,
        Cow::Borrowed("t004 deliberate failure"),
        MigrationType::Simple,
        Cow::Borrowed("CREATE TABLE t004_rollback_probe (id INTEGER); SELECT 1 / 0;"),
        false,
    );
    let mut migrations: Vec<_> = ALL.iter().cloned().collect();
    migrations.push(failing);
    let migrator = Migrator {
        migrations: Cow::Owned(migrations),
        ignore_missing: false,
        locking: true,
        no_tx: false,
    };
    let failure = migrator.run(&pool).await;
    assert!(matches!(
        failure,
        Err(sqlx::migrate::MigrateError::ExecuteMigration(_, _))
    ));
    assert!(
        !sqlx::query_scalar::<_, bool>("SELECT to_regclass('t004_rollback_probe') IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM _sqlx_migrations WHERE version=99",)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn actual_migration_copy_rolls_back_after_partial_ddl() {
    let (pool, admin, name) = database().await;
    through_0013().run(&pool).await.unwrap();
    let original = include_str!("../migrations/0014_geographic_directory.sql");
    let failing_sql = format!("{original}\nSELECT 1 / 0;");
    let failing = Migration::new(
        14,
        Cow::Borrowed("geographic_directory_failed_copy"),
        MigrationType::Simple,
        Cow::Owned(failing_sql),
        false,
    );
    let mut migrations: Vec<_> = through_0013().iter().cloned().collect();
    migrations.push(failing);
    let migrator = Migrator {
        migrations: Cow::Owned(migrations),
        ignore_missing: false,
        locking: true,
        no_tx: false,
    };
    let failure = migrator
        .run(&pool)
        .await
        .expect_err("failing migration succeeded");
    match failure {
        sqlx::migrate::MigrateError::ExecuteMigration(error, version) => {
            assert_eq!(version, 14);
            let database = error.as_database_error().expect("expected database error");
            assert_eq!(database.code().unwrap(), "22012");
        }
        other => panic!("unexpected migration failure: {other:?}"),
    }
    for object in [
        "georef_snapshots",
        "georef_catalog_state",
        "geographic_provinces",
        "geographic_localities",
        "clinic_directory_profiles",
    ] {
        assert!(
            sqlx::query_scalar::<_, bool>(&format!("SELECT to_regclass('{object}') IS NULL"))
                .fetch_one(&pool)
                .await
                .unwrap()
        );
    }
    for function in [
        "georef_reject_snapshot_mutation",
        "georef_reject_truncate",
        "georef_guard_catalog_state",
        "georef_reject_catalog_delete",
        "georef_guard_province",
        "georef_guard_locality",
    ] {
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM pg_proc WHERE proname=$1")
                .bind(function)
                .fetch_one(&pool)
                .await
                .unwrap(),
            0,
            "partial migration function remained: {function}"
        );
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM _sqlx_migrations WHERE version=14")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM _sqlx_migrations WHERE version BETWEEN 1 AND 13 AND success"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        13
    );
    cleanup(pool, admin, name).await;
}
