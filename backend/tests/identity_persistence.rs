use std::time::Duration;

use bookflow_backend::identity::{
    BackfillPolicy, ExternalIdentity, IdentityError, IdentityIssuer, IdentityRepository,
    IdentitySubject, PostgresIdentityRepository, UserId, persistence::backfill_existing_users,
};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use uuid::Uuid;

struct TestDatabase {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn database(migrate: bool) -> TestDatabase {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let options: PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_identity_{}", Uuid::new_v4().simple());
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
    if migrate {
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    }
    TestDatabase { pool, admin, name }
}

impl TestDatabase {
    async fn cleanup(self) {
        self.pool.close().await;
        sqlx::query(&format!("DROP DATABASE {} WITH (FORCE)", self.name))
            .execute(&self.admin)
            .await
            .unwrap();
        self.admin.close().await;
    }
}

fn identity(issuer: &str, subject: &str) -> ExternalIdentity {
    ExternalIdentity::new(
        IdentityIssuer::try_from(issuer).unwrap(),
        IdentitySubject::try_from(subject).unwrap(),
    )
}

#[tokio::test]
async fn resolves_by_both_values_and_has_no_subject_fallback() {
    let db = database(true).await;
    let user = Uuid::new_v4();
    let subject = format!("shared-subject-{user}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2)")
        .bind(user)
        .bind(&subject)
        .execute(&db.pool)
        .await
        .unwrap();
    let first = identity("issuer-a", &subject);
    let second = identity("issuer-b", &subject);
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ($1, $2, $3)")
        .bind(first.issuer().as_str())
        .bind(first.subject().as_str())
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ($1, $2, $3)")
        .bind(second.issuer().as_str())
        .bind(second.subject().as_str())
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap();
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    assert_eq!(
        repository.find_user_id(&first).await.unwrap(),
        Some(UserId::new(user))
    );
    assert_eq!(
        repository.find_user_id(&second).await.unwrap(),
        Some(UserId::new(user))
    );
    assert_eq!(
        repository
            .find_user_id(&identity("issuer-c", &subject))
            .await
            .unwrap(),
        None
    );
    db.cleanup().await;
}

#[tokio::test]
async fn same_subject_with_different_issuers_can_belong_to_different_users() {
    let db = database(true).await;
    let first_user = Uuid::new_v4();
    let second_user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2), ($3, $4)")
        .bind(first_user)
        .bind(format!("legacy-{first_user}"))
        .bind(second_user)
        .bind(format!("legacy-{second_user}"))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ($1, 'same-subject', $2), ($3, 'same-subject', $4)")
        .bind("issuer-a").bind(first_user).bind("issuer-b").bind(second_user)
        .execute(&db.pool).await.unwrap();
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    assert_eq!(
        repository
            .find_user_id(&identity("issuer-a", "same-subject"))
            .await
            .unwrap(),
        Some(UserId::new(first_user))
    );
    assert_eq!(
        repository
            .find_user_id(&identity("issuer-b", "same-subject"))
            .await
            .unwrap(),
        Some(UserId::new(second_user))
    );
    db.cleanup().await;
}

#[tokio::test]
async fn distinguishes_missing_identity_from_persistence_failure() {
    let db = database(true).await;
    let repository = PostgresIdentityRepository::new(db.pool.clone());
    assert_eq!(
        repository
            .find_user_id(&identity("missing", "subject"))
            .await
            .unwrap(),
        None
    );
    db.pool.close().await;
    assert!(matches!(
        repository
            .find_user_id(&identity("issuer", "subject"))
            .await,
        Err(IdentityError::Persistence)
    ));
    db.cleanup().await;
}

#[tokio::test]
async fn backfill_is_explicit_and_exactly_idempotent() {
    let db = database(true).await;
    let user = Uuid::new_v4();
    let subject = format!("backfill-{user}");
    let issuer = format!("verified-{user}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2)")
        .bind(user)
        .bind(&subject)
        .execute(&db.pool)
        .await
        .unwrap();
    let policy =
        BackfillPolicy::operator_confirmed(IdentityIssuer::try_from(issuer.as_str()).unwrap());
    assert_eq!(backfill_existing_users(&db.pool, &policy).await.unwrap(), 1);
    let first: (Uuid, String, chrono::DateTime<chrono::Utc>) = sqlx::query_as("SELECT user_id, subject, created_at FROM user_auth_identities WHERE issuer = $1 AND subject = $2")
        .bind(&issuer).bind(&subject).fetch_one(&db.pool).await.unwrap();
    assert_eq!(backfill_existing_users(&db.pool, &policy).await.unwrap(), 0);
    let second: (Uuid, String, chrono::DateTime<chrono::Utc>) = sqlx::query_as("SELECT user_id, subject, created_at FROM user_auth_identities WHERE issuer = $1 AND subject = $2")
        .bind(&issuer).bind(&subject).fetch_one(&db.pool).await.unwrap();
    assert_eq!(first, second);
    db.cleanup().await;
}

