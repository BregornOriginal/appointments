use std::borrow::Cow;

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static ALL: Migrator = sqlx::migrate!();
type AuditSnapshot = (Uuid, String, String, Option<Value>, Value, DateTime<Utc>);

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

fn through(version: i64) -> Migrator {
    Migrator {
        migrations: Cow::Owned(
            ALL.iter()
                .filter(|migration| migration.version <= version)
                .cloned()
                .collect(),
        ),
        ignore_missing: false,
        locking: true,
        no_tx: false,
    }
}

async fn db() -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_account_migration_{}", Uuid::new_v4().simple());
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
    through(12).run(&pool).await.unwrap();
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

async fn seed(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid, Uuid, Uuid) {
    let clinic = Uuid::new_v4();
    let other_clinic = Uuid::new_v4();
    let actor = Uuid::new_v4();
    let linked = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let other_professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,'migration-actor'),($2,'migration-linked')").bind(actor).bind(linked).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Account Migration Clinic','UTC','draft'),($3,$4,'Other Account Migration Clinic','UTC','draft')")
        .bind(clinic).bind(format!("account-migration-{}", clinic.simple())).bind(other_clinic).bind(format!("other-account-migration-{}", other_clinic.simple())).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active'),($1,$3,'active'),($4,$3,'active')").bind(clinic).bind(actor).bind(linked).bind(other_clinic).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner'),($1,$3,'professional'),($4,$3,'professional')").bind(clinic).bind(actor).bind(linked).bind(other_clinic).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Migration Professional',true),($3,$2,'Other Professional',true),($4,$5,'Cross Professional',true)").bind(professional).bind(clinic).bind(Uuid::new_v4()).bind(other_professional).bind(other_clinic).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Migration Service',30,1000,true)").bind(service).bind(clinic).execute(pool).await.unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(pool)
    .await
    .unwrap();
    let schedule_id = Uuid::new_v4();
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,1,'09:00','10:00')").bind(schedule_id).bind(professional).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,association_service_id,previous_state,resulting_state) VALUES($1,$2,'professional_create','professional',$3,NULL,NULL,$4),($1,$2,'professional_schedule_replace','professional_schedule',$3,NULL,$5,$6),($1,$2,'professional_service_assign','professional_service',$3,$7,NULL,$8)")
        .bind(actor).bind(clinic).bind(professional)
        .bind(serde_json::json!({"name":"Migration Professional","active":true}))
        .bind(serde_json::json!([]))
        .bind(serde_json::json!([{"id":schedule_id,"day_of_week":1,"start_time":"09:00:00.000000","end_time":"10:00:00.000000"}]))
        .bind(service)
        .bind(serde_json::json!({"professional_id":professional,"service_id":service}))
        .execute(pool).await.unwrap();
    (clinic, other_clinic, actor, linked, professional, service)
}

