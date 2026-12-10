use crate::identity::UserId;
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PatientProfile {
    pub user_id: UserId,
    pub first_name: String,
    pub last_name: String,
    pub document_type: Option<String>,
    pub document_number: Option<String>,
    pub birth_date: Option<NaiveDate>,
    pub contact_email: Option<String>,
    pub phone: Option<String>,
    pub province: Option<String>,
    pub city: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PatientProfileInput {
    pub first_name: String,
    pub last_name: String,
    pub document_type: Option<String>,
    pub document_number: Option<String>,
    pub birth_date: Option<NaiveDate>,
    pub contact_email: Option<String>,
    pub phone: Option<String>,
    pub province: Option<String>,
    pub city: Option<String>,
}

pub const DOCUMENT_TYPES: [&str; 4] = ["DNI", "Pasaporte", "Cédula de identidad", "Otro"];
pub const PROVINCES: [&str; 25] = [
    "Buenos Aires",
    "Catamarca",
    "Chaco",
    "Chubut",
    "CABA",
    "Córdoba",
    "Corrientes",
    "Entre Ríos",
    "Formosa",
    "Jujuy",
    "La Pampa",
    "La Rioja",
    "Mendoza",
    "Misiones",
    "Neuquén",
    "Río Negro",
    "Salta",
    "San Juan",
    "San Luis",
    "Santa Cruz",
    "Santa Fe",
    "Santiago del Estero",
    "Tierra del Fuego",
    "Tucumán",
    "Otro",
];

impl PatientProfile {
    pub fn create(
        user_id: UserId,
        input: PatientProfileInput,
    ) -> Result<Self, crate::domain::DomainError> {
        let clean = |value: Option<String>| {
            value
                .map(|v| v.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|v| !v.is_empty())
        };
        let first_name = input
            .first_name
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let last_name = input
            .last_name
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if first_name.is_empty()
            || last_name.is_empty()
            || first_name.len() > 100
            || last_name.len() > 100
        {
            return Err(crate::domain::DomainError::InvalidRequest);
        }
        if input
            .birth_date
            .is_some_and(|date| date > Utc::now().date_naive())
        {
            return Err(crate::domain::DomainError::InvalidRequest);
        }
        let document_type = clean(input.document_type);
        let document_number = clean(input.document_number);
        let province = clean(input.province);
        let city = clean(input.city);
        if document_type.is_some() != document_number.is_some() {
            return Err(crate::domain::DomainError::InvalidRequest);
        }
        if let (Some(kind), Some(number)) = (document_type.as_deref(), document_number.as_deref()) {
            if !DOCUMENT_TYPES.contains(&kind)
                || match kind {
                    "DNI" => {
                        !number.chars().all(|c| c.is_ascii_digit())
                            || !(7..=8).contains(&number.len())
                    }
                    "Pasaporte" => {
                        number.len() < 6
                            || number.len() > 20
                            || !number.chars().all(|c| c.is_ascii_alphanumeric())
                    }
                    _ => number.len() > 40,
                }
            {
                return Err(crate::domain::DomainError::InvalidRequest);
            }
        }
        let contact_email = clean(input.contact_email);
        if contact_email.as_deref().is_some_and(|email| {
            !email.contains('@') || email.starts_with('@') || email.ends_with('@')
        }) {
            return Err(crate::domain::DomainError::InvalidRequest);
        }
        if let Some(phone) = input.phone.as_deref() {
            let digits = phone.chars().filter(|c| c.is_ascii_digit()).count();
            if !(7..=15).contains(&digits)
                || !phone
                    .chars()
                    .all(|c| c.is_ascii_digit() || "+ -().".contains(c))
            {
                return Err(crate::domain::DomainError::InvalidRequest);
            }
        }
        if province
            .as_deref()
            .is_some_and(|value| !PROVINCES.contains(&value))
        {
            return Err(crate::domain::DomainError::InvalidRequest);
        }
        for value in [
            &document_type,
            &document_number,
            &contact_email,
            &input.phone,
            &province,
            &city,
        ] {
            if value.as_ref().is_some_and(|v| v.len() > 160) {
                return Err(crate::domain::DomainError::InvalidRequest);
            }
        }
        Ok(Self {
            user_id,
            first_name,
            last_name,
            document_type,
            document_number,
            birth_date: input.birth_date,
            contact_email,
            phone: clean(input.phone),
            province,
            city,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn input() -> PatientProfileInput {
        PatientProfileInput {
            first_name: "  Ana   María ".into(),
            last_name: " Pérez ".into(),
            document_type: Some("DNI".into()),
            document_number: Some(" 1234567 ".into()),
            birth_date: Some("1990-01-01".parse().unwrap()),
            contact_email: Some("ana@example.com".into()),
            phone: None,
            province: Some(" Buenos   Aires ".into()),
            city: Some("La Plata".into()),
        }
    }

    #[test]
    fn creates_and_normalizes_profile() {
        let profile = PatientProfile::create(UserId::new(Uuid::nil()), input()).unwrap();
        assert_eq!(profile.first_name, "Ana María");
        assert_eq!(profile.province.as_deref(), Some("Buenos Aires"));
    }

    #[test]
    fn rejects_invalid_required_and_optional_values() {
        let id = UserId::new(Uuid::nil());
        let mut value = input();
        value.first_name = "  ".into();
        assert!(PatientProfile::create(id, value).is_err());
        let mut value = input();
        value.contact_email = Some("invalid".into());
        assert!(PatientProfile::create(id, value).is_err());
        let mut value = input();
        value.document_number = None;
        assert!(PatientProfile::create(id, value).is_err());
    }

    #[test]
    fn rejects_future_birth_date_and_excessive_names() {
        let id = UserId::new(Uuid::nil());
        let mut value = input();
        value.birth_date = Some(Utc::now().date_naive() + chrono::Days::new(1));
        assert!(PatientProfile::create(id, value).is_err());
        let mut value = input();
        value.last_name = "x".repeat(101);
        assert!(PatientProfile::create(id, value).is_err());
    }
}
