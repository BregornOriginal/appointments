use std::{collections::HashMap, sync::Arc};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use bookflow_backend::{
    auth::AuthConfig, http::router, identity::PostgresIdentityRepository,
    persistence::PostgresAppointmentRepository,
};
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tower::ServiceExt;
use uuid::Uuid;

const PUBLIC_KEY: &[u8] = include_bytes!("fixtures/rs256-test-public.pem");

async fn pool() -> PgPool {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&url)
        .await
        .unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    pool
}

async fn request(app: axum::Router, uri: &str) -> (StatusCode, Value) {
    let response = app
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn public_directory_http_contract_is_complete() {
    let pool = pool().await;
    let suffix = Uuid::new_v4().simple().to_string();
    let snapshot = format!("t04-{suffix}");
    let province = format!("t04-province-{suffix}");
    let locality = format!("t04-locality-{suffix}");
    let digest = format!("{suffix}{suffix}");
    let profile_clinic = Uuid::new_v4();
    let no_profile_clinic = Uuid::new_v4();
    let tie_a = Uuid::new_v4();
    let tie_b = Uuid::new_v4();
    let draft = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let profile_slug = format!("t04-profile-{suffix}");
    let no_profile_slug = format!("t04-no-profile-{suffix}");
    let fixture_name = suffix.clone();

    sqlx::query("INSERT INTO georef_snapshots (snapshot_id, schema_version, admission_sequence, provinces_sha256, localities_sha256) SELECT $1, 1, COALESCE(MAX(admission_sequence), 0) + 1, $2, $3 FROM georef_snapshots")
        .bind(&snapshot).bind(&digest).bind(&digest).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO geographic_provinces (id, name, source, snapshot_id) VALUES ($1, 'T04 Province', 't04', $2)")
        .bind(&province).bind(&snapshot).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO geographic_localities (id, province_id, name, category, source, last_seen_snapshot_id) VALUES ($1, $2, 'T04 Locality', 'localidad', 't04', $3)")
        .bind(&locality).bind(&province).bind(&snapshot).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1,$2,$3,'UTC','published'),($4,$5,$6,'UTC','published'),($7,$8,$9,'UTC','published'),($10,$11,$9,'UTC','published'),($12,$13,'T04 Draft','UTC','draft')")
        .bind(profile_clinic).bind(&profile_slug).bind(format!("T04 Árbol {suffix}"))
        .bind(no_profile_clinic).bind(&no_profile_slug).bind(format!("T04 No Profile {suffix}"))
        .bind(tie_a).bind(format!("t04-tie-a-{suffix}")).bind(format!("T04 Tie {suffix}"))
        .bind(tie_b).bind(format!("t04-tie-b-{suffix}"))
        .bind(draft).bind(format!("t04-draft-{suffix}"))
        .execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinic_directory_profiles (clinic_id, locality_id, address_line, short_description) VALUES ($1,$2,'T04 address','T04 summary')")
        .bind(profile_clinic).bind(&locality).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professionals (id, clinic_id, display_name, active) VALUES ($1,$2,'Dr. T04',true)")
        .bind(professional).bind(profile_clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents, active) VALUES ($1,$2,'T04 service',30,7000,true)")
        .bind(service).bind(profile_clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_services (professional_id, clinic_id, service_id) VALUES ($1,$2,$3)")
        .bind(professional).bind(profile_clinic).bind(service).execute(&pool).await.unwrap();

    let app = router(
        Arc::new(PostgresAppointmentRepository::new(pool.clone())),
        Arc::new(PostgresIdentityRepository::new(pool.clone())),
        AuthConfig {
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
        },
    );

    let (status, page) = request(app.clone(), "/api/v1/clinics").await;
    assert_eq!(status, StatusCode::OK);
    assert!(!page["items"].as_array().unwrap().is_empty());
    assert!(page["items"].as_array().unwrap().len() <= 50);
    assert!(
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item.get("private_phone").is_none())
    );
    assert!(
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["slug"] != format!("t04-draft-{suffix}"))
    );
    assert_eq!(page["next_cursor"], Value::Null);

    for limit in ["1", "100"] {
        let (status, body) = request(
            app.clone(),
            &format!("/api/v1/clinics?name={fixture_name}&limit={limit}"),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body["items"].as_array().unwrap().len(),
            if limit == "1" { 1 } else { 4 }
        );
    }
    for uri in [
        "/api/v1/clinics?limit=0",
        "/api/v1/clinics?limit=101",
        "/api/v1/clinics?limit=1&limit=2",
        "/api/v1/clinics?unknown=value",
    ] {
        let (status, body) = request(app.clone(), uri).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    let (status, by_name) = request(
        app.clone(),
        &format!("/api/v1/clinics?name=arbol%20{suffix}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(by_name["items"].as_array().unwrap().len(), 1);
    let (status, by_geo) = request(
        app.clone(),
        &format!("/api/v1/clinics?province={province}&locality={locality}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(by_geo["items"][0]["id"], profile_clinic.to_string());
    let (status, no_profile) = request(
        app.clone(),
        &format!("/api/v1/clinics?name=no%20profile%20{suffix}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(no_profile["items"][0]["province"], Value::Null);

    let tie_name = format!("T04 Tie {suffix}");
    let (_, first) = request(
        app.clone(),
        &format!(
            "/api/v1/clinics?name={}&limit=1",
            tie_name.replace(' ', "%20")
        ),
    )
    .await;
    let cursor = first["next_cursor"].as_str().expect("first page cursor");
    let first_id = Uuid::parse_str(first["items"][0]["id"].as_str().unwrap()).unwrap();
    let second_uri = format!(
        "/api/v1/clinics?name={}&limit=1&cursor={cursor}",
        tie_name.replace(' ', "%20")
    );
    let (status, second) = request(app.clone(), &second_uri).await;
    assert_eq!(status, StatusCode::OK);
    let second_id = Uuid::parse_str(second["items"][0]["id"].as_str().unwrap()).unwrap();
    assert_eq!(vec![first_id, second_id], {
        let mut expected = vec![tie_a, tie_b];
        expected.sort();
        expected
    });
    assert_eq!(second["next_cursor"], Value::Null);
    for uri in [
        "/api/v1/clinics?cursor=not-hex",
        &format!("/api/v1/clinics?name=other%20{suffix}&cursor={cursor}"),
    ] {
        let (status, body) = request(app.clone(), uri).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "invalid_request");
    }

    let (status, detail) = request(app.clone(), &format!("/api/v1/clinics/{profile_slug}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        detail,
        json!({
            "summary": {"id": profile_clinic, "slug": profile_slug, "name": format!("T04 Árbol {suffix}"), "timezone": "UTC", "province": "T04 Province", "locality": "T04 Locality", "short_description": "T04 summary"},
            "profile": {"province": "T04 Province", "locality": "T04 Locality", "address_line": "T04 address", "postal_code": null, "website_url": null, "short_description": "T04 summary"},
            "professionals": [{"id": professional, "display_name": "Dr. T04", "service_ids": [service]}],
            "services": [{"id": service, "name": "T04 service", "duration_minutes": 30, "price_cents": 7000}]
        })
    );
    let (status, no_profile_detail) =
        request(app.clone(), &format!("/api/v1/clinics/{no_profile_slug}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(no_profile_detail["profile"], Value::Null);
    assert_eq!(
        request(app.clone(), &format!("/api/v1/clinics/t04-draft-{suffix}"))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(app, "/api/v1/clinics/t04-missing").await.0,
        StatusCode::NOT_FOUND
    );
}
