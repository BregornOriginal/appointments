use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use bookflow_backend::{
    auth::AuthConfig,
    clinic_application::ClinicApplicationService,
    clinic_persistence::{
        PostgresClinicMembershipRepository, PostgresClinicRepository,
        PostgresGuardedMembershipMutationAdapter,
    },
    global_authority_application::GlobalAuthorityApplicationService,
    http::router_with_platform,
    identity::UserId,
    identity::persistence::PostgresIdentityRepository,
    persistence::PostgresAppointmentRepository,
    platform_administration::PlatformAdministrationService,
};
use jsonwebtoken::{EncodingKey, Header, encode};
use serde_json::json;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{collections::HashMap, sync::Arc};
use tower::ServiceExt;
use uuid::Uuid;
const PRIVATE_KEY: &[u8] = include_bytes!("fixtures/rs256-test-private.pem");
const PUBLIC_KEY: &[u8] = include_bytes!("fixtures/rs256-test-public.pem");

fn token(subject: &str) -> String {
    let mut h = Header::new(jsonwebtoken::Algorithm::RS256);
    h.kid = Some("bookflow-static".into());
    encode(&h,&json!({"sub":subject,"iss":"bookflow-tests","aud":"bookflow-api","exp":4_000_000_000u64,"typ":"Bearer"}),&EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap()).unwrap()
}
async fn pool() -> PgPool {
    let p = PgPoolOptions::new()
        .max_connections(8)
        .connect(&std::env::var("TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::migrate!().run(&p).await.unwrap();
    p
}
async fn get(app: axum::Router, path: &str, subject: &str) -> (StatusCode, Vec<u8>) {
    let mut r = Request::builder().uri(path).body(Body::empty()).unwrap();
    r.headers_mut().insert(
        "authorization",
        format!("Bearer {}", token(subject)).parse().unwrap(),
    );
    let response = app.oneshot(r).await.unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap()
        .to_vec();
    (status, body)
}

async fn call(
    app: axum::Router,
    method: Method,
    path: &str,
    subject: &str,
    body: Vec<u8>,
) -> (StatusCode, Vec<u8>) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .body(Body::from(body))
        .unwrap();
    request.headers_mut().insert(
        "authorization",
        format!("Bearer {}", token(subject)).parse().unwrap(),
    );
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap()
        .to_vec();
    (status, body)
}

#[tokio::test]
async fn active_administrator_reads_authority_and_paginated_clinics() {
    let pool = pool().await;
    let user = UserId::new(Uuid::new_v4());
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
        .bind(user.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let subject = user.as_uuid().to_string();
    sqlx::query(
        "INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('bookflow-tests',$1,$2)",
    )
    .bind(&subject)
    .bind(user.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    GlobalAuthorityApplicationService::new(pool.clone())
        .grant(user, "http-test")
        .await
        .unwrap();
    let suffix = Uuid::new_v4().simple().to_string();
    let slugs = [
        format!("alpha-http-{suffix}"),
        format!("beta-http-{suffix}"),
        format!("gamma-http-{suffix}"),
    ];
    for (name, slug) in [
        ("Alpha", &slugs[0]),
        ("Beta", &slugs[1]),
        ("Gamma", &slugs[2]),
    ] {
        sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES($1,$2,$3,'UTC','draft')").bind(Uuid::new_v4()).bind(name).bind(slug).execute(&pool).await.unwrap();
    }
    let auth = AuthConfig {
        keys: Arc::new(HashMap::from([(
            "bookflow-static".into(),
            jsonwebtoken::DecodingKey::from_rsa_pem(PUBLIC_KEY).unwrap(),
        )])),
        issuer: "bookflow-tests".into(),
        audience: "bookflow-api".into(),
        discovery_url: "http://127.0.0.1:1".into(),
        provider: None,
        auth_allow_http: false,
        auth_allowed_jwks_origin: None,
    };
    let clinic_service = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    let app = router_with_platform(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        auth,
        clinic_service,
        Arc::new(PlatformAdministrationService::new(pool)),
    );
    let (status, body) = get(app.clone(), "/api/v1/admin/me", &subject).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8_lossy(&body).contains(&user.as_uuid().to_string()));
    let (status, body) = get(app.clone(), "/api/v1/admin/clinics?limit=100", &subject).await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains(&slugs[0]) && text.contains(&slugs[1]) && text.contains(&slugs[2]));
    let (status, _) = get(app, "/api/v1/admin/clinics?limit=101", &subject).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn platform_http_owner_lifecycle_preserves_roles_and_audit_semantics() {
    let pool = pool().await;
    let actor = UserId::new(Uuid::new_v4());
    let first = UserId::new(Uuid::new_v4());
    let second = UserId::new(Uuid::new_v4());
    for user in [actor, first, second] {
        sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
            .bind(user.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('bookflow-tests',$1,$1)").bind(user.as_uuid()).execute(&pool).await.unwrap();
    }
    GlobalAuthorityApplicationService::new(pool.clone())
        .grant(actor, "http-test")
        .await
        .unwrap();
    let clinic = Uuid::new_v4();
    sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES($1,'Ownership Clinic',$2,'UTC','draft')").bind(clinic).bind(format!("ownership-{}", Uuid::new_v4().simple())).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_memberships(clinic_id,user_id,status) VALUES($1,$2,'active')")
        .bind(clinic)
        .bind(first.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    for role in ["secretary", "professional"] {
        sqlx::query("INSERT INTO clinic_membership_roles(clinic_id,user_id,role) VALUES($1,$2,$3::clinic_membership_role)").bind(clinic).bind(first.as_uuid()).bind(role).execute(&pool).await.unwrap();
    }
    let auth = AuthConfig {
        keys: Arc::new(HashMap::from([(
            "bookflow-static".into(),
            jsonwebtoken::DecodingKey::from_rsa_pem(PUBLIC_KEY).unwrap(),
        )])),
        issuer: "bookflow-tests".into(),
        audience: "bookflow-api".into(),
        discovery_url: "http://127.0.0.1:1".into(),
        provider: None,
        auth_allow_http: false,
        auth_allowed_jwks_origin: None,
    };
    let clinic_service = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    let app = router_with_platform(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        auth,
        clinic_service,
        Arc::new(PlatformAdministrationService::new(pool.clone())),
    );
    let subject = actor.as_uuid().to_string();
    let path = format!("/api/v1/admin/clinics/{clinic}/owners/{}", first.as_uuid());
    let (status, body) = call(app.clone(), Method::PUT, &path, &subject, b"{}".to_vec()).await;
    assert_eq!(status, StatusCode::OK);
    let first_response: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(first_response["user_id"], json!(first.as_uuid()));
    assert_eq!(
        first_response["roles"],
        json!(["owner", "secretary", "professional"])
    );
    let audit_one: i64 = sqlx::query_scalar("SELECT count(*) FROM global_authority_audit WHERE operation_type='owner_assign' AND target_user_id=$1 AND target_clinic_id=$2").bind(first.as_uuid()).bind(clinic).fetch_one(&pool).await.unwrap();
    assert_eq!(audit_one, 1);
    let (status, repeat) = call(app.clone(), Method::PUT, &path, &subject, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(repeat, body);
    let audit_repeat: i64 = sqlx::query_scalar("SELECT count(*) FROM global_authority_audit WHERE operation_type='owner_assign' AND target_user_id=$1 AND target_clinic_id=$2").bind(first.as_uuid()).bind(clinic).fetch_one(&pool).await.unwrap();
    assert_eq!(audit_repeat, 1);
    let (status, _) = call(app.clone(), Method::DELETE, &path, &subject, vec![]).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let audit_rejected: i64 = sqlx::query_scalar("SELECT count(*) FROM global_authority_audit WHERE operation_type='owner_revoke' AND target_user_id=$1 AND target_clinic_id=$2").bind(first.as_uuid()).bind(clinic).fetch_one(&pool).await.unwrap();
    assert_eq!(audit_rejected, 0);
    let second_path = format!("/api/v1/admin/clinics/{clinic}/owners/{}", second.as_uuid());
    assert_eq!(
        call(
            app.clone(),
            Method::PUT,
            &second_path,
            &subject,
            b"{}".to_vec()
        )
        .await
        .0,
        StatusCode::OK
    );
    let mut cursor: Option<String> = None;
    let mut seen = Vec::new();
    loop {
        let uri = match &cursor {
            Some(c) => format!("/api/v1/admin/clinics/{clinic}/owners?limit=1&cursor={c}"),
            None => format!("/api/v1/admin/clinics/{clinic}/owners?limit=1"),
        };
        let (status, body) = call(app.clone(), Method::GET, &uri, &subject, vec![]).await;
        assert_eq!(status, StatusCode::OK);
        let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(page["items"].as_array().unwrap().len() <= 1);
        for item in page["items"].as_array().unwrap() {
            seen.push(item["user_id"].as_str().unwrap().to_owned());
            assert!(
                item["roles"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|role| role == "owner")
            );
        }
        cursor = page["next_cursor"].as_str().map(ToOwned::to_owned);
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen.iter().collect::<std::collections::HashSet<_>>().len(),
        2
    );
    let (status, body) = call(app.clone(), Method::DELETE, &path, &subject, vec![]).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(body.is_empty());
    let (status, body) = call(app, Method::DELETE, &path, &subject, vec![]).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(body.is_empty());
    let roles: Vec<String> = sqlx::query_scalar("SELECT role::text FROM clinic_membership_roles WHERE clinic_id=$1 AND user_id=$2 ORDER BY role::text").bind(clinic).bind(first.as_uuid()).fetch_all(&pool).await.unwrap();
    assert_eq!(roles, vec!["professional", "secretary"]);
    let second_active: bool = sqlx::query_scalar(
        "SELECT status='active' FROM clinic_memberships WHERE clinic_id=$1 AND user_id=$2",
    )
    .bind(clinic)
    .bind(second.as_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(second_active);
    let revoke_count: i64 = sqlx::query_scalar("SELECT count(*) FROM global_authority_audit WHERE operation_type='owner_revoke' AND target_user_id=$1 AND target_clinic_id=$2").bind(first.as_uuid()).bind(clinic).fetch_one(&pool).await.unwrap();
    assert_eq!(revoke_count, 1);
}

#[tokio::test]
async fn platform_http_eligible_owner_discovery_uses_authoritative_identities() {
    let pool = pool().await;
    let actor = UserId::new(Uuid::new_v4());
    let linked = UserId::new(Uuid::new_v4());
    let multi = UserId::new(Uuid::new_v4());
    let legacy = UserId::new(Uuid::new_v4());
    let unlinked = UserId::new(Uuid::new_v4());
    for user in [actor, linked, multi, legacy, unlinked] {
        sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
            .bind(user.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("UPDATE users SET external_subject=$1 WHERE id=$2")
        .bind(format!("legacy-only-{}", Uuid::new_v4()))
        .bind(legacy.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    for user in [actor, linked] {
        sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('bookflow-tests',$1,$1)").bind(user.as_uuid()).execute(&pool).await.unwrap();
    }
    let multi_suffix = Uuid::new_v4().simple().to_string();
    for issuer in ["bookflow-tests", "another-issuer"] {
        sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES($1,$2,$3)")
            .bind(issuer)
            .bind(format!("multi-{issuer}-{multi_suffix}"))
            .bind(multi.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
    }
    GlobalAuthorityApplicationService::new(pool.clone())
        .grant(actor, "http-test")
        .await
        .unwrap();
    let auth = AuthConfig {
        keys: Arc::new(HashMap::from([(
            "bookflow-static".into(),
            jsonwebtoken::DecodingKey::from_rsa_pem(PUBLIC_KEY).unwrap(),
        )])),
        issuer: "bookflow-tests".into(),
        audience: "bookflow-api".into(),
        discovery_url: "http://127.0.0.1:1".into(),
        provider: None,
        auth_allow_http: false,
        auth_allowed_jwks_origin: None,
    };
    let clinic_service = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    let app = router_with_platform(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        auth,
        clinic_service,
        Arc::new(PlatformAdministrationService::new(pool.clone())),
    );
    let subject = actor.as_uuid().to_string();
    let (status, body) = call(
        app.clone(),
        Method::GET,
        "/api/v1/admin/users/eligible-owners?limit=1",
        &subject,
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let mut page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let mut seen = Vec::new();
    loop {
        for item in page["items"].as_array().unwrap() {
            seen.push(item["user_id"].as_str().unwrap().to_owned());
        }
        let Some(cursor) = page["next_cursor"].as_str() else {
            break;
        };
        let (status, body) = call(
            app.clone(),
            Method::GET,
            &format!("/api/v1/admin/users/eligible-owners?limit=1&cursor={cursor}"),
            &subject,
            vec![],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        page = serde_json::from_slice(&body).unwrap();
    }
    let expected: std::collections::HashSet<_> = [actor, linked, multi]
        .into_iter()
        .map(|id| id.as_uuid().to_string())
        .collect();
    assert!(expected.iter().all(|id| seen.contains(id)));
    assert_eq!(
        seen.iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        seen.len()
    );
    assert!(!seen.contains(&legacy.as_uuid().to_string()));
    assert!(!seen.contains(&unlinked.as_uuid().to_string()));
    let prefix = &linked.as_uuid().to_string()[..8];
    let (status, body) = call(
        app.clone(),
        Method::GET,
        &format!("/api/v1/admin/users/eligible-owners?user_id_prefix={prefix}"),
        &subject,
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let filtered: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(filtered["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        call(
            app,
            Method::GET,
            "/api/v1/admin/users/eligible-owners?limit=101",
            &subject,
            vec![]
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn platform_http_clinic_lifecycle_preserves_publication_and_audit_semantics() {
    let pool = pool().await;
    let actor = UserId::new(Uuid::new_v4());
    let owner = UserId::new(Uuid::new_v4());
    for user in [actor, owner] {
        sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
            .bind(user.as_uuid())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('bookflow-tests',$1,$1)").bind(user.as_uuid()).execute(&pool).await.unwrap();
    }
    GlobalAuthorityApplicationService::new(pool.clone())
        .grant(actor, "http-test")
        .await
        .unwrap();
    let auth = AuthConfig {
        keys: Arc::new(HashMap::from([(
            "bookflow-static".into(),
            jsonwebtoken::DecodingKey::from_rsa_pem(PUBLIC_KEY).unwrap(),
        )])),
        issuer: "bookflow-tests".into(),
        audience: "bookflow-api".into(),
        discovery_url: "http://127.0.0.1:1".into(),
        provider: None,
        auth_allow_http: false,
        auth_allowed_jwks_origin: None,
    };
    let clinic_service = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    let app = router_with_platform(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        auth,
        clinic_service,
        Arc::new(PlatformAdministrationService::new(pool.clone())),
    );
    let subject = actor.as_uuid().to_string();
    let create_slug = format!("http-clinic-b4-{}", Uuid::new_v4().simple());
    let geo_suffix = Uuid::new_v4().simple().to_string();
    let province_id = format!("province-{geo_suffix}");
    let locality_id = format!("locality-{geo_suffix}");
    sqlx::query("INSERT INTO georef_snapshots(snapshot_id,schema_version,admission_sequence,provinces_sha256,localities_sha256) SELECT $1,1,COALESCE(MAX(admission_sequence),0)+1,$2,$2 FROM georef_snapshots")
        .bind(&geo_suffix).bind(format!("{geo_suffix}{geo_suffix}")).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO geographic_provinces(id,name,source,snapshot_id) VALUES($1,'HTTP Province','test',$2)")
        .bind(&province_id).bind(&geo_suffix).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO geographic_localities(id,province_id,name,category,source,last_seen_snapshot_id) VALUES($1,$2,'HTTP Locality','localidad','test',$3)")
        .bind(&locality_id).bind(&province_id).bind(&geo_suffix).execute(&pool).await.unwrap();
    let create_body = format!(
        r#"{{"name":"HTTP Clinic {geo_suffix}","slug":"{create_slug}","timezone":"UTC","province_id":"{province_id}","locality_id":"{locality_id}"}}"#
    );
    for invalid in [
        json!({"name":"Invalid","slug":format!("invalid-{geo_suffix}"),"timezone":"UTC","locality_id":locality_id}),
        json!({"name":"Invalid","slug":format!("invalid-{geo_suffix}"),"timezone":"UTC","province_id":province_id,"locality_id":null}),
        json!({"name":"Invalid","slug":format!("invalid-{geo_suffix}"),"timezone":"UTC","province_id":"malformed!","locality_id":locality_id}),
        json!({"name":"Invalid","slug":format!("invalid-{geo_suffix}"),"timezone":"UTC","province_id":province_id,"locality_id":"unknown"}),
        json!({"name":"Invalid","slug":format!("invalid-{geo_suffix}"),"timezone":"UTC","province_id":"wrong-province","locality_id":locality_id}),
    ] {
        let (status, body) = call(
            app.clone(),
            Method::POST,
            "/api/v1/admin/clinics",
            &subject,
            serde_json::to_vec(&invalid).unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["error"]["code"],
            "invalid_request"
        );
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM clinics WHERE slug=$1")
            .bind(format!("invalid-{geo_suffix}"))
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    let (status, body) = call(
        app.clone(),
        Method::POST,
        "/api/v1/admin/clinics",
        &subject,
        create_body.into_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let created: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let clinic = created["clinic_id"].as_str().unwrap();
    assert_eq!(
        call(
            app.clone(),
            Method::GET,
            &format!("/api/v1/admin/clinics/{clinic}"),
            &subject,
            vec![]
        )
        .await
        .0,
        StatusCode::OK
    );
    let publish = format!("/api/v1/admin/clinics/{clinic}/publish");
    let unpublish = format!("/api/v1/admin/clinics/{clinic}/unpublish");
    assert_eq!(
        call(app.clone(), Method::POST, &publish, &subject, vec![])
            .await
            .0,
        StatusCode::CONFLICT
    );
    let owner_path = format!("/api/v1/admin/clinics/{clinic}/owners/{}", owner.as_uuid());
    assert_eq!(
        call(
            app.clone(),
            Method::PUT,
            &owner_path,
            &subject,
            b"{}".to_vec()
        )
        .await
        .0,
        StatusCode::OK
    );
    sqlx::query("DELETE FROM clinic_directory_profiles WHERE clinic_id=$1")
        .bind(Uuid::parse_str(clinic).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = call(app.clone(), Method::POST, &publish, &subject, vec![]).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["error"]["code"],
        "state_conflict"
    );
    sqlx::query("INSERT INTO clinic_directory_profiles(clinic_id,locality_id) VALUES($1,$2)")
        .bind(Uuid::parse_str(clinic).unwrap())
        .bind(&locality_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        call(
            app.clone(),
            Method::POST,
            &publish,
            &subject,
            b"{}".to_vec()
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, body) = call(
        app.clone(),
        Method::GET,
        &format!("/api/v1/clinics?name={geo_suffix}&province={province_id}&locality={locality_id}"),
        &subject,
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["slug"] == create_slug)
            .count(),
        1
    );
    let (status, body) = call(
        app.clone(),
        Method::GET,
        &format!(
            "/api/v1/clinics?name={geo_suffix}&province=wrong-province&locality={locality_id}"
        ),
        &subject,
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["slug"] != create_slug)
    );
    assert_eq!(
        call(app.clone(), Method::POST, &publish, &subject, vec![])
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        call(app.clone(), Method::POST, &unpublish, &subject, vec![])
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        call(app, Method::POST, &unpublish, &subject, b"{}".to_vec())
            .await
            .0,
        StatusCode::OK
    );
    let clinic_id = Uuid::parse_str(clinic).unwrap();
    let publish_audits: i64 = sqlx::query_scalar("SELECT count(*) FROM global_authority_audit WHERE operation_type='clinic_publish' AND actor_user_id=$1 AND target_clinic_id=$2").bind(actor.as_uuid()).bind(clinic_id).fetch_one(&pool).await.unwrap();
    assert_eq!(publish_audits, 1);
    let unpublish_audits: i64 = sqlx::query_scalar("SELECT count(*) FROM global_authority_audit WHERE operation_type='clinic_unpublish' AND actor_user_id=$1 AND target_clinic_id=$2").bind(actor.as_uuid()).bind(clinic_id).fetch_one(&pool).await.unwrap();
    assert_eq!(unpublish_audits, 1);
}

#[tokio::test]
async fn platform_http_clinic_pagination_returns_all_records_without_duplicates() {
    let pool = pool().await;
    let actor = UserId::new(Uuid::new_v4());
    sqlx::query("INSERT INTO users(id,external_subject) VALUES($1,NULL)")
        .bind(actor.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO user_auth_identities(issuer,subject,user_id) VALUES('bookflow-tests',$1,$1)",
    )
    .bind(actor.as_uuid())
    .execute(&pool)
    .await
    .unwrap();
    GlobalAuthorityApplicationService::new(pool.clone())
        .grant(actor, "http-test")
        .await
        .unwrap();
    let mut ids = Vec::new();
    let suffix = Uuid::new_v4().simple().to_string();
    for (index, name) in ["Same", "Same", "Third", "Fourth", "Fifth"]
        .into_iter()
        .enumerate()
    {
        let id = Uuid::new_v4();
        ids.push(id);
        sqlx::query("INSERT INTO clinics(id,name,slug,timezone,publication_status) VALUES($1,$2,$3,'UTC','draft')").bind(id).bind(name).bind(format!("b4-page-{suffix}-{index}")).execute(&pool).await.unwrap();
    }
    let auth = AuthConfig {
        keys: Arc::new(HashMap::from([(
            "bookflow-static".into(),
            jsonwebtoken::DecodingKey::from_rsa_pem(PUBLIC_KEY).unwrap(),
        )])),
        issuer: "bookflow-tests".into(),
        audience: "bookflow-api".into(),
        discovery_url: "http://127.0.0.1:1".into(),
        provider: None,
        auth_allow_http: false,
        auth_allowed_jwks_origin: None,
    };
    let clinic_service = Arc::new(ClinicApplicationService::new(
        Arc::new(PostgresClinicRepository::new(pool.clone())),
        Arc::new(PostgresClinicMembershipRepository::new(pool.clone())),
        Arc::new(PostgresGuardedMembershipMutationAdapter::new(pool.clone())),
    ));
    let app = router_with_platform(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        auth,
        clinic_service,
        Arc::new(PlatformAdministrationService::new(pool.clone())),
    );
    let subject = actor.as_uuid().to_string();
    let mut cursor: Option<String> = None;
    let mut seen = Vec::new();
    loop {
        let uri = match &cursor {
            Some(c) => format!(
                "/api/v1/admin/clinics?limit=2&cursor={}",
                c.replace('|', "%7C").replace(' ', "%20")
            ),
            None => "/api/v1/admin/clinics?limit=2".into(),
        };
        let (status, body) = call(app.clone(), Method::GET, &uri, &subject, vec![]).await;
        assert_eq!(status, StatusCode::OK);
        let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
        for item in page["items"].as_array().unwrap() {
            let id = item["clinic_id"].as_str().unwrap().to_owned();
            if ids.iter().any(|expected| expected.to_string() == id) {
                seen.push(id);
            }
        }
        cursor = page["next_cursor"].as_str().map(ToOwned::to_owned);
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(seen.len(), 5);
    assert_eq!(
        seen.iter().collect::<std::collections::HashSet<_>>().len(),
        5
    );
}
