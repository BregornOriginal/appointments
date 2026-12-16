use bookflow_backend::{
    clinic::{ClinicId, ClinicMembership, ClinicRole, MembershipStatus, ProfessionalId},
    clinic_application::{ClinicApplicationError, GuardedMembershipMutationPort},
    clinic_persistence::PostgresGuardedMembershipMutationAdapter,
    identity::UserId,
    professional_account_persistence::GuardedProfessionalAccountService,
    schedule::{DayOfWeek, WeeklyScheduleInterval},
    schedule_persistence::GuardedScheduleService,
};
use chrono::NaiveTime;
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};
use uuid::Uuid;

static MIGRATOR: Migrator = sqlx::migrate!();

struct Db {
    pool: PgPool,
    admin: PgPool,
    name: String,
}

async fn db() -> Db {
    let options: sqlx::postgres::PgConnectOptions =
        std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    let name = format!("bookflow_own_schedule_{}", Uuid::new_v4().simple());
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

fn interval() -> WeeklyScheduleInterval {
    WeeklyScheduleInterval::new(
        DayOfWeek::Monday,
        NaiveTime::from_hms_micro_opt(9, 0, 0, 0).unwrap(),
        NaiveTime::from_hms_micro_opt(10, 0, 0, 0).unwrap(),
    )
    .unwrap()
}

async fn membership(pool: &PgPool, clinic: Uuid, user: Uuid, status: &str, roles: &[&str]) {
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,$3::clinic_membership_status)")
        .bind(clinic).bind(user).bind(status).execute(pool).await.unwrap();
    for role in roles {
        sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,$3::clinic_membership_role)")
            .bind(clinic).bind(user).bind(role).execute(pool).await.unwrap();
    }
}

async fn change_membership(pool: &PgPool, actor: UserId, membership: ClinicMembership) {
    PostgresGuardedMembershipMutationAdapter::new(pool.clone())
        .change(actor, &membership)
        .await
        .unwrap();
}

#[tokio::test]
async fn own_schedule_uses_current_trusted_linkage_and_role_boundaries() {
    let db = db().await;
    let clinic = Uuid::new_v4();
    let other_clinic = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let professional_user = Uuid::new_v4();
    let secretary = Uuid::new_v4();
    let outsider = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let same_clinic_professional = Uuid::new_v4();
    let other_professional = Uuid::new_v4();
    for user in [owner, professional_user, secretary, outsider] {
        sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,$2)")
            .bind(user)
            .bind(user.to_string())
            .execute(&db.pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Own Schedule','UTC','draft'),($3,$4,'Other Own Schedule','UTC','draft')")
        .bind(clinic).bind(format!("own-{}", clinic.simple())).bind(other_clinic).bind(format!("other-own-{}", other_clinic.simple())).execute(&db.pool).await.unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Linked',true),($3,$2,'Same Clinic Other',true),($4,$5,'Other',true)")
        .bind(professional).bind(clinic).bind(same_clinic_professional).bind(other_professional).bind(other_clinic).execute(&db.pool).await.unwrap();
    membership(&db.pool, clinic, owner, "active", &["owner"]).await;
    membership(
        &db.pool,
        clinic,
        professional_user,
        "active",
        &["professional"],
    )
    .await;
    membership(&db.pool, clinic, secretary, "active", &["secretary"]).await;
    let schedule = GuardedScheduleService::new(db.pool.clone());
    let account = GuardedProfessionalAccountService::new(db.pool.clone());
    let clinic_id = ClinicId::new(clinic);
    let professional_id = ProfessionalId::new(professional);
    let owner_id = UserId::new(owner);
    let professional_user_id = UserId::new(professional_user);
    let secretary_id = UserId::new(secretary);
    schedule
        .replace(owner_id, clinic_id, professional_id, vec![interval()])
        .await
        .unwrap();
    account
        .link(owner_id, clinic_id, professional_id, professional_user_id)
        .await
        .unwrap();
    assert_eq!(
        schedule
            .read(professional_user_id, clinic_id, professional_id)
            .await
            .unwrap()
            .intervals()
            .len(),
        1
    );
    assert!(matches!(
        schedule
            .read(
                professional_user_id,
                clinic_id,
                ProfessionalId::new(same_clinic_professional)
            )
            .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    assert!(matches!(
        schedule
            .read(
                professional_user_id,
                clinic_id,
                ProfessionalId::new(other_professional)
            )
            .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    assert!(matches!(
        schedule
            .replace(professional_user_id, clinic_id, professional_id, vec![])
            .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    assert_eq!(
        schedule
            .read(secretary_id, clinic_id, professional_id)
            .await
            .unwrap()
            .intervals()
            .len(),
        1
    );
    assert!(matches!(
        schedule
            .read(UserId::new(outsider), clinic_id, professional_id)
            .await,
        Err(ClinicApplicationError::NotFound)
    ));

    account
        .unlink(owner_id, clinic_id, professional_id)
        .await
        .unwrap();
    assert!(matches!(
        schedule
            .read(professional_user_id, clinic_id, professional_id)
            .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    account
        .link(owner_id, clinic_id, professional_id, professional_user_id)
        .await
        .unwrap();
    change_membership(
        &db.pool,
        owner_id,
        ClinicMembership::new(
            clinic_id,
            professional_user_id,
            vec![],
            MembershipStatus::Inactive,
        )
        .unwrap(),
    )
    .await;
    assert!(matches!(
        schedule
            .read(professional_user_id, clinic_id, professional_id)
            .await,
        Err(ClinicApplicationError::NotFound)
    ));
    change_membership(
        &db.pool,
        owner_id,
        ClinicMembership::new(
            clinic_id,
            professional_user_id,
            vec![ClinicRole::Professional],
            MembershipStatus::Active,
        )
        .unwrap(),
    )
    .await;
    assert!(matches!(
        schedule
            .read(professional_user_id, clinic_id, professional_id)
            .await,
        Err(ClinicApplicationError::Forbidden)
    ));
    account
        .link(owner_id, clinic_id, professional_id, professional_user_id)
        .await
        .unwrap();
    sqlx::query("UPDATE professionals SET active=false WHERE id=$1")
        .bind(professional)
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        schedule
            .read(professional_user_id, clinic_id, professional_id)
            .await
            .unwrap()
            .intervals()
            .len(),
        1
    );
    cleanup(db).await;
}
