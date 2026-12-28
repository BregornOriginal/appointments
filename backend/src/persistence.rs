use std::{future::Future, pin::Pin};

use chrono::{Datelike, NaiveDate, NaiveTime, Timelike, Utc};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, QueryBuilder, Row, Transaction, postgres::PgDatabaseError};
use uuid::Uuid;

use crate::{
    application::AppointmentRepository,
    domain::{
        Appointment, AppointmentStatus, Availability, BookingRequest, ClinicDetail, ClinicSummary,
        Clock, DomainError, ProfessionalSummary, ServiceSummary, Slot, SystemClock, booking_end,
    },
    geographic::{
        ClinicDirectoryProfile, DirectoryProfileFields, LocalityId, ProtectedDirectoryProfile,
    },
    profile::PatientProfile,
    public_directory::{
        PublicClinicDetail, PublicClinicPage, PublicClinicProfile, PublicClinicSummary,
        PublicDirectoryQuery, decode_directory_cursor, encode_directory_cursor,
    },
    temporal,
};

const NORMALIZED_CLINIC_NAME_SQL: &str = "trim(regexp_replace(translate(regexp_replace(replace(normalize(lower(c.name), NFD), 'ñ', 'ñ'), '[̀-ͯ]', '', 'g'), chr(9)||chr(10)||chr(11)||chr(12)||chr(13)||chr(32)||chr(133)||chr(160)||chr(5760)||chr(8192)||chr(8193)||chr(8194)||chr(8195)||chr(8196)||chr(8197)||chr(8198)||chr(8199)||chr(8200)||chr(8201)||chr(8202)||chr(8232)||chr(8233)||chr(8239)||chr(8287)||chr(12288), repeat(' ', 25)), '[[:space:]]+', ' ', 'g'))";

fn escape_like_literal(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn public_summary_from_row(row: &sqlx::postgres::PgRow) -> PublicClinicSummary {
    PublicClinicSummary {
        id: row.get("id"),
        slug: row.get("slug"),
        name: row.get("name"),
        timezone: row.get("timezone"),
        province: row.get("province_name"),
        locality: row.get("locality_name"),
        short_description: row.get("short_description"),
    }
}

async fn protected_profile_from_tx(
    tx: &mut Transaction<'_, Postgres>,
    clinic_id: Uuid,
) -> Result<Option<ProtectedDirectoryProfile>, DomainError> {
    let row = sqlx::query("SELECT p.locality_id, l.province_id, province.name AS province_name, l.name AS locality_name, p.address_line, p.postal_code, p.public_phone, p.public_email, p.website_url, p.short_description, p.updated_at FROM clinic_directory_profiles p LEFT JOIN geographic_localities l ON l.id = p.locality_id LEFT JOIN geographic_provinces province ON province.id = l.province_id WHERE p.clinic_id=$1")
        .bind(clinic_id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|_| DomainError::Internal)?;
    Ok(row.map(|row| ProtectedDirectoryProfile {
        locality_id: row.get("locality_id"),
        province_id: row.get("province_id"),
        province: row.get("province_name"),
        locality: row.get("locality_name"),
        address_line: row.get("address_line"),
        postal_code: row.get("postal_code"),
        public_phone: row.get("public_phone"),
        public_email: row.get("public_email"),
        website_url: row.get("website_url"),
        short_description: row.get("short_description"),
        updated_at: row.get("updated_at"),
    }))
}

fn contact_changes(
    old_phone: Option<&str>,
    old_email: Option<&str>,
    new_phone: Option<&str>,
    new_email: Option<&str>,
) -> Vec<&'static str> {
    let mut changes = Vec::new();
    if old_email != new_email {
        changes.push("public_email");
    }
    if old_phone != new_phone {
        changes.push("public_phone");
    }
    changes
}

fn profile_audit_state(
    locality_id: Option<&str>,
    province_id: Option<&str>,
    address_line: Option<&str>,
    postal_code: Option<&str>,
    website_url: Option<&str>,
    short_description: Option<&str>,
    contact_changes: Vec<&'static str>,
) -> Value {
    json!({
        "locality_id": locality_id,
        "province_id": province_id,
        "address_line": address_line,
        "postal_code": postal_code,
        "website_url": website_url,
        "short_description": short_description,
        "contact_changes": contact_changes,
    })
}

pub struct PostgresAppointmentRepository {
    pool: PgPool,
    clock: std::sync::Arc<dyn Clock>,
}
impl PostgresAppointmentRepository {
    pub fn new(pool: PgPool) -> Self {
        Self::with_clock(pool, std::sync::Arc::new(SystemClock))
    }

    pub fn with_clock(pool: PgPool, clock: std::sync::Arc<dyn Clock>) -> Self {
        Self { pool, clock }
    }
}

