use bookflow_backend::{
    clinic::{ClinicId, ClinicMembership, ClinicRole, MembershipStatus, ProfessionalId},
    clinic_application::GuardedMembershipMutationPort,
    clinic_persistence::{
        ClinicMembershipRepository, PostgresClinicMembershipRepository,
        PostgresGuardedMembershipMutationAdapter,
    },
    identity::UserId,
    professional_account_persistence::{
        GuardedProfessionalAccountService, ProfessionalAccountError,
    },
};
use serde_json::Value;
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();
type AuditSnapshot = (
    Uuid,
    Uuid,
    String,
    String,
    Uuid,
    Option<Value>,
    Value,
    String,
);

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn db() -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_account_{}", Uuid::new_v4().simple());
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

async fn fixture(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid, Uuid, Uuid) {
    let clinic = Uuid::new_v4();
    let other_clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let first_user = Uuid::new_v4();
    let second_user = Uuid::new_v4();
    let first_professional = Uuid::new_v4();
    let second_professional = Uuid::new_v4();
    let other_professional = Uuid::new_v4();
    for (id, subject) in [
        (owner, "owner"),
        (first_user, "first"),
        (second_user, "second"),
    ] {
        sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2)")
            .bind(id)
            .bind(format!("account-{subject}-{id}"))
            .execute(pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Account Clinic',$3,'draft'),($4,$5,'Other Account Clinic','UTC','draft')")
        .bind(clinic).bind(format!("account-{}", clinic.simple())).bind("UTC").bind(other_clinic).bind(format!("other-account-{}", other_clinic.simple())).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active'),($1,$3,'active'),($1,$4,'active'),($5,$2,'active'),($5,$3,'active')")
        .bind(clinic).bind(owner).bind(first_user).bind(second_user).bind(other_clinic).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,'owner'),($1,$2,'professional'),($1,$3,'professional'),($1,$4,'professional'),($5,$2,'owner'),($5,$3,'professional')")
        .bind(clinic).bind(owner).bind(first_user).bind(second_user).bind(other_clinic).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'First Professional',true),($3,$2,'Second Professional',true),($4,$5,'Other Professional',true)")
        .bind(first_professional).bind(clinic).bind(second_professional).bind(other_professional).bind(other_clinic).execute(pool).await.unwrap();
    (
        clinic,
        other_clinic,
        owner,
        first_user,
        first_professional,
        second_professional,
    )
}

fn service(pool: &PgPool) -> GuardedProfessionalAccountService {
    GuardedProfessionalAccountService::new(pool.clone())
}

