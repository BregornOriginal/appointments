use bookflow_backend::{
    clinic::{ClinicId, ProfessionalId, ProfessionalName, ServiceId},
    clinic_application::ClinicApplicationError,
    global_authority_application::GlobalAuthorityApplicationService,
    identity::UserId,
    professional_persistence::{
        GuardedProfessionalService, PostgresProfessionalRepository, ProfessionalCursor,
        ProfessionalRepository,
    },
    service_persistence::GuardedServiceService,
};
use chrono::{DateTime, Utc};
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn db() -> Db {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let name = format!("bookflow_professional_{}", Uuid::new_v4().simple());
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
        .max_connections(12)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    MIGRATOR.run(&pool).await.unwrap();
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

async fn fixture(pool: &PgPool) -> (Uuid, UserId, UserId, UserId) {
    let clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let secretary = Uuid::new_v4();
    let professional = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1,$2),($3,$4),($5,$6)")
        .bind(owner)
        .bind(format!("owner-{owner}"))
        .bind(secretary)
        .bind(format!("secretary-{secretary}"))
        .bind(professional)
        .bind(format!("professional-{professional}"))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinics (id,name,slug,timezone) VALUES ($1,'M6 Professional Clinic',$2,'UTC')",
    )
    .bind(clinic)
    .bind(format!("clinic-{}", clinic.simple()))
    .execute(pool)
    .await
    .unwrap();
    for (user, role) in [
        (owner, "owner"),
        (secretary, "secretary"),
        (professional, "professional"),
    ] {
        sqlx::query(
            "INSERT INTO clinic_memberships (clinic_id,user_id,status) VALUES ($1,$2,'active')",
        )
        .bind(clinic)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO clinic_membership_roles (clinic_id,user_id,role) VALUES ($1,$2,$3::clinic_membership_role)")
            .bind(clinic).bind(user).bind(role).execute(pool).await.unwrap();
    }
    (
        clinic,
        UserId::new(owner),
        UserId::new(secretary),
        UserId::new(professional),
    )
}

fn service(pool: &PgPool) -> GuardedProfessionalService {
    GuardedProfessionalService::new(pool.clone())
}

