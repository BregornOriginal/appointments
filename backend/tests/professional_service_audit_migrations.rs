use std::borrow::Cow;

use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static ALL: Migrator = sqlx::migrate!();

type MembershipSnapshot = Vec<(Uuid, Uuid, String)>;
type RoleSnapshot = Vec<(Uuid, Uuid, String)>;
type AssociationSnapshot = Vec<(Uuid, Uuid, Uuid)>;
type AppointmentSnapshot = Vec<(
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    DateTime<Utc>,
    DateTime<Utc>,
    String,
)>;
type ProfessionalAuditSnapshot = Vec<(
    Uuid,
    Uuid,
    Uuid,
    String,
    String,
    Uuid,
    Option<serde_json::Value>,
    serde_json::Value,
    DateTime<Utc>,
)>;
type GlobalAuditSnapshot = Vec<(
    Uuid,
    String,
    Option<String>,
    String,
    Option<Uuid>,
    Option<Uuid>,
    serde_json::Value,
    serde_json::Value,
    DateTime<Utc>,
)>;

fn through(version: i64) -> Migrator {
    Migrator {
        migrations: Cow::Owned(
            ALL.iter()
                .filter(|m| m.version <= version)
                .cloned()
                .collect(),
        ),
        ignore_missing: false,
        locking: true,
        no_tx: false,
    }
}