#[tokio::test]
async fn linkage_lifecycle_cardinality_and_integrity_are_persisted() {
    let db = db().await;
    let (clinic, other_clinic, owner, first_user, first_professional, second_professional) =
        fixture(&db.pool).await;
    let service = service(&db.pool);
    let clinic_id = ClinicId::new(clinic);
    let owner_id = UserId::new(owner);
    let first_id = UserId::new(first_user);
    let first_professional_id = ProfessionalId::new(first_professional);

    assert!(matches!(
        service
            .read(first_id, clinic_id, first_professional_id)
            .await,
        Err(ProfessionalAccountError::Forbidden)
    ));
    assert!(matches!(
        service
            .read(
                UserId::new(Uuid::new_v4()),
                clinic_id,
                first_professional_id
            )
            .await,
        Err(ProfessionalAccountError::NotFound)
    ));
    assert_eq!(
        service
            .read(owner_id, clinic_id, first_professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        None
    );
    assert_eq!(
        service
            .link(owner_id, clinic_id, first_professional_id, first_id)
            .await
            .unwrap()
            .linked_user_id(),
        Some(first_id)
    );
    assert_eq!(
        service
            .link(owner_id, clinic_id, first_professional_id, first_id)
            .await
            .unwrap()
            .linked_user_id(),
        Some(first_id)
    );
    assert!(matches!(
        service
            .link(
                owner_id,
                clinic_id,
                first_professional_id,
                UserId::new(Uuid::new_v4())
            )
            .await,
        Err(ProfessionalAccountError::Validation(_))
    ));
    assert!(matches!(
        service
            .link(
                owner_id,
                clinic_id,
                ProfessionalId::new(second_professional),
                first_id
            )
            .await,
        Err(ProfessionalAccountError::Conflict)
    ));
    let other_professional: Uuid =
        sqlx::query_scalar("SELECT id FROM professionals WHERE clinic_id=$1")
            .bind(other_clinic)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(
        service
            .link(
                owner_id,
                ClinicId::new(other_clinic),
                ProfessionalId::new(other_professional),
                first_id,
            )
            .await
            .unwrap()
            .linked_user_id(),
        Some(first_id)
    );

    let other_link = service
        .link(
            owner_id,
            ClinicId::new(other_clinic),
            first_professional_id,
            first_id,
        )
        .await;
    assert!(matches!(
        other_link,
        Err(ProfessionalAccountError::NotFound)
    ));
    assert_eq!(
        service
            .unlink(owner_id, clinic_id, first_professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        None
    );
    assert_eq!(
        service
            .unlink(owner_id, clinic_id, first_professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        None
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text LIKE 'professional_account%'").fetch_one(&db.pool).await.unwrap(), 3);
    cleanup(db).await;
}

#[tokio::test]
async fn inactive_professional_preserves_existing_link_but_rejects_new_linkage() {
    let db = db().await;
    let (clinic, _, owner, first_user, first_professional, second_professional) =
        fixture(&db.pool).await;
    let service = service(&db.pool);
    let clinic_id = ClinicId::new(clinic);
    let owner_id = UserId::new(owner);
    let first_id = UserId::new(first_user);
    let first_professional_id = ProfessionalId::new(first_professional);
    service
        .link(owner_id, clinic_id, first_professional_id, first_id)
        .await
        .unwrap();
    sqlx::query("UPDATE professionals SET active=false WHERE id=$1")
        .bind(first_professional)
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        service
            .link(owner_id, clinic_id, first_professional_id, first_id)
            .await
            .unwrap()
            .linked_user_id(),
        Some(first_id)
    );
    assert_eq!(
        service
            .unlink(owner_id, clinic_id, first_professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        None
    );
    sqlx::query("UPDATE professionals SET active=false WHERE id=$1")
        .bind(second_professional)
        .execute(&db.pool)
        .await
        .unwrap();
    assert!(matches!(
        service
            .link(
                owner_id,
                clinic_id,
                ProfessionalId::new(second_professional),
                first_id
            )
            .await,
        Err(ProfessionalAccountError::Validation(_))
    ));
    cleanup(db).await;
}

#[tokio::test]
async fn membership_role_loss_unlinks_atomically_and_preserves_other_resources() {
    let db = db().await;
    let (clinic, _, owner, first_user, first_professional, _) = fixture(&db.pool).await;
    let service = service(&db.pool);
    let owner_id = UserId::new(owner);
    let target_id = UserId::new(first_user);
    let clinic_id = ClinicId::new(clinic);
    let professional_id = ProfessionalId::new(first_professional);
    service
        .link(owner_id, clinic_id, professional_id, target_id)
        .await
        .unwrap();
    let adapter = PostgresGuardedMembershipMutationAdapter::new(db.pool.clone());
    let preserved = ClinicMembership::new(
        clinic_id,
        target_id,
        vec![ClinicRole::Professional, ClinicRole::Secretary],
        MembershipStatus::Active,
    )
    .unwrap();
    adapter.change(owner_id, &preserved).await.unwrap();
    assert_eq!(
        service
            .read(owner_id, clinic_id, professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        Some(target_id)
    );
    let removed_secretary = ClinicMembership::new(
        clinic_id,
        target_id,
        vec![ClinicRole::Professional],
        MembershipStatus::Active,
    )
    .unwrap();
    adapter.change(owner_id, &removed_secretary).await.unwrap();
    assert_eq!(
        service
            .read(owner_id, clinic_id, professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        Some(target_id)
    );
    let removed_professional = ClinicMembership::new(
        clinic_id,
        target_id,
        vec![ClinicRole::Secretary],
        MembershipStatus::Active,
    )
    .unwrap();
    adapter
        .change(owner_id, &removed_professional)
        .await
        .unwrap();
    assert_eq!(
        service
            .read(owner_id, clinic_id, professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        None
    );
    let reactivated = ClinicMembership::new(
        clinic_id,
        target_id,
        vec![ClinicRole::Professional],
        MembershipStatus::Active,
    )
    .unwrap();
    adapter.change(owner_id, &reactivated).await.unwrap();
    assert_eq!(
        service
            .read(owner_id, clinic_id, professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        None
    );
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_account_membership_unlink'").fetch_one(&db.pool).await.unwrap(), 1);
    cleanup(db).await;
}

#[tokio::test]
async fn linkage_and_membership_audit_failures_roll_back_business_state() {
    let db = db().await;
    let (clinic, _, owner, first_user, first_professional, _) = fixture(&db.pool).await;
    let service = service(&db.pool);
    let owner_id = UserId::new(owner);
    let target_id = UserId::new(first_user);
    let clinic_id = ClinicId::new(clinic);
    let professional_id = ProfessionalId::new(first_professional);
    sqlx::query("CREATE FUNCTION fail_account_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.operation::text LIKE 'professional_account%' OR NEW.operation::text='clinic_membership_change' THEN RAISE EXCEPTION 'account audit failure'; END IF; RETURN NEW; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_account_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_account_audit()").execute(&db.pool).await.unwrap();
    assert!(
        service
            .link(owner_id, clinic_id, professional_id, target_id)
            .await
            .is_err()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM professional_account_links")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        0
    );
    sqlx::query("DROP TRIGGER fail_account_audit_trigger ON clinic_operational_audit")
        .execute(&db.pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION fail_account_audit()")
        .execute(&db.pool)
        .await
        .unwrap();
    service
        .link(owner_id, clinic_id, professional_id, target_id)
        .await
        .unwrap();
    sqlx::query("CREATE FUNCTION fail_account_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.operation::text LIKE 'professional_account%' OR NEW.operation::text='clinic_membership_change' THEN RAISE EXCEPTION 'account audit failure'; END IF; RETURN NEW; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_account_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_account_audit()").execute(&db.pool).await.unwrap();
    let adapter = PostgresGuardedMembershipMutationAdapter::new(db.pool.clone());
    let proposed = ClinicMembership::new(
        clinic_id,
        target_id,
        vec![ClinicRole::Secretary],
        MembershipStatus::Active,
    )
    .unwrap();
    assert!(adapter.change(owner_id, &proposed).await.is_err());
    assert_eq!(
        service
            .read(owner_id, clinic_id, professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        Some(target_id)
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT status::text FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2"
        )
        .bind(clinic)
        .bind(first_user)
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        "active"
    );
    cleanup(db).await;
}

#[tokio::test]
async fn raw_membership_repository_cannot_leave_a_linked_account_invalid() {
    let db = db().await;
    let (clinic, _, owner, first_user, first_professional, _) = fixture(&db.pool).await;
    let account = service(&db.pool);
    account
        .link(
            UserId::new(owner),
            ClinicId::new(clinic),
            ProfessionalId::new(first_professional),
            UserId::new(first_user),
        )
        .await
        .unwrap();
    let proposed = ClinicMembership::new(
        ClinicId::new(clinic),
        UserId::new(first_user),
        vec![],
        MembershipStatus::Inactive,
    )
    .unwrap();
    let error = PostgresClinicMembershipRepository::new(db.pool.clone())
        .save(&proposed)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        bookflow_backend::clinic_persistence::ClinicPersistenceError::Integrity(_)
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM professional_account_links")
            .fetch_one(&db.pool)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT status::text FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2",
        )
        .bind(clinic)
        .bind(first_user)
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        "active"
    );
    cleanup(db).await;
}

#[tokio::test]
async fn explicit_unlink_audit_failure_rolls_back_linkage_and_audit_state() {
    let db = db().await;
    let (clinic, _, owner, first_user, first_professional, _) = fixture(&db.pool).await;
    let service = service(&db.pool);
    let owner_id = UserId::new(owner);
    let clinic_id = ClinicId::new(clinic);
    let professional_id = ProfessionalId::new(first_professional);
    let user_id = UserId::new(first_user);
    service
        .link(owner_id, clinic_id, professional_id, user_id)
        .await
        .unwrap();
    let before_audit: Vec<(Uuid, String, Option<Value>, Value)> = sqlx::query_as("SELECT id,operation::text,previous_state,resulting_state FROM clinic_operational_audit ORDER BY id").fetch_all(&db.pool).await.unwrap();
    sqlx::query("CREATE FUNCTION fail_unlink_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.operation::text='professional_account_unlink' THEN RAISE EXCEPTION 'unlink audit failure'; END IF; RETURN NEW; END $$").execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_unlink_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_unlink_audit()").execute(&db.pool).await.unwrap();
    assert!(
        service
            .unlink(owner_id, clinic_id, professional_id)
            .await
            .is_err()
    );
    assert_eq!(
        service
            .read(owner_id, clinic_id, professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        Some(user_id)
    );
    assert_eq!(sqlx::query_as::<_, (Uuid, String, Option<Value>, Value)>("SELECT id,operation::text,previous_state,resulting_state FROM clinic_operational_audit ORDER BY id").fetch_all(&db.pool).await.unwrap(), before_audit);
    cleanup(db).await;
}

#[tokio::test]
async fn ordinary_membership_audit_failure_rolls_back_membership_and_linkage_state() {
    let db = db().await;
    let (clinic, _, owner, first_user, first_professional, _) = fixture(&db.pool).await;
    let owner_id = UserId::new(owner);
    let target_id = UserId::new(first_user);
    let clinic_id = ClinicId::new(clinic);
    let account = service(&db.pool);
    let professional_id = ProfessionalId::new(first_professional);
    account
        .link(owner_id, clinic_id, professional_id, target_id)
        .await
        .unwrap();
    let proposed = ClinicMembership::new(
        clinic_id,
        target_id,
        vec![ClinicRole::Secretary],
        MembershipStatus::Active,
    )
    .unwrap();
    let before_membership: (String, Vec<String>) = sqlx::query_as("SELECT m.status::text, COALESCE(array_agg(r.role::text ORDER BY r.role::text),'{}') FROM clinic_memberships m LEFT JOIN clinic_membership_roles r USING(clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2 GROUP BY m.status").bind(clinic).bind(first_user).fetch_one(&db.pool).await.unwrap();
    let before_linkage: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as("SELECT clinic_id,professional_id,user_id FROM professional_account_links ORDER BY clinic_id,professional_id,user_id").fetch_all(&db.pool).await.unwrap();
    let before_audit: Vec<AuditSnapshot> = sqlx::query_as("SELECT id,actor_user_id,operation::text,target_type::text,target_id,previous_state,resulting_state,occurred_at::text FROM clinic_operational_audit ORDER BY id").fetch_all(&db.pool).await.unwrap();
    let trigger = format!(
        "CREATE FUNCTION fail_membership_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.operation::text='clinic_membership_change' THEN IF EXISTS (SELECT 1 FROM professional_account_links WHERE clinic_id='{clinic}' AND user_id='{first_user}') THEN RAISE EXCEPTION 'membership-driven unlink was not reached before membership audit'; END IF; IF NOT EXISTS (SELECT 1 FROM clinic_operational_audit WHERE operation::text='professional_account_membership_unlink') THEN RAISE EXCEPTION 'membership-driven unlink audit was not inserted before membership audit'; END IF; RAISE EXCEPTION 'membership audit failure'; END IF; RETURN NEW; END $$"
    );
    sqlx::query(&trigger).execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_membership_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_membership_audit()").execute(&db.pool).await.unwrap();
    assert!(
        PostgresGuardedMembershipMutationAdapter::new(db.pool.clone())
            .change(owner_id, &proposed)
            .await
            .is_err()
    );
    let after_membership: (String, Vec<String>) = sqlx::query_as("SELECT m.status::text, COALESCE(array_agg(r.role::text ORDER BY r.role::text),'{}') FROM clinic_memberships m LEFT JOIN clinic_membership_roles r USING(clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2 GROUP BY m.status").bind(clinic).bind(first_user).fetch_one(&db.pool).await.unwrap();
    let after_linkage: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as("SELECT clinic_id,professional_id,user_id FROM professional_account_links ORDER BY clinic_id,professional_id,user_id").fetch_all(&db.pool).await.unwrap();
    let after_audit: Vec<AuditSnapshot> = sqlx::query_as("SELECT id,actor_user_id,operation::text,target_type::text,target_id,previous_state,resulting_state,occurred_at::text FROM clinic_operational_audit ORDER BY id").fetch_all(&db.pool).await.unwrap();
    assert_eq!(after_membership, before_membership);
    assert_eq!(after_linkage, before_linkage);
    assert_eq!(after_audit, before_audit);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='clinic_membership_change'").fetch_one(&db.pool).await.unwrap(), 0);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinic_operational_audit WHERE operation::text='professional_account_membership_unlink'").fetch_one(&db.pool).await.unwrap(), 0);
    cleanup(db).await;
}

#[tokio::test]
async fn membership_driven_unlink_audit_failure_rolls_back_both_mutations() {
    let db = db().await;
    let (clinic, _, owner, first_user, first_professional, _) = fixture(&db.pool).await;
    let owner_id = UserId::new(owner);
    let target_id = UserId::new(first_user);
    let clinic_id = ClinicId::new(clinic);
    let professional_id = ProfessionalId::new(first_professional);
    let account = service(&db.pool);
    account
        .link(owner_id, clinic_id, professional_id, target_id)
        .await
        .unwrap();
    let before_membership: (String, Vec<String>) = sqlx::query_as(
        "SELECT m.status::text, COALESCE(array_agg(r.role::text ORDER BY r.role::text),'{}')
         FROM clinic_memberships m LEFT JOIN clinic_membership_roles r USING(clinic_id,user_id)
         WHERE m.clinic_id=$1 AND m.user_id=$2 GROUP BY m.status",
    )
    .bind(clinic)
    .bind(first_user)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let before_linkage: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT clinic_id,professional_id,user_id FROM professional_account_links ORDER BY clinic_id,professional_id,user_id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let before_audit: Vec<(Uuid, String, Option<Value>, Value)> = sqlx::query_as(
        "SELECT id,operation::text,previous_state,resulting_state FROM clinic_operational_audit ORDER BY id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let trigger = format!(
        "CREATE FUNCTION fail_membership_unlink_audit() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.operation::text='professional_account_membership_unlink' THEN IF EXISTS (SELECT 1 FROM professional_account_links WHERE clinic_id='{clinic}' AND user_id='{first_user}') THEN RAISE EXCEPTION 'membership-driven unlink was not reached before audit insertion'; END IF; RAISE EXCEPTION 'membership unlink audit failure'; END IF; RETURN NEW; END $$"
    );
    sqlx::query(&trigger).execute(&db.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_membership_unlink_audit_trigger BEFORE INSERT ON clinic_operational_audit FOR EACH ROW EXECUTE FUNCTION fail_membership_unlink_audit()").execute(&db.pool).await.unwrap();
    let proposed =
        ClinicMembership::new(clinic_id, target_id, vec![], MembershipStatus::Inactive).unwrap();
    assert!(
        PostgresGuardedMembershipMutationAdapter::new(db.pool.clone())
            .change(owner_id, &proposed)
            .await
            .is_err()
    );
    assert_eq!(
        account
            .read(owner_id, clinic_id, professional_id)
            .await
            .unwrap()
            .linked_user_id(),
        Some(target_id)
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT status::text FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2"
        )
        .bind(clinic)
        .bind(first_user)
        .fetch_one(&db.pool)
        .await
        .unwrap(),
        "active"
    );
    let after_membership: (String, Vec<String>) = sqlx::query_as(
        "SELECT m.status::text, COALESCE(array_agg(r.role::text ORDER BY r.role::text),'{}')
         FROM clinic_memberships m LEFT JOIN clinic_membership_roles r USING(clinic_id,user_id)
         WHERE m.clinic_id=$1 AND m.user_id=$2 GROUP BY m.status",
    )
    .bind(clinic)
    .bind(first_user)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    let after_linkage: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT clinic_id,professional_id,user_id FROM professional_account_links ORDER BY clinic_id,professional_id,user_id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    let after_audit: Vec<(Uuid, String, Option<Value>, Value)> = sqlx::query_as(
        "SELECT id,operation::text,previous_state,resulting_state FROM clinic_operational_audit ORDER BY id",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap();
    assert_eq!(after_membership, before_membership);
    assert_eq!(after_linkage, before_linkage);
    assert_eq!(after_audit, before_audit);
    cleanup(db).await;
}
