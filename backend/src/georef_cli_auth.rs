//! Restricted local CLI browser login. Tokens and PKCE material remain in memory.
use std::{sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{Query, State},
    http::StatusCode,
    routing::get,
};
use serde::Deserialize;
use sha2::Digest;
use tokio::sync::{Mutex, oneshot};
use uuid::Uuid;

use crate::{
    auth::{AuthConfig, AuthenticatedIdentity, validate_access_token},
    identity::{IdentityRepository, UserId},
};

pub const CALLBACK: &str = "http://127.0.0.1:18082/callback";
pub const CLIENT_ID: &str = "bookflow-georef-cli";
const CALLBACK_WAIT: Duration = Duration::from_secs(120);

fn token_exchange_client() -> Result<reqwest::Client, CliAuthError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| CliAuthError::Authentication)
}

fn token_endpoint(config: &AuthConfig) -> Result<reqwest::Url, CliAuthError> {
    let base = config
        .discovery_url
        .split_once("/.well-known/openid-configuration")
        .map(|(base, _)| base)
        .ok_or(CliAuthError::Authentication)?;
    let endpoint = reqwest::Url::parse(&format!("{base}/protocol/openid-connect/token"))
        .map_err(|_| CliAuthError::Authentication)?;
    if endpoint.scheme() == "http" && !config.auth_allow_http {
        return Err(CliAuthError::Authentication);
    }
    let allowed = config
        .auth_allowed_jwks_origin
        .as_deref()
        .and_then(|origin| reqwest::Url::parse(origin).ok())
        .ok_or(CliAuthError::Authentication)?;
    if endpoint.scheme() != allowed.scheme()
        || endpoint.host_str() != allowed.host_str()
        || endpoint.port_or_known_default() != allowed.port_or_known_default()
    {
        return Err(CliAuthError::Authentication);
    }
    Ok(endpoint)
}

#[derive(Debug, thiserror::Error)]
pub enum CliAuthError {
    #[error("CLI authentication is unavailable or invalid")]
    Authentication,
    #[error("operator has no existing BookFlow identity")]
    Unmapped,
}

#[derive(Debug, Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

#[derive(Clone)]
struct CallbackState {
    expected_state: String,
    sender: Arc<Mutex<Option<oneshot::Sender<String>>>>,
}

async fn callback(
    State(state): State<CallbackState>,
    Query(query): Query<CallbackQuery>,
) -> (StatusCode, &'static str) {
    if query.state.as_deref() != Some(state.expected_state.as_str())
        || query.code.as_deref().is_none_or(str::is_empty)
    {
        return (StatusCode::BAD_REQUEST, "Invalid callback");
    }
    let Some(sender) = state.sender.lock().await.take() else {
        return (StatusCode::CONFLICT, "Callback already used");
    };
    if sender.send(query.code.unwrap()).is_err() {
        return (StatusCode::GONE, "Callback expired");
    }
    (
        StatusCode::OK,
        "Authentication received. Return to the CLI.",
    )
}