impl AppointmentRepository for PostgresAppointmentRepository {
    fn replace_directory_profile<'a>(
        &'a self,
        clinic_id: Uuid,
        actor_user_id: Uuid,
        locality_id: Option<String>,
        fields: DirectoryProfileFields,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Option<ProtectedDirectoryProfile>, DomainError>> + Send + 'a,
        >,
    > {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(|_| DomainError::Internal)?;
            sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
                .execute(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?;
            sqlx::query("SELECT coordination_key FROM platform_authority_coordination WHERE coordination_key='global' FOR UPDATE")
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?
                .ok_or(DomainError::Internal)?;
            let clinic_exists = sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
                .bind(clinic_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?;
            if clinic_exists.is_none() {
                return Err(DomainError::NotFound);
            }

            let is_global_admin: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM global_administrators WHERE user_id=$1 AND status='active')",
            )
            .bind(actor_user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| DomainError::Internal)?;
            let has_visible_membership: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2 AND m.status='active')",
            )
            .bind(clinic_id)
            .bind(actor_user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| DomainError::Internal)?;
            let is_owner: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM clinic_memberships m JOIN clinic_membership_roles r USING (clinic_id,user_id) WHERE m.clinic_id=$1 AND m.user_id=$2 AND m.status='active' AND r.role='owner')",
            )
            .bind(clinic_id)
            .bind(actor_user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| DomainError::Internal)?;
            if !is_global_admin && !has_visible_membership {
                return Err(DomainError::NotFound);
            }
            if !is_global_admin && !is_owner {
                return Err(DomainError::Forbidden);
            }
            if locality_id.is_none() {
                return Err(DomainError::InvalidRequest);
            }
            sqlx::query(
                "SELECT singleton FROM georef_catalog_state WHERE singleton=TRUE FOR SHARE",
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| DomainError::Internal)?;

            let locality = match locality_id.as_deref() {
                Some(value) => {
                    let row = sqlx::query("SELECT l.id, l.province_id, p.name AS province_name, l.name AS locality_name FROM geographic_localities l JOIN geographic_provinces p ON p.id=l.province_id WHERE l.id=$1 AND (l.available=TRUE OR l.id=(SELECT locality_id FROM clinic_directory_profiles WHERE clinic_id=$2))")
                        .bind(value)
                        .bind(clinic_id)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(|_| DomainError::Internal)?
                        .ok_or(DomainError::InvalidRequest)?;
                    Some((
                        row.get::<String, _>("id"),
                        row.get::<String, _>("province_id"),
                        row.get::<String, _>("province_name"),
                        row.get::<String, _>("locality_name"),
                    ))
                }
                None => None,
            };
            let locality_value = locality_id
                .as_deref()
                .map(LocalityId::try_new)
                .transpose()
                .map_err(|_| DomainError::InvalidRequest)?;
            let candidate =
                ClinicDirectoryProfile::try_new(clinic_id, locality_value, fields, Utc::now())
                    .map_err(|_| DomainError::InvalidRequest)?;
            let old = sqlx::query("SELECT locality_id, address_line, postal_code, public_phone, public_email, website_url, short_description FROM clinic_directory_profiles WHERE clinic_id=$1")
                .bind(clinic_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?;
            let old_values = old.as_ref().map(|row| {
                (
                    row.get::<Option<String>, _>("locality_id"),
                    row.get::<Option<String>, _>("address_line"),
                    row.get::<Option<String>, _>("postal_code"),
                    row.get::<Option<String>, _>("public_phone"),
                    row.get::<Option<String>, _>("public_email"),
                    row.get::<Option<String>, _>("website_url"),
                    row.get::<Option<String>, _>("short_description"),
                )
            });
            let old_is_equal = old_values.as_ref().is_some_and(|value| {
                value.0 == candidate.locality_id().map(|id| id.as_str().to_owned())
                    && value.1.as_deref() == candidate.address_line()
                    && value.2.as_deref() == candidate.postal_code()
                    && value.3.as_deref() == candidate.public_phone()
                    && value.4.as_deref() == candidate.public_email()
                    && value.5.as_deref() == candidate.website_url()
                    && value.6.as_deref() == candidate.short_description()
            });
            if old_is_equal || (old.is_none() && candidate.is_empty()) {
                let result = protected_profile_from_tx(&mut tx, clinic_id).await?;
                tx.commit().await.map_err(|_| DomainError::Internal)?;
                return Ok(result);
            }

            let old_province_id =
                if let Some(Some(old_locality_id)) = old_values.as_ref().map(|v| v.0.clone()) {
                    sqlx::query_scalar::<_, String>(
                        "SELECT province_id FROM geographic_localities WHERE id=$1",
                    )
                    .bind(old_locality_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|_| DomainError::Internal)?
                } else {
                    None
                };
            let contacts = contact_changes(
                old_values.as_ref().and_then(|v| v.3.as_deref()),
                old_values.as_ref().and_then(|v| v.4.as_deref()),
                candidate.public_phone(),
                candidate.public_email(),
            );
            let previous_state = old_values.as_ref().map(|value| {
                profile_audit_state(
                    value.0.as_deref(),
                    old_province_id.as_deref(),
                    value.1.as_deref(),
                    value.2.as_deref(),
                    value.5.as_deref(),
                    value.6.as_deref(),
                    contacts.clone(),
                )
            });
            if candidate.is_empty() {
                sqlx::query("DELETE FROM clinic_directory_profiles WHERE clinic_id=$1")
                    .bind(clinic_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|_| DomainError::Internal)?;
            } else {
                sqlx::query("INSERT INTO clinic_directory_profiles (clinic_id, locality_id, address_line, postal_code, public_phone, public_email, website_url, short_description) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT (clinic_id) DO UPDATE SET locality_id=EXCLUDED.locality_id,address_line=EXCLUDED.address_line,postal_code=EXCLUDED.postal_code,public_phone=EXCLUDED.public_phone,public_email=EXCLUDED.public_email,website_url=EXCLUDED.website_url,short_description=EXCLUDED.short_description,updated_at=now()")
                    .bind(clinic_id)
                    .bind(candidate.locality_id().map(|id| id.as_str()))
                    .bind(candidate.address_line())
                    .bind(candidate.postal_code())
                    .bind(candidate.public_phone())
                    .bind(candidate.public_email())
                    .bind(candidate.website_url())
                    .bind(candidate.short_description())
                    .execute(&mut *tx)
                    .await
                    .map_err(|_| DomainError::Internal)?;
            }
            let resulting_state = if candidate.is_empty() {
                Value::Null
            } else {
                profile_audit_state(
                    candidate.locality_id().map(|id| id.as_str()),
                    locality.as_ref().map(|v| v.1.as_str()),
                    candidate.address_line(),
                    candidate.postal_code(),
                    candidate.website_url(),
                    candidate.short_description(),
                    contacts,
                )
            };
            sqlx::query("INSERT INTO clinic_operational_audit (actor_user_id, clinic_id, operation, target_type, target_id, previous_state, resulting_state) VALUES ($1,$2,'clinic_directory_profile_replace'::clinic_operational_audit_operation,'clinic_directory_profile',$2,$3,$4)")
                .bind(actor_user_id)
                .bind(clinic_id)
                .bind(previous_state)
                .bind(resulting_state)
                .execute(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?;
            let result = protected_profile_from_tx(&mut tx, clinic_id).await?;
            tx.commit().await.map_err(|_| DomainError::Internal)?;
            Ok(result)
        })
    }

    fn get_directory_profile<'a>(
        &'a self,
        clinic_id: Uuid,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Option<ProtectedDirectoryProfile>, DomainError>> + Send + 'a,
        >,
    > {
        Box::pin(async move {
            let row = sqlx::query("SELECT p.locality_id, l.province_id, province.name AS province_name, l.name AS locality_name, p.address_line, p.postal_code, p.public_phone, p.public_email, p.website_url, p.short_description, p.updated_at FROM clinic_directory_profiles p LEFT JOIN geographic_localities l ON l.id = p.locality_id LEFT JOIN geographic_provinces province ON province.id = l.province_id WHERE p.clinic_id=$1")
                .bind(clinic_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|_| DomainError::Internal)?;
            Ok(row.map(|row| ProtectedDirectoryProfile {
                locality_id: row.get("locality_id"),
                province_id: row.get("province_id"),
                province: row.get("province_name"),
                locality: row.get("locality_name"),
                address_line: row.get("address_line"),
                postal_code: row.get("postal_code"),
                public_phone: row.get("public_phone"),
                public_email: row.get("public_email"),
                website_url: row.get("website_url"),
                short_description: row.get("short_description"),
                updated_at: row.get("updated_at"),
            }))
        })
    }
    fn get_profile<'a>(
        &'a self,
        user_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Option<PatientProfile>, DomainError>> + Send + 'a>>
    {
        <Self as crate::application::PatientProfileRepository>::get_profile(self, user_id)
    }

    fn save_profile<'a>(
        &'a self,
        profile: PatientProfile,
    ) -> Pin<Box<dyn Future<Output = Result<bool, DomainError>> + Send + 'a>> {
        <Self as crate::application::PatientProfileRepository>::save_profile(self, profile)
    }

    fn list_appointments_for_user<'a>(
        &'a self,
        patient_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Appointment>, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let rows = sqlx::query_as::<_, (Uuid, Uuid, Uuid, Uuid, Uuid, chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>, String)>("SELECT id, clinic_id, patient_id, professional_id, service_id, starts_at, ends_at, status::text FROM appointments WHERE patient_id = $1 ORDER BY starts_at ASC")
                .bind(patient_id).fetch_all(&self.pool).await.map_err(|_| DomainError::Internal)?;
            rows.into_iter()
                .map(
                    |(
                        id,
                        clinic_id,
                        patient_id,
                        professional_id,
                        service_id,
                        starts_at,
                        ends_at,
                        status,
                    )| {
                        let status = match status.as_str() {
                            "confirmed" => AppointmentStatus::Confirmed,
                            "completed" => AppointmentStatus::Completed,
                            "cancelled" => AppointmentStatus::Cancelled,
                            _ => return Err(DomainError::Internal),
                        };
                        Ok(Appointment {
                            id,
                            clinic_id,
                            patient_id,
                            professional_id,
                            service_id,
                            starts_at,
                            ends_at,
                            status,
                        })
                    },
                )
                .collect()
        })
    }
    fn list_clinics<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ClinicSummary>, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            sqlx::query_as::<_, (Uuid, String, String, String)>("SELECT id, slug, name, timezone FROM clinics WHERE publication_status = 'published' ORDER BY name").fetch_all(&self.pool).await.map(|rows| rows.into_iter().map(|(id,slug,name,timezone)| ClinicSummary{id,slug,name,timezone}).collect()).map_err(|_| DomainError::Internal)
        })
    }

    fn clinic_detail<'a>(
        &'a self,
        slug: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<ClinicDetail, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let summary = sqlx::query_as::<_, (Uuid, String, String, String)>("SELECT id, slug, name, timezone FROM clinics WHERE slug = $1 AND publication_status = 'published'").bind(slug).fetch_optional(&self.pool).await.map_err(|_| DomainError::Internal)?.map(|(id,slug,name,timezone)| ClinicSummary{id,slug,name,timezone}).ok_or(DomainError::NotFound)?;
            let professionals = sqlx::query_as::<_, (Uuid, String)> ("SELECT id, display_name FROM professionals WHERE clinic_id = $1 AND active ORDER BY display_name").bind(summary.id).fetch_all(&self.pool).await.map_err(|_| DomainError::Internal)?;
            let mut ps = Vec::new();
            for (id, display_name) in professionals {
                let service_ids = sqlx::query_scalar("SELECT service_id FROM professional_services WHERE professional_id = $1 ORDER BY service_id").bind(id).fetch_all(&self.pool).await.map_err(|_| DomainError::Internal)?;
                ps.push(ProfessionalSummary {
                    id,
                    display_name,
                    service_ids,
                });
            }
            let services = sqlx::query_as::<_, (Uuid, String, i32, i32)>("SELECT id, name, duration_minutes, price_cents FROM services WHERE clinic_id = $1 AND active ORDER BY name").bind(summary.id).fetch_all(&self.pool).await.map_err(|_| DomainError::Internal)?.into_iter().map(|(id,name,duration_minutes,price_cents)| ServiceSummary{id,name,duration_minutes,price_cents}).collect();
            Ok(ClinicDetail {
                summary,
                professionals: ps,
                services,
            })
        })
    }

    fn list_public_directory<'a>(
        &'a self,
        query: PublicDirectoryQuery,
    ) -> Pin<Box<dyn Future<Output = Result<PublicClinicPage, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let cursor = query
                .cursor()
                .map(|cursor| {
                    decode_directory_cursor(&query, cursor).map_err(|_| DomainError::InvalidRequest)
                })
                .transpose()?;
            let mut statement = QueryBuilder::<Postgres>::new(format!(
                "SELECT c.id, c.slug, c.name, c.timezone, {NORMALIZED_CLINIC_NAME_SQL} AS normalized_name, p.clinic_id AS profile_clinic_id, p.short_description, l.name AS locality_name, province.name AS province_name FROM clinics c LEFT JOIN clinic_directory_profiles p ON p.clinic_id = c.id LEFT JOIN geographic_localities l ON l.id = p.locality_id LEFT JOIN geographic_provinces province ON province.id = l.province_id WHERE c.publication_status = 'published'"
            ));
            if let Some(name) = query.name() {
                statement
                    .push(" AND ")
                    .push(NORMALIZED_CLINIC_NAME_SQL)
                    .push(" LIKE ")
                    .push_bind(format!("%{}%", escape_like_literal(name)))
                    .push(" ESCAPE '\\'");
            }
            if let Some(province) = query.province() {
                statement
                    .push(" AND l.province_id = ")
                    .push_bind(province.as_str());
            }
            if let Some(locality) = query.locality() {
                statement.push(" AND l.id = ").push_bind(locality.as_str());
            }
            if let Some((normalized_name, id)) = cursor {
                statement
                    .push(" AND (")
                    .push(NORMALIZED_CLINIC_NAME_SQL)
                    .push(", c.id) > (")
                    .push_bind(normalized_name)
                    .push(", ")
                    .push_bind(id)
                    .push(")");
            }
            statement
                .push(" ORDER BY normalized_name, c.id LIMIT ")
                .push_bind(i64::from(query.limit()) + 1);
            let rows = statement
                .build()
                .fetch_all(&self.pool)
                .await
                .map_err(|_| DomainError::Internal)?;
            let has_more = rows.len() > usize::from(query.limit());
            let rows = rows.into_iter().take(usize::from(query.limit()));
            let mut items = Vec::new();
            let mut last_cursor = None;
            for row in rows {
                let id = row.get::<Uuid, _>("id");
                let normalized_name = row.get::<String, _>("normalized_name");
                last_cursor = Some((normalized_name, id));
                items.push(public_summary_from_row(&row));
            }
            let next_cursor = if has_more {
                last_cursor
                    .map(|(name, id)| encode_directory_cursor(&query, &name, id))
                    .transpose()
                    .map_err(|_| DomainError::Internal)?
            } else {
                None
            };
            Ok(PublicClinicPage { items, next_cursor })
        })
    }

    fn public_directory_detail<'a>(
        &'a self,
        slug: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<PublicClinicDetail, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let row = sqlx::query(&format!(
                "SELECT c.id, c.slug, c.name, c.timezone, {NORMALIZED_CLINIC_NAME_SQL} AS normalized_name, p.clinic_id AS profile_clinic_id, p.locality_id, p.address_line, p.postal_code, p.website_url, p.short_description, l.name AS locality_name, province.name AS province_name FROM clinics c LEFT JOIN clinic_directory_profiles p ON p.clinic_id = c.id LEFT JOIN geographic_localities l ON l.id = p.locality_id LEFT JOIN geographic_provinces province ON province.id = l.province_id WHERE c.slug = $1 AND c.publication_status = 'published'"
            ))
            .bind(slug)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?
            .ok_or(DomainError::NotFound)?;
            let summary = public_summary_from_row(&row);
            let profile = if row.get::<Option<Uuid>, _>("profile_clinic_id").is_some() {
                Some(PublicClinicProfile {
                    province: row.get("province_name"),
                    locality: row.get("locality_name"),
                    address_line: row.get("address_line"),
                    postal_code: row.get("postal_code"),
                    website_url: row.get("website_url"),
                    short_description: row.get("short_description"),
                })
            } else {
                None
            };
            let professionals = sqlx::query_as::<_, (Uuid, String)>(
                "SELECT id, display_name FROM professionals WHERE clinic_id = $1 AND active ORDER BY display_name, id",
            )
            .bind(summary.id)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?;
            let mut public_professionals = Vec::new();
            for (id, display_name) in professionals {
                let service_ids = sqlx::query_scalar(
                    "SELECT service_id FROM professional_services WHERE professional_id = $1 ORDER BY service_id",
                )
                .bind(id)
                .fetch_all(&self.pool)
                .await
                .map_err(|_| DomainError::Internal)?;
                public_professionals.push(ProfessionalSummary {
                    id,
                    display_name,
                    service_ids,
                });
            }
            let services = sqlx::query_as::<_, (Uuid, String, i32, i32)>(
                "SELECT id, name, duration_minutes, price_cents FROM services WHERE clinic_id = $1 AND active ORDER BY name, id",
            )
            .bind(summary.id)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?
            .into_iter()
            .map(|(id, name, duration_minutes, price_cents)| ServiceSummary {
                id,
                name,
                duration_minutes,
                price_cents,
            })
            .collect();
            Ok(PublicClinicDetail {
                summary,
                profile,
                professionals: public_professionals,
                services,
            })
        })
    }

    fn availability<'a>(
        &'a self,
        slug: &'a str,
        professional_id: Uuid,
        service_id: Uuid,
        date: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Availability, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let date_value = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .map_err(|_| DomainError::InvalidRequest)?;
            let (clinic_id, timezone) = sqlx::query_as::<_, (Uuid, String)>(
                "SELECT id, timezone FROM clinics WHERE slug = $1 AND publication_status = 'published'",
            )
            .bind(slug)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?
            .ok_or(DomainError::NotFound)?;
            let dow = date_value.weekday().num_days_from_sunday() as i16;
            temporal::validate_timezone(&timezone).map_err(|_| DomainError::Internal)?;
            let service = sqlx::query_as::<_, (String,i32,i32)>("SELECT name, duration_minutes, price_cents FROM services WHERE id=$1 AND clinic_id=$2 AND active").bind(service_id).bind(clinic_id).fetch_optional(&self.pool).await.map_err(|_| DomainError::Internal)?.ok_or(DomainError::NotFound)?;
            let professional_exists = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM professionals WHERE id=$1 AND clinic_id=$2 AND active)").bind(professional_id).bind(clinic_id).fetch_one(&self.pool).await.map_err(|_| DomainError::Internal)?;
            if !professional_exists {
                return Err(DomainError::NotFound);
            }
            let offered = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM professional_services WHERE professional_id=$1 AND service_id=$2 AND clinic_id=$3)").bind(professional_id).bind(service_id).bind(clinic_id).fetch_one(&self.pool).await.map_err(|_| DomainError::Internal)?;
            if !offered {
                return Err(DomainError::InvalidProfessionalService);
            }
            let schedule_rows = sqlx::query_as::<_, (String, String)>(
                "SELECT start_time::text, end_time::text FROM professional_schedules WHERE professional_id=$1 AND day_of_week=$2 ORDER BY start_time, end_time",
            )
            .bind(professional_id)
            .bind(dow)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?;
            let windows = eligible_schedule_occurrences(date_value, &timezone, schedule_rows)?;
            let occupied = sqlx::query_as::<_, (chrono::DateTime<chrono::Utc>,chrono::DateTime<chrono::Utc>)>("SELECT starts_at, ends_at FROM appointments WHERE professional_id=$1 AND status IN ('confirmed','completed')")
                .bind(professional_id)
                .fetch_all(&self.pool)
                .await
                .map_err(|_| DomainError::Internal)?;
            let duration = chrono::Duration::minutes(i64::from(service.1));
            let mut slots = Vec::new();
            let now = self.clock.now();
            for (start, end) in windows {
                let mut cursor = start;
                while cursor + duration <= end {
                    let slot_end = cursor + duration;
                    if cursor > now && !occupied.iter().any(|(a, b)| cursor < *b && slot_end > *a) {
                        slots.push(Slot {
                            starts_at: cursor,
                            ends_at: slot_end,
                        });
                    }
                    cursor = slot_end;
                }
            }
            Ok(Availability {
                clinic_id,
                timezone,
                professional_id,
                service_id,
                date: date.to_owned(),
                duration_minutes: service.1,
                slots,
            })
        })
    }
    fn service_duration_and_offering<'a>(
        &'a self,
        request: &'a BookingRequest,
    ) -> Pin<Box<dyn Future<Output = Result<Option<i32>, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let published = sqlx::query_scalar::<_, bool>(
                "SELECT publication_status = 'published' FROM clinics WHERE id = $1",
            )
            .bind(request.clinic_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?
            .ok_or(DomainError::NotFound)?;
            if !published {
                return Err(DomainError::NotFound);
            }
            let professional =
                sqlx::query("SELECT clinic_id, active FROM professionals WHERE id = $1")
                    .bind(request.professional_id)
                    .fetch_optional(&self.pool)
                    .await
                    .map_err(|_| DomainError::Internal)?
                    .ok_or(DomainError::NotFound)?;
            if !professional.get::<bool, _>("active") {
                return Err(DomainError::NotFound);
            }
            let service = sqlx::query(
                "SELECT clinic_id, duration_minutes, active FROM services WHERE id = $1",
            )
            .bind(request.service_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?
            .ok_or(DomainError::NotFound)?;
            if !service.get::<bool, _>("active") {
                return Err(DomainError::NotFound);
            }
            let professional_clinic: Uuid = professional.get("clinic_id");
            let service_clinic: Uuid = service.get("clinic_id");
            if professional_clinic != request.clinic_id || service_clinic != request.clinic_id {
                return Ok(None);
            }
            let offering = sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM professional_services WHERE professional_id = $1 AND service_id = $2 AND clinic_id = $3)")
                .bind(request.professional_id).bind(request.service_id).bind(request.clinic_id)
                .fetch_one(&self.pool).await.map_err(|_| DomainError::Internal)?;
            if !offering {
                return Ok(None);
            }
            let duration: i32 = service.get("duration_minutes");
            Ok(Some(duration))
        })
    }
    fn create<'a>(
        &'a self,
        request: BookingRequest,
        ends_at: chrono::DateTime<chrono::Utc>,
    ) -> Pin<Box<dyn Future<Output = Result<Appointment, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let appointment = Appointment {
                id: Uuid::new_v4(),
                clinic_id: request.clinic_id,
                patient_id: request.patient_id,
                professional_id: request.professional_id,
                service_id: request.service_id,
                starts_at: request.starts_at,
                ends_at,
                status: AppointmentStatus::Confirmed,
            };
            for attempt in 1..=MAX_INSERT_ATTEMPTS {
                let mut tx = self.pool.begin().await.map_err(|_| DomainError::Internal)?;
                sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
                    .execute(&mut *tx)
                    .await
                    .map_err(|_| DomainError::Internal)?;
                let (published, timezone): (bool, String) = sqlx::query_as(
                    "SELECT publication_status = 'published', timezone FROM clinics WHERE id=$1 FOR UPDATE",
                )
                .bind(appointment.clinic_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?
                .ok_or(DomainError::NotFound)?;
                if !published {
                    return Err(DomainError::NotFound);
                }
                let professional_active: Option<bool> = sqlx::query_scalar(
                    "SELECT active FROM professionals WHERE id=$1 AND clinic_id=$2",
                )
                .bind(appointment.professional_id)
                .bind(appointment.clinic_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?;
                if professional_active != Some(true) {
                    return Err(DomainError::NotFound);
                }
                let service = sqlx::query("SELECT clinic_id, duration_minutes, active FROM services WHERE id=$1 AND clinic_id=$2")
                    .bind(appointment.service_id)
                    .bind(appointment.clinic_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|_| DomainError::Internal)?
                    .ok_or(DomainError::NotFound)?;
                if !service.get::<bool, _>("active") {
                    return Err(DomainError::NotFound);
                }
                let offered = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM professional_services WHERE professional_id=$1 AND service_id=$2 AND clinic_id=$3)")
                    .bind(appointment.professional_id)
                    .bind(appointment.service_id)
                    .bind(appointment.clinic_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|_| DomainError::Internal)?;
                if !offered {
                    return Err(DomainError::InvalidProfessionalService);
                }
                let current_duration: i32 = service.get("duration_minutes");
                let current_end = booking_end(appointment.starts_at, current_duration)?;
                if current_end != appointment.ends_at {
                    return Err(DomainError::InvalidProfessionalService);
                }
                let local_date = temporal::local_date_for_instant(appointment.starts_at, &timezone)
                    .map_err(|_| DomainError::Internal)?;
                let dow = local_date.weekday().num_days_from_sunday() as i16;
                let schedule_rows = sqlx::query_as::<_, (String, String)>(
                    "SELECT start_time::text, end_time::text FROM professional_schedules WHERE professional_id=$1 AND day_of_week=$2 ORDER BY start_time, end_time",
                )
                .bind(appointment.professional_id)
                .bind(dow)
                .fetch_all(&mut *tx)
                .await
                .map_err(|_| DomainError::Internal)?;
                let covered = eligible_schedule_occurrences(local_date, &timezone, schedule_rows)?
                    .into_iter()
                    .any(|(start, end)| {
                        start <= appointment.starts_at && end >= appointment.ends_at
                    });
                if !covered {
                    return Err(DomainError::OutsideSchedule);
                }
                let result = sqlx::query(
                    "INSERT INTO appointments \
                     (id, clinic_id, patient_id, professional_id, \
                      service_id, starts_at, ends_at, status) \
                     VALUES ($1,$2,$3,$4,$5,$6,$7,'confirmed')",
                )
                .bind(appointment.id)
                .bind(appointment.clinic_id)
                .bind(appointment.patient_id)
                .bind(appointment.professional_id)
                .bind(appointment.service_id)
                .bind(appointment.starts_at)
                .bind(appointment.ends_at)
                .execute(&mut *tx)
                .await;
                match result {
                    Ok(_) => {
                        tx.commit().await.map_err(|_| DomainError::Internal)?;
                        if attempt > 1 {
                            tracing::info!(attempts = attempt, "appointment_insert_recovered");
                        }
                        return Ok(appointment);
                    }
                    Err(error) => match classify_insert_error(&error) {
                        InsertFailure::Conflict => return Err(DomainError::AppointmentConflict),
                        InsertFailure::Deadlock if attempt < MAX_INSERT_ATTEMPTS => {
                            tx.rollback().await.map_err(|_| DomainError::Internal)?;
                            tokio::time::sleep(INSERT_RETRY_DELAY).await;
                        }
                        InsertFailure::Deadlock | InsertFailure::Other => {
                            return Err(DomainError::Internal);
                        }
                    },
                }
            }
            Err(DomainError::Internal)
        })
    }
}

