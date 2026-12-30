#![cfg(target_os = "linux")]

use std::{
    collections::HashMap,
    fs::OpenOptions,
    io::Write,
    os::unix::fs::{FileTypeExt, MetadataExt},
    sync::Arc,
    time::Duration,
};

use bookflow_backend::{
    auth::{AuthConfig, JwksProvider},
    config::Config,
    georef_cli_auth::{self, CALLBACK, CLIENT_ID},
    identity::PostgresIdentityRepository,
};
use serde_json::Value;
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

const ISSUER: &str = "http://localhost:8180/realms/bookflow-local";
const DISCOVERY: &str =
    "http://keycloak:8080/realms/bookflow-local/.well-known/openid-configuration";
const INTERNAL_ORIGIN: &str = "http://keycloak:8080/";
const SUBJECT: &str = "10000000-0000-4000-8000-000000000002";
const LOCAL_USER: &str = "10000000-0000-4000-8000-000000000099";

fn diagnostic(phase: &str, outcome: &str) {
    assert!(
        matches!(
            phase,
            "test_execution"
                | "configuration"
                | "database_connection"
                | "database_identity"
                | "migrations"
                | "identity_fixture"
                | "protected_baseline"
                | "internal_discovery"
                | "production_authentication"
                | "fifo_handoff"
                | "identity_mapping"
                | "protected_state_comparison"
        ),
        "diagnostic_phase_invalid"
    );
    assert!(
        matches!(outcome, "started" | "succeeded"),
        "diagnostic_outcome_invalid"
    );
    eprintln!(
        "oauth_diag component=rust_test scenario=positive phase={phase} outcome={outcome} category=none"
    );
}

#[derive(PartialEq, Eq)]
struct ProtectedState {
    users: String,
    identities: String,
    administrators: String,
    attempts: i64,
    audit_events: i64,
    snapshots: i64,
}

async fn protected_state(pool: &PgPool) -> ProtectedState {
    let users = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(u) ORDER BY u.id), '[]'::jsonb)::text FROM users u",
    )
    .fetch_one(pool)
    .await
    .unwrap_or_else(|_| panic!("users_state_unavailable"));
    let identities = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(i) ORDER BY i.issuer, i.subject), '[]'::jsonb)::text FROM user_auth_identities i",
    )
    .fetch_one(pool)
    .await
    .unwrap_or_else(|_| panic!("identities_state_unavailable"));
    let administrators = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(to_jsonb(a) ORDER BY a.user_id), '[]'::jsonb)::text FROM global_administrators a",
    )
    .fetch_one(pool)
    .await
    .unwrap_or_else(|_| panic!("administrators_state_unavailable"));
    let attempts = sqlx::query_scalar("SELECT count(*) FROM georef_provisioning_attempts")
        .fetch_one(pool)
        .await
        .unwrap_or_else(|_| panic!("attempt_state_unavailable"));
    let audit_events = sqlx::query_scalar("SELECT count(*) FROM georef_provisioning_audit")
        .fetch_one(pool)
        .await
        .unwrap_or_else(|_| panic!("audit_state_unavailable"));
    let snapshots = sqlx::query_scalar("SELECT count(*) FROM georef_snapshots")
        .fetch_one(pool)
        .await
        .unwrap_or_else(|_| panic!("snapshot_state_unavailable"));
    ProtectedState {
        users,
        identities,
        administrators,
        attempts,
        audit_events,
        snapshots,
    }
}

fn checked_handoff() -> std::fs::File {
    let path = "/handoff/url.pipe";
    let uid: u32 = std::env::var("OAUTH_RUNNER_UID")
        .unwrap_or_else(|_| panic!("runner_uid_missing"))
        .parse()
        .unwrap_or_else(|_| panic!("runner_uid_invalid"));
    let directory = std::fs::symlink_metadata("/handoff")
        .unwrap_or_else(|_| panic!("handoff_directory_missing"));
    assert!(directory.file_type().is_dir(), "handoff_directory_invalid");
    assert_eq!(directory.uid(), uid, "handoff_directory_owner_invalid");
    assert_eq!(
        directory.mode() & 0o777,
        0o700,
        "handoff_directory_mode_invalid"
    );
    let metadata =
        std::fs::symlink_metadata(path).unwrap_or_else(|_| panic!("handoff_fifo_missing"));
    assert!(metadata.file_type().is_fifo(), "handoff_fifo_type_invalid");
    assert_eq!(metadata.uid(), uid, "handoff_fifo_owner_invalid");
    assert_eq!(metadata.mode() & 0o777, 0o600, "handoff_fifo_mode_invalid");
    // The supervisor owns the deadline and force-removes this container if open blocks.
    let file = OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap_or_else(|_| panic!("handoff_fifo_open_failed"));
    let opened = file
        .metadata()
        .unwrap_or_else(|_| panic!("handoff_descriptor_invalid"));
    assert!(
        opened.file_type().is_fifo(),
        "handoff_descriptor_type_invalid"
    );
    assert_eq!(
        (opened.dev(), opened.ino()),
        (metadata.dev(), metadata.ino()),
        "handoff_descriptor_replaced"
    );
    assert_eq!(opened.uid(), uid, "handoff_descriptor_owner_invalid");
    assert_eq!(
        opened.mode() & 0o777,
        0o600,
        "handoff_descriptor_mode_invalid"
    );
    file
}