#[tokio::test]
async fn migration_0013_preserves_history_and_enforces_linkage_and_audit_constraints() {
    let db = db().await;
    let (clinic, other_clinic, actor, linked, professional, service) = seed(&db.pool).await;
    let other_professional: Uuid =
        sqlx::query_scalar("SELECT id FROM professionals WHERE clinic_id=$1")
            .bind(other_clinic)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let historical_professional_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM professionals")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let historical_membership_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM clinic_memberships")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    let historical_audits: Vec<AuditSnapshot> = sqlx::query_as("SELECT id,operation::text,target_type::text,previous_state,resulting_state,occurred_at FROM clinic_operational_audit ORDER BY id").fetch_all(&db.pool).await.unwrap();
    let historical_association_targets: (Option<Uuid>, Option<Uuid>) = sqlx::query_as("SELECT association_professional_id, association_service_id FROM clinic_operational_audit WHERE target_type::text='professional_service'").fetch_one(&db.pool).await.unwrap();
    ALL.run(&db.pool).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM professional_account_links")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM professionals")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        historical_professional_count
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_memberships")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        historical_membership_count
    );
    assert_eq!(sqlx::query_as::<_, AuditSnapshot>("SELECT id,operation::text,target_type::text,previous_state,resulting_state,occurred_at FROM clinic_operational_audit ORDER BY id").fetch_all(&db.pool).await.unwrap(), historical_audits);
    assert_eq!(sqlx::query_as::<_, (Option<Uuid>, Option<Uuid>)>("SELECT association_professional_id, association_service_id FROM clinic_operational_audit WHERE target_type::text='professional_service'").fetch_one(&db.pool).await.unwrap(), historical_association_targets);
    let metadata: (i64, bool, Vec<u8>) =
        sqlx::query_as("SELECT version,success,checksum FROM _sqlx_migrations WHERE version=13")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(metadata.0, 13);
    assert!(metadata.1);
    assert!(!metadata.2.is_empty());
    ALL.run(&db.pool).await.unwrap();

    sqlx::query("INSERT INTO professional_account_links(clinic_id,professional_id,user_id) VALUES($1,$2,$3)").bind(clinic).bind(professional).bind(linked).execute(&db.pool).await.unwrap();
    let duplicate_professional = sqlx::query("INSERT INTO professional_account_links(clinic_id,professional_id,user_id) VALUES($1,$2,$3)").bind(clinic).bind(professional).bind(linked).execute(&db.pool).await;
    assert_eq!(
        sqlstate(duplicate_professional),
        (
            "23505".into(),
            Some("professional_account_links_pkey".into())
        )
    );
    let duplicate_user = sqlx::query("INSERT INTO professional_account_links(clinic_id,professional_id,user_id) VALUES($1,$2,$3)").bind(clinic).bind(Uuid::new_v4()).bind(linked).execute(&db.pool).await;
    assert_eq!(
        sqlstate(duplicate_user),
        (
            "23505".into(),
            Some("professional_account_links_clinic_user_uidx".into())
        )
    );
    let cross_clinic = sqlx::query("INSERT INTO professional_account_links(clinic_id,professional_id,user_id) VALUES($1,$2,$3)").bind(clinic).bind(other_professional).bind(actor).execute(&db.pool).await;
    assert_eq!(
        sqlstate(cross_clinic),
        (
            "23503".into(),
            Some("professional_account_links_professional_fkey".into())
        )
    );
    let missing_user = sqlx::query("INSERT INTO professional_account_links(clinic_id,professional_id,user_id) VALUES($1,$2,$3)").bind(clinic).bind(Uuid::new_v4()).bind(Uuid::new_v4()).execute(&db.pool).await;
    assert_eq!(sqlstate(missing_user).0, "23503");

    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'professional_account_link','professional_account',$3,NULL,$4)")
        .bind(actor).bind(clinic).bind(professional).bind(serde_json::json!({"user_id":linked})).execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,association_service_id,previous_state,resulting_state) VALUES($1,$2,'professional_service_assign','professional_service',$3,$4,NULL,$5)")
        .bind(actor).bind(clinic).bind(professional).bind(service).bind(serde_json::json!({"professional_id":professional,"service_id":service})).execute(&db.pool).await.unwrap();
    assert_eq!(sqlx::query_as::<_, (Option<Uuid>, Option<Uuid>)>("SELECT association_professional_id, association_service_id FROM clinic_operational_audit WHERE target_type::text='professional_service' ORDER BY id DESC LIMIT 1").fetch_one(&db.pool).await.unwrap(), (Some(professional), Some(service)));
    sqlx::query("DELETE FROM professional_account_links WHERE clinic_id=$1 AND professional_id=$2")
        .bind(clinic)
        .bind(professional)
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'professional_account_unlink','professional_account',$3,$4,'null')")
        .bind(actor).bind(clinic).bind(professional).bind(serde_json::json!({"user_id":linked})).execute(&db.pool).await.unwrap();
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE target_type::text='professional_account'").fetch_one(&db.pool).await.unwrap(), 2);
    cleanup(db).await;
}