impl crate::application::PatientProfileRepository for PostgresAppointmentRepository {
    fn get_profile<'a>(
        &'a self,
        user_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Option<PatientProfile>, DomainError>> + Send + 'a>>
    {
        Box::pin(async move {
            sqlx::query_as::<_, (Uuid,String,String,Option<String>,Option<String>,Option<chrono::NaiveDate>,Option<String>,Option<String>,Option<String>,Option<String>)>("SELECT user_id, first_name, last_name, document_type, document_number, birth_date, contact_email, phone, province, city FROM patient_profiles WHERE user_id=$1")
                .bind(user_id).fetch_optional(&self.pool).await.map_err(|_| DomainError::Internal).map(|row| row.map(|(user_id,first_name,last_name,document_type,document_number,birth_date,contact_email,phone,province,city)| PatientProfile { user_id: crate::identity::UserId::new(user_id), first_name,last_name,document_type,document_number,birth_date,contact_email,phone,province,city }))
        })
    }
    fn save_profile<'a>(
        &'a self,
        profile: PatientProfile,
    ) -> Pin<Box<dyn Future<Output = Result<bool, DomainError>> + Send + 'a>> {
        Box::pin(async move {
            let exists = sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM patient_profiles WHERE user_id=$1)",
            )
            .bind(profile.user_id.as_uuid())
            .fetch_one(&self.pool)
            .await
            .map_err(|_| DomainError::Internal)?;
            sqlx::query("INSERT INTO patient_profiles (user_id,first_name,last_name,document_type,document_number,birth_date,contact_email,phone,province,city) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT (user_id) DO UPDATE SET first_name=EXCLUDED.first_name,last_name=EXCLUDED.last_name,document_type=EXCLUDED.document_type,document_number=EXCLUDED.document_number,birth_date=EXCLUDED.birth_date,contact_email=EXCLUDED.contact_email,phone=EXCLUDED.phone,province=EXCLUDED.province,city=EXCLUDED.city,updated_at=now()")
                .bind(profile.user_id.as_uuid()).bind(profile.first_name).bind(profile.last_name).bind(profile.document_type).bind(profile.document_number).bind(profile.birth_date).bind(profile.contact_email).bind(profile.phone).bind(profile.province).bind(profile.city).execute(&self.pool).await.map_err(|_| DomainError::Internal)?;
            Ok(!exists)
        })
    }
}