fn base64url(input: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut result = String::new();
    for chunk in input.chunks(3) {
        let n = ((chunk[0] as u32) << 16)
            | ((chunk.get(1).copied().unwrap_or(0) as u32) << 8)
            | chunk.get(2).copied().unwrap_or(0) as u32;
        result.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        result.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            result.push(ALPHABET[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            result.push(ALPHABET[(n & 63) as usize] as char);
        }
    }
    result
}

fn new_pkce() -> (String, String, String) {
    let state = Uuid::new_v4().to_string();
    let mut random = [0u8; 32];
    random[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    random[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    let verifier = base64url(&random);
    let challenge = base64url(&sha2::Sha256::digest(verifier.as_bytes()));
    (state, verifier, challenge)
}

/// Returns the URL for a host browser and a single-use receiver for its callback.
/// The caller must never log the returned URL because it contains the state value.
pub async fn authenticate(
    config: &AuthConfig,
    identity_repository: &dyn IdentityRepository,
    display_authorization_url: impl FnOnce(&str),
) -> Result<(AuthenticatedIdentity, UserId), CliAuthError> {
    let (csrf_state, verifier, challenge) = new_pkce();
    let listener = tokio::net::TcpListener::bind("0.0.0.0:18082")
        .await
        .map_err(|_| CliAuthError::Authentication)?;
    let (sender, receiver) = oneshot::channel();
    let callback_state = CallbackState {
        expected_state: csrf_state.clone(),
        sender: Arc::new(Mutex::new(Some(sender))),
    };
    let app = Router::new()
        .route("/callback", get(callback))
        .with_state(callback_state);
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await;
    });
    let mut authorization_url = reqwest::Url::parse(&format!(
        "{}/protocol/openid-connect/auth",
        config.issuer.trim_end_matches('/')
    ))
    .map_err(|_| CliAuthError::Authentication)?;
    authorization_url.query_pairs_mut().extend_pairs([
        ("client_id", CLIENT_ID),
        ("response_type", "code"),
        ("scope", "openid"),
        ("redirect_uri", CALLBACK),
        ("state", csrf_state.as_str()),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
    ]);
    display_authorization_url(authorization_url.as_str());
    let code = tokio::time::timeout(CALLBACK_WAIT, receiver)
        .await
        .map_err(|_| CliAuthError::Authentication)
        .and_then(|received| received.map_err(|_| CliAuthError::Authentication));
    let _ = shutdown_tx.send(());
    let mut server = server;
    if tokio::time::timeout(Duration::from_secs(3), &mut server)
        .await
        .is_err()
    {
        server.abort();
    }
    let code = code?;

    // The browser uses the public issuer; the container uses the configured
    // internal discovery origin. JWT validation still requires the public issuer.
    let token_url = token_endpoint(config)?;
    let mut form =
        reqwest::Url::parse("http://local.invalid/").map_err(|_| CliAuthError::Authentication)?;
    form.query_pairs_mut().extend_pairs([
        ("grant_type", "authorization_code"),
        ("client_id", CLIENT_ID),
        ("code", code.as_str()),
        ("redirect_uri", CALLBACK),
        ("code_verifier", verifier.as_str()),
    ]);
    let body = form.query().ok_or(CliAuthError::Authentication)?.to_owned();
    #[derive(Deserialize)]
    struct TokenResponse {
        access_token: String,
    }
    let client = token_exchange_client()?;
    let response = client
        .post(token_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|_| CliAuthError::Authentication)?;
    if !response.status().is_success() {
        return Err(CliAuthError::Authentication);
    }
    let token: TokenResponse = response
        .json()
        .await
        .map_err(|_| CliAuthError::Authentication)?;
    let identity = validate_access_token(&token.access_token, config)
        .await
        .map_err(|_| CliAuthError::Authentication)?;
    let user = identity_repository
        .find_user_id(&identity.external)
        .await
        .map_err(|_| CliAuthError::Authentication)?
        .ok_or(CliAuthError::Unmapped)?;
    Ok((identity, user))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::routing::post;

    use super::*;
    #[test]
    fn pkce_material_is_random_and_url_safe() {
        let first = new_pkce();
        let second = new_pkce();
        assert_ne!(first, second);
        assert_eq!(first.2.len(), 43);
        assert!(
            first
                .1
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        );
    }

    #[test]
    fn token_endpoint_requires_the_trusted_internal_origin_and_no_redirect_policy() {
        let config = AuthConfig {
            keys: Arc::new(std::collections::HashMap::new()),
            issuer: "http://localhost:8180/realms/bookflow-local".into(),
            audience: "bookflow-api".into(),
            discovery_url:
                "http://keycloak:8080/realms/bookflow-local/.well-known/openid-configuration".into(),
            provider: None,
            auth_allow_http: true,
            auth_allowed_jwks_origin: Some("http://keycloak:8080/".into()),
        };
        assert_eq!(
            token_endpoint(&config).unwrap().as_str(),
            "http://keycloak:8080/realms/bookflow-local/protocol/openid-connect/token"
        );
        let mut redirected = config.clone();
        redirected.discovery_url =
            "http://evil.invalid/realms/bookflow-local/.well-known/openid-configuration".into();
        assert!(token_endpoint(&redirected).is_err());
    }

    #[tokio::test]
    async fn token_exchange_does_not_follow_a_redirect_to_forward_code_or_verifier() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let token_requests = Arc::new(AtomicUsize::new(0));
        let redirect_requests = Arc::new(AtomicUsize::new(0));
        let app = Router::new()
            .route(
                "/token",
                post({
                    let token_requests = Arc::clone(&token_requests);
                    move || async move {
                        token_requests.fetch_add(1, Ordering::SeqCst);
                        (
                            StatusCode::TEMPORARY_REDIRECT,
                            [(axum::http::header::LOCATION, "/evil")],
                            "redirect",
                        )
                    }
                }),
            )
            .route(
                "/evil",
                post({
                    let redirect_requests = Arc::clone(&redirect_requests);
                    move || async move {
                        redirect_requests.fetch_add(1, Ordering::SeqCst);
                        StatusCode::OK
                    }
                }),
            );
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let response = token_exchange_client()
            .unwrap()
            .post(format!("http://{address}/token"))
            .body("code=one-time&code_verifier=secret")
            .send()
            .await
            .unwrap();
        assert_eq!(token_requests.load(Ordering::SeqCst), 1);
        assert_eq!(
            response.status().as_u16(),
            StatusCode::TEMPORARY_REDIRECT.as_u16()
        );
        assert_eq!(redirect_requests.load(Ordering::SeqCst), 0);
        server.abort();
        let _ = server.await;
    }

    #[tokio::test]
    async fn callback_rejects_wrong_state_and_replay() {
        let (sender, receiver) = oneshot::channel();
        let state = CallbackState {
            expected_state: "expected".into(),
            sender: Arc::new(Mutex::new(Some(sender))),
        };
        let wrong = callback(
            State(state.clone()),
            Query(CallbackQuery {
                code: Some("code".into()),
                state: Some("wrong".into()),
            }),
        )
        .await;
        assert_eq!(wrong.0, StatusCode::BAD_REQUEST);
        let accepted = callback(
            State(state.clone()),
            Query(CallbackQuery {
                code: Some("code".into()),
                state: Some("expected".into()),
            }),
        )
        .await;
        assert_eq!(accepted.0, StatusCode::OK);
        assert_eq!(receiver.await.unwrap(), "code");
        let replay = callback(
            State(state),
            Query(CallbackQuery {
                code: Some("code".into()),
                state: Some("expected".into()),
            }),
        )
        .await;
        assert_eq!(replay.0, StatusCode::CONFLICT);
    }
}
