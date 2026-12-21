//! Deterministic raw Georef JSON normalization.
//!
//! This module implements the approved `bookflow-georef-normalization-v1`
//! policy. It does not acquire network data, publish evidence, or write the
//! accepted baseline.

use std::collections::HashSet;

use serde::{Deserialize, Deserializer};
use sha2::{Digest, Sha256};

pub const NORMALIZATION_POLICY_ID: &str = "bookflow-georef-normalization-v1";
pub const ALLOWED_CATEGORIES: [&str; 3] = [
    "Localidad simple",
    "Entidad",
    "Componente de localidad compuesta",
];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NormalizationError {
    #[error("malformed {role} JSON: {detail}")]
    Malformed { role: &'static str, detail: String },
    #[error("missing or invalid {field} in {role}")]
    InvalidField {
        role: &'static str,
        field: &'static str,
    },
    #[error("duplicate {role} identifier: {id}")]
    DuplicateId { role: &'static str, id: String },
    #[error("locality {id} references unknown province {province_id}")]
    UnknownProvince { id: String, province_id: String },
    #[error("unknown locality category: {0}")]
    UnknownCategory(String),
    #[error("department for locality {id} must be null or contain both id and name")]
    InvalidDepartment { id: String },
    #[error("normalized JSON serialization failed: {0}")]
    Serialization(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedArtifact {
    pub bytes: Vec<u8>,
    pub sha256: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedSnapshot {
    pub provinces: NormalizedArtifact,
    pub localities: NormalizedArtifact,
}

#[derive(Debug, Deserialize)]
struct RawProvince {
    id: String,
    nombre: String,
}

#[derive(Debug, Deserialize)]
struct RawProvinceReference {
    id: String,
}

#[derive(Debug, Deserialize)]
struct RawDepartment {
    id: String,
    nombre: String,
}

#[derive(Debug, Deserialize)]
struct RawLocality {
    id: String,
    nombre: String,
    provincia: RawProvinceReference,
    #[serde(deserialize_with = "required_nullable")]
    departamento: Option<RawDepartment>,
    categoria: String,
}

fn required_nullable<'de, D>(deserializer: D) -> Result<Option<RawDepartment>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<RawDepartment>::deserialize(deserializer)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
struct NormalizedProvince {
    id: String,
    name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
struct NormalizedLocality {
    id: String,
    province_id: String,
    name: String,
    department_id: Option<String>,
    department_name: Option<String>,
    category: String,
}

pub fn normalize_raw(
    provinces_json: &[u8],
    localities_json: &[u8],
) -> Result<NormalizedSnapshot, NormalizationError> {
    let mut provinces: Vec<RawProvince> = parse_json(provinces_json, "provinces")?;
    let mut localities: Vec<RawLocality> = parse_json(localities_json, "localities")?;

    let mut province_ids = HashSet::new();
    let mut normalized_provinces = Vec::with_capacity(provinces.len());
    for province in provinces.drain(..) {
        let id = nonempty(province.id, "provinces", "id")?;
        let name = nonempty(province.nombre, "provinces", "nombre")?;
        if !province_ids.insert(id.clone()) {
            return Err(NormalizationError::DuplicateId {
                role: "province",
                id,
            });
        }
        normalized_provinces.push(NormalizedProvince { id, name });
    }
    normalized_provinces.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.id.cmp(&right.id))
    });

    let mut locality_ids = HashSet::new();
    let mut normalized_localities = Vec::with_capacity(localities.len());
    for locality in localities.drain(..) {
        let id = nonempty(locality.id, "localities", "id")?;
        let name = nonempty(locality.nombre, "localities", "nombre")?;
        let province_id = nonempty(locality.provincia.id, "localities", "provincia.id")?;
        if !province_ids.contains(&province_id) {
            return Err(NormalizationError::UnknownProvince { id, province_id });
        }
        if !locality_ids.insert(id.clone()) {
            return Err(NormalizationError::DuplicateId {
                role: "locality",
                id,
            });
        }
        if !ALLOWED_CATEGORIES.contains(&locality.categoria.as_str()) {
            return Err(NormalizationError::UnknownCategory(locality.categoria));
        }
        let (department_id, department_name) = match locality.departamento {
            None => (None, None),
            Some(department) => {
                let department_id = nonempty(department.id, "localities", "departamento.id")?;
                let department_name =
                    nonempty(department.nombre, "localities", "departamento.nombre")?;
                (Some(department_id), Some(department_name))
            }
        };
        normalized_localities.push(NormalizedLocality {
            id,
            province_id,
            name,
            department_id,
            department_name,
            category: locality.categoria,
        });
    }
    normalized_localities.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.id.cmp(&right.id))
    });

    Ok(NormalizedSnapshot {
        provinces: serialize(&normalized_provinces)?,
        localities: serialize(&normalized_localities)?,
    })
}

fn parse_json<T: for<'de> Deserialize<'de>>(
    bytes: &[u8],
    role: &'static str,
) -> Result<Vec<T>, NormalizationError> {
    serde_json::from_slice(bytes).map_err(|error| NormalizationError::Malformed {
        role,
        detail: error.to_string(),
    })
}

fn nonempty(
    value: String,
    role: &'static str,
    field: &'static str,
) -> Result<String, NormalizationError> {
    if value.trim().is_empty() {
        return Err(NormalizationError::InvalidField { role, field });
    }
    Ok(value)
}

