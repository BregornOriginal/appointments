use std::{collections::HashMap, sync::Arc};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use bookflow_backend::{
    auth::AuthConfig, http::router, identity::PostgresIdentityRepository,
    persistence::PostgresAppointmentRepository,
};
use chrono::Utc;
use jsonwebtoken::{EncodingKey, Header, encode};
use serde::Deserialize;
use serde_json::json;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tower::ServiceExt;
use uuid::Uuid;

const PRIVATE_KEY: &[u8] = include_bytes!("fixtures/rs256-test-private.pem");
const PUBLIC_KEY: &[u8] = include_bytes!("fixtures/rs256-test-public.pem");

#[derive(Deserialize)]
struct AppointmentResponse {
    id: Uuid,
    patient_id: Uuid,
}

async fn pool() -> PgPool {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");

    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&url)
        .await
        .expect("PostgreSQL connection failed");

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("PostgreSQL migrations failed");

    pool
}

#[tokio::test]
async fn authenticated_appointments_are_isolated_by_resolved_user() {
    let pool = pool().await;
    let clinic = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let legacy = Uuid::new_v4();
    let first_subject = format!("first-{first}");
    let second_subject = format!("second-{second}");
    let legacy_subject = format!("legacy-{legacy}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1,$2),($3,$4),($5,$6)")
        .bind(first)
        .bind(&first_subject)
        .bind(second)
        .bind(&second_subject)
        .bind(legacy)
        .bind(&legacy_subject)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('bookflow-tests',$1,$2),('bookflow-tests',$3,$4)")
        .bind(&first_subject).bind(first).bind(&second_subject).bind(second)
        .execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1,$2,'Isolation Clinic','UTC','published')")
        .bind(clinic).bind(format!("isolation-{clinic}")).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professionals (id, clinic_id, display_name, active) VALUES ($1,$2,'Dr Isolation',true)")
        .bind(professional).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents, active) VALUES ($1,$2,'Consultation',30,100,true)")
        .bind(service).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_services (professional_id, clinic_id, service_id) VALUES ($1,$2,$3)")
        .bind(professional).bind(clinic).bind(service).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'13:00','16:00')")
        .bind(Uuid::new_v4()).bind(professional).execute(&pool).await.unwrap();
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
    let create = |subject: &str, start: &str| {
        request(
            app.clone(), "POST", "/api/v1/appointments",
            Some(json!({"clinic_id":clinic,"professional_id":professional,"service_id":service,"starts_at":start}).to_string()),
            Some(token(subject)),
        )
    };
    let first_response = create(&first_subject, "2027-01-07T13:00:00Z").await;
    let second_response = create(&second_subject, "2027-01-07T14:00:00Z").await;
    assert_eq!(first_response.status(), StatusCode::CREATED);
    assert_eq!(second_response.status(), StatusCode::CREATED);
    let first_appointment: AppointmentResponse = serde_json::from_slice(
        &axum::body::to_bytes(first_response.into_body(), 64 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    let second_appointment: AppointmentResponse = serde_json::from_slice(
        &axum::body::to_bytes(second_response.into_body(), 64 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(first_appointment.patient_id, first);
    assert_eq!(second_appointment.patient_id, second);
    for (subject, own_id, other_id) in [
        (&first_subject, first_appointment.id, second_appointment.id),
        (&second_subject, second_appointment.id, first_appointment.id),
    ] {
        let response = request(
            app.clone(),
            "GET",
            "/api/v1/appointments",
            None,
            Some(token(subject)),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let appointments: Vec<AppointmentResponse> = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 64 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            appointments
                .iter()
                .map(|appointment| appointment.id)
                .collect::<Vec<_>>(),
            vec![own_id]
        );
        assert!(
            !appointments
                .iter()
                .any(|appointment| appointment.id == other_id)
        );
    }
    assert_eq!(
        request(
            app,
            "GET",
            "/api/v1/appointments",
            None,
            Some(token(&legacy_subject))
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
}

fn token(subject: &str) -> String {
    let mut header = Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some("bookflow-static".into());
    encode(&header, &json!({"sub":subject,"iss":"bookflow-tests","aud":"bookflow-api","exp":(Utc::now().timestamp()+600) as usize,"typ":"Bearer"}), &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap()).unwrap()
}

async fn request(
    app: axum::Router,
    method: &str,
    uri: &str,
    body: Option<String>,
    auth: Option<String>,
) -> axum::response::Response {
    let mut builder = Request::builder().method(method).uri(uri);
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    if let Some(value) = auth {
        builder = builder.header("authorization", format!("Bearer {value}"));
    }
    app.oneshot(builder.body(Body::from(body.unwrap_or_default())).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn catalog_availability_and_authenticated_booking_are_verified_over_http() {
    let pool = pool().await;
    let suffix = Uuid::new_v4();
    let clinic = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let patient = Uuid::new_v4();
    let draft_clinic = Uuid::new_v4();
    let slug = format!("integration-{suffix}");
    let subject = format!("patient-{patient}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1,$2)")
        .bind(patient)
        .bind(&subject)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('bookflow-tests',$1,$2)")
        .bind(&subject).bind(patient).execute(&pool).await.unwrap();
    let clinic_name = format!("Integration Clinic {suffix}");
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1,$2,$3,'UTC','published')").bind(clinic).bind(&slug).bind(&clinic_name).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1,$2,'Draft Integration Clinic','UTC','draft')")
        .bind(draft_clinic)
        .bind(format!("draft-{slug}"))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professionals (id, clinic_id, display_name, active) VALUES ($1,$2,'Dr. Integration',true)").bind(professional).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents, active) VALUES ($1,$2,'Consultation',30,100,true)").bind(service).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_services (professional_id, clinic_id, service_id) VALUES ($1,$2,$3)").bind(professional).bind(clinic).bind(service).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'13:00','16:00')").bind(Uuid::new_v4()).bind(professional).execute(&pool).await.unwrap();
    let repo = Arc::new(PostgresAppointmentRepository::new(pool.clone()));
    let app = router(
        repo,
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

    let auth_token = token(&subject);
    let list = request(
        app.clone(),
        "GET",
        &format!("/api/v1/clinics?name=Integration%20Clinic%20{suffix}&limit=1"),
        None,
        None,
    )
    .await;
    assert_eq!(list.status(), StatusCode::OK);
    let list_json: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(list.into_body(), 64 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        list_json,
        json!({
            "items": [{
                "id": clinic,
                "slug": slug.clone(),
                "name": clinic_name,
                "timezone": "UTC",
                "province": null,
                "locality": null,
                "short_description": null
            }],
            "next_cursor": null
        })
    );
    assert_eq!(
        request(
            app.clone(),
            "GET",
            &format!("/api/v1/clinics/{slug}"),
            None,
            None
        )
        .await
        .status(),
        StatusCode::OK
    );
    let detail = request(
        app.clone(),
        "GET",
        &format!("/api/v1/clinics/{slug}"),
        None,
        None,
    )
    .await;
    let detail_json: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(detail.into_body(), 64 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(detail_json["profile"], serde_json::Value::Null);
    assert_eq!(detail_json["summary"]["name"], clinic_name);
    assert_eq!(
        detail_json["professionals"][0]["display_name"],
        "Dr. Integration"
    );
    assert_eq!(detail_json["services"][0]["name"], "Consultation");
    let invalid = request(app.clone(), "GET", "/api/v1/clinics?limit=101", None, None).await;
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    let invalid_json: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(invalid.into_body(), 64 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(invalid_json["error"]["code"], "invalid_request");
    assert_eq!(
        request(
            app.clone(),
            "GET",
            &format!("/api/v1/clinics/draft-{slug}"),
            None,
            None,
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(app.clone(), "GET", "/api/v1/clinics/missing", None, None)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let availability_uri = format!(
        "/api/v1/clinics/{slug}/availability?professional_id={professional}&service_id={service}&date=2027-01-07"
    );
    let availability = request(app.clone(), "GET", &availability_uri, None, None).await;
    assert_eq!(availability.status(), StatusCode::OK);
    let booking_body = json!({
        "clinic_id": clinic,
        "professional_id": professional,
        "service_id": service,
        "starts_at": "2027-01-07T13:00:00Z"
    })
    .to_string();

    let (one, two) = tokio::join!(
        request(
            app.clone(),
            "POST",
            "/api/v1/appointments",
            Some(booking_body.clone()),
            Some(auth_token.clone()),
        ),
        request(
            app.clone(),
            "POST",
            "/api/v1/appointments",
            Some(booking_body),
            Some(auth_token.clone()),
        ),
    );

    assert!(matches!(
        (one.status(), two.status()),
        (StatusCode::CREATED, StatusCode::CONFLICT) | (StatusCode::CONFLICT, StatusCode::CREATED)
    ));

    let conflict = if one.status() == StatusCode::CONFLICT {
        one
    } else {
        two
    };

    let bytes = axum::body::to_bytes(conflict.into_body(), 16 * 1024)
        .await
        .unwrap();

    assert!(String::from_utf8_lossy(&bytes).contains("appointment_conflict"));

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM appointments WHERE clinic_id = $1")
        .bind(clinic)
        .fetch_one(&pool)
        .await
        .unwrap();

    assert_eq!(count, 1);

    let past = request(
        app.clone(),
        "POST",
        "/api/v1/appointments",
        Some(
            json!({
                "clinic_id": clinic,
                "professional_id": professional,
                "service_id": service,
                "starts_at": "2026-12-10T13:30:00Z"
            })
            .to_string(),
        ),
        Some(auth_token.clone()),
    )
    .await;
    assert_eq!(past.status(), StatusCode::BAD_REQUEST);
    let past_body = axum::body::to_bytes(past.into_body(), 16 * 1024)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&past_body).contains("appointment_in_past"));
    let count_after_past: i64 =
        sqlx::query_scalar("SELECT count(*) FROM appointments WHERE clinic_id = $1")
            .bind(clinic)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count_after_past, 1);

    assert_eq!(
        request(
            app.clone(),
            "GET",
            "/api/v1/appointments",
            None,
            Some(auth_token)
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        request(app.clone(), "GET", "/api/v1/appointments", None, None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let after = request(app.clone(), "GET", &availability_uri, None, None).await;
    assert_eq!(after.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(after.into_body(), 64 * 1024)
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("2027-01-07T13:00:00Z"));
}

#[tokio::test]
async fn patient_profile_http_lifecycle_is_persistent_and_isolated() {
    let pool = pool().await;
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    let first_subject = format!("profile-first-{first}");
    let second_subject = format!("profile-second-{second}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1,$2),($3,$4)")
        .bind(first)
        .bind(&first_subject)
        .bind(second)
        .bind(&second_subject)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('bookflow-tests',$1,$2),('bookflow-tests',$3,$4)")
        .bind(&first_subject).bind(first).bind(&second_subject).bind(second)
        .execute(&pool).await.unwrap();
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
    assert_eq!(
        request(
            app.clone(),
            "GET",
            "/api/v1/me/profile",
            None,
            Some(token(&first_subject))
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    let body = json!({"first_name":"Ana","last_name":"Pérez","contact_email":"ana@example.com"})
        .to_string();
    assert_eq!(
        request(
            app.clone(),
            "PUT",
            "/api/v1/me/profile",
            Some(body),
            Some(token(&first_subject))
        )
        .await
        .status(),
        StatusCode::CREATED
    );
    let response = request(
        app.clone(),
        "GET",
        "/api/v1/me/profile",
        None,
        Some(token(&first_subject)),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let value: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(value["first_name"], "Ana");
    assert_eq!(
        request(
            app.clone(),
            "PUT",
            "/api/v1/me/profile",
            Some(json!({"first_name":"Ana Updated","last_name":"Pérez"}).to_string()),
            Some(token(&first_subject))
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        request(
            app,
            "GET",
            "/api/v1/me/profile",
            None,
            Some(token(&second_subject))
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn authenticated_booking_outside_schedule_returns_400_without_persistence() {
    let pool = pool().await;
    let suffix = Uuid::new_v4();
    let clinic = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let patient = Uuid::new_v4();
    let slug = format!("outside-{suffix}");
    let subject = format!("patient-{patient}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1,$2)")
        .bind(patient)
        .bind(&subject)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('bookflow-tests',$1,$2)")
        .bind(&subject).bind(patient).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1,$2,'Outside Clinic','UTC','published')").bind(clinic).bind(&slug).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professionals (id, clinic_id, display_name, active) VALUES ($1,$2,'Dr. Outside',true)").bind(professional).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents, active) VALUES ($1,$2,'Consultation',30,100,true)").bind(service).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_services (professional_id, clinic_id, service_id) VALUES ($1,$2,$3)").bind(professional).bind(clinic).bind(service).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'13:00','16:00')").bind(Uuid::new_v4()).bind(professional).execute(&pool).await.unwrap();
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM appointments WHERE clinic_id=$1")
        .bind(clinic)
        .fetch_one(&pool)
        .await
        .unwrap();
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
    let body = json!({"clinic_id":clinic,"professional_id":professional,"service_id":service,"starts_at":"2027-01-07T17:00:00Z"}).to_string();
    let response = request(
        app,
        "POST",
        "/api/v1/appointments",
        Some(body),
        Some(token(&subject)),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let bytes = axum::body::to_bytes(response.into_body(), 16 * 1024)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("outside_schedule"));
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM appointments WHERE clinic_id=$1")
        .bind(clinic)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(before, after);
}

#[tokio::test]
async fn inactive_service_and_schedule_boundary_are_rejected_without_persistence() {
    let pool = pool().await;
    let clinic = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let patient = Uuid::new_v4();
    let slug = format!("regression-{}", Uuid::new_v4());
    let subject = format!("patient-{patient}");
    sqlx::query("INSERT INTO users (id, external_subject) VALUES ($1,$2)")
        .bind(patient)
        .bind(&subject)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO user_auth_identities (issuer, subject, user_id) VALUES ('bookflow-tests',$1,$2)")
        .bind(&subject).bind(patient).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1,$2,'Regression Clinic','UTC','published')").bind(clinic).bind(&slug).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professionals (id, clinic_id, display_name, active) VALUES ($1,$2,'Regression Professional',true)").bind(professional).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents, active) VALUES ($1,$2,'Regression Service',30,100,false)").bind(service).bind(clinic).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_services (professional_id, clinic_id, service_id) VALUES ($1,$2,$3)").bind(professional).bind(clinic).bind(service).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO professional_schedules (id, professional_id, day_of_week, start_time, end_time) VALUES ($1,$2,4,'13:00','16:00')").bind(Uuid::new_v4()).bind(professional).execute(&pool).await.unwrap();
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
    let auth = token(&subject);
    let body = |start: &str| {
        json!({"clinic_id":clinic,"professional_id":professional,"service_id":service,"starts_at":start}).to_string()
    };
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM appointments WHERE clinic_id=$1")
        .bind(clinic)
        .fetch_one(&pool)
        .await
        .unwrap();
    let inactive = request(
        app.clone(),
        "POST",
        "/api/v1/appointments",
        Some(body("2027-01-07T14:00:00Z")),
        Some(auth.clone()),
    )
    .await;
    assert_eq!(inactive.status(), StatusCode::NOT_FOUND);
    sqlx::query("UPDATE services SET active = true WHERE id=$1")
        .bind(service)
        .execute(&pool)
        .await
        .unwrap();
    let exceeding = request(
        app.clone(),
        "POST",
        "/api/v1/appointments",
        Some(body("2027-01-07T15:45:00Z")),
        Some(auth.clone()),
    )
    .await;
    assert_eq!(exceeding.status(), StatusCode::BAD_REQUEST);
    let bytes = axum::body::to_bytes(exceeding.into_body(), 16 * 1024)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("outside_schedule"));
    let exact = request(
        app,
        "POST",
        "/api/v1/appointments",
        Some(body("2027-01-07T15:30:00Z")),
        Some(auth),
    )
    .await;
    assert_eq!(exact.status(), StatusCode::CREATED);
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM appointments WHERE clinic_id=$1")
        .bind(clinic)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after - before, 1);
}