async fn database() -> (PgPool, PgPool, String) {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_assoc_migrations_{}", Uuid::new_v4().simple());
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
        .max_connections(6)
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

async fn professional_audits(pool: &PgPool) -> ProfessionalAuditSnapshot {
    sqlx::query_as("SELECT id,actor_user_id,clinic_id,operation::text,target_type::text,target_id,previous_state,resulting_state,occurred_at FROM clinic_operational_audit WHERE target_type::text='professional' ORDER BY occurred_at,id")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn all_operational_audits(
    pool: &PgPool,
) -> Vec<(
    Uuid,
    Uuid,
    Uuid,
    Uuid,
    String,
    String,
    Option<Uuid>,
    Option<Uuid>,
    Option<serde_json::Value>,
    serde_json::Value,
    DateTime<Utc>,
)> {
    sqlx::query_as("SELECT id,actor_user_id,clinic_id,target_id,operation::text,target_type::text,professional_target_id,service_target_id,previous_state,resulting_state,occurred_at FROM clinic_operational_audit ORDER BY occurred_at,id")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn historical_snapshots(
    pool: &PgPool,
) -> (
    MembershipSnapshot,
    RoleSnapshot,
    AssociationSnapshot,
    AppointmentSnapshot,
    ProfessionalAuditSnapshot,
    GlobalAuditSnapshot,
) {
    (
        sqlx::query_as("SELECT clinic_id,user_id,status::text FROM clinic_memberships ORDER BY clinic_id,user_id").fetch_all(pool).await.unwrap(),
        sqlx::query_as("SELECT clinic_id,user_id,role::text FROM clinic_membership_roles ORDER BY clinic_id,user_id,role").fetch_all(pool).await.unwrap(),
        sqlx::query_as("SELECT professional_id,clinic_id,service_id FROM professional_services ORDER BY professional_id,clinic_id,service_id").fetch_all(pool).await.unwrap(),
        sqlx::query_as("SELECT id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status::text FROM appointments ORDER BY id").fetch_all(pool).await.unwrap(),
        professional_audits(pool).await,
        sqlx::query_as("SELECT id,actor_type::text,operator_id,operation_type,target_user_id,target_clinic_id,previous_state,resulting_state,created_at FROM global_authority_audit ORDER BY id").fetch_all(pool).await.unwrap(),
    )
}

#[tokio::test]
async fn migrations_0010_and_0011_preserve_history_and_enforce_association_audit() {
    let (pool, admin, name) = database().await;
    through(9).run(&pool).await.unwrap();
    let actor = Uuid::new_v4();
    let patient = Uuid::new_v4();
    let clinic = Uuid::new_v4();
    let other_clinic = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let other_professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let other_service = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,'migration-actor'),($2,'migration-patient')")
        .bind(actor)
        .bind(patient)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES($1,'A','migration-a','UTC','published'),($2,'B','migration-b','UTC','published')")
        .bind(clinic)
        .bind(other_clinic)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'A',true),($3,$4,'B',true)")
        .bind(professional)
        .bind(clinic)
        .bind(other_professional)
        .bind(other_clinic)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'A',30,100,true),($3,$4,'B',30,100,true)")
        .bind(service)
        .bind(clinic)
        .bind(other_service)
        .bind(other_clinic)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')")
        .bind(clinic)
        .bind(actor)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner')",
    )
    .bind(clinic)
    .bind(actor)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(&pool)
    .await
    .unwrap();
    let appointment = Uuid::new_v4();
    sqlx::query("INSERT INTO appointments(id,clinic_id,patient_id,professional_id,service_id,starts_at,ends_at,status) VALUES($1,$2,$3,$4,$5,'2030-01-03 14:00:00+00','2030-01-03 14:30:00+00','confirmed')")
        .bind(appointment).bind(clinic).bind(patient).bind(professional).bind(service).execute(&pool).await.unwrap();
    let professional_audit = Uuid::new_v4();
    sqlx::query("INSERT INTO clinic_operational_audit(id,actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,$3,'professional_create','professional',$4,NULL,'{\"active\":true}')")
        .bind(professional_audit).bind(actor).bind(clinic).bind(professional).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO global_authority_audit(actor_type,operator_id,operation_type,target_user_id,previous_state,resulting_state) VALUES('operator','migration-seed','grant',$1,'{}','{\"active\":true}')")
        .bind(actor).execute(&pool).await.unwrap();
    let before = historical_snapshots(&pool).await;

    through(10).run(&pool).await.unwrap();
    let after_0010 = historical_snapshots(&pool).await;
    assert_eq!(after_0010.0, before.0);
    assert_eq!(after_0010.1, before.1);
    assert_eq!(after_0010.2, before.2);
    assert_eq!(after_0010.3, before.3);
    assert_eq!(after_0010.4, before.4);
    assert_eq!(after_0010.5, before.5);
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'service_create','service',$3,NULL,'{\"active\":true}')")
        .bind(actor).bind(clinic).bind(service).execute(&pool).await.unwrap();
    let operational_after_service = all_operational_audits(&pool).await;
    assert_eq!(operational_after_service.len(), 2);
    assert!(
        operational_after_service
            .iter()
            .any(|row| row.4 == "service_create" && row.5 == "service" && row.7 == Some(service))
    );
    let error = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,previous_state,resulting_state) VALUES($1,$2,'service_create','service',$3,NULL,'{}')")
        .bind(actor).bind(clinic).bind(other_service).execute(&pool).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("23503")
    );

    through(11).run(&pool).await.unwrap();
    let after_0011 = historical_snapshots(&pool).await;
    assert_eq!(after_0011.0, before.0);
    assert_eq!(after_0011.1, before.1);
    assert_eq!(after_0011.2, before.2);
    assert_eq!(after_0011.3, before.3);
    assert_eq!(after_0011.4, before.4);
    assert_eq!(after_0011.5, before.5);
    assert_eq!(
        all_operational_audits(&pool).await,
        operational_after_service
    );
    let versions: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(versions, (1..=11).collect::<Vec<_>>());
    for version in [10_i64, 11] {
        let stored: Vec<u8> =
            sqlx::query_scalar("SELECT checksum FROM _sqlx_migrations WHERE version=$1")
                .bind(version)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            stored,
            ALL.iter()
                .find(|m| m.version == version)
                .unwrap()
                .checksum
                .as_ref()
        );
    }
    let valid_assign = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,association_service_id,previous_state,resulting_state) VALUES($1,$2,'professional_service_assign','professional_service',$3,$4,NULL,'{\"associated\":true}') RETURNING id")
        .bind(actor).bind(clinic).bind(professional).bind(service).fetch_one(&pool).await.unwrap();
    let assign_id: Uuid = valid_assign.get("id");
    let valid_remove = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,association_service_id,previous_state,resulting_state) VALUES($1,$2,'professional_service_remove','professional_service',$3,$4,'{\"associated\":true}','{\"associated\":false}') RETURNING id")
        .bind(actor).bind(clinic).bind(professional).bind(service).fetch_one(&pool).await.unwrap();
    let remove_id: Uuid = valid_remove.get("id");
    let association_audit_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM clinic_operational_audit WHERE id IN ($1,$2) ORDER BY id",
    )
    .bind(assign_id)
    .bind(remove_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(association_audit_ids.len(), 2);

    for (actor_id, clinic_id, target_professional, target_service) in [
        (Uuid::new_v4(), clinic, professional, service),
        (actor, Uuid::new_v4(), professional, service),
        (actor, clinic, Uuid::new_v4(), service),
        (actor, clinic, professional, Uuid::new_v4()),
        (actor, clinic, other_professional, service),
        (actor, clinic, professional, other_service),
    ] {
        let error = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,association_service_id,previous_state,resulting_state) VALUES($1,$2,'professional_service_assign','professional_service',$3,$4,NULL,'{}')")
            .bind(actor_id).bind(clinic_id).bind(target_professional).bind(target_service).execute(&pool).await.unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().code().as_deref(),
            Some("23503")
        );
    }
    let error = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,association_service_id,previous_state,resulting_state) VALUES($1,$2,'professional_create','service',$3,$4,NULL,'{}')")
        .bind(actor).bind(clinic).bind(professional).bind(service).execute(&pool).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("23503")
    );
    let error = sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,association_service_id,previous_state,resulting_state) VALUES($1,$2,'professional_service_remove','professional_service',$3,$4,NULL,'{}')")
        .bind(actor).bind(clinic).bind(professional).bind(service).execute(&pool).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("23514")
    );
    sqlx::query("DELETE FROM professional_services WHERE professional_id=$1 AND service_id=$2")
        .bind(professional)
        .bind(service)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM clinic_operational_audit WHERE id IN ($1,$2)"
        )
        .bind(assign_id)
        .bind(remove_id)
        .fetch_one(&pool)
        .await
        .unwrap(),
        2
    );
    cleanup(pool, admin, name).await;
}
