use std::borrow::Cow;

use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static ALL_MIGRATIONS: Migrator = sqlx::migrate!();

fn all_migration_versions() -> Vec<i64> {
    ALL_MIGRATIONS
        .iter()
        .map(|migration| migration.version)
        .collect()
}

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
    let (prefix, _) = url.rsplit_once('/').unwrap();
    let name = format!("bookflow_migration_{}", Uuid::new_v4().simple());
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

fn code(result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>) -> (String, Option<String>) {
    let error = result.unwrap_err();
    let db_error = error.as_database_error().unwrap();
    (
        db_error.code().unwrap().to_string(),
        db_error.constraint().map(str::to_owned),
    )
}

#[tokio::test]
async fn audit_constraints_cover_all_approved_operations_with_exact_sqlstates() {
    let db = db().await;
    let operator_target = Uuid::from_u128(1);
    let actor = Uuid::from_u128(2);
    let clinic = Uuid::from_u128(3);
    sqlx::query(
        "INSERT INTO users(id,external_subject) VALUES ($1,'legacy-one'),($2,'legacy-two')",
    )
    .bind(operator_target)
    .bind(actor)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES ('issuer','subject',$1)",
    )
    .bind(actor)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone) VALUES ($1,'Clinic','clinic','UTC')")
        .bind(clinic)
        .execute(&db.pool)
        .await
        .unwrap();

    for operation in ["grant", "revoke"] {
        sqlx::query("INSERT INTO global_authority_audit(actor_type,operator_id,operation_type,target_user_id,previous_state,resulting_state) VALUES ('operator','ops',$1,$2,'{}','{}')")
            .bind(operation).bind(operator_target).execute(&db.pool).await.unwrap();
    }
    for operation in ["clinic_create", "clinic_publish", "clinic_unpublish"] {
        sqlx::query("INSERT INTO global_authority_audit(actor_type,actor_user_id,operation_type,target_clinic_id,previous_state,resulting_state) VALUES ('authenticated_platform_administrator',$1,$2,$3,'{}','{}')")
            .bind(actor).bind(operation).bind(clinic).execute(&db.pool).await.unwrap();
    }
    for operation in ["owner_assign", "owner_revoke"] {
        sqlx::query("INSERT INTO global_authority_audit(actor_type,actor_user_id,operation_type,target_user_id,target_clinic_id,previous_state,resulting_state) VALUES ('authenticated_platform_administrator',$1,$2,$3,$4,'{}','{}')")
            .bind(actor).bind(operation).bind(operator_target).bind(clinic).execute(&db.pool).await.unwrap();
    }

    let (sqlstate, _) = code(sqlx::query("INSERT INTO global_authority_audit(actor_type,operator_id,operation_type,target_user_id,previous_state,resulting_state) VALUES ('operator',E' \t\n','grant',$1,'{}','{}')").bind(operator_target).execute(&db.pool).await);
    assert_eq!(sqlstate, "23514");
    let (sqlstate, _) = code(sqlx::query("INSERT INTO global_authority_audit(actor_type,operator_id,operation_type,target_user_id,target_clinic_id,previous_state,resulting_state) VALUES ('operator','ops','grant',$1,$2,'{}','{}')").bind(operator_target).bind(clinic).execute(&db.pool).await);
    assert_eq!(sqlstate, "23514");
    let (sqlstate, _) = code(sqlx::query("INSERT INTO global_authority_audit(actor_type,operator_id,operation_type,target_user_id,previous_state,resulting_state) VALUES ('operator','ops','clinic_create',$1,'{}','{}')").bind(operator_target).execute(&db.pool).await);
    assert_eq!(sqlstate, "23514");
    let (sqlstate, _) = code(sqlx::query("INSERT INTO global_authority_audit(actor_type,operator_id,operation_type,target_user_id,previous_state,resulting_state) VALUES ('operator','ops','grant',$1,'{}','{}')").bind(Uuid::from_u128(99)).execute(&db.pool).await);
    assert_eq!(sqlstate, "23503");
    let (sqlstate, _) = code(sqlx::query("INSERT INTO global_authority_audit(actor_type,actor_user_id,operation_type,target_clinic_id,previous_state,resulting_state) VALUES ('authenticated_platform_administrator',$1,'clinic_create',$2,'{}','{}')").bind(actor).bind(Uuid::from_u128(99)).execute(&db.pool).await);
    assert_eq!(sqlstate, "23503");
    let (sqlstate, _) = code(
        sqlx::query("DELETE FROM users WHERE id=$1")
            .bind(operator_target)
            .execute(&db.pool)
            .await,
    );
    assert_eq!(sqlstate, "23503");
    cleanup(db).await;
}