const MAX_INSERT_ATTEMPTS: usize = 3;
const INSERT_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(50);
type UtcInterval = (chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>);

#[derive(Debug, Clone, Copy)]
enum InsertFailure {
    Conflict,
    Deadlock,
    Other,
}

fn classify_insert_error(error: &sqlx::Error) -> InsertFailure {
    match error
        .as_database_error()
        .and_then(|error| error.try_downcast_ref::<PgDatabaseError>())
    {
        Some(error) if error.code() == "23P01" => InsertFailure::Conflict,
        Some(error) if error.code() == "40P01" => InsertFailure::Deadlock,
        _ => InsertFailure::Other,
    }
}

fn eligible_schedule_occurrences(
    date: NaiveDate,
    timezone: &str,
    rows: Vec<(String, String)>,
) -> Result<Vec<UtcInterval>, DomainError> {
    let mut occurrences = Vec::with_capacity(rows.len());
    for (start_text, end_text) in rows {
        let start = parse_schedule_time(&start_text)?;
        let end = parse_schedule_time(&end_text)?;
        match temporal::resolve_schedule_occurrence(date, start, end, timezone) {
            Ok(Some(occurrence)) => occurrences.push((occurrence.starts_at, occurrence.ends_at)),
            Ok(None) | Err(temporal::TemporalEligibilityError::InvalidLocalValue) => {}
            Err(_) => return Err(DomainError::Internal),
        }
    }
    Ok(occurrences)
}

