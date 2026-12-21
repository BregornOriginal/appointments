use serde::Serialize;
use std::fmt;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
/// An immutable, validated province identifier.
///
/// ```compile_fail
/// use bookflow_backend::geographic::{LocalityId, ProvinceId};
/// fn needs_locality(_: LocalityId) {}
/// let province = ProvinceId::try_new("02").unwrap();
/// needs_locality(province);
/// ```
pub struct ProvinceId(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
/// An immutable, validated locality identifier.
///
/// ```compile_fail
/// use bookflow_backend::geographic::LocalityId;
/// let _invalid = LocalityId(String::from("02"));
/// ```
pub struct LocalityId(String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
/// A validated province whose fields cannot be mutated externally.
///
/// ```compile_fail
/// use bookflow_backend::geographic::{GeographicProvince, ProvinceId};
/// let mut province = GeographicProvince::try_new(ProvinceId::try_new("02").unwrap(), "Córdoba").unwrap();
/// province.name = String::from("invalid mutation");
/// ```
pub struct GeographicProvince {
    id: ProvinceId,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
/// A validated locality whose identity and references cannot be mutated externally.
///
/// ```compile_fail
/// use bookflow_backend::geographic::{GeographicLocality, LocalityId, ProvinceId};
/// let mut locality = GeographicLocality::try_new(LocalityId::try_new("1").unwrap(), ProvinceId::try_new("02").unwrap(), "A", None, None, "localidad", true).unwrap();
/// locality.province_id = ProvinceId::try_new("03").unwrap();
/// ```
pub struct GeographicLocality {
    id: LocalityId,
    province_id: ProvinceId,
    name: String,
    department_id: Option<String>,
    department_name: Option<String>,
    category: String,
    available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GeographicValidationError {
    #[error("geographic identifier must be a non-empty string")]
    EmptyIdentifier,
    #[error("geographic name must be non-empty")]
    EmptyName,
    #[error("geographic category must be non-empty")]
    EmptyCategory,
    #[error("invalid geographic reference")]
    InvalidReference,
}

impl ProvinceId {
    pub fn try_new(value: impl Into<String>) -> Result<Self, GeographicValidationError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(GeographicValidationError::EmptyIdentifier);
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl LocalityId {
    pub fn try_new(value: impl Into<String>) -> Result<Self, GeographicValidationError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(GeographicValidationError::EmptyIdentifier);
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl GeographicProvince {
    pub fn try_new(
        id: ProvinceId,
        name: impl Into<String>,
    ) -> Result<Self, GeographicValidationError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(GeographicValidationError::EmptyName);
        }
        Ok(Self { id, name })
    }

    pub fn id(&self) -> &ProvinceId {
        &self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl GeographicLocality {
    pub fn try_new(
        id: LocalityId,
        province_id: ProvinceId,
        name: impl Into<String>,
        department_id: Option<String>,
        department_name: Option<String>,
        category: impl Into<String>,
        available: bool,
    ) -> Result<Self, GeographicValidationError> {
        let name = name.into();
        let category = category.into();
        if name.trim().is_empty() {
            return Err(GeographicValidationError::EmptyName);
        }
        if category.trim().is_empty() {
            return Err(GeographicValidationError::EmptyCategory);
        }
        if department_id.is_some() != department_name.is_some()
            || department_id
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
            || department_name
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
        {
            return Err(GeographicValidationError::InvalidReference);
        }
        Ok(Self {
            id,
            province_id,
            name,
            department_id,
            department_name,
            category,
            available,
        })
    }

    pub fn id(&self) -> &LocalityId {
        &self.id
    }
    pub fn province_id(&self) -> &ProvinceId {
        &self.province_id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn department_id(&self) -> Option<&str> {
        self.department_id.as_deref()
    }
    pub fn department_name(&self) -> Option<&str> {
        self.department_name.as_deref()
    }
    pub fn category(&self) -> &str {
        &self.category
    }
    pub fn is_available(&self) -> bool {
        self.available
    }
}

impl fmt::Display for ProvinceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl fmt::Display for LocalityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn normalize_search_text(value: &str) -> String {
    let decomposed: Vec<char> = value.nfd().flat_map(char::to_lowercase).collect();
    let mut result = String::new();
    let mut index = 0;
    while index < decomposed.len() {
        let current = decomposed[index];
        if current.is_whitespace() {
            result.push(' ');
            index += 1;
            continue;
        }
        if is_combining_mark(current) {
            index += 1;
            continue;
        }
        let mut next = index + 1;
        let mut has_tilde = false;
        while next < decomposed.len() && is_combining_mark(decomposed[next]) {
            has_tilde |= decomposed[next] == '\u{0303}';
            next += 1;
        }
        result.push(if current == 'n' && has_tilde {
            'ñ'
        } else {
            fold_search_base(current)
        });
        index = next;
    }
    result.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn fold_search_base(value: char) -> char {
    match value {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ń' => 'n',
        value => value,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DirectoryProfileValidationError {
    #[error("{field} exceeds its maximum length")]
    TooLong { field: &'static str },
    #[error("{field} must not be blank")]
    Blank { field: &'static str },
    #[error("{field} contains a prohibited control character")]
    ControlCharacter { field: &'static str },
    #[error("website_url must be an absolute HTTP or HTTPS URL without credentials")]
    InvalidWebsite,
}

/// A validated public clinic profile with private invariant-bearing state.
///
/// ```compile_fail
/// use bookflow_backend::geographic::{ClinicDirectoryProfile, DirectoryProfileFields};
/// let mut profile = ClinicDirectoryProfile::try_new(
///     uuid::Uuid::nil(), None, DirectoryProfileFields::default(), chrono::Utc::now(),
/// ).unwrap();
/// profile.public_email = Some(String::from("bypass@example.com"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClinicDirectoryProfile {
    clinic_id: uuid::Uuid,
    locality_id: Option<LocalityId>,
    address_line: Option<String>,
    postal_code: Option<String>,
    public_phone: Option<String>,
    public_email: Option<String>,
    website_url: Option<String>,
    short_description: Option<String>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProtectedDirectoryProfile {
    pub locality_id: Option<String>,
    pub province_id: Option<String>,
    pub province: Option<String>,
    pub locality: Option<String>,
    pub address_line: Option<String>,
    pub postal_code: Option<String>,
    pub public_phone: Option<String>,
    pub public_email: Option<String>,
    pub website_url: Option<String>,
    pub short_description: Option<String>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryProfileReplacement {
    pub locality_id: Option<String>,
    pub fields: DirectoryProfileFields,
}

impl ClinicDirectoryProfile {
    pub fn try_new(
        clinic_id: uuid::Uuid,
        locality_id: Option<LocalityId>,
        fields: DirectoryProfileFields,
        updated_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<Self, DirectoryProfileValidationError> {
        Ok(Self {
            clinic_id,
            locality_id,
            address_line: clean(fields.address_line, "address_line", 250)?,
            postal_code: clean(fields.postal_code, "postal_code", 20)?,
            public_phone: clean(fields.public_phone, "public_phone", 50)?,
            public_email: clean(fields.public_email, "public_email", 254)?,
            website_url: validate_website(fields.website_url)?,
            short_description: clean(fields.short_description, "short_description", 1000)?,
            updated_at,
        })
    }
    pub fn is_empty(&self) -> bool {
        self.locality_id.is_none()
            && self.address_line.is_none()
            && self.postal_code.is_none()
            && self.public_phone.is_none()
            && self.public_email.is_none()
            && self.website_url.is_none()
            && self.short_description.is_none()
    }

    pub fn clinic_id(&self) -> uuid::Uuid {
        self.clinic_id
    }
    pub fn locality_id(&self) -> Option<&LocalityId> {
        self.locality_id.as_ref()
    }
    pub fn address_line(&self) -> Option<&str> {
        self.address_line.as_deref()
    }
    pub fn postal_code(&self) -> Option<&str> {
        self.postal_code.as_deref()
    }
    pub fn public_phone(&self) -> Option<&str> {
        self.public_phone.as_deref()
    }
    pub fn public_email(&self) -> Option<&str> {
        self.public_email.as_deref()
    }
    pub fn website_url(&self) -> Option<&str> {
        self.website_url.as_deref()
    }
    pub fn short_description(&self) -> Option<&str> {
        self.short_description.as_deref()
    }
    pub fn updated_at(&self) -> chrono::DateTime<chrono::Utc> {
        self.updated_at
    }
}

/// Untrusted persistence or request input for a directory profile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirectoryProfileFields {
    pub address_line: Option<String>,
    pub postal_code: Option<String>,
    pub public_phone: Option<String>,
    pub public_email: Option<String>,
    pub website_url: Option<String>,
    pub short_description: Option<String>,
}

fn clean(
    value: Option<String>,
    field: &'static str,
    max: usize,
) -> Result<Option<String>, DirectoryProfileValidationError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.trim().to_owned();
    if value.is_empty() {
        return Err(DirectoryProfileValidationError::Blank { field });
    }
    if value.chars().count() > max {
        return Err(DirectoryProfileValidationError::TooLong { field });
    }
    if value.chars().any(char::is_control) {
        return Err(DirectoryProfileValidationError::ControlCharacter { field });
    }
    Ok(Some(value))
}

fn validate_website(
    value: Option<String>,
) -> Result<Option<String>, DirectoryProfileValidationError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.trim().to_owned();
    if value.is_empty() {
        return Err(DirectoryProfileValidationError::Blank {
            field: "website_url",
        });
    }
    if value.chars().count() > 2048 || value.chars().any(char::is_control) {
        return Err(DirectoryProfileValidationError::InvalidWebsite);
    }
    let parsed =
        reqwest::Url::parse(&value).map_err(|_| DirectoryProfileValidationError::InvalidWebsite)?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || parsed.username() != ""
        || parsed.password().is_some()
    {
        return Err(DirectoryProfileValidationError::InvalidWebsite);
    }
    Ok(Some(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_leading_zero_ids_and_accents() {
        assert_eq!(ProvinceId::try_new("02").unwrap().as_str(), "02");
        assert_eq!(normalize_search_text(" Córdoba  Ñandú "), "cordoba ñandu");
    }

    #[test]
    fn normalization_handles_canonical_equivalence_and_protected_ene() {
        assert_eq!(
            normalize_search_text("ñ"),
            normalize_search_text("n\u{0303}")
        );
        assert_eq!(normalize_search_text("N\u{0303}"), "ñ");
        assert_eq!(normalize_search_text("n"), "n");
        assert_ne!(normalize_search_text("n"), normalize_search_text("ñ"));
        assert_eq!(normalize_search_text("n\u{0303}\u{0301}"), "ñ");
        assert_eq!(normalize_search_text("n\u{0301}"), "n");
    }

    #[test]
    fn normalization_is_accent_insensitive_and_idempotent() {
        let value = "  Ávila\u{00a0}\t  Übeda  ";
        let normalized = normalize_search_text(value);
        assert_eq!(normalized, "avila ubeda");
        assert_eq!(normalize_search_text(&normalized), normalized);
    }

    #[test]
    fn normalization_handles_canonical_decomposition_cases() {
        let cases = [
            ("ñ\u{0323}", "ñ"),
            ("n\u{0323}\u{0303}", "ñ"),
            ("ǘ", "u"),
            ("u\u{0308}\u{0301}", "u"),
            ("a\u{0301}\u{0323}", "a"),
        ];
        for (input, expected) in cases {
            assert_eq!(normalize_search_text(input), expected, "input={input:?}");
        }
    }

    #[test]
    fn normalization_is_idempotent_for_deterministic_unicode_corpus() {
        for input in [
            "",
            " \t\u{00a0} ",
            "\u{1100}\u{0301}\u{1161}",
            "ñ\u{0323}",
            "a\u{0301}\u{0323}",
        ] {
            let once = normalize_search_text(input);
            assert_eq!(normalize_search_text(&once), once, "input={input:?}");
        }
    }
    #[test]
    fn accepts_distinct_homonyms() {
        let province = ProvinceId::try_new("02").unwrap();
        let a = GeographicLocality::try_new(
            LocalityId::try_new("1").unwrap(),
            province.clone(),
            "San José",
            None,
            None,
            "localidad",
            true,
        )
        .unwrap();
        let b = GeographicLocality::try_new(
            LocalityId::try_new("2").unwrap(),
            province,
            "San José",
            None,
            None,
            "localidad",
            true,
        )
        .unwrap();
        assert_eq!(a.name(), b.name());
        assert_ne!(a.id(), b.id());
    }

    #[test]
    fn preserves_display_names_and_validates_department_pairs() {
        let display_name = "Ñandú Ágil";
        let locality = GeographicLocality::try_new(
            LocalityId::try_new("0001").unwrap(),
            ProvinceId::try_new("02").unwrap(),
            display_name,
            Some("D01".into()),
            Some("Departamento".into()),
            "localidad",
            true,
        )
        .unwrap();
        assert_eq!(locality.name(), display_name);
        assert_eq!(normalize_search_text(locality.name()), "ñandu agil");
        assert!(
            GeographicLocality::try_new(
                LocalityId::try_new("1").unwrap(),
                ProvinceId::try_new("02").unwrap(),
                "A",
                Some("D01".into()),
                None,
                "localidad",
                true,
            )
            .is_err()
        );
        assert!(
            GeographicLocality::try_new(
                LocalityId::try_new("1").unwrap(),
                ProvinceId::try_new("02").unwrap(),
                "A",
                Some("\u{00a0}\t".into()),
                Some("Departamento".into()),
                "localidad",
                true,
            )
            .is_err()
        );
    }
    #[test]
    fn rejects_unsafe_or_invalid_profile_values() {
        let fields = DirectoryProfileFields {
            website_url: Some("javascript:alert(1)".into()),
            ..Default::default()
        };
        assert!(matches!(
            ClinicDirectoryProfile::try_new(uuid::Uuid::nil(), None, fields, chrono::Utc::now()),
            Err(DirectoryProfileValidationError::InvalidWebsite)
        ));
    }
    #[test]
    fn empty_profile_has_no_persistence_row_semantics() {
        let profile = ClinicDirectoryProfile::try_new(
            uuid::Uuid::nil(),
            None,
            DirectoryProfileFields::default(),
            chrono::Utc::now(),
        )
        .unwrap();
        assert!(profile.is_empty());
    }

    #[test]
    fn profile_validation_preserves_length_blank_and_url_rules() {
        let long_address = "a".repeat(251);
        let fields = DirectoryProfileFields {
            address_line: Some(long_address),
            ..Default::default()
        };
        assert!(matches!(
            ClinicDirectoryProfile::try_new(uuid::Uuid::nil(), None, fields, chrono::Utc::now()),
            Err(DirectoryProfileValidationError::TooLong {
                field: "address_line"
            })
        ));
        let fields = DirectoryProfileFields {
            short_description: Some("\u{00a0}\t".into()),
            ..Default::default()
        };
        assert!(matches!(
            ClinicDirectoryProfile::try_new(uuid::Uuid::nil(), None, fields, chrono::Utc::now()),
            Err(DirectoryProfileValidationError::Blank {
                field: "short_description"
            })
        ));
        for url in [
            "https://user:password@example.com",
            "http://user@example.com",
        ] {
            let fields = DirectoryProfileFields {
                website_url: Some(url.into()),
                ..Default::default()
            };
            assert!(matches!(
                ClinicDirectoryProfile::try_new(
                    uuid::Uuid::nil(),
                    None,
                    fields,
                    chrono::Utc::now()
                ),
                Err(DirectoryProfileValidationError::InvalidWebsite)
            ));
        }
    }
}
