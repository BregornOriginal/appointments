use bookflow_backend::{
    administrative_bootstrap::run,
    config::{AdministrativeBootstrapConfig, TrustedIdentityConfig},
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::net::SocketAddr;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use uuid::Uuid;

async fn database() -> (PgPool, PgPool, String) {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let (prefix, _) = url.rsplit_once('/').unwrap();
    let name = format!("bookflow_bootstrap_{}", Uuid::new_v4().simple());
    let admin = PgPoolOptions::new()
        .max_connections(2)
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

fn config(url: String) -> AdministrativeBootstrapConfig {
    AdministrativeBootstrapConfig {
        enabled: true,
        admin_base_url: url,
        admin_username: Some("admin".into()),
        admin_password: Some("admin".into()),
        username: "global-admin".into(),
        email: "global-admin@bookflow.local.invalid".into(),
        subject: "subject-1".into(),
        marker: "marker-1".into(),
        operational: vec![
            TrustedIdentityConfig {
                username: "clinic-owner".into(),
                email: "clinic-owner@bookflow.local.invalid".into(),
                subject: "subject-2".into(),
                marker: "marker-2".into(),
            },
            TrustedIdentityConfig {
                username: "secretary".into(),
                email: "secretary@bookflow.local.invalid".into(),
                subject: "subject-3".into(),
                marker: "marker-3".into(),
            },
            TrustedIdentityConfig {
                username: "professional".into(),
                email: "professional@bookflow.local.invalid".into(),
                subject: "subject-4".into(),
                marker: "marker-4".into(),
            },
        ],
    }
}

async fn mock_keycloak(valid: bool, invalid_operational: bool) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        for _ in 0..20 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 4096];
            let size = stream.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..size]);
            let body = if request.contains("/token") {
                r#"{"access_token":"test"}"#.to_owned()
            } else {
                let (id, username, email, marker) = if request.contains("subject-1") {
                    (
                        "subject-1",
                        "global-admin",
                        "global-admin@bookflow.local.invalid",
                        "marker-1",
                    )
                } else if request.contains("subject-2") {
                    (
                        "subject-2",
                        "clinic-owner",
                        "clinic-owner@bookflow.local.invalid",
                        "marker-2",
                    )
                } else if request.contains("subject-3") {
                    (
                        "subject-3",
                        "secretary",
                        "secretary@bookflow.local.invalid",
                        "marker-3",
                    )
                } else {
                    (
                        "subject-4",
                        "professional",
                        "professional@bookflow.local.invalid",
                        "marker-4",
                    )
                };
                if !valid || (invalid_operational && id != "subject-1") {
                    r#"{"id":"wrong","username":"wrong","email":"wrong","enabled":false,"attributes":{}}"#.to_owned()
                } else {
                    format!(
                        r#"{{"id":"{id}","username":"{username}","email":"{email}","enabled":true,"attributes":{{"bookflow_bootstrap_marker":["{marker}"]}}}}"#
                    )
                }
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        }
    });
    address
}

#[tokio::test]
async fn initial_bootstrap_is_idempotent_and_audited() {
    let (pool, admin, name) = database().await;
    let address = mock_keycloak(true, false).await;
    let cfg = config(format!("http://{address}"));
    run(&pool, "http://issuer.test", &cfg).await.unwrap();
    assert!(run(&pool, "http://issuer.test", &cfg).await.is_ok());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_administrators")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users")
            .fetch_one(&pool)
            .await
            .unwrap(),
        4
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM user_auth_identities")
            .fetch_one(&pool)
            .await
            .unwrap(),
        4
    );
    for table in [
        "clinics",
        "clinic_memberships",
        "professional_account_links",
        "appointments",
    ] {
        let count: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 0, "unexpected rows in {table}");
    }
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT operational_identities_completed FROM administrative_bootstrap_state"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_authority_audit")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn invalid_trusted_identity_does_not_mutate_database() {
    let (pool, admin, name) = database().await;
    let address = mock_keycloak(false, false).await;
    let cfg = config(format!("http://{address}"));
    assert!(run(&pool, "http://issuer.test", &cfg).await.is_err());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM global_administrators")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn invalid_operational_identity_does_not_complete_bootstrap() {
    let (pool, admin, name) = database().await;
    let address = mock_keycloak(true, true).await;
    let cfg = config(format!("http://{address}"));
    assert!(run(&pool, "http://issuer.test", &cfg).await.is_err());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status::text FROM administrative_bootstrap_state")
            .fetch_one(&pool)
            .await
            .unwrap(),
        "pending"
    );
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn incomplete_operational_configuration_is_rejected() {
    let (pool, admin, name) = database().await;
    let address = mock_keycloak(true, false).await;
    let mut cfg = config(format!("http://{address}"));
    cfg.operational.pop();
    assert!(run(&pool, "http://issuer.test", &cfg).await.is_err());
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn completed_bootstrap_does_not_need_keycloak_credentials() {
    let (pool, admin, name) = database().await;
    let address = mock_keycloak(true, false).await;
    let mut cfg = config(format!("http://{address}"));
    run(&pool, "http://issuer.test", &cfg).await.unwrap();
    cfg.admin_username = None;
    cfg.admin_password = None;
    assert!(run(&pool, "http://unused.invalid", &cfg).await.is_ok());
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn concurrent_initialization_preserves_uniqueness() {
    let (pool, admin, name) = database().await;
    let address = mock_keycloak(true, false).await;
    let cfg = config(format!("http://{address}"));
    let first = run(&pool, "http://issuer.test", &cfg);
    let second = run(&pool, "http://issuer.test", &cfg);
    let (a, b) = tokio::join!(first, second);
    assert!(a.is_ok() || b.is_ok());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users")
            .fetch_one(&pool)
            .await
            .unwrap(),
        4
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM user_auth_identities")
            .fetch_one(&pool)
            .await
            .unwrap(),
        4
    );
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn provisioning_failure_rolls_back_all_rows() {
    let (pool, admin, name) = database().await;
    sqlx::query("DROP TABLE user_auth_identities")
        .execute(&pool)
        .await
        .unwrap();
    let address = mock_keycloak(true, false).await;
    let cfg = config(format!("http://{address}"));
    assert!(run(&pool, "http://issuer.test", &cfg).await.is_err());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    cleanup(pool, admin, name).await;
}

#[tokio::test]
async fn migration_0017_has_only_pending_and_completed_states() {
    let (pool, admin, name) = database().await;
    let states: Vec<String> = sqlx::query_scalar(
        "SELECT unnest(enum_range(NULL::administrative_bootstrap_status))::text",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(states, vec!["pending", "completed"]);
    cleanup(pool, admin, name).await;
}
