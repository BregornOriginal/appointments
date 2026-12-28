use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::FromRequestParts,
    http::{StatusCode, header::AUTHORIZATION, request::Parts},
    response::{IntoResponse, Response},
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde::{Deserialize, Serialize};

use crate::identity::{ExternalIdentity, IdentityIssuer, IdentitySubject};

#[derive(Clone)]
pub struct AuthConfig {
    pub keys: Arc<HashMap<String, DecodingKey>>,
    pub issuer: String,
    pub audience: String,
    pub discovery_url: String,
    pub provider: Option<Arc<JwksProvider>>,
    pub auth_allow_http: bool,
    pub auth_allowed_jwks_origin: Option<String>,
}

#[derive(Clone)]
pub struct JwksProvider {
    inner: Arc<ProviderInner>,
}
struct ProviderInner {
    client: reqwest::Client,
    discovery_url: String,
    issuer: String,
    refresh_lock: tokio::sync::Mutex<()>,
    allowed_jwks_origin: Option<String>,
    allow_http: bool,
    cache: Mutex<Cache>,
}
struct Cache {
    keys: HashMap<String, DecodingKey>,
    expires: Instant,
    last_refresh: Option<Instant>,
    last_result: Option<RefreshResult>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RefreshResult {
    Success,
    Failure,
}
#[derive(Debug)]
enum ProviderKeyError {
    UnknownKid,
    Unavailable,
    InvalidProvider,
}
#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    jwks_uri: String,
}
#[derive(Deserialize)]
struct Jwks {
    keys: Vec<Jwk>,
}
#[derive(Deserialize)]
struct Jwk {
    kty: String,
    n: String,
    e: String,
    kid: Option<String>,
    alg: Option<String>,
    #[serde(rename = "use")]
    use_: Option<String>,
    key_ops: Option<Vec<String>>,
}