fn parse_schedule_time(value: &str) -> Result<NaiveTime, DomainError> {
    if value.starts_with("24:") {
        return Err(DomainError::Internal);
    }
    let parsed =
        NaiveTime::parse_from_str(value, "%H:%M:%S%.f").map_err(|_| DomainError::Internal)?;
    if parsed.nanosecond() % 1_000 != 0 {
        return Err(DomainError::Internal);
    }
    Ok(parsed)
}

#[allow(dead_code)]
async fn insert_with_retry<F, Fut>(
    appointment: Appointment,
    mut insert: F,
) -> Result<Appointment, DomainError>
where
    F: FnMut(Appointment) -> Fut,
    Fut: Future<Output = Result<(), InsertFailure>>,
{
    for attempt in 1..=MAX_INSERT_ATTEMPTS {
        match insert(appointment.clone()).await {
            Ok(()) => {
                if attempt > 1 {
                    tracing::info!(attempts = attempt, "appointment_insert_recovered");
                }
                return Ok(appointment);
            }

            Err(InsertFailure::Conflict) => {
                return Err(DomainError::AppointmentConflict);
            }

            Err(InsertFailure::Deadlock) if attempt < MAX_INSERT_ATTEMPTS => {
                tracing::warn!(
                    sqlstate = "40P01",
                    attempt,
                    max_attempts = MAX_INSERT_ATTEMPTS,
                    "appointment_insert_retry"
                );

                tokio::time::sleep(INSERT_RETRY_DELAY).await;
            }

            Err(InsertFailure::Deadlock) => {
                tracing::error!(
                    sqlstate = "40P01",
                    attempts = attempt,
                    "appointment_insert_retries_exhausted"
                );

                return Err(DomainError::Internal);
            }

            Err(InsertFailure::Other) => {
                return Err(DomainError::Internal);
            }
        }
    }

    Err(DomainError::Internal)
}