fn serialize<T: serde::Serialize>(records: &[T]) -> Result<NormalizedArtifact, NormalizationError> {
    let bytes = serde_json::to_vec(records)
        .map_err(|error| NormalizationError::Serialization(error.to_string()))?;
    let sha256 = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(NormalizedArtifact {
        bytes,
        sha256,
        count: records.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROVINCES: &str = r#"[{"id":"02","nombre":"Ciudad Autónoma de Buenos Aires"},{"id":"06","nombre":"Buenos Aires"}]"#;
    const LOCALITIES: &str = r#"[{"id":"06000002","nombre":"Ávila","provincia":{"id":"06"},"departamento":null,"categoria":"Localidad simple"},{"id":"02014010","nombre":"Ciudad de Buenos Aires","provincia":{"id":"02"},"departamento":{"id":"02014","nombre":"Comuna 2"},"categoria":"Componente de localidad compuesta"}]"#;

    #[test]
    fn known_answer_is_compact_ordered_utf8_without_trailing_newline() {
        let result = normalize_raw(PROVINCES.as_bytes(), LOCALITIES.as_bytes()).unwrap();
        assert_eq!(
            result.provinces.bytes,
            r#"[{"id":"06","name":"Buenos Aires"},{"id":"02","name":"Ciudad Autónoma de Buenos Aires"}]"#.as_bytes()
        );
        assert_eq!(
            result.localities.bytes,
            r#"[{"id":"02014010","province_id":"02","name":"Ciudad de Buenos Aires","department_id":"02014","department_name":"Comuna 2","category":"Componente de localidad compuesta"},{"id":"06000002","province_id":"06","name":"Ávila","department_id":null,"department_name":null,"category":"Localidad simple"}]"#.as_bytes()
        );
        assert!(!result.localities.bytes.ends_with(b"\n"));
        assert_eq!(result.localities.count, 2);
    }

    #[test]
    fn repeated_runs_are_byte_identical_and_hash_identical() {
        let first = normalize_raw(PROVINCES.as_bytes(), LOCALITIES.as_bytes()).unwrap();
        let second = normalize_raw(PROVINCES.as_bytes(), LOCALITIES.as_bytes()).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn malformed_json_and_required_fields_are_rejected() {
        assert!(matches!(
            normalize_raw(b"not-json", LOCALITIES.as_bytes()),
            Err(NormalizationError::Malformed {
                role: "provinces",
                ..
            })
        ));
        let missing_name = br#"[{"id":"06"}]"#;
        assert!(normalize_raw(missing_name, LOCALITIES.as_bytes()).is_err());
        let missing_department =
            br#"[{"id":"1","nombre":"X","provincia":{"id":"06"},"categoria":"Entidad"}]"#;
        assert!(normalize_raw(PROVINCES.as_bytes(), missing_department).is_err());
    }

    #[test]
    fn leading_zero_ids_and_authoritative_unicode_are_preserved() {
        let result = normalize_raw(PROVINCES.as_bytes(), LOCALITIES.as_bytes()).unwrap();
        let text = String::from_utf8(result.localities.bytes).unwrap();
        assert!(text.contains("06000002"));
        assert!(text.contains("Ávila"));
        assert!(text.contains("Ciudad de Buenos Aires"));
    }

    #[test]
    fn references_duplicates_departments_and_categories_fail_closed() {
        let unknown_province = br#"[{"id":"1","nombre":"X","provincia":{"id":"99"},"departamento":null,"categoria":"Entidad"}]"#;
        assert!(matches!(
            normalize_raw(PROVINCES.as_bytes(), unknown_province),
            Err(NormalizationError::UnknownProvince { .. })
        ));
        let duplicate = br#"[{"id":"1","nombre":"X","provincia":{"id":"06"},"departamento":null,"categoria":"Entidad"},{"id":"1","nombre":"Y","provincia":{"id":"06"},"departamento":null,"categoria":"Entidad"}]"#;
        assert!(matches!(
            normalize_raw(PROVINCES.as_bytes(), duplicate),
            Err(NormalizationError::DuplicateId {
                role: "locality",
                ..
            })
        ));
        let unknown_category = br#"[{"id":"1","nombre":"X","provincia":{"id":"06"},"departamento":null,"categoria":"Municipio"}]"#;
        assert!(matches!(
            normalize_raw(PROVINCES.as_bytes(), unknown_category),
            Err(NormalizationError::UnknownCategory(_))
        ));
        let partial_department = br#"[{"id":"1","nombre":"X","provincia":{"id":"06"},"departamento":{"id":"06001"},"categoria":"Entidad"}]"#;
        assert!(normalize_raw(PROVINCES.as_bytes(), partial_department).is_err());
    }

    #[test]
    fn all_approved_categories_and_caba_are_preserved_without_synthesis() {
        let localities = br#"[{"id":"02014010","nombre":"CABA entidad","provincia":{"id":"02"},"departamento":{"id":"02014","nombre":"Comuna 2"},"categoria":"Entidad"},{"id":"02014011","nombre":"CABA componente","provincia":{"id":"02"},"departamento":null,"categoria":"Componente de localidad compuesta"},{"id":"06000001","nombre":"Simple","provincia":{"id":"06"},"departamento":null,"categoria":"Localidad simple"}]"#;
        let result = normalize_raw(PROVINCES.as_bytes(), localities).unwrap();
        let text = String::from_utf8(result.localities.bytes).unwrap();
        assert!(text.contains("Entidad"));
        assert!(text.contains("Componente de localidad compuesta"));
        assert!(text.contains("Localidad simple"));
        assert!(text.contains("\"province_id\":\"02\""));
    }
}