#[tokio::test]
#[ignore = "requires disposable Keycloak and PostgreSQL in the focused Quality job"]
async fn georef_cli_authenticates_with_real_keycloak() {
    diagnostic("test_execution", "started");
    assert_eq!(CLIENT_ID, "bookflow-georef-cli", "client_id_changed");
    assert_eq!(
        CALLBACK, "http://127.0.0.1:18082/callback",
        "callback_changed"
    );
    let config = Config::from_env().unwrap_or_else(|_| panic!("oauth_configuration_unavailable"));
    assert_eq!(config.auth_issuer, ISSUER, "issuer_config_invalid");
    assert_eq!(
        config.auth_audience, "bookflow-api",
        "audience_config_invalid"
    );
    assert_eq!(
        config.auth_discovery_url, DISCOVERY,
        "discovery_config_invalid"
    );
    assert!(config.auth_allow_http, "http_config_invalid");
    assert_eq!(
        config.auth_allowed_jwks_origin.as_deref(),
        Some(INTERNAL_ORIGIN),
        "jwks_origin_config_invalid"
    );
    assert!(
        !config.administrative_bootstrap.enabled,
        "bootstrap_must_be_disabled"
    );
    let database = std::env::var("OAUTH_EXPECTED_DATABASE")
        .unwrap_or_else(|_| panic!("database_name_missing"));
    let role =
        std::env::var("OAUTH_EXPECTED_ROLE").unwrap_or_else(|_| panic!("database_role_missing"));
    assert!(
        database.starts_with("bookflow_oauth_"),
        "database_name_invalid"
    );
    assert!(role.starts_with("bookflow_oauth_"), "database_role_invalid");
    let parsed = reqwest::Url::parse(&config.database_url)
        .unwrap_or_else(|_| panic!("database_url_invalid"));
    assert_eq!(parsed.scheme(), "postgres", "database_scheme_invalid");
    assert_eq!(parsed.host_str(), Some("database"), "database_host_invalid");
    assert_eq!(parsed.port(), Some(5432), "database_port_invalid");
    assert_eq!(parsed.username(), role, "database_user_invalid");
    assert_eq!(
        parsed.path(),
        format!("/{database}"),
        "database_path_invalid"
    );
    assert!(
        parsed.query().is_none() && parsed.fragment().is_none(),
        "database_url_invalid"
    );
    diagnostic("configuration", "succeeded");

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&config.database_url)
        .await
        .unwrap_or_else(|_| panic!("disposable_database_unavailable"));
    diagnostic("database_connection", "succeeded");
    let (actual_database, actual_role, version, owner, superuser, create_role, create_db): (
        String,
        String,
        String,
        String,
        bool,
        bool,
        bool,
    ) = sqlx::query_as(
        "SELECT current_database(), current_user, current_setting('server_version_num'), \
         pg_get_userbyid(d.datdba), r.rolsuper, r.rolcreaterole, r.rolcreatedb \
         FROM pg_database d JOIN pg_roles r ON r.rolname=current_user \
         WHERE d.datname=current_database()",
    )
    .fetch_one(&pool)
    .await
    .unwrap_or_else(|_| panic!("database_identity_unavailable"));
    assert_eq!(actual_database, database, "database_identity_invalid");
    assert_eq!(actual_role, role, "database_role_invalid");
    assert_eq!(owner, role, "database_owner_invalid");
    assert_eq!(version, "170012", "database_version_invalid");
    assert!(
        !(superuser || create_role || create_db),
        "database_privileges_invalid"
    );
    diagnostic("database_identity", "succeeded");
    let initial_tables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.tables WHERE table_schema='public'",
    )
    .fetch_one(&pool)
    .await
    .unwrap_or_else(|_| panic!("initial_schema_unavailable"));
    assert_eq!(initial_tables, 0, "database_not_empty");
    sqlx::migrate!()
        .run(&pool)
        .await
        .unwrap_or_else(|_| panic!("migration_failed"));
    let (migration_count, migration_max, all_successful): (i64, i64, bool) =
        sqlx::query_as("SELECT count(*), max(version), bool_and(success) FROM _sqlx_migrations")
            .fetch_one(&pool)
            .await
            .unwrap_or_else(|_| panic!("migration_history_unavailable"));
    assert_eq!(migration_count, 20, "migration_count_invalid");
    assert_eq!(migration_max, 20, "migration_version_invalid");
    assert!(all_successful, "migration_history_invalid");
    diagnostic("migrations", "succeeded");

    let local_user =
        Uuid::parse_str(LOCAL_USER).unwrap_or_else(|_| panic!("local_user_constant_invalid"));
    sqlx::query("INSERT INTO users(id,external_subject) VALUES ($1,NULL)")
        .bind(local_user)
        .execute(&pool)
        .await
        .unwrap_or_else(|_| panic!("local_fixture_failed"));
    sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES ($1,$2,$3)")
        .bind(ISSUER)
        .bind(SUBJECT)
        .bind(local_user)
        .execute(&pool)
        .await
        .unwrap_or_else(|_| panic!("identity_fixture_failed"));
    sqlx::query("INSERT INTO global_administrators(user_id,status) VALUES ($1,'active')")
        .bind(local_user)
        .execute(&pool)
        .await
        .unwrap_or_else(|_| panic!("authority_fixture_failed"));
    diagnostic("identity_fixture", "succeeded");
    let baseline = protected_state(&pool).await;
    assert_eq!(baseline.attempts, 0, "attempt_baseline_not_empty");
    assert_eq!(baseline.audit_events, 0, "audit_baseline_not_empty");
    assert_eq!(baseline.snapshots, 0, "snapshot_baseline_not_empty");
    diagnostic("protected_baseline", "succeeded");

    let preflight = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap_or_else(|_| panic!("internal_preflight_client_invalid"));
    let metadata: Value = preflight
        .get(DISCOVERY)
        .send()
        .await
        .unwrap_or_else(|_| panic!("internal_discovery_unavailable"))
        .error_for_status()
        .unwrap_or_else(|_| panic!("internal_discovery_rejected"))
        .json()
        .await
        .unwrap_or_else(|_| panic!("internal_discovery_invalid"));
    assert_eq!(metadata["issuer"], ISSUER, "discovery_issuer_invalid");
    assert_eq!(
        metadata["token_endpoint"],
        "http://keycloak:8080/realms/bookflow-local/protocol/openid-connect/token",
        "internal_token_endpoint_invalid"
    );
    assert_eq!(
        metadata["jwks_uri"],
        "http://keycloak:8080/realms/bookflow-local/protocol/openid-connect/certs",
        "internal_jwks_uri_invalid"
    );
    diagnostic("internal_discovery", "succeeded");
    let provider = JwksProvider::new(
        config.auth_discovery_url.clone(),
        config.auth_issuer.clone(),
        config.auth_allow_http,
        config.auth_allowed_jwks_origin.clone(),
    )
    .unwrap_or_else(|_| panic!("jwks_provider_invalid"));
    let auth = AuthConfig {
        keys: Arc::new(HashMap::new()),
        issuer: config.auth_issuer,
        audience: config.auth_audience,
        discovery_url: config.auth_discovery_url,
        provider: Some(Arc::new(provider)),
        auth_allow_http: config.auth_allow_http,
        auth_allowed_jwks_origin: config.auth_allowed_jwks_origin,
    };
    let identities = PostgresIdentityRepository::new(pool.clone());
    diagnostic("production_authentication", "started");
    let result = georef_cli_auth::authenticate(&auth, &identities, |url| {
        assert!(
            url.len() <= 4095 && !url.contains('\r') && !url.contains('\n'),
            "auth_url_invalid"
        );
        diagnostic("fifo_handoff", "started");
        let mut fifo = checked_handoff();
        fifo.write_all(url.as_bytes())
            .unwrap_or_else(|_| panic!("handoff_write_failed"));
        fifo.write_all(b"\n")
            .unwrap_or_else(|_| panic!("handoff_write_failed"));
        diagnostic("fifo_handoff", "succeeded");
    })
    .await
    .unwrap_or_else(|_| panic!("production_auth_failed"));
    diagnostic("production_authentication", "succeeded");
    assert_eq!(
        result.0.external.issuer().as_str(),
        ISSUER,
        "mapped_issuer_invalid"
    );
    assert_eq!(
        result.0.external.subject().as_str(),
        SUBJECT,
        "mapped_subject_invalid"
    );
    assert_eq!(result.1.as_uuid(), local_user, "mapped_user_invalid");
    diagnostic("identity_mapping", "succeeded");

    let after = protected_state(&pool).await;
    assert!(baseline == after, "authentication_state_changed");
    diagnostic("protected_state_comparison", "succeeded");
    pool.close().await;
}