async fn professional_snapshot(pool: &PgPool, clinic: Uuid) -> Vec<(Uuid, Uuid, String, bool)> {
    sqlx::query_as(
        "SELECT id,clinic_id,display_name,active FROM professionals WHERE clinic_id=$1 ORDER BY id",
    )
    .bind(clinic)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn audit_snapshot(
    pool: &PgPool,
    clinic: Uuid,
) -> Vec<(
    Uuid,
    Uuid,
    String,
    String,
    Uuid,
    Option<serde_json::Value>,
    serde_json::Value,
    DateTime<Utc>,
)> {
    sqlx::query_as("SELECT id,actor_user_id,operation::text,target_type::text,target_id,previous_state,resulting_state,occurred_at FROM clinic_operational_audit WHERE clinic_id=$1 ORDER BY occurred_at,id")
        .bind(clinic)
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn link_and_grant(pool: &PgPool, user: UserId) {
    sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES ('issuer',$1,$2)")
        .bind(format!("subject-{}", user.as_uuid()))
        .bind(user.as_uuid())
        .execute(pool)
        .await
        .unwrap();
    GlobalAuthorityApplicationService::new(pool.clone())
        .grant(user, "professional-persistence-test")
        .await
        .unwrap();
}

#[tokio::test]
async fn owner_lifecycle_persists_state_and_exact_operational_audit() {
    let db = db().await;
    let (clinic, owner, _, _) = fixture(&db.pool).await;
    let service = service(&db.pool);
    let created = service
        .create(
            owner,
            ClinicId::new(clinic),
            ProfessionalName::try_from("  Dra.   Álvarez  ").unwrap(),
        )
        .await
        .unwrap();
    assert!(created.is_active());
    assert_eq!(created.name().as_str(), "Dra.   Álvarez");
    let duplicate = service
        .create(
            owner,
            ClinicId::new(clinic),
            ProfessionalName::try_from("Dra.   Álvarez").unwrap(),
        )
        .await
        .unwrap();
    assert_ne!(created.id(), duplicate.id());
    let renamed = service
        .rename(
            owner,
            ClinicId::new(clinic),
            created.id(),
            ProfessionalName::try_from(" Dra. Li ").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(renamed.name().as_str(), "Dra. Li");
    let noop = service
        .rename(
            owner,
            ClinicId::new(clinic),
            created.id(),
            ProfessionalName::try_from("  Dra. Li ").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(noop.name().as_str(), "Dra. Li");
    assert!(
        !service
            .deactivate(owner, ClinicId::new(clinic), created.id())
            .await
            .unwrap()
            .is_active()
    );
    assert!(
        !service
            .deactivate(owner, ClinicId::new(clinic), created.id())
            .await
            .unwrap()
            .is_active()
    );
    assert!(
        service
            .reactivate(owner, ClinicId::new(clinic), created.id())
            .await
            .unwrap()
            .is_active()
    );
    assert!(
        service
            .reactivate(owner, ClinicId::new(clinic), created.id())
            .await
            .unwrap()
            .is_active()
    );
    let audits: Vec<(String, Uuid, Uuid, Option<serde_json::Value>, serde_json::Value)> = sqlx::query_as(
        "SELECT operation::text,actor_user_id,target_id,previous_state,resulting_state FROM clinic_operational_audit WHERE clinic_id=$1 AND target_id=$2 ORDER BY occurred_at,id"
    ).bind(clinic).bind(created.id().as_uuid()).fetch_all(&db.pool).await.unwrap();
    assert_eq!(audits.len(), 4);
    assert_eq!(audits[0].0, "professional_create");
    assert_eq!(audits[0].1, owner.as_uuid());
    assert_eq!(audits[0].2, created.id().as_uuid());
    assert!(audits[0].3.is_none());
    assert_eq!(audits[1].0, "professional_rename");
    assert_eq!(audits[1].3.as_ref().unwrap()["name"], "Dra.   Álvarez");
    assert_eq!(audits[1].4["name"], "Dra. Li");
    assert_eq!(audits[2].0, "professional_deactivate");
    assert_eq!(audits[3].0, "professional_reactivate");
    cleanup(db).await;
}

#[tokio::test]
async fn authorized_list_includes_inactive_records_with_deterministic_pagination() {
    let db = db().await;
    let (clinic, owner, secretary, professional) = fixture(&db.pool).await;
    let service = service(&db.pool);
    let one = service
        .create(
            owner,
            ClinicId::new(clinic),
            ProfessionalName::try_from("Same").unwrap(),
        )
        .await
        .unwrap();
    let two = service
        .create(
            owner,
            ClinicId::new(clinic),
            ProfessionalName::try_from("Same").unwrap(),
        )
        .await
        .unwrap();
    let three = service
        .create(
            owner,
            ClinicId::new(clinic),
            ProfessionalName::try_from("Third").unwrap(),
        )
        .await
        .unwrap();
    service
        .deactivate(owner, ClinicId::new(clinic), two.id())
        .await
        .unwrap();
    let first = service
        .list(secretary, ClinicId::new(clinic), 2, None)
        .await
        .unwrap();
    assert_eq!(first.items.len(), 2);
    assert!(first.items.iter().any(|item| item.id() == one.id()));
    assert!(first.items.iter().any(|item| item.id() == two.id()));
    let second = service
        .list(secretary, ClinicId::new(clinic), 2, first.next_cursor)
        .await
        .unwrap();
    assert_eq!(
        second
            .items
            .iter()
            .map(|item| item.id())
            .collect::<Vec<_>>(),
        vec![three.id()]
    );
    assert!(
        service
            .list(professional, ClinicId::new(clinic), 0, None)
            .await
            .is_err()
    );
    assert!(
        service
            .list(professional, ClinicId::new(clinic), 101, None)
            .await
            .is_err()
    );
    cleanup(db).await;
}

#[tokio::test]
async fn rejected_mutations_have_no_audit_and_cross_clinic_resources_are_invisible() {
    let db = db().await;
    let (clinic, owner, secretary, professional) = fixture(&db.pool).await;
    let service = service(&db.pool);
    let created = service
        .create(
            owner,
            ClinicId::new(clinic),
            ProfessionalName::try_from("Visible").unwrap(),
        )
        .await
        .unwrap();
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM clinic_operational_audit")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert!(matches!(
        service
            .deactivate(secretary, ClinicId::new(clinic), created.id())
            .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    assert!(matches!(
        service
            .deactivate(professional, ClinicId::new(clinic), created.id())
            .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        before
    );
    let other_clinic = Uuid::new_v4();
    sqlx::query("INSERT INTO clinics (id,name,slug,timezone) VALUES ($1,'Other',$2,'UTC')")
        .bind(other_clinic)
        .bind(format!("other-{}", other_clinic.simple()))
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(matches!(
        service
            .read(owner, ClinicId::new(other_clinic), created.id())
            .await,
        Err(ClinicApplicationError::NotFound)
    ));
    cleanup(db).await;
}

#[tokio::test]
async fn direct_guarded_authorization_requires_active_clinic_membership() {
    let db = db().await;
    let (clinic, owner, _, _) = fixture(&db.pool).await;
    let service = service(&db.pool);
    let created = service
        .create(
            owner,
            ClinicId::new(clinic),
            ProfessionalName::try_from("Authorization target").unwrap(),
        )
        .await
        .unwrap();

    let global_without_membership = UserId::new(Uuid::new_v4());
    sqlx::query("INSERT INTO users(id,external_subject) VALUES ($1,$2)")
        .bind(global_without_membership.as_uuid())
        .bind(format!(
            "global-without-membership-{}",
            global_without_membership.as_uuid()
        ))
        .execute(&db.pool)
        .await
        .unwrap();
    link_and_grant(&db.pool, global_without_membership).await;

    let patient_without_membership = UserId::new(Uuid::new_v4());
    sqlx::query("INSERT INTO users(id,external_subject) VALUES ($1,$2)")
        .bind(patient_without_membership.as_uuid())
        .bind(format!(
            "patient-without-membership-{}",
            patient_without_membership.as_uuid()
        ))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO patient_profiles(user_id,first_name,last_name,contact_email) VALUES ($1,'Patient','Without Membership',$2)")
        .bind(patient_without_membership.as_uuid())
        .bind(format!(
            "patient-without-membership-{}@example.test",
            patient_without_membership.as_uuid()
        ))
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM patient_profiles WHERE user_id=$1)"
        )
        .bind(patient_without_membership.as_uuid())
        .fetch_one(&db.pool)
        .await
        .unwrap(),
    );

    let historical_user = UserId::new(Uuid::new_v4());
    sqlx::query("INSERT INTO users(id,external_subject) VALUES ($1,$2)")
        .bind(historical_user.as_uuid())
        .bind(format!("historical-user-{}", historical_user.as_uuid()))
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES ($1,$2,'inactive')",
    )
    .bind(clinic)
    .bind(historical_user.as_uuid())
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO clinic_membership_legacy_roles(clinic_id,user_id,legacy_role) VALUES ($1,$2,'owner')")
        .bind(clinic)
        .bind(historical_user.as_uuid())
        .execute(&db.pool)
        .await
        .unwrap();
    link_and_grant(&db.pool, owner).await;

    let before_professionals = professional_snapshot(&db.pool, clinic).await;
    let before_audits = audit_snapshot(&db.pool, clinic).await;
    for actor in [
        global_without_membership,
        patient_without_membership,
        historical_user,
    ] {
        assert!(matches!(
            service
                .read(actor, ClinicId::new(clinic), created.id())
                .await,
            Err(ClinicApplicationError::NotFound)
        ));
        assert!(matches!(
            service.list(actor, ClinicId::new(clinic), 10, None).await,
            Err(ClinicApplicationError::NotFound)
        ));
        assert!(matches!(
            service
                .rename(
                    actor,
                    ClinicId::new(clinic),
                    created.id(),
                    ProfessionalName::try_from("Rejected").unwrap(),
                )
                .await,
            Err(ClinicApplicationError::NotFound)
        ));
        assert_eq!(
            professional_snapshot(&db.pool, clinic).await,
            before_professionals
        );
        assert_eq!(audit_snapshot(&db.pool, clinic).await, before_audits);
    }

    let renamed = service
        .rename(
            owner,
            ClinicId::new(clinic),
            created.id(),
            ProfessionalName::try_from("Owner-authorized").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(renamed.name().as_str(), "Owner-authorized");
    let audit = sqlx::query_as::<_, (Uuid, String, Uuid)>(
        "SELECT actor_user_id,operation::text,target_id FROM clinic_operational_audit WHERE clinic_id=$1 AND operation='professional_rename'",
    )
    .bind(clinic)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(audit.0, owner.as_uuid());
    assert_eq!(audit.1, "professional_rename");
    assert_eq!(audit.2, created.id().as_uuid());
    cleanup(db).await;
}

#[tokio::test]
async fn professional_can_list_only_services_of_trusted_linkage() {
    let db = db().await;
    let (clinic, owner, _, professional_user) = fixture(&db.pool).await;
    let professional_id = Uuid::new_v4();
    let service_id = Uuid::new_v4();
    let unrelated_service_id = Uuid::new_v4();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Linked Professional',true)")
        .bind(professional_id).bind(clinic).execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$3,'Own Service',30,100,true),($2,$3,'Other Service',30,100,true)")
        .bind(service_id).bind(unrelated_service_id).bind(clinic).execute(&db.pool).await.unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional_id)
    .bind(clinic)
    .bind(service_id)
    .execute(&db.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO professional_account_links(clinic_id,professional_id,user_id) VALUES($1,$2,$3)")
        .bind(clinic).bind(professional_id).bind(professional_user.as_uuid()).execute(&db.pool).await.unwrap();
    let service = GuardedServiceService::new(db.pool.clone());
    let own = service
        .list_own(professional_user, ClinicId::new(clinic), 10, None)
        .await
        .unwrap();
    assert_eq!(
        own.items
            .iter()
            .map(|item| item.id().as_uuid())
            .collect::<Vec<_>>(),
        vec![service_id]
    );
    assert!(matches!(
        service
            .list(professional_user, ClinicId::new(clinic), 10, None)
            .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    assert!(matches!(
        service
            .read(
                professional_user,
                ClinicId::new(clinic),
                ServiceId::new(unrelated_service_id)
            )
            .await,
        Err(ClinicApplicationError::Forbidden) | Err(ClinicApplicationError::NotFound)
    ));
    cleanup(db).await;
    let _ = owner;
}

#[tokio::test]
async fn strict_hydration_rejects_noncanonical_persisted_names_and_audit_failure_rolls_back() {
    let db = db().await;
    let (clinic, owner, _, _) = fixture(&db.pool).await;
    let service = service(&db.pool);
    let created = service
        .create(
            owner,
            ClinicId::new(clinic),
            ProfessionalName::try_from("Stored").unwrap(),
        )
        .await
        .unwrap();
    sqlx::query("UPDATE professionals SET display_name='  corrupt  ' WHERE id=$1")
        .bind(created.id().as_uuid())
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(matches!(
        service
            .read(owner, ClinicId::new(clinic), created.id())
            .await,
        Err(ClinicApplicationError::Persistence(_))
    ));
    sqlx::query("UPDATE professionals SET display_name='Stored' WHERE id=$1")
        .bind(created.id().as_uuid())
        .execute(&db.pool)
        .await
        .unwrap();
    let before_create_professionals = professional_snapshot(&db.pool, clinic).await;
    let before_create_audits = audit_snapshot(&db.pool, clinic).await;
    sqlx::query("CREATE FUNCTION fail_professional_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test audit failure'; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_professional_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_professional_audit()").execute(&db.pool).await.unwrap();
    assert!(matches!(
        service
            .create(
                owner,
                ClinicId::new(clinic),
                ProfessionalName::try_from("Creation rollback").unwrap(),
            )
            .await,
        Err(ClinicApplicationError::Persistence(_))
    ));
    assert_eq!(
        professional_snapshot(&db.pool, clinic).await,
        before_create_professionals
    );
    assert_eq!(audit_snapshot(&db.pool, clinic).await, before_create_audits);
    let before_rename_professionals = professional_snapshot(&db.pool, clinic).await;
    let before_rename_audits = audit_snapshot(&db.pool, clinic).await;
    assert!(
        service
            .rename(
                owner,
                ClinicId::new(clinic),
                created.id(),
                ProfessionalName::try_from("Rollback").unwrap()
            )
            .await
            .is_err()
    );
    assert_eq!(
        professional_snapshot(&db.pool, clinic).await,
        before_rename_professionals
    );
    assert_eq!(audit_snapshot(&db.pool, clinic).await, before_rename_audits);
    sqlx::query("DROP TRIGGER fail_professional_audit_trigger ON clinic_operational_audit")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_professional_audit()")
        .execute(&db.pool)
        .await
        .unwrap();
    cleanup(db).await;
}

#[tokio::test]
async fn repository_list_rejects_invalid_limits_and_preserves_persisted_identity() {
    let db = db().await;
    let (clinic, owner, _, _) = fixture(&db.pool).await;
    let service = service(&db.pool);
    let created = service
        .create(
            owner,
            ClinicId::new(clinic),
            ProfessionalName::try_from("Repo").unwrap(),
        )
        .await
        .unwrap();
    let repo = PostgresProfessionalRepository::new(db.pool.clone());
    assert!(repo.list(ClinicId::new(clinic), 0, None).await.is_err());
    assert!(repo.list(ClinicId::new(clinic), 101, None).await.is_err());
    let page = repo
        .list(
            ClinicId::new(clinic),
            50,
            Some(ProfessionalCursor {
                name: "Repo".into(),
                id: ProfessionalId::new(Uuid::nil()),
            }),
        )
        .await;
    assert!(page.is_err());
    assert!(
        repo.list(
            ClinicId::new(clinic),
            50,
            Some(ProfessionalCursor {
                name: "  ".into(),
                id: ProfessionalId::new(Uuid::new_v4()),
            }),
        )
        .await
        .is_err()
    );
    assert!(
        service
            .list(
                owner,
                ClinicId::new(clinic),
                50,
                Some(ProfessionalCursor {
                    name: "  Réservé  ".into(),
                    id: ProfessionalId::new(Uuid::new_v4()),
                }),
            )
            .await
            .is_err()
    );
    let loaded = repo
        .get(ClinicId::new(clinic), created.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.id(), created.id());
    assert_eq!(loaded.clinic_id(), ClinicId::new(clinic));
    cleanup(db).await;
}
