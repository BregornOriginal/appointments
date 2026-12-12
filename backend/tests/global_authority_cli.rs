use std::process::Command;

use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

async fn database() -> (PgPool, PgPool, String, String) {
    let base = std::env::var("TEST_DATABASE_URL").unwrap();
    let (prefix, _) = base.rsplit_once('/').unwrap();
    let name = format!("bookflow_cli_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .connect(&format!("{prefix}/postgres"))
        .await
        .unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let url = format!("{prefix}/{name}");
    let pool = PgPoolOptions::new().connect(&url).await.unwrap();
    sqlx::migrate!().run(&pool).await.unwrap();
    (pool, admin, name, url)
}

#[tokio::test]
async fn bookflow_admin_dispatches_guarded_lifecycle_commands() {
    let (pool, admin, name, url) = database().await;
    let first = Uuid::from_u128(201);
    let second = Uuid::from_u128(202);
    sqlx::query("INSERT INTO users(id,external_subject) VALUES ($1,NULL),($2,NULL)")
        .bind(first)
        .bind(second)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES ('issuer','first',$1),('issuer','second',$2)").bind(first).bind(second).execute(&pool).await.unwrap();
    let binary = env!("CARGO_BIN_EXE_bookflow-admin");
    let run = |args: &[&str]| {
        Command::new(binary)
            .args(args)
            .env("DATABASE_URL", &url)
            .output()
            .unwrap()
    };
    assert!(
        !run(&["grant", "--user-id", "bad", "--operator-id", "ops"])
            .status
            .success()
    );
    let first_text = first.to_string();
    let second_text = second.to_string();
    assert!(
        run(&["grant", "--user-id", &first_text, "--operator-id", "ops"])
            .status
            .success()
    );
    assert!(
        run(&["grant", "--user-id", &first_text, "--operator-id", "ops"])
            .status
            .success()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_authority_audit")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    let listed = run(&["list"]);
    assert!(listed.status.success());
    assert!(String::from_utf8_lossy(&listed.stdout).contains(&first_text));
    assert!(
        !run(&["revoke", "--user-id", &first_text, "--operator-id", "ops"])
            .status
            .success()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_authority_audit")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    assert!(
        run(&["grant", "--user-id", &second_text, "--operator-id", "ops"])
            .status
            .success()
    );
    assert!(
        run(&["revoke", "--user-id", &first_text, "--operator-id", "ops"])
            .status
            .success()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_authority_audit")
            .fetch_one(&pool)
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM global_administrators WHERE status='active'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
    pool.close().await;
    sqlx::query(&format!("DROP DATABASE {name} WITH (FORCE)"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
