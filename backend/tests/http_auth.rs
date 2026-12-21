use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    body::{Body, to_bytes},
    extract::State,
    http::{Request, StatusCode},
    routing::get,
};
use bookflow_backend::{
    application::AppointmentRepository,
    auth::{AuthConfig, JwksProvider},
    domain::{
        Appointment, AppointmentStatus, Availability, BookingRequest, ClinicDetail, ClinicSummary,
        DomainError,
    },
    http::router,
    identity::{ExternalIdentity, IdentityError, IdentityRepository, UserId},
};
use chrono::{Duration, Utc};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use std::sync::atomic::{AtomicUsize, Ordering};
use tower::ServiceExt;
use uuid::Uuid;

const SECRET: &[u8] = b"test-secret-that-is-long-enough-for-hs256";
const PRIVATE_KEY: &[u8] = include_bytes!("fixtures/rs256-test-private.pem");
const UNTRUSTED_PRIVATE_KEY: &[u8] = include_bytes!("fixtures/rs256-untrusted-private.pem");
const ISSUER: &str = "bookflow-tests";
const AUDIENCE: &str = "bookflow-api";

fn token(sub: Option<&str>, issuer: &str, audience: &str, exp: usize) -> String {
    let claims = serde_json::json!({"sub": sub, "iss": issuer, "aud": audience, "exp": exp, "typ": "Bearer"});
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("bookflow-static".into());
    encode(
        &header,
        &claims,
        &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap(),
    )
    .unwrap()
}

#[derive(Clone, Copy)]
enum Mode {
    Conflict,
    Internal,
    IdentityPersistence,
}

#[derive(Clone)]
struct FakeRepo {
    user: Option<Uuid>,
    mode: Option<Mode>,
    captured: Arc<Mutex<Option<Uuid>>>,
    captured_identity: Arc<Mutex<Option<(String, String)>>>,
}

impl IdentityRepository for FakeRepo {
    fn find_user_id<'a>(
        &'a self,
        identity: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<Option<UserId>, IdentityError>> + Send + 'a>> {
        if matches!(self.mode, Some(Mode::IdentityPersistence)) {
            return Box::pin(async { Err(IdentityError::Persistence) });
        }
        let user = self.user;
        let captured = self.captured_identity.clone();
        let issuer = identity.issuer().as_str().to_owned();
        let subject = identity.subject().as_str().to_owned();
        Box::pin(async move {
            *captured.lock().unwrap() = Some((issuer, subject));
            Ok(user.map(UserId::new))
        })
    }

    fn provision_identity<'a>(
        &'a self,
        _identity: &'a ExternalIdentity,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<bookflow_backend::identity::ProvisionedIdentity, IdentityError>,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async { Err(IdentityError::Persistence) })
    }
}
impl AppointmentRepository for FakeRepo {
    fn list_appointments_for_user<'a>(
        &'a self,
        _: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Appointment>, DomainError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn list_clinics<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ClinicSummary>, DomainError>> + Send + 'a>> {
        Box::pin(async {
            Ok(vec![ClinicSummary {
                id: Uuid::nil(),
                slug: "demo".into(),
                name: "Demo".into(),
                timezone: "UTC".into(),
            }])
        })
    }
    fn clinic_detail<'a>(
        &'a self,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<ClinicDetail, DomainError>> + Send + 'a>> {
        Box::pin(async {
            Ok(ClinicDetail {
                summary: ClinicSummary {
                    id: Uuid::nil(),
                    slug: "demo".into(),
                    name: "Demo".into(),
                    timezone: "UTC".into(),
                },
                professionals: vec![],
                services: vec![],
            })
        })
    }
    fn availability<'a>(
        &'a self,
        _: &'a str,
        professional_id: Uuid,
        service_id: Uuid,
        date: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Availability, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(Availability {
                clinic_id: Uuid::nil(),
                timezone: "UTC".into(),
                professional_id,
                service_id,
                date: date.into(),
                duration_minutes: 30,
                slots: vec![],
            })
        })
    }
    fn service_duration_and_offering<'a>(
        &'a self,
        _: &'a BookingRequest,
    ) -> Pin<Box<dyn Future<Output = Result<Option<i32>, DomainError>> + Send + 'a>> {
        let e = self.mode.and_then(|e| match e {
            Mode::Conflict => None,
            Mode::Internal => Some(DomainError::Internal),
            Mode::IdentityPersistence => None,
        });
        Box::pin(async move {
            if let Some(e) = e {
                Err(e)
            } else {
                Ok(Some(30))
            }
        })
    }
    fn create<'a>(
        &'a self,
        request: BookingRequest,
        ends_at: chrono::DateTime<Utc>,
    ) -> Pin<Box<dyn Future<Output = Result<Appointment, DomainError>> + Send + 'a>> {
        let mode = self.mode.map(|e| match e {
            Mode::Conflict => DomainError::AppointmentConflict,
            Mode::Internal => DomainError::Internal,
            Mode::IdentityPersistence => DomainError::Internal,
        });
        let c = self.captured.clone();
        Box::pin(async move {
            if let Some(e) = mode {
                return Err(e);
            }
            *c.lock().unwrap() = Some(request.patient_id);
            Ok(Appointment {
                id: Uuid::new_v4(),
                clinic_id: request.clinic_id,
                patient_id: request.patient_id,
                professional_id: request.professional_id,
                service_id: request.service_id,
                starts_at: request.starts_at,
                ends_at,
                status: AppointmentStatus::Confirmed,
            })
        })
    }
}

