use std::time::Duration;

use bookflow_backend::{
    clinic::{Clinic, ClinicId, ClinicName, ClinicPublicationStatus, ClinicSlug, ClinicTimezone},
    clinic_persistence::{ClinicPersistenceError, ClinicRepository, PostgresClinicRepository},
};
use chrono::{DateTime, Utc};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();

struct TestDatabase {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn database() -> TestDatabase {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_clinic_repo_{}", Uuid::new_v4().simple());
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
    MIGRATOR.run(&pool).await.unwrap();
    TestDatabase { pool, admin, name }
}

async fn cleanup(db: TestDatabase) {
    db.pool.close().await;
    sqlx::query(&format!("DROP DATABASE {} WITH (FORCE)", db.name))
        .execute(&db.admin)
        .await
        .unwrap();
    db.admin.close().await;
}

fn clinic(id: Uuid, slug: &str, status: ClinicPublicationStatus) -> Clinic {
    if status == ClinicPublicationStatus::Draft {
        return Clinic::new(
            ClinicId::new(id),
            ClinicName::try_from("Repository Clinic").unwrap(),
            ClinicSlug::try_from(slug).unwrap(),
            ClinicTimezone::try_from("UTC").unwrap(),
        );
    }
    Clinic::rehydrate(
        ClinicId::new(id),
        ClinicName::try_from("Repository Clinic").unwrap(),
        ClinicSlug::try_from(slug).unwrap(),
        ClinicTimezone::try_from("UTC").unwrap(),
        status,
        "2000-01-01T00:00:00Z".parse().unwrap(),
    )
}

fn repo(pool: &PgPool) -> PostgresClinicRepository {
    PostgresClinicRepository::new(pool.clone())
}

#[tokio::test]
async fn save_new_clinic_uses_creation_path() {
    let db = database().await;
    let id = Uuid::new_v4();
    let input = Clinic::new(
        ClinicId::new(id),
        ClinicName::try_from("New Clinic").unwrap(),
        ClinicSlug::try_from("new-clinic").unwrap(),
        ClinicTimezone::try_from("UTC").unwrap(),
    );
    assert!(input.created_at().is_none());
    let saved = repo(&db.pool).save(&input).await.unwrap();
    assert!(saved.created_at().is_some());
    assert_eq!(saved.publication_status(), ClinicPublicationStatus::Draft);
    cleanup(db).await;
}

#[tokio::test]
async fn save_new_clinic_with_existing_id_returns_unique_conflict() {
    let db = database().await;
    let id = Uuid::new_v4();
    let first = repo(&db.pool)
        .save(&Clinic::new(
            ClinicId::new(id),
            ClinicName::try_from("Original Clinic").unwrap(),
            ClinicSlug::try_from("original-clinic").unwrap(),
            ClinicTimezone::try_from("UTC").unwrap(),
        ))
        .await
        .unwrap();
    let duplicate = Clinic::new(
        ClinicId::new(id),
        ClinicName::try_from("Duplicate Clinic").unwrap(),
        ClinicSlug::try_from("duplicate-clinic").unwrap(),
        ClinicTimezone::try_from("UTC").unwrap(),
    );
    assert!(matches!(
        repo(&db.pool).save(&duplicate).await,
        Err(ClinicPersistenceError::UniqueConflict { .. })
    ));
    assert_eq!(
        repo(&db.pool).get_by_id(first.id()).await.unwrap().unwrap(),
        first
    );
    cleanup(db).await;
}

#[tokio::test]
async fn save_persisted_clinic_updates_existing_row() {
    let db = database().await;
    let first = repo(&db.pool)
        .save(&clinic(
            Uuid::new_v4(),
            "update-source",
            ClinicPublicationStatus::Draft,
        ))
        .await
        .unwrap();
    let updated = Clinic::rehydrate(
        first.id(),
        ClinicName::try_from("Updated Clinic").unwrap(),
        ClinicSlug::try_from("update-result").unwrap(),
        ClinicTimezone::try_from("UTC").unwrap(),
        ClinicPublicationStatus::Published,
        first.created_at().unwrap(),
    );
    let saved = repo(&db.pool).save(&updated).await.unwrap();
    assert_eq!(saved.name().as_str(), "Updated Clinic");
    assert_eq!(saved.slug().as_str(), "update-result");
    assert_eq!(
        saved.publication_status(),
        ClinicPublicationStatus::Published
    );
    assert_eq!(saved.created_at(), first.created_at());
    cleanup(db).await;
}

#[tokio::test]
async fn save_persisted_clinic_with_missing_id_returns_not_found() {
    let db = database().await;
    let missing = clinic(
        Uuid::new_v4(),
        "missing-persisted",
        ClinicPublicationStatus::Published,
    );
    assert!(matches!(
        repo(&db.pool).save(&missing).await,
        Err(ClinicPersistenceError::NotFound)
    ));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM clinics WHERE id=$1")
        .bind(missing.id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    cleanup(db).await;
}

#[tokio::test]
async fn save_creates_draft_clinic() {
    let db = database().await;
    let saved = repo(&db.pool)
        .save(&clinic(
            Uuid::new_v4(),
            "draft-clinic",
            ClinicPublicationStatus::Draft,
        ))
        .await
        .unwrap();
    assert_eq!(saved.publication_status(), ClinicPublicationStatus::Draft);
    cleanup(db).await;
}

#[tokio::test]
async fn save_uses_database_generated_creation_timestamp() {
    let db = database().await;
    let id = Uuid::new_v4();
    let input = Clinic::new(
        ClinicId::new(id),
        ClinicName::try_from("Timestamp Clinic").unwrap(),
        ClinicSlug::try_from("timestamp-clinic").unwrap(),
        ClinicTimezone::try_from("UTC").unwrap(),
    );
    let saved = repo(&db.pool).save(&input).await.unwrap();
    assert!(saved.created_at().is_some());
    let persisted: DateTime<Utc> = sqlx::query_scalar("SELECT created_at FROM clinics WHERE id=$1")
        .bind(id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(saved.created_at(), Some(persisted));
    cleanup(db).await;
}

#[tokio::test]
async fn get_by_id_returns_persisted_clinic() {
    let db = database().await;
    let saved = repo(&db.pool)
        .save(&clinic(
            Uuid::new_v4(),
            "by-id",
            ClinicPublicationStatus::Draft,
        ))
        .await
        .unwrap();
    let found = repo(&db.pool).get_by_id(saved.id()).await.unwrap().unwrap();
    assert_eq!(found, saved);
    cleanup(db).await;
}

#[tokio::test]
async fn get_by_slug_returns_persisted_clinic() {
    let db = database().await;
    let saved = repo(&db.pool)
        .save(&clinic(
            Uuid::new_v4(),
            "by-slug",
            ClinicPublicationStatus::Draft,
        ))
        .await
        .unwrap();
    let found = repo(&db.pool)
        .get_by_slug("by-slug")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found, saved);
    cleanup(db).await;
}

#[tokio::test]
async fn get_returns_none_for_missing_clinic() {
    let db = database().await;
    assert!(
        repo(&db.pool)
            .get_by_id(ClinicId::new(Uuid::new_v4()))
            .await
            .unwrap()
            .is_none()
    );
    cleanup(db).await;
}

#[tokio::test]
async fn rehydration_preserves_published_status() {
    let db = database().await;
    let draft = repo(&db.pool)
        .save(&clinic(
            Uuid::new_v4(),
            "published",
            ClinicPublicationStatus::Draft,
        ))
        .await
        .unwrap();
    let published = Clinic::rehydrate(
        draft.id(),
        ClinicName::try_from("Repository Clinic").unwrap(),
        ClinicSlug::try_from("published").unwrap(),
        ClinicTimezone::try_from("UTC").unwrap(),
        ClinicPublicationStatus::Published,
        draft.created_at().unwrap(),
    );
    let saved = repo(&db.pool).save(&published).await.unwrap();
    assert_eq!(
        repo(&db.pool)
            .get_by_id(saved.id())
            .await
            .unwrap()
            .unwrap()
            .publication_status(),
        ClinicPublicationStatus::Published
    );
    cleanup(db).await;
}

#[tokio::test]
async fn update_preserves_original_creation_timestamp() {
    let db = database().await;
    let first = repo(&db.pool)
        .save(&clinic(
            Uuid::new_v4(),
            "original-slug",
            ClinicPublicationStatus::Draft,
        ))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(5)).await;
    let updated = Clinic::rehydrate(
        first.id(),
        ClinicName::try_from("Updated Clinic").unwrap(),
        ClinicSlug::try_from("updated-slug").unwrap(),
        ClinicTimezone::try_from("UTC").unwrap(),
        ClinicPublicationStatus::Published,
        first.created_at().unwrap(),
    );
    let saved = repo(&db.pool).save(&updated).await.unwrap();
    assert_eq!(saved.created_at(), first.created_at());
    assert_eq!(
        saved.publication_status(),
        ClinicPublicationStatus::Published
    );
    cleanup(db).await;
}

#[tokio::test]
async fn read_rejects_invalid_persisted_clinic() {
    let db = database().await;
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO clinics (id,slug,name,timezone,publication_status) VALUES ($1,'invalid-clinic','Invalid','Not/A/Timezone','draft')").bind(id).execute(&db.pool).await.unwrap();
    assert!(matches!(
        repo(&db.pool).get_by_id(ClinicId::new(id)).await,
        Err(ClinicPersistenceError::Integrity(_))
    ));
    cleanup(db).await;
}

#[tokio::test]
async fn save_duplicate_clinic_slug_returns_unique_conflict() {
    let db = database().await;
    let repository = repo(&db.pool);
    repository
        .save(&clinic(
            Uuid::new_v4(),
            "duplicate-slug",
            ClinicPublicationStatus::Draft,
        ))
        .await
        .unwrap();
    let error = repository
        .save(&clinic(
            Uuid::new_v4(),
            "duplicate-slug",
            ClinicPublicationStatus::Draft,
        ))
        .await
        .unwrap_err();
    match error {
        ClinicPersistenceError::UniqueConflict { constraint, .. } => {
            assert_eq!(constraint.as_deref(), Some("clinics_slug_uidx"));
        }
        other => panic!("unexpected error: {other:?}"),
    }
    cleanup(db).await;
}