#[tokio::test]
async fn concurrent_incompatible_identity_is_not_ignored() {
    let db = database(true).await;
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let subject = format!("concurrent-{first}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2), ($3, $4)")
        .bind(first)
        .bind(&subject)
        .bind(second)
        .bind(format!("other-{second}"))
        .execute(&db.pool)
        .await
        .unwrap();
    let mut competing = db.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE user_auth_identities IN ROW EXCLUSIVE MODE")
        .execute(&mut *competing)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('concurrent-issuer', $1, $2)")
        .bind(&subject).bind(second).execute(&mut *competing).await.unwrap();
    let policy =
        BackfillPolicy::operator_confirmed(IdentityIssuer::try_from("concurrent-issuer").unwrap());
    let backfill_pool = db.pool.clone();
    let backfill = backfill_existing_users(&backfill_pool, &policy);
    tokio::pin!(backfill);
    assert!(
        tokio::time::timeout(Duration::from_millis(100), &mut backfill)
            .await
            .is_err()
    );
    competing.commit().await.unwrap();
    assert!(matches!(
        backfill.await,
        Err(IdentityError::IncompatibleBackfill { .. })
    ));
    let existing: (Uuid, String) = sqlx::query_as(
        "SELECT user_id, subject FROM user_auth_identities WHERE issuer = 'concurrent-issuer'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(existing, (second, subject));
    let associations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_auth_identities WHERE issuer = 'concurrent-issuer'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(associations, 1);
    db.cleanup().await;
}

#[tokio::test]
async fn constraints_return_expected_sqlstate_codes() {
    let db = database(true).await;
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, $2)")
        .bind(user)
        .bind(format!("constraints-{user}"))
        .execute(&db.pool)
        .await
        .unwrap();
    for (issuer, subject) in [("", "subject"), ("issuer", "   ")] {
        let error = sqlx::query(
            "INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ($1, $2, $3)",
        )
        .bind(issuer)
        .bind(subject)
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().code().as_deref(),
            Some("23514")
        );
    }
    let error = sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('issuer', 'subject', $1)")
        .bind(Uuid::new_v4()).execute(&db.pool).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("23503")
    );
    sqlx::query(
        "INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('duplicate', 'subject', $1)",
    )
    .bind(user)
    .execute(&db.pool)
    .await
    .unwrap();
    let error = sqlx::query(
        "INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('duplicate', 'subject', $1)",
    )
    .bind(user)
    .execute(&db.pool)
    .await
    .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("23505")
    );
    db.cleanup().await;
}

#[tokio::test]
async fn migration_from_0002_preserves_users_and_appointments_without_backfill() {
    let db = database(false).await;
    sqlx::raw_sql(include_str!("../migrations/0001_initial.sql"))
        .execute(&db.pool)
        .await
        .unwrap();
    let user = Uuid::new_v4();
    let clinic = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let appointment = Uuid::new_v4();
    sqlx::raw_sql(include_str!("../migrations/0002_catalog_availability.sql"))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1, 'legacy-subject')")
        .bind(user)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1, 'legacy', 'Legacy', 'UTC', 'published')").bind(clinic).execute(&db.pool).await.unwrap();
    sqlx::query(
        "INSERT INTO professionals (id, clinic_id, display_name) VALUES ($1, $2, 'Professional')",
    )
    .bind(professional)
    .bind(clinic)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents) VALUES ($1, $2, 'Service', 30, 100)").bind(service).bind(clinic).execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO appointments (id, clinic_id, patient_id, professional_id, service_id, starts_at, ends_at) VALUES ($1, $2, $3, $4, $5, '2026-12-03T14:00:00Z', '2026-12-03T14:30:00Z')")
        .bind(appointment).bind(clinic).bind(user).bind(professional).bind(service).execute(&db.pool).await.unwrap();
    sqlx::raw_sql(include_str!("../migrations/0003_identity_foundation.sql"))
        .execute(&db.pool)
        .await
        .unwrap();
    let preserved: Uuid = sqlx::query_scalar("SELECT patient_id FROM appointments WHERE id = $1")
        .bind(appointment)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(preserved, user);
    let identity_count: i64 = sqlx::query_scalar("SELECT count(*) FROM user_auth_identities")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(identity_count, 0);
    db.cleanup().await;
}
