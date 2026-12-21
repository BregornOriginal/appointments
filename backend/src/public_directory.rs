use crate::{
    domain::{ProfessionalSummary, ServiceSummary},
    geographic::{LocalityId, ProvinceId, normalize_search_text},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const DEFAULT_DIRECTORY_LIMIT: u16 = 50;
pub const MAX_DIRECTORY_LIMIT: u16 = 100;
pub const MAX_CURSOR_LENGTH: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PublicDirectoryValidationError {
    #[error("directory limit must be between 1 and 100")]
    InvalidLimit,
    #[error("directory name filter must not be blank")]
    BlankName,
    #[error("directory cursor has an invalid shape")]
    InvalidCursor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicDirectoryCursor(String);

impl PublicDirectoryCursor {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for PublicDirectoryCursor {
    type Error = PublicDirectoryValidationError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        if value.is_empty()
            || value.len() > MAX_CURSOR_LENGTH
            || !value.is_ascii()
            || value.chars().any(char::is_control)
        {
            return Err(PublicDirectoryValidationError::InvalidCursor);
        }
        Ok(Self(value.to_owned()))
    }
}

impl TryFrom<String> for PublicDirectoryCursor {
    type Error = PublicDirectoryValidationError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_from(value.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicDirectoryQuery {
    name: Option<String>,
    province: Option<ProvinceId>,
    locality: Option<LocalityId>,
    limit: u16,
    cursor: Option<PublicDirectoryCursor>,
}

impl PublicDirectoryQuery {
    pub fn new(
        name: Option<&str>,
        province: Option<ProvinceId>,
        locality: Option<LocalityId>,
        limit: Option<u16>,
        cursor: Option<PublicDirectoryCursor>,
    ) -> Result<Self, PublicDirectoryValidationError> {
        let limit = limit.unwrap_or(DEFAULT_DIRECTORY_LIMIT);
        if !(1..=MAX_DIRECTORY_LIMIT).contains(&limit) {
            return Err(PublicDirectoryValidationError::InvalidLimit);
        }
        let name = match name {
            Some(value) => {
                let normalized = normalize_search_text(value);
                if normalized.is_empty() {
                    return Err(PublicDirectoryValidationError::BlankName);
                }
                Some(normalized)
            }
            None => None,
        };
        Ok(Self {
            name,
            province,
            locality,
            limit,
            cursor,
        })
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn province(&self) -> Option<&ProvinceId> {
        self.province.as_ref()
    }

    pub fn locality(&self) -> Option<&LocalityId> {
        self.locality.as_ref()
    }

    pub fn limit(&self) -> u16 {
        self.limit
    }

    pub fn cursor(&self) -> Option<&PublicDirectoryCursor> {
        self.cursor.as_ref()
    }
}

pub(crate) fn encode_directory_cursor(
    query: &PublicDirectoryQuery,
    normalized_name: &str,
    id: Uuid,
) -> Result<PublicDirectoryCursor, PublicDirectoryValidationError> {
    PublicDirectoryCursor::try_from(format!(
        "v1:{}:{}:{}",
        query_signature(query),
        hex_encode(normalized_name.as_bytes()),
        id
    ))
}

pub(crate) fn decode_directory_cursor(
    query: &PublicDirectoryQuery,
    cursor: &PublicDirectoryCursor,
) -> Result<(String, Uuid), PublicDirectoryValidationError> {
    let mut parts = cursor.as_str().split(':');
    let version = parts.next();
    let signature = parts.next();
    let encoded_name = parts.next();
    let id = parts.next();
    if version != Some("v1")
        || signature != Some(query_signature(query).as_str())
        || parts.next().is_some()
    {
        return Err(PublicDirectoryValidationError::InvalidCursor);
    }
    let encoded_name = encoded_name.ok_or(PublicDirectoryValidationError::InvalidCursor)?;
    let id = id
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or(PublicDirectoryValidationError::InvalidCursor)?;
    let bytes = hex_decode(encoded_name).ok_or(PublicDirectoryValidationError::InvalidCursor)?;
    let name =
        String::from_utf8(bytes).map_err(|_| PublicDirectoryValidationError::InvalidCursor)?;
    Ok((name, id))
}

fn query_signature(query: &PublicDirectoryQuery) -> String {
    let canonical = format!(
        "name={}\0province={}\0locality={}",
        query.name().unwrap_or_default(),
        query.province().map(ProvinceId::as_str).unwrap_or_default(),
        query.locality().map(LocalityId::as_str).unwrap_or_default()
    );
    Sha256::digest(canonical.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn hex_decode(value: &str) -> Option<Vec<u8>> {
    let bytes = value.as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    bytes
        .chunks_exact(2)
        .map(|pair| {
            let high = hex_digit(pair[0])?;
            let low = hex_digit(pair[1])?;
            Some((high << 4) | low)
        })
        .collect()
}

fn hex_digit(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicClinicProfile {
    pub province: Option<String>,
    pub locality: Option<String>,
    pub address_line: Option<String>,
    pub postal_code: Option<String>,
    pub website_url: Option<String>,
    pub short_description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicClinicSummary {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub timezone: String,
    pub province: Option<String>,
    pub locality: Option<String>,
    pub short_description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicClinicPage {
    pub items: Vec<PublicClinicSummary>,
    pub next_cursor: Option<PublicDirectoryCursor>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicClinicDetail {
    pub summary: PublicClinicSummary,
    pub profile: Option<PublicClinicProfile>,
    pub professionals: Vec<ProfessionalSummary>,
    pub services: Vec<ServiceSummary>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geographic::{LocalityId, ProvinceId};
    use serde_json::json;
    use uuid::Uuid;

    #[test]
    fn defaults_to_fifty_and_rejects_more_than_one_hundred() {
        let query = PublicDirectoryQuery::new(None, None, None, None, None).unwrap();
        assert_eq!(query.limit(), DEFAULT_DIRECTORY_LIMIT);

        assert_eq!(
            PublicDirectoryQuery::new(None, None, None, Some(1), None)
                .unwrap()
                .limit(),
            1
        );
        assert_eq!(
            PublicDirectoryQuery::new(None, None, None, Some(100), None)
                .unwrap()
                .limit(),
            100
        );

        assert!(matches!(
            PublicDirectoryQuery::new(None, None, None, Some(MAX_DIRECTORY_LIMIT + 1), None),
            Err(PublicDirectoryValidationError::InvalidLimit)
        ));
    }

    #[test]
    fn rejects_zero_limit() {
        assert!(matches!(
            PublicDirectoryQuery::new(None, None, None, Some(0), None),
            Err(PublicDirectoryValidationError::InvalidLimit)
        ));
    }

    #[test]
    fn normalizes_name_with_the_existing_search_policy() {
        let query =
            PublicDirectoryQuery::new(Some("  CÓRDOBA  ÑANDÚ "), None, None, None, None).unwrap();
        assert_eq!(query.name(), Some("cordoba ñandu"));
    }

    #[test]
    fn rejects_blank_name_after_normalization() {
        assert!(matches!(
            PublicDirectoryQuery::new(Some("  \t "), None, None, None, None),
            Err(PublicDirectoryValidationError::BlankName)
        ));
    }

    #[test]
    fn accepts_only_validated_geographic_ids() {
        let province = ProvinceId::try_new("02").unwrap();
        let locality = LocalityId::try_new("0001").unwrap();
        let query = PublicDirectoryQuery::new(
            None,
            Some(province.clone()),
            Some(locality.clone()),
            None,
            None,
        )
        .unwrap();
        assert_eq!(query.province(), Some(&province));
        assert_eq!(query.locality(), Some(&locality));
    }

    #[test]
    fn cursor_is_opaque_but_has_a_bounded_safe_shape() {
        let cursor = PublicDirectoryCursor::try_from("opaque|value").unwrap();
        assert_eq!(cursor.as_str(), "opaque|value");
        assert!(PublicDirectoryCursor::try_from("").is_err());
        assert!(PublicDirectoryCursor::try_from("bad\nvalue").is_err());
        assert!(PublicDirectoryCursor::try_from("💥").is_err());
        assert!(PublicDirectoryCursor::try_from("x".repeat(MAX_CURSOR_LENGTH + 1)).is_err());
    }

    #[test]
    fn cursor_round_trip_rejects_malformed_hex_utf8_and_oversized_values() {
        let query = PublicDirectoryQuery::new(Some("CÓRDOBA"), None, None, None, None).unwrap();
        let id = Uuid::nil();
        let cursor = encode_directory_cursor(&query, "ñandu", id).unwrap();
        assert!(cursor.as_str().len() <= MAX_CURSOR_LENGTH);
        assert_eq!(
            decode_directory_cursor(&query, &cursor).unwrap(),
            ("ñandu".into(), id)
        );

        for encoded_name in ["zz", "f", "ff"] {
            let mut parts = cursor
                .as_str()
                .split(':')
                .map(str::to_owned)
                .collect::<Vec<_>>();
            parts[2] = encoded_name.into();
            let malformed = PublicDirectoryCursor::try_from(parts.join(":")).unwrap();
            assert!(decode_directory_cursor(&query, &malformed).is_err());
        }
        assert!(encode_directory_cursor(&query, &"x".repeat(300), id).is_err());
    }

    #[test]
    fn detail_serializes_exact_existing_projection_with_absent_profile() {
        let clinic_id = Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap();
        let professional_id = Uuid::parse_str("00000000-0000-0000-0000-000000000002").unwrap();
        let service_id = Uuid::parse_str("00000000-0000-0000-0000-000000000003").unwrap();
        let summary = PublicClinicSummary {
            id: clinic_id,
            slug: "clinic".into(),
            name: "Clinic".into(),
            timezone: "UTC".into(),
            province: None,
            locality: None,
            short_description: None,
        };
        let detail = PublicClinicDetail {
            summary,
            profile: None,
            professionals: vec![ProfessionalSummary {
                id: professional_id,
                display_name: "Dr. Ada".into(),
                service_ids: vec![service_id],
            }],
            services: vec![ServiceSummary {
                id: service_id,
                name: "Consultation".into(),
                duration_minutes: 30,
                price_cents: 5000,
            }],
        };
        assert_eq!(
            serde_json::to_value(detail).unwrap(),
            json!({
                "summary": {
                    "id": clinic_id,
                    "slug": "clinic",
                    "name": "Clinic",
                    "timezone": "UTC",
                    "province": null,
                    "locality": null,
                    "short_description": null
                },
                "profile": null,
                "professionals": [{
                    "id": professional_id,
                    "display_name": "Dr. Ada",
                    "service_ids": [service_id]
                }],
                "services": [{
                    "id": service_id,
                    "name": "Consultation",
                    "duration_minutes": 30,
                    "price_cents": 5000
                }]
            })
        );
    }
}