impl JwksProvider {
    pub fn new(
        discovery_url: String,
        issuer: String,
        allow_http: bool,
        allowed_jwks_origin: Option<String>,
    ) -> Result<Self, String> {
        let parsed = reqwest::Url::parse(&discovery_url).map_err(|_| "invalid discovery URL")?;
        if parsed.scheme() != "https" && !(allow_http && parsed.scheme() == "http") {
            return Err("discovery URL must use HTTPS".to_owned());
        }
        if let Some(origin) = allowed_jwks_origin.as_deref() {
            let origin_url = reqwest::Url::parse(origin).map_err(|_| "invalid JWKS origin")?;
            if origin_url.path() != "/"
                || origin_url.query().is_some()
                || origin_url.fragment().is_some()
                || (origin_url.scheme() != "https"
                    && !(allow_http && origin_url.scheme() == "http"))
            {
                return Err("invalid JWKS origin".to_owned());
            }
        }
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "invalid HTTP client")?;
        Ok(Self {
            inner: Arc::new(ProviderInner {
                client,
                discovery_url,
                issuer,
                refresh_lock: tokio::sync::Mutex::new(()),
                allowed_jwks_origin,
                allow_http,
                cache: Mutex::new(Cache {
                    keys: HashMap::new(),
                    expires: Instant::now(),
                    last_refresh: None,
                    last_result: None,
                }),
            }),
        })
    }
    async fn keys(&self, kid: &str) -> Result<DecodingKey, ProviderKeyError> {
        {
            let c = self.inner.cache.lock().unwrap();
            if Instant::now() < c.expires {
                if let Some(key) = c.keys.get(kid) {
                    return Ok(key.clone());
                }
            }
        }
        let _refresh = self.inner.refresh_lock.lock().await;
        {
            let c = self.inner.cache.lock().unwrap();
            if Instant::now() < c.expires {
                if let Some(key) = c.keys.get(kid) {
                    return Ok(key.clone());
                }
            }
            if c.last_refresh
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            {
                return Err(match c.last_result {
                    Some(RefreshResult::Success) => ProviderKeyError::UnknownKid,
                    _ => ProviderKeyError::Unavailable,
                });
            }
        }
        self.begin_refresh();
        tracing::debug!(kid = %kid, "refreshing JWKS");
        let metadata: Discovery =
            match fetch_json(&self.inner.client, &self.inner.discovery_url).await {
                Ok(metadata) => metadata,
                Err(error) => {
                    self.record_refresh(RefreshResult::Failure);
                    return Err(error);
                }
            };
        if metadata.issuer != self.inner.issuer
            || !self.inner.allow_http
                && reqwest::Url::parse(&metadata.jwks_uri)
                    .ok()
                    .is_none_or(|url| url.scheme() != "https")
            || !same_origin(&self.inner.discovery_url, &metadata.jwks_uri)
                && !self
                    .inner
                    .allowed_jwks_origin
                    .as_deref()
                    .is_some_and(|origin| same_origin(origin, &metadata.jwks_uri))
        {
            self.record_refresh(RefreshResult::Failure);
            return Err(ProviderKeyError::InvalidProvider);
        }
        let jwks: Jwks = match fetch_json(&self.inner.client, &metadata.jwks_uri).await {
            Ok(jwks) => jwks,
            Err(error) => {
                self.record_refresh(RefreshResult::Failure);
                return Err(error);
            }
        };
        let mut next = HashMap::new();
        let mut duplicate = false;
        for key in jwks.keys {
            if key.kty == "RSA"
                && key.alg.as_deref() == Some("RS256")
                && key.use_.as_deref().unwrap_or("sig") == "sig"
                && key
                    .key_ops
                    .as_ref()
                    .is_none_or(|ops| ops.iter().any(|op| op == "verify"))
            {
                if let (Some(kid), Ok(decoded)) =
                    (key.kid, DecodingKey::from_rsa_components(&key.n, &key.e))
                {
                    if kid.is_empty() || next.insert(kid, decoded).is_some() {
                        duplicate = true;
                    }
                }
            }
        }
        if next.is_empty() || duplicate {
            self.record_refresh(RefreshResult::Failure);
            return Err(ProviderKeyError::InvalidProvider);
        }
        let result = next.get(kid).cloned();
        let mut c = self.inner.cache.lock().unwrap();
        c.keys = next;
        c.expires = Instant::now() + Duration::from_secs(300);
        c.last_refresh = Some(Instant::now());
        c.last_result = Some(RefreshResult::Success);
        result.ok_or(ProviderKeyError::UnknownKid)
    }
    fn record_refresh(&self, result: RefreshResult) {
        let mut c = self.inner.cache.lock().unwrap();
        c.last_refresh = Some(Instant::now());
        c.last_result = Some(result);
    }
    fn begin_refresh(&self) {
        let mut c = self.inner.cache.lock().unwrap();
        c.last_refresh = Some(Instant::now());
        c.last_result = None;
    }
}
async fn fetch_json<T: for<'de> Deserialize<'de>>(
    client: &reqwest::Client,
    url: &str,
) -> Result<T, ProviderKeyError> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| ProviderKeyError::Unavailable)?;
    let response = response
        .error_for_status()
        .map_err(|_| ProviderKeyError::Unavailable)?;
    response
        .json()
        .await
        .map_err(|_| ProviderKeyError::InvalidProvider)
}
fn same_origin(a: &str, b: &str) -> bool {
    reqwest::Url::parse(a)
        .ok()
        .zip(reqwest::Url::parse(b).ok())
        .is_some_and(|(x, y)| {
            x.scheme() == y.scheme()
                && x.host_str() == y.host_str()
                && x.port_or_known_default() == y.port_or_known_default()
        })
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub iss: String,
    pub aud: Audience,
    pub exp: usize,
    pub typ: String,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Audience {
    One(String),
    Many(Vec<String>),
}

#[derive(Clone)]
pub struct AuthenticatedIdentity {
    pub external: ExternalIdentity,
}

pub struct AuthRejection {
    status: StatusCode,
    code: &'static str,
    message: &'static str,
}

impl AuthRejection {
    fn unauthorized(code: &'static str, message: &'static str) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code,
            message,
        }
    }
}

impl IntoResponse for AuthRejection {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({
                "error": { "code": self.code, "message": self.message }
            })),
        )
            .into_response()
    }
}