#[cfg(test)]
mod retry_tests {
    use super::*;
    use std::{collections::VecDeque, future::ready};

    #[test]
    fn name_search_escapes_like_wildcards_as_literals() {
        assert_eq!(escape_like_literal(r"100%_\\"), r"100\%\_\\\\");
    }

    fn appointment() -> Appointment {
        Appointment {
            id: Uuid::new_v4(),
            clinic_id: Uuid::new_v4(),
            patient_id: Uuid::new_v4(),
            professional_id: Uuid::new_v4(),
            service_id: Uuid::new_v4(),
            starts_at: "2026-12-03T14:00:00Z".parse().unwrap(),
            ends_at: "2026-12-03T14:30:00Z".parse().unwrap(),
            status: AppointmentStatus::Confirmed,
        }
    }

    async fn run_sequence(
        sequence: Vec<Result<(), InsertFailure>>,
    ) -> (Result<Appointment, DomainError>, usize) {
        let mut outcomes = VecDeque::from(sequence);
        let mut attempts = 0;

        let result = insert_with_retry(appointment(), |_| {
            attempts += 1;
            ready(outcomes.pop_front().expect("Unexpected attempt"))
        })
        .await;

        (result, attempts)
    }

    #[tokio::test]
    async fn tu01_success_without_retry() {
        let (result, attempts) = run_sequence(vec![Ok(())]).await;
        assert!(result.is_ok());
        assert_eq!(attempts, 1);
    }