fn app(repo: FakeRepo) -> Router {
    router(
        Arc::new(repo.clone()),
        Arc::new(repo),
        AuthConfig {
            keys: Arc::new(HashMap::from([(
                "bookflow-static".into(),
                jsonwebtoken::DecodingKey::from_rsa_pem(include_bytes!(
                    "fixtures/rs256-test-public.pem"
                ))
                .unwrap(),
            )])),
            issuer: ISSUER.into(),
            audience: AUDIENCE.into(),
            discovery_url: "http://127.0.0.1:1".into(),
            provider: None,
            auth_allow_http: false,
            auth_allowed_jwks_origin: None,
        },
    )
}

#[tokio::test]
async fn real_router_validates_rs256_access_token_from_jwks_provider() {
    const N: &str = "mqWJZL-fCNuS8fClm4fxnmlq_Uii9-AANcJ-NIgCZMQlO2kjzSot8AOxE3dvnsyBRtzrSuyyx0AFWfjLyQgefb0FzPc5PLoXTRXJybBVdVaCwvhDy0g37o8lxWnTVNXb1vMYU3mOnATjMrV38L2TbAdhmLXIRXf_Y1Tz1IHMaTJVKHBYYE1scAk1CQ7ANkNARaQYEYT2CgBimF7XRh5km_6vdZjyf-Yw2SqBK0nEUY3Ljd8Tk1pwXZNKNSeIGdo8w4_-_apfUKjWlZM-17FaJY_BAuk5TjoW-oQ6HB86Qxs1uchi3esBVDMswVfk1sADFlj3rxqCZFG8rtywHYKwdw";
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let discovery_count = Arc::new(AtomicUsize::new(0));
    let state = (format!("http://{addr}/jwks"), discovery_count.clone());
    let jwks = serde_json::json!({"keys":[{"kty":"RSA","n":N,"e":"AQAB","kid":"dynamic","alg":"RS256","use":"sig","key_ops":["verify"]}]});
    let app = Router::new()
        .route(
            "/discovery",
            get(
                |State((jwks_url, count)): State<(String, Arc<AtomicUsize>)>| async move {
                    count.fetch_add(1, Ordering::SeqCst);
                    Json(serde_json::json!({"issuer":ISSUER,"jwks_uri":jwks_url}))
                },
            ),
        )
        .route("/jwks", get(move || async move { Json(jwks) }))
        .with_state(state);
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let provider = JwksProvider::new(
        format!("http://{addr}/discovery"),
        ISSUER.into(),
        true,
        None,
    )
    .unwrap();
    let repo = FakeRepo {
        user: Some(Uuid::new_v4()),
        mode: None,
        captured: Arc::new(Mutex::new(None)),
        captured_identity: Arc::new(Mutex::new(None)),
    };
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("dynamic".into());
    let claims = serde_json::json!({"sub":"patient-1","iss":ISSUER,"aud":[AUDIENCE,"other"],"exp":9999999999usize,"typ":"Bearer"});
    let access = encode(
        &header,
        &claims,
        &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap(),
    )
    .unwrap();
    let response = call_response(
        router(
            Arc::new(repo.clone()),
            Arc::new(repo),
            AuthConfig {
                keys: Arc::new(HashMap::new()),
                issuer: ISSUER.into(),
                audience: AUDIENCE.into(),
                discovery_url: format!("http://{addr}/discovery"),
                provider: Some(Arc::new(provider)),
                auth_allow_http: true,
                auth_allowed_jwks_origin: None,
            },
        ),
        Some(access),
        body(),
    )
    .await;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    println!(
        "dynamic response: {status:?} {}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(discovery_count.load(Ordering::SeqCst), 1);
    task.abort();
}
fn body() -> String {
    serde_json::json!({"clinic_id":Uuid::new_v4(),"professional_id":Uuid::new_v4(),"service_id":Uuid::new_v4(),"starts_at":"2027-01-07T14:00:00Z"}).to_string()
}

#[tokio::test]
async fn public_catalog_routes_use_the_real_router() {
    let repo = FakeRepo {
        user: None,
        mode: None,
        captured: Arc::new(Mutex::new(None)),
        captured_identity: Arc::new(Mutex::new(None)),
    };
    let response = app(repo.clone())
        .oneshot(
            Request::builder()
                .uri("/api/v1/clinics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({
            "items": [{
                "id": Uuid::nil(),
                "slug": "demo",
                "name": "Demo",
                "timezone": "UTC",
                "province": null,
                "locality": null,
                "short_description": null
            }],
            "next_cursor": null
        })
    );
    let detail = app(repo.clone())
        .oneshot(
            Request::builder()
                .uri("/api/v1/clinics/demo")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(detail.status(), StatusCode::OK);
    let detail_body = to_bytes(detail.into_body(), 64 * 1024).await.unwrap();
    let detail_json: serde_json::Value = serde_json::from_slice(&detail_body).unwrap();
    assert_eq!(detail_json["summary"]["slug"], "demo");
    assert_eq!(detail_json["profile"], serde_json::Value::Null);
    assert!(detail_json["professionals"].is_array());
    assert!(detail_json["services"].is_array());
    let invalid = app(repo.clone())
        .oneshot(
            Request::builder()
                .uri("/api/v1/clinics?limit=101")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    let response = app(repo).oneshot(Request::builder().uri("/api/v1/clinics/demo/availability?professional_id=00000000-0000-0000-0000-000000000001&service_id=00000000-0000-0000-0000-000000000002&date=2027-01-07").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}
async fn call(app: Router, auth: Option<String>, payload: String) -> StatusCode {
    call_response(app, auth, payload).await.status()
}
async fn call_response(
    app: Router,
    auth: Option<String>,
    payload: String,
) -> axum::response::Response {
    let mut b = Request::builder()
        .method("POST")
        .uri("/api/v1/appointments")
        .header("content-type", "application/json");
    if let Some(t) = auth {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    app.oneshot(b.body(Body::from(payload)).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn authentication_and_booking_contract() {
    let uid = Uuid::new_v4();
    let repo = FakeRepo {
        user: Some(uid),
        mode: None,
        captured: Arc::new(Mutex::new(None)),
        captured_identity: Arc::new(Mutex::new(None)),
    };
    let valid = token(
        Some("patient-1"),
        ISSUER,
        AUDIENCE,
        (Utc::now() + Duration::minutes(5)).timestamp() as usize,
    );
    assert_eq!(
        call(app(repo.clone()), Some(valid), body()).await,
        StatusCode::CREATED
    );
    assert_eq!(*repo.captured.lock().unwrap(), Some(uid));
    assert_eq!(
        *repo.captured_identity.lock().unwrap(),
        Some((ISSUER.into(), "patient-1".into()))
    );
    assert_eq!(
        call(app(repo.clone()), None, body()).await,
        StatusCode::UNAUTHORIZED
    );
    let bad = token(
        Some("patient-1"),
        ISSUER,
        AUDIENCE,
        (Utc::now() + Duration::minutes(5)).timestamp() as usize,
    ) + "x";
    assert_eq!(
        call(app(repo.clone()), Some(bad), body()).await,
        StatusCode::UNAUTHORIZED
    );
    assert!(repo.captured_identity.lock().unwrap().is_some());
    assert_eq!(
        call(
            app(repo.clone()),
            Some(token(Some("patient-1"), ISSUER, AUDIENCE, 1)),
            body()
        )
        .await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(
            app(repo.clone()),
            Some(token(Some("patient-1"), "wrong", AUDIENCE, 9999999999)),
            body()
        )
        .await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(
            app(repo.clone()),
            Some(token(Some("patient-1"), ISSUER, "wrong", 9999999999)),
            body()
        )
        .await,
        StatusCode::UNAUTHORIZED
    );
    let missing_claim = encode(
        &Header::default(),
        &serde_json::json!({"iss":ISSUER,"aud":AUDIENCE,"exp":9999999999usize}),
        &EncodingKey::from_secret(SECRET),
    )
    .unwrap();
    assert_eq!(
        call(app(repo.clone()), Some(missing_claim), body()).await,
        StatusCode::UNAUTHORIZED
    );
    for subject in ["", "   "] {
        let invalid_repo = FakeRepo {
            user: Some(uid),
            mode: None,
            captured: Arc::new(Mutex::new(None)),
            captured_identity: Arc::new(Mutex::new(None)),
        };
        assert_eq!(
            call(
                app(invalid_repo.clone()),
                Some(token(Some(subject), ISSUER, AUDIENCE, 9999999999)),
                body()
            )
            .await,
            StatusCode::UNAUTHORIZED
        );
        assert!(invalid_repo.captured_identity.lock().unwrap().is_none());
    }
    assert_eq!(
        call(app(repo.clone()), Some("x".repeat(9000)), body()).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(
            app(FakeRepo {
                user: None,
                ..repo.clone()
            }),
            Some(token(Some("missing"), ISSUER, AUDIENCE, 9999999999)),
            body()
        )
        .await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            app(repo.clone()),
            Some(token(Some("patient-1"), ISSUER, AUDIENCE, 9999999999)),
            "not-json".into()
        )
        .await,
        StatusCode::BAD_REQUEST
    );
    let spoof=serde_json::json!({"clinic_id":Uuid::new_v4(),"professional_id":Uuid::new_v4(),"service_id":Uuid::new_v4(),"starts_at":"2027-01-07T14:00:00Z","patient_id":Uuid::new_v4()}).to_string();
    assert_eq!(
        call(
            app(repo),
            Some(token(Some("patient-1"), ISSUER, AUDIENCE, 9999999999)),
            spoof
        )
        .await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn identity_persistence_errors_are_internal_and_do_not_book() {
    let repo = FakeRepo {
        user: Some(Uuid::new_v4()),
        mode: Some(Mode::IdentityPersistence),
        captured: Arc::new(Mutex::new(None)),
        captured_identity: Arc::new(Mutex::new(None)),
    };
    let response = app(repo.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/appointments")
                .header("content-type", "application/json")
                .header(
                    "authorization",
                    format!(
                        "Bearer {}",
                        token(Some("patient-1"), ISSUER, AUDIENCE, 9999999999)
                    ),
                )
                .body(Body::from(body()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let bytes = axum::body::to_bytes(response.into_body(), 16 * 1024)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("internal_error"));
    assert!(!text.contains("Persistence"));
    assert!(repo.captured.lock().unwrap().is_none());
}

#[tokio::test]
async fn service_conflict_and_internal_errors_are_mapped() {
    let base = FakeRepo {
        user: Some(Uuid::new_v4()),
        mode: Some(Mode::Conflict),
        captured: Arc::new(Mutex::new(None)),
        captured_identity: Arc::new(Mutex::new(None)),
    };
    let t = token(Some("p"), ISSUER, AUDIENCE, 9999999999);
    assert_eq!(
        call(app(base), Some(t.clone()), body()).await,
        StatusCode::CONFLICT
    );
    let internal = FakeRepo {
        user: Some(Uuid::new_v4()),
        mode: Some(Mode::Internal),
        captured: Arc::new(Mutex::new(None)),
        captured_identity: Arc::new(Mutex::new(None)),
    };
    let r = app(internal)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/appointments")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {t}"))
                .body(Body::from(body()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let bytes = axum::body::to_bytes(r.into_body(), 1024 * 16)
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("Internal"));
}

#[tokio::test]
async fn rejects_jwt_signed_with_algorithm_other_than_rs256() {
    let claims = serde_json::json!({
        "sub": "patient-1",
        "iss": ISSUER,
        "aud": AUDIENCE,
        "exp": 9999999999usize
    });
    let header = Header::new(Algorithm::HS384);
    let alternative_algorithm_token =
        encode(&header, &claims, &EncodingKey::from_secret(SECRET)).unwrap();
    let repo = FakeRepo {
        user: Some(Uuid::new_v4()),
        mode: None,
        captured: Arc::new(Mutex::new(None)),
        captured_identity: Arc::new(Mutex::new(None)),
    };

    assert_eq!(
        call(app(repo), Some(alternative_algorithm_token), body()).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn rejects_hs256_unknown_kid_bad_signature_and_id_tokens() {
    let repo = FakeRepo {
        user: Some(Uuid::new_v4()),
        mode: None,
        captured: Arc::new(Mutex::new(None)),
        captured_identity: Arc::new(Mutex::new(None)),
    };
    let claims = serde_json::json!({"sub":"patient-1","iss":ISSUER,"aud":AUDIENCE,"exp":9999999999usize,"typ":"Bearer"});
    let hs = encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(SECRET),
    )
    .unwrap();
    assert_eq!(
        call(app(repo.clone()), Some(hs), body()).await,
        StatusCode::UNAUTHORIZED
    );
    let mut unknown = Header::new(Algorithm::RS256);
    unknown.kid = Some("unknown".into());
    let unknown = encode(
        &unknown,
        &claims,
        &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap(),
    )
    .unwrap();
    assert_eq!(
        call(app(repo.clone()), Some(unknown), body()).await,
        StatusCode::UNAUTHORIZED
    );
    let mut id_header = Header::new(Algorithm::RS256);
    id_header.kid = Some("bookflow-static".into());
    let id = encode(&id_header, &serde_json::json!({"sub":"patient-1","iss":ISSUER,"aud":AUDIENCE,"exp":9999999999usize,"typ":"ID"}), &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap()).unwrap();
    assert_eq!(
        call(app(repo), Some(id), body()).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn rejects_rs256_token_signed_by_untrusted_key_without_invoking_identity_repository() {
    let repo = FakeRepo {
        user: Some(Uuid::new_v4()),
        mode: None,
        captured: Arc::new(Mutex::new(None)),
        captured_identity: Arc::new(Mutex::new(None)),
    };
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("bookflow-static".into());
    let token = encode(
        &header,
        &serde_json::json!({"sub":"patient-1","iss":ISSUER,"aud":AUDIENCE,"exp":9999999999usize,"typ":"Bearer"}),
        &EncodingKey::from_rsa_pem(UNTRUSTED_PRIVATE_KEY).unwrap(),
    ).unwrap();
    assert_eq!(
        call(app(repo.clone()), Some(token), body()).await,
        StatusCode::UNAUTHORIZED
    );
    assert!(repo.captured_identity.lock().unwrap().is_none());
}