impl<S> FromRequestParts<S> for AuthenticatedIdentity
where
    S: Send + Sync,
{
    type Rejection = AuthRejection;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let config = parts
            .extensions
            .get::<AuthConfig>()
            .cloned()
            .ok_or_else(|| {
                AuthRejection::unauthorized(
                    "authentication_unavailable",
                    "Authentication is unavailable",
                )
            })?;
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| {
                AuthRejection::unauthorized("authentication_required", "Authentication is required")
            })?;
        let token = header
            .strip_prefix("Bearer ")
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
            })?;
        validate_access_token(token, &config).await
    }
}

/// Shared HTTP/CLI access-token policy; callers receive only the resolved external identity.
pub async fn validate_access_token(
    token: &str,
    config: &AuthConfig,
) -> Result<AuthenticatedIdentity, AuthRejection> {
    if token.len() > 8192 {
        return Err(AuthRejection::unauthorized(
            "invalid_credentials",
            "Credentials are invalid",
        ));
    }
    let header = jsonwebtoken::decode_header(token).map_err(|_| {
        AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
    })?;
    if header.alg != Algorithm::RS256 {
        return Err(AuthRejection::unauthorized(
            "invalid_credentials",
            "Credentials are invalid",
        ));
    }
    let kid = header.kid.ok_or_else(|| {
        AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
    })?;
    let key = if let Some(key) = config.keys.get(&kid) {
        key.clone()
    } else if let Some(provider) = config.provider.as_ref() {
        provider.keys(&kid).await.map_err(|error| match error {
            ProviderKeyError::UnknownKid => {
                AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
            }
            ProviderKeyError::Unavailable | ProviderKeyError::InvalidProvider => AuthRejection {
                status: StatusCode::SERVICE_UNAVAILABLE,
                code: "authentication_unavailable",
                message: "Authentication provider is unavailable",
            },
        })?
    } else {
        return Err(AuthRejection::unauthorized(
            "invalid_credentials",
            "Credentials are invalid",
        ));
    };
    let mut validation = Validation::new(Algorithm::RS256);
    validation.leeway = 30;
    validation.iss = Some(std::collections::HashSet::from([config.issuer.clone()]));
    validation.aud = Some(std::collections::HashSet::from([config.audience.clone()]));
    let token = decode::<Claims>(token, &key, &validation).map_err(|_| {
        AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
    })?;
    if token.claims.typ != "Bearer" {
        return Err(AuthRejection::unauthorized(
            "invalid_credentials",
            "Credentials are invalid",
        ));
    }
    let issuer = IdentityIssuer::try_from(token.claims.iss.as_str()).map_err(|_| {
        AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
    })?;
    let subject = IdentitySubject::try_from(token.claims.sub.as_str()).map_err(|_| {
        AuthRejection::unauthorized("invalid_credentials", "Credentials are invalid")
    })?;
    Ok(AuthenticatedIdentity {
        external: ExternalIdentity::new(issuer, subject),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, extract::State, http::StatusCode, response::Redirect, routing::get};
    use jsonwebtoken::{EncodingKey, Header, Validation, decode, encode};
    use std::sync::{
        Mutex as StdMutex,
        atomic::{AtomicUsize, Ordering},
    };

    const N: &str = "mqWJZL-fCNuS8fClm4fxnmlq_Uii9-AANcJ-NIgCZMQlO2kjzSot8AOxE3dvnsyBRtzrSuyyx0AFWfjLyQgefb0FzPc5PLoXTRXJybBVdVaCwvhDy0g37o8lxWnTVNXb1vMYU3mOnATjMrV38L2TbAdhmLXIRXf_Y1Tz1IHMaTJVKHBYYE1scAk1CQ7ANkNARaQYEYT2CgBimF7XRh5km_6vdZjyf-Yw2SqBK0nEUY3Ljd8Tk1pwXZNKNSeIGdo8w4_-_apfUKjWlZM-17FaJY_BAuk5TjoW-oQ6HB86Qxs1uchi3esBVDMswVfk1sADFlj3rxqCZFG8rtywHYKwdw";
    const E: &str = "AQAB";
    const SECOND_N: &str = "09Zhdt9cMI7k3XtLWwU-I0nQN2q64dQ86Aul1X868fp86VsvzqoMDaM84_alIqeBbweTlwYaVqeqyVlE1J7DUZY2Al0eAYYBfRnZ7l4BpcShf9eQqkToUTkTAEEwxvZ6bYGZc3SEsM8XG03wlX-GhW5ZM6ctjvoUuI7PGf6AGC9CbjBVLrINX8PUxHgZABmBxw_-T19whJ80lGYd4_m82x3c7R1BFjJkhUUsZTVyaWxiJttFOBIbEk7nW0MNokkHLHytjQDrnorqZIEnaVX7M16BQt-4dDx3dmEMAoD4WJ8YRCTKM2xqsutcMcuYUeRd5HKItUH5fbYGLlThZuvJAQ";
    const PRIVATE: &[u8] = include_bytes!("../tests/fixtures/rs256-test-private.pem");
    fn jwks(kids: &[&str]) -> String {
        serde_json::json!({"keys": kids.iter().map(|kid| serde_json::json!({"kty":"RSA","n":N,"e":E,"kid":kid,"alg":"RS256","use":"sig"})).collect::<Vec<_>>()}).to_string()
    }

    #[derive(Clone)]
    struct DynamicState {
        issuer: Arc<StdMutex<String>>,
        jwks_url: String,
        jwks: Arc<StdMutex<String>>,
        discovery_requests: Arc<AtomicUsize>,
        jwks_requests: Arc<AtomicUsize>,
        discovery_status: Arc<StdMutex<StatusCode>>,
        jwks_status: Arc<StdMutex<StatusCode>>,
    }

    async fn dynamic_discovery(
        State(s): State<DynamicState>,
    ) -> (StatusCode, Json<serde_json::Value>) {
        s.discovery_requests.fetch_add(1, Ordering::SeqCst);
        let status = *s.discovery_status.lock().unwrap();
        let issuer = s.issuer.lock().unwrap().clone();
        (
            status,
            Json(serde_json::json!({"issuer": issuer, "jwks_uri": s.jwks_url})),
        )
    }

    async fn dynamic_keys(State(s): State<DynamicState>) -> (StatusCode, String) {
        s.jwks_requests.fetch_add(1, Ordering::SeqCst);
        let status = *s.jwks_status.lock().unwrap();
        let body = s.jwks.lock().unwrap().clone();
        (status, body)
    }

    async fn dynamic_provider() -> (JwksProvider, DynamicState, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = DynamicState {
            issuer: Arc::new(StdMutex::new("http://issuer.test".into())),
            jwks_url: format!("http://{addr}/jwks"),
            jwks: Arc::new(StdMutex::new(jwks(&["k1"]))),
            discovery_requests: Arc::new(AtomicUsize::new(0)),
            jwks_requests: Arc::new(AtomicUsize::new(0)),
            discovery_status: Arc::new(StdMutex::new(StatusCode::OK)),
            jwks_status: Arc::new(StdMutex::new(StatusCode::OK)),
        };
        let discovery = format!("http://{addr}/discovery");
        let app = Router::new()
            .route("/discovery", get(dynamic_discovery))
            .route("/jwks", get(dynamic_keys))
            .with_state(state.clone());
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (
            JwksProvider::new(discovery, "http://issuer.test".into(), true, None).unwrap(),
            state,
            handle,
        )
    }

    async fn provider(
        jwks: String,
        discovery_count: Arc<AtomicUsize>,
        jwks_count: Arc<AtomicUsize>,
    ) -> (JwksProvider, tokio::task::JoinHandle<()>) {
        let issuer = "http://issuer.test";
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let discovery_url = format!("http://{addr}/discovery");
        let metadata =
            serde_json::json!({"issuer":issuer,"jwks_uri":format!("http://{addr}/jwks")})
                .to_string();
        let app = Router::new()
            .route(
                "/discovery",
                get({
                    let c = discovery_count.clone();
                    let body = metadata;
                    move || {
                        c.fetch_add(1, Ordering::SeqCst);
                        let body = body.clone();
                        async move { body }
                    }
                }),
            )
            .route(
                "/jwks",
                get({
                    let c = jwks_count.clone();
                    move || {
                        c.fetch_add(1, Ordering::SeqCst);
                        let body = jwks.clone();
                        async move { body }
                    }
                }),
            );
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let p = JwksProvider::new(discovery_url, issuer.into(), true, None).unwrap();
        (p, handle)
    }

    #[tokio::test]
    async fn jwks_provider_fetches_valid_keys_and_caches_them() {
        let dc = Arc::new(AtomicUsize::new(0));
        let kc = Arc::new(AtomicUsize::new(0));
        let (p, h) = provider(jwks(&["k1"]), dc.clone(), kc.clone()).await;
        let _key = p.keys("k1").await.unwrap();
        assert!(matches!(
            p.keys("missing").await,
            Err(ProviderKeyError::UnknownKid)
        ));
        assert_eq!(dc.load(Ordering::SeqCst), 1);
        assert_eq!(kc.load(Ordering::SeqCst), 1);
        h.abort();
    }

    #[tokio::test]
    async fn jwks_provider_rejects_duplicate_keys_and_bad_issuer() {
        let dc = Arc::new(AtomicUsize::new(0));
        let kc = Arc::new(AtomicUsize::new(0));
        let (p, h) = provider(jwks(&["k1", "k1"]), dc.clone(), kc.clone()).await;
        assert!(matches!(
            p.keys("k1").await,
            Err(ProviderKeyError::InvalidProvider)
        ));
        h.abort();
        assert!(
            JwksProvider::new("http://127.0.0.1:1".into(), "issuer".into(), false, None).is_err()
        );
    }

    #[tokio::test]
    async fn concurrent_unknown_kids_share_one_refresh() {
        let dc = Arc::new(AtomicUsize::new(0));
        let kc = Arc::new(AtomicUsize::new(0));
        let (p, h) = provider(jwks(&["k1"]), dc.clone(), kc.clone()).await;
        let mut tasks = Vec::new();
        for _ in 0..8 {
            let p = p.clone();
            tasks.push(tokio::spawn(async move { p.keys("missing").await }));
        }
        for task in tasks {
            assert!(matches!(
                task.await.unwrap(),
                Err(ProviderKeyError::UnknownKid)
            ));
        }
        assert_eq!(dc.load(Ordering::SeqCst), 1);
        assert_eq!(kc.load(Ordering::SeqCst), 1);
        h.abort();
    }

    #[tokio::test]
    async fn dynamic_provider_rotates_and_validates_array_audience() {
        let (p, state, h) = dynamic_provider().await;
        let token = encode(&Header { kid: Some("k1".into()), ..Header::new(Algorithm::RS256) }, &serde_json::json!({"sub":"patient","iss":"http://issuer.test","aud":["bookflow-api","other"],"exp":4102444800usize,"typ":"Bearer"}), &EncodingKey::from_rsa_pem(PRIVATE).unwrap()).unwrap();
        let key = p.keys("k1").await.unwrap();
        let mut validation = Validation::new(Algorithm::RS256);
        validation.aud = Some(["bookflow-api".into()].into_iter().collect());
        assert!(decode::<Claims>(&token, &key, &validation).is_ok());
        *state.jwks.lock().unwrap() = jwks(&["k2"]);
        {
            let mut cache = p.inner.cache.lock().unwrap();
            cache.expires = Instant::now() - Duration::from_secs(1);
            cache.last_refresh = Some(Instant::now() - Duration::from_secs(2));
        }
        assert!(p.keys("k2").await.is_ok());
        assert_eq!(state.discovery_requests.load(Ordering::SeqCst), 2);
        h.abort();
    }

    #[tokio::test]
    async fn dynamic_provider_accepts_rotation_to_a_distinct_rsa_key() {
        let (p, state, h) = dynamic_provider().await;
        p.keys("k1").await.unwrap();
        *state.jwks.lock().unwrap() = serde_json::json!({"keys":[{"kty":"RSA","n":SECOND_N,"e":E,"kid":"k2","alg":"RS256","use":"sig"}]}).to_string();
        {
            let mut cache = p.inner.cache.lock().unwrap();
            cache.expires = Instant::now() - Duration::from_secs(1);
            cache.last_refresh = Some(Instant::now() - Duration::from_secs(2));
        }
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("k2".into());
        let token = encode(&header, &serde_json::json!({"sub":"patient","iss":"http://issuer.test","aud":"bookflow-api","exp":4102444800usize,"typ":"Bearer"}), &EncodingKey::from_rsa_pem(include_bytes!("../tests/fixtures/rs256-untrusted-private.pem")).unwrap()).unwrap();
        let key = p.keys("k2").await.unwrap();
        let mut validation = Validation::new(Algorithm::RS256);
        validation.aud = Some(["bookflow-api".into()].into_iter().collect());
        let decoded = decode::<Claims>(&token, &key, &validation);
        assert!(decoded.is_ok(), "{decoded:?}");
        h.abort();
    }

    #[tokio::test]
    async fn dynamic_provider_rejects_bad_key_ops_and_preserves_cache() {
        let (p, state, h) = dynamic_provider().await;
        assert!(p.keys("k1").await.is_ok());
        *state.jwks.lock().unwrap() = serde_json::json!({"keys":[{"kty":"RSA","n":N,"e":E,"kid":"k1","alg":"RS256","key_ops":["encrypt"]}]}).to_string();
        {
            let mut cache = p.inner.cache.lock().unwrap();
            cache.expires = Instant::now() - Duration::from_secs(1);
            cache.last_refresh = Some(Instant::now() - Duration::from_secs(2));
        }
        assert!(matches!(
            p.keys("k1").await,
            Err(ProviderKeyError::InvalidProvider)
        ));
        assert!(p.inner.cache.lock().unwrap().keys.contains_key("k1"));
        h.abort();
    }

    #[tokio::test]
    async fn dynamic_provider_rejects_discovered_issuer_mismatch() {
        let (p, state, h) = dynamic_provider().await;
        *state.issuer.lock().unwrap() = "http://wrong-issuer.test".into();
        assert!(matches!(
            p.keys("k1").await,
            Err(ProviderKeyError::InvalidProvider)
        ));
        assert_eq!(state.jwks_requests.load(Ordering::SeqCst), 0);
        h.abort();
    }

    #[tokio::test]
    async fn dynamic_provider_rejects_redirects_and_invalid_jwks_origin() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = Router::new()
            .route(
                "/discovery",
                get(move || async move {
                    Json(serde_json::json!({
                        "issuer": "http://issuer.test",
                        "jwks_uri": format!("http://127.0.0.1:{}/jwks", addr.port())
                    }))
                }),
            )
            .route(
                "/jwks",
                get(|| async { Redirect::temporary("http://example.test/jwks") }),
            );
        let h = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let p = JwksProvider::new(
            format!("http://127.0.0.1:{}/discovery", addr.port()),
            "http://issuer.test".into(),
            true,
            None,
        )
        .unwrap();
        assert!(matches!(
            p.keys("k1").await,
            Err(ProviderKeyError::Unavailable | ProviderKeyError::InvalidProvider)
        ));
        assert!(
            JwksProvider::new(
                format!("http://127.0.0.1:{}/discovery", addr.port()),
                "http://issuer.test".into(),
                true,
                Some(format!("http://127.0.0.1:{}/not-an-origin", addr.port())),
            )
            .is_err()
        );
        h.abort();
    }

    #[tokio::test]
    async fn refresh_cancellation_releases_the_provider_lock() {
        let (p, _state, h) = dynamic_provider().await;
        let task = tokio::spawn({
            let p = p.clone();
            async move { p.keys("missing").await }
        });
        task.abort();
        let _ = task.await;
        assert!(p.keys("k1").await.is_ok());
        h.abort();
    }

    #[tokio::test]
    async fn dynamic_provider_rejects_issuer_and_http_failures_are_limited() {
        let (p, state, h) = dynamic_provider().await;
        *state.discovery_status.lock().unwrap() = StatusCode::INTERNAL_SERVER_ERROR;
        assert!(matches!(
            p.keys("k1").await,
            Err(ProviderKeyError::Unavailable)
        ));
        assert!(matches!(
            p.keys("k1").await,
            Err(ProviderKeyError::Unavailable)
        ));
        assert_eq!(state.discovery_requests.load(Ordering::SeqCst), 1);
        h.abort();
    }
}