    #[tokio::test]
    async fn tu02_conflict_without_retry() {
        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Conflict)]).await;

        assert!(matches!(result, Err(DomainError::AppointmentConflict)));
        assert_eq!(attempts, 1);
    }

    #[tokio::test]
    async fn tu03_deadlock_then_success() {
        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Deadlock), Ok(())]).await;

        assert!(result.is_ok());
        assert_eq!(attempts, 2);
    }

    #[tokio::test]
    async fn tu04_deadlock_then_conflict() {
        let (result, attempts) = run_sequence(vec![
            Err(InsertFailure::Deadlock),
            Err(InsertFailure::Conflict),
        ])
        .await;

        assert!(matches!(result, Err(DomainError::AppointmentConflict)));
        assert_eq!(attempts, 2);
    }

    #[tokio::test]
    async fn tu05_two_deadlocks_then_success() {
        let (result, attempts) = run_sequence(vec![
            Err(InsertFailure::Deadlock),
            Err(InsertFailure::Deadlock),
            Ok(()),
        ])
        .await;

        assert!(result.is_ok());
        assert_eq!(attempts, 3);
    }

    #[tokio::test]
    async fn tu06_retry_budget_exhausted() {
        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Deadlock); 3]).await;

        assert!(matches!(result, Err(DomainError::Internal)));
        assert_eq!(attempts, 3);
    }

    #[tokio::test]
    async fn tu07_other_error_without_retry() {
        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Other)]).await;

        assert!(matches!(result, Err(DomainError::Internal)));
        assert_eq!(attempts, 1);
    }

    #[tokio::test]
    async fn tu08_deadlock_then_other_error() {
        let (result, attempts) = run_sequence(vec![
            Err(InsertFailure::Deadlock),
            Err(InsertFailure::Other),
        ])
        .await;

        assert!(matches!(result, Err(DomainError::Internal)));
        assert_eq!(attempts, 2);
    }

    #[tokio::test]
    async fn tu09_preserves_uuid_and_parameters() {
        let original = appointment();
        let expected = serde_json::to_value(&original).unwrap();
        let mut attempts = 0;

        let result = insert_with_retry(original, |candidate| {
            assert_eq!(serde_json::to_value(&candidate).unwrap(), expected);

            attempts += 1;

            ready(if attempts == 1 {
                Err(InsertFailure::Deadlock)
            } else {
                Ok(())
            })
        })
        .await;

        assert_eq!(attempts, 2);
        assert_eq!(serde_json::to_value(result.unwrap()).unwrap(), expected);
    }

    #[tokio::test]
    async fn tv01_postgres_sqlstate_classification() {
        let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");

        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .expect("PostgreSQL connection failed");

        for (state, expected) in [
            ("40P01", "deadlock"),
            ("23P01", "conflict"),
            ("40001", "other"),
            ("23505", "other"),
        ] {
            let statement = format!(
                "DO $$ BEGIN RAISE EXCEPTION \
                 'Verification error' USING ERRCODE = '{state}'; END $$;"
            );

            let error = sqlx::query(&statement)
                .execute(&pool)
                .await
                .expect_err("Expected PostgreSQL error");

            let database_error = error.as_database_error().expect("Expected database error");

            assert_eq!(database_error.code().as_deref(), Some(state));

            let actual = match classify_insert_error(&error) {
                InsertFailure::Deadlock => "deadlock",
                InsertFailure::Conflict => "conflict",
                InsertFailure::Other => "other",
            };

            assert_eq!(actual, expected, "SQLSTATE {state}");
        }

        assert!(matches!(
            classify_insert_error(&sqlx::Error::PoolClosed),
            InsertFailure::Other
        ));
    }

    #[tokio::test]
    async fn tv02a_retry_waits_are_respected() {
        let mut timestamps = Vec::new();

        let result = insert_with_retry(appointment(), |_| {
            timestamps.push(std::time::Instant::now());

            ready(if timestamps.len() < 3 {
                Err(InsertFailure::Deadlock)
            } else {
                Ok(())
            })
        })
        .await;

        assert!(result.is_ok());
        assert_eq!(timestamps.len(), 3);

        for pair in timestamps.windows(2) {
            let elapsed = pair[1].duration_since(pair[0]);

            assert!(
                elapsed >= std::time::Duration::from_millis(50),
                "Retry occurred too early: {elapsed:?}"
            );
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn tv02b_retry_logging_events() {
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct LogBuffer(Arc<Mutex<Vec<u8>>>, std::thread::ThreadId);

        impl Write for LogBuffer {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if std::thread::current().id() == self.1 {
                    self.0.lock().unwrap().extend_from_slice(bytes);
                }
                Ok(bytes.len())
            }

            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let buffer = Arc::new(Mutex::new(Vec::new()));
        let writer = LogBuffer(buffer.clone(), std::thread::current().id());

        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_ansi(false)
            .without_time()
            .with_writer(move || writer.clone())
            .finish();

        tracing::subscriber::set_global_default(subscriber)
            .expect("Unable to install test subscriber");

        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Deadlock), Ok(())]).await;

        assert!(result.is_ok());
        assert_eq!(attempts, 2);

        let (result, attempts) = run_sequence(vec![Err(InsertFailure::Deadlock); 3]).await;

        assert!(matches!(result, Err(DomainError::Internal)));
        assert_eq!(attempts, 3);

        let logs = String::from_utf8(buffer.lock().unwrap().clone()).unwrap();

        assert_eq!(logs.matches("appointment_insert_retry").count(), 3);

        assert_eq!(logs.matches("appointment_insert_recovered").count(), 1);

        assert_eq!(
            logs.matches("appointment_insert_retries_exhausted").count(),
            1
        );

        assert!(logs.lines().any(|line| {
            line.contains("WARN")
                && line.contains("appointment_insert_retry")
                && line.contains("40P01")
                && line.contains("max_attempts=3")
        }));

        assert!(logs.lines().any(|line| {
            line.contains("INFO")
                && line.contains("appointment_insert_recovered")
                && line.contains("attempts=2")
        }));

        assert!(logs.lines().any(|line| {
            line.contains("ERROR")
                && line.contains("appointment_insert_retries_exhausted")
                && line.contains("attempts=3")
                && line.contains("40P01")
        }));
    }
}