#[tokio::test]
async fn authority_constraints_and_migration_rerun_are_verified() {
    let db = db().await;
    let user = Uuid::from_u128(10);
    sqlx::query("INSERT INTO users(id,external_subject) VALUES ($1,'legacy')")
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap();
    let (sqlstate, constraint) = code(sqlx::query("INSERT INTO global_administrators(user_id,status,revoked_at) VALUES ($1,'active',now())").bind(user).execute(&db.pool).await);
    assert_eq!(sqlstate, "23514");
    assert_eq!(
        constraint.as_deref(),
        Some("global_administrators_status_timestamps")
    );
    sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap();
    let (sqlstate, _) = code(
        sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
            .bind(user)
            .execute(&db.pool)
            .await,
    );
    assert_eq!(sqlstate, "23505");
    let (sqlstate, constraint) = code(
        sqlx::query(
            "INSERT INTO platform_authority_coordination(coordination_key) VALUES ('invalid')",
        )
        .execute(&db.pool)
        .await,
    );
    assert_eq!(sqlstate, "23514");
    assert_eq!(
        constraint.as_deref(),
        Some("platform_authority_coordination_singleton")
    );
    let (sqlstate, _) = code(
        sqlx::query(
            "INSERT INTO platform_authority_coordination(coordination_key) VALUES ('global')",
        )
        .execute(&db.pool)
        .await,
    );
    assert_eq!(sqlstate, "23505");
    sqlx::query("INSERT INTO users(id,external_subject) VALUES ($1,'legacy-eleven')")
        .bind(Uuid::from_u128(11))
        .execute(&db.pool)
        .await
        .unwrap();
    let (sqlstate, constraint) = code(
        sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'inactive')")
            .bind(Uuid::from_u128(11))
            .execute(&db.pool)
            .await,
    );
    assert_eq!(sqlstate, "23514");
    assert_eq!(
        constraint.as_deref(),
        Some("global_administrators_status_timestamps")
    );
    sqlx::migrate!().run(&db.pool).await.unwrap();
    let versions: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&db.pool)
            .await
            .unwrap();
    let expected_versions = all_migration_versions();
    assert_eq!(versions, expected_versions);
    cleanup(db).await;
}

#[tokio::test]
async fn authority_and_audit_migrations_preserve_existing_application_data() {
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let (prefix, _) = url.rsplit_once('/').unwrap();
    let name = format!("bookflow_historical_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .connect(&format!("{prefix}/postgres"))
        .await
        .unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .connect(&format!("{prefix}/{name}"))
        .await
        .unwrap();
    migrations_through(6).run(&pool).await.unwrap();
    let user = Uuid::from_u128(101);
    let clinic = Uuid::from_u128(102);
    sqlx::query("INSERT INTO users(id,external_subject) VALUES ($1,NULL)")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES ($1,'historical-upgrade','Historical','UTC','published')").bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES ($1,$2,'active')")
        .bind(clinic)
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES ($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    let historical_before: (Uuid, String, String, String, String, Uuid, String, String) = sqlx::query_as("SELECT c.id,c.slug,c.name,c.timezone,c.publication_status::text,m.user_id,m.status::text,r.role::text FROM clinics c JOIN clinic_memberships m ON m.clinic_id=c.id JOIN clinic_membership_roles r ON r.clinic_id=m.clinic_id AND r.user_id=m.user_id WHERE c.id=$1").bind(clinic).fetch_one(&pool).await.unwrap();
    migrations_through(7).run(&pool).await.unwrap();
    let historical_after_7: (Uuid, String, String, String, String, Uuid, String, String) = sqlx::query_as("SELECT c.id,c.slug,c.name,c.timezone,c.publication_status::text,m.user_id,m.status::text,r.role::text FROM clinics c JOIN clinic_memberships m ON m.clinic_id=c.id JOIN clinic_membership_roles r ON r.clinic_id=m.clinic_id AND r.user_id=m.user_id WHERE c.id=$1").bind(clinic).fetch_one(&pool).await.unwrap();
    assert_eq!(historical_after_7, historical_before);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_administrators")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM platform_authority_coordination")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    migrations_through(8).run(&pool).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_authority_audit")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    let metadata_before: Vec<(i64, bool, Vec<u8>)> =
        sqlx::query_as("SELECT version,success,checksum FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    ALL_MIGRATIONS.run(&pool).await.unwrap();
    let metadata_after: Vec<(i64, bool, Vec<u8>)> =
        sqlx::query_as("SELECT version,success,checksum FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    let expected_versions = all_migration_versions();
    assert_eq!(metadata_after.len(), expected_versions.len());
    assert_eq!(
        &metadata_after[..metadata_before.len()],
        metadata_before.as_slice()
    );
    assert_eq!(
        metadata_after.last().map(|row| row.0),
        expected_versions.last().copied()
    );
    let historical_after_8: (Uuid, String, String, String, String, Uuid, String, String) = sqlx::query_as("SELECT c.id,c.slug,c.name,c.timezone,c.publication_status::text,m.user_id,m.status::text,r.role::text FROM clinics c JOIN clinic_memberships m ON m.clinic_id=c.id JOIN clinic_membership_roles r ON r.clinic_id=m.clinic_id AND r.user_id=m.user_id WHERE c.id=$1").bind(clinic).fetch_one(&pool).await.unwrap();
    assert_eq!(historical_after_8, historical_before);
    pool.close().await;
    sqlx::query(&format!("DROP DATABASE {name} WITH (FORCE)"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
