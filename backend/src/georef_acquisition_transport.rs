//! Bounded, explicit HTTPS acquisition for the controlled T-008 producer.
//!
//! This module is deliberately outside the BookFlow runtime and never issues
//! approval capabilities or writes to the database.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, LOCATION};
use sha2::{Digest, Sha256};

use crate::georef_acquisition::{AcquisitionPolicy, ArtifactRole};

const MAX_RESPONSE_HEADER_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AcquisitionFailure {
    #[error("client construction failed: {0}")]
    Client(String),
    #[error("request failed for {role:?}: {detail}")]
    Request { role: ArtifactRole, detail: String },
    #[error("redirect rejected for {role:?}: {detail}")]
    Redirect { role: ArtifactRole, detail: String },
    #[error("response rejected for {role:?}: {detail}")]
    Response { role: ArtifactRole, detail: String },
    #[error("body limit exceeded for {role:?}")]
    BodyLimit { role: ArtifactRole },
    #[error("acquisition deadline expired for {role:?}")]
    Deadline { role: ArtifactRole },
    #[error("body read failed for {role:?}: {detail}")]
    Body { role: ArtifactRole, detail: String },
    #[error("source policy rejected for {role:?}: {detail}")]
    SourcePolicy { role: ArtifactRole, detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcquiredArtifact {
    pub role: ArtifactRole,
    pub requested_url: String,
    pub final_url: String,
    pub redirect_chain: Vec<String>,
    pub retrieved_at: String,
    pub status: u16,
    pub content_type: String,
    pub content_length: Option<u64>,
    pub response_headers: BTreeMap<String, String>,
    pub bytes: Vec<u8>,
    pub sha256: String,
}

pub struct HttpsAcquisition {
    policy: AcquisitionPolicy,
    client: reqwest::Client,
}

impl HttpsAcquisition {
    pub fn new(policy: AcquisitionPolicy) -> Result<Self, AcquisitionFailure> {
        Self::build(policy, None)
    }

    #[cfg(test)]
    pub(crate) fn new_with_test_root(
        policy: AcquisitionPolicy,
        root: reqwest::Certificate,
    ) -> Result<Self, AcquisitionFailure> {
        Self::build(policy, Some(root))
    }

    fn build(
        policy: AcquisitionPolicy,
        root: Option<reqwest::Certificate>,
    ) -> Result<Self, AcquisitionFailure> {
        let mut builder = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(
                policy.limits().connection_timeout_seconds(),
            ))
            .read_timeout(Duration::from_secs(
                policy.limits().inactivity_timeout_seconds(),
            ))
            .timeout(Duration::from_secs(
                policy.limits().total_deadline_seconds(),
            ));
        if let Some(root) = root {
            builder = builder.add_root_certificate(root);
        }
        let client = builder
            .build()
            .map_err(|error| AcquisitionFailure::Client(error.to_string()))?;
        Ok(Self { policy, client })
    }

    pub async fn acquire(&self) -> Result<[AcquiredArtifact; 2], AcquisitionFailure> {
        let deadline =
            Instant::now() + Duration::from_secs(self.policy.limits().total_deadline_seconds());
        let mut combined = 0usize;
        let provinces = self
            .acquire_one(ArtifactRole::Provinces, deadline, &mut combined)
            .await?;
        let localities = self
            .acquire_one(ArtifactRole::Localities, deadline, &mut combined)
            .await?;
        Ok([provinces, localities])
    }

    async fn acquire_one(
        &self,
        role: ArtifactRole,
        deadline: Instant,
        combined: &mut usize,
    ) -> Result<AcquiredArtifact, AcquisitionFailure> {
        let requested_url = self.policy.source_url(role);
        let mut url = requested_url.clone();
        let mut chain = vec![url.clone()];
        let max_bytes = match role {
            ArtifactRole::Provinces => self.policy.limits().provinces_bytes(),
            ArtifactRole::Localities => self.policy.limits().localities_bytes(),
        };
        let response = loop {
            if Instant::now() >= deadline {
                return Err(AcquisitionFailure::Deadline { role });
            }
            self.policy.validate_source(&url, role).map_err(|error| {
                AcquisitionFailure::SourcePolicy {
                    role,
                    detail: error.to_string(),
                }
            })?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            let response = tokio::time::timeout(
                remaining,
                self.client
                    .get(&url)
                    .header(ACCEPT_ENCODING, "identity")
                    .send(),
            )
            .await
            .map_err(|_| AcquisitionFailure::Deadline { role })?
            .map_err(|error| {
                if error.is_timeout() {
                    AcquisitionFailure::Deadline { role }
                } else {
                    AcquisitionFailure::Request {
                        role,
                        detail: format!("{error:?}"),
                    }
                }
            })?;
            validate_transport_headers(&response, role)?;
            if response.status().is_redirection() {
                let status = response.status().as_u16();
                let current_url = url.clone();
                if chain.len() > usize::from(self.policy.limits().max_redirects()) {
                    return Err(AcquisitionFailure::Redirect {
                        role,
                        detail: format!(
                            "status={status}; current_url={current_url}; observed_location=<not-read>; resolved_target=<unavailable>; reason=maximum redirect count exceeded"
                        ),
                    });
                }
                let location = response.headers().get(LOCATION).ok_or_else(|| {
                    AcquisitionFailure::Redirect {
                        role,
                        detail: format!(
                            "status={status}; current_url={current_url}; observed_location=<missing>; resolved_target=<unavailable>; reason=redirect lacks Location"
                        ),
                    }
                })?;
                let next = location
                    .to_str()
                    .map_err(|_| AcquisitionFailure::Redirect {
                        role,
                        detail: format!(
                            "status={status}; current_url={current_url}; observed_location=<invalid-utf8>; resolved_target=<unavailable>; reason=redirect Location is not valid UTF-8"
                        ),
                    })?;
                let observed_location = next.to_string();
                let next = reqwest::Url::parse(next).or_else(|_| {
                    reqwest::Url::parse(&current_url).and_then(|base| base.join(next))
                }).map_err(|error| {
                    AcquisitionFailure::Redirect {
                        role,
                        detail: format!(
                            "status={status}; current_url={current_url}; observed_location={observed_location}; resolved_target=<unavailable>; reason=redirect target parse failed: {error}"
                        ),
                    }
                })?;
                let next = next.to_string();
                if chain.contains(&next) {
                    return Err(AcquisitionFailure::Redirect {
                        role,
                        detail: format!(
                            "status={status}; current_url={current_url}; observed_location={observed_location}; resolved_target={next}; reason=redirect loop detected"
                        ),
                    });
                }
                if let Err(error) = self.policy.validate_source(&next, role) {
                    return Err(AcquisitionFailure::Redirect {
                        role,
                        detail: format!(
                            "status={status}; current_url={current_url}; observed_location={observed_location}; resolved_target={next}; reason={error}"
                        ),
                    });
                }
                chain.push(next.clone());
                url = next;
                continue;
            }
            break response;
        };

        if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
            return Err(AcquisitionFailure::Response {
                role,
                detail: "partial content is not a complete acquisition".into(),
            });
        }
        if !response.status().is_success() {
            return Err(AcquisitionFailure::Response {
                role,
                detail: format!("unexpected HTTP status {}", response.status()),
            });
        }
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(|value| {
                value
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase()
            })
            .ok_or_else(|| AcquisitionFailure::Response {
                role,
                detail: "missing content type".into(),
            })?;
        if content_type != "application/json" {
            return Err(AcquisitionFailure::Response {
                role,
                detail: "expected application/json".into(),
            });
        }
        let content_length = response
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok());
        let mut response = response;
        let mut bytes = Vec::new();
        let mut hasher = Sha256::new();
        while let Some(chunk) = tokio::time::timeout(
            deadline.saturating_duration_since(Instant::now()),
            response.chunk(),
        )
        .await
        .map_err(|_| AcquisitionFailure::Deadline { role })?
        .map_err(|error| {
            if error.is_timeout() {
                AcquisitionFailure::Deadline { role }
            } else {
                AcquisitionFailure::Body {
                    role,
                    detail: error.to_string(),
                }
            }
        })? {
            let next_len = bytes
                .len()
                .checked_add(chunk.len())
                .ok_or(AcquisitionFailure::BodyLimit { role })?;
            let next_combined = combined
                .checked_add(chunk.len())
                .ok_or(AcquisitionFailure::BodyLimit { role })?;
            if next_len > max_bytes || next_combined > self.policy.limits().combined_bytes() {
                return Err(AcquisitionFailure::BodyLimit { role });
            }
            hasher.update(&chunk);
            bytes.extend_from_slice(&chunk);
            *combined = next_combined;
        }
        if content_length != Some(bytes.len() as u64) && content_length.is_some() {
            return Err(AcquisitionFailure::Response {
                role,
                detail: "Content-Length does not match streamed bytes".into(),
            });
        }
        let response_headers = response_headers(&response);
        Ok(AcquiredArtifact {
            role,
            requested_url,
            final_url: url,
            redirect_chain: chain,
            retrieved_at: chrono::Utc::now().to_rfc3339(),
            status: response.status().as_u16(),
            content_type,
            content_length,
            response_headers,
            bytes,
            sha256: hex_digest(hasher.finalize()),
        })
    }
}

fn validate_transport_headers(
    response: &reqwest::Response,
    role: ArtifactRole,
) -> Result<(), AcquisitionFailure> {
    let headers_size = response
        .headers()
        .iter()
        .map(|(name, value)| name.as_str().len() + value.as_bytes().len())
        .try_fold(0usize, usize::checked_add)
        .ok_or_else(|| AcquisitionFailure::Response {
            role,
            detail: "response headers overflow".into(),
        })?;
    if headers_size > MAX_RESPONSE_HEADER_BYTES {
        return Err(AcquisitionFailure::Response {
            role,
            detail: "response headers exceed bound".into(),
        });
    }
    if let Some(encoding) = response.headers().get(CONTENT_ENCODING) {
        if encoding != "identity" {
            return Err(AcquisitionFailure::Response {
                role,
                detail: "unsupported content encoding".into(),
            });
        }
    }
    Ok(())
}

fn response_headers(response: &reqwest::Response) -> BTreeMap<String, String> {
    response
        .headers()
        .iter()
        .filter_map(|(name, value)| {
            Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
        })
        .collect()
}

fn hex_digest(bytes: impl AsRef<[u8]>) -> String {
    bytes
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
#[path = "georef_acquisition_transport_acceptance.rs"]
mod acceptance;
