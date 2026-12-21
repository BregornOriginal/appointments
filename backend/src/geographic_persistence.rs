use crate::geographic::{
    ClinicDirectoryProfile, DirectoryProfileFields, GeographicLocality, GeographicProvince,
    LocalityId, ProvinceId,
};
use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum GeographicPersistenceError {
    #[error("database failure")]
    Database(#[source] sqlx::Error),
    #[error("invalid persisted geographic value")]
    InvalidValue,
}

pub struct PostgresGeographicRepository {
    pool: PgPool,
}
impl PostgresGeographicRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
    pub async fn list_provinces(
        &self,
    ) -> Result<Vec<GeographicProvince>, GeographicPersistenceError> {
        let rows = sqlx::query("SELECT id, name FROM geographic_provinces ORDER BY name, id")
            .fetch_all(&self.pool)
            .await
            .map_err(GeographicPersistenceError::Database)?;
        rows.into_iter()
            .map(|row| {
                GeographicProvince::try_new(
                    ProvinceId::try_new(row.get::<String, _>("id"))
                        .map_err(|_| GeographicPersistenceError::InvalidValue)?,
                    row.get::<String, _>("name"),
                )
                .map_err(|_| GeographicPersistenceError::InvalidValue)
            })
            .collect()
    }
    pub async fn list_localities_by_province(
        &self,
        province_id: &ProvinceId,
    ) -> Result<Vec<GeographicLocality>, GeographicPersistenceError> {
        let rows = sqlx::query("SELECT id, province_id, name, department_id, department_name, category, available FROM geographic_localities WHERE province_id=$1 AND available=TRUE ORDER BY name, COALESCE(department_name,''), id").bind(province_id.as_str()).fetch_all(&self.pool).await.map_err(GeographicPersistenceError::Database)?;
        rows.into_iter().map(locality_from_row).collect()
    }
    pub async fn get_locality(
        &self,
        locality_id: &LocalityId,
    ) -> Result<Option<GeographicLocality>, GeographicPersistenceError> {
        let row = sqlx::query("SELECT id, province_id, name, department_id, department_name, category, available FROM geographic_localities WHERE id=$1").bind(locality_id.as_str()).fetch_optional(&self.pool).await.map_err(GeographicPersistenceError::Database)?;
        row.map(locality_from_row).transpose()
    }
    pub async fn get_profile(
        &self,
        clinic_id: Uuid,
    ) -> Result<Option<ClinicDirectoryProfile>, GeographicPersistenceError> {
        let row = sqlx::query("SELECT clinic_id, locality_id, address_line, postal_code, public_phone, public_email, website_url, short_description, updated_at FROM clinic_directory_profiles WHERE clinic_id=$1").bind(clinic_id).fetch_optional(&self.pool).await.map_err(GeographicPersistenceError::Database)?;
        row.map(profile_from_row).transpose()
    }
}

fn locality_from_row(
    row: sqlx::postgres::PgRow,
) -> Result<GeographicLocality, GeographicPersistenceError> {
    GeographicLocality::try_new(
        LocalityId::try_new(row.get::<String, _>("id"))
            .map_err(|_| GeographicPersistenceError::InvalidValue)?,
        ProvinceId::try_new(row.get::<String, _>("province_id"))
            .map_err(|_| GeographicPersistenceError::InvalidValue)?,
        row.get::<String, _>("name"),
        row.get("department_id"),
        row.get("department_name"),
        row.get::<String, _>("category"),
        row.get::<bool, _>("available"),
    )
    .map_err(|_| GeographicPersistenceError::InvalidValue)
}
fn profile_from_row(
    row: sqlx::postgres::PgRow,
) -> Result<ClinicDirectoryProfile, GeographicPersistenceError> {
    let fields = DirectoryProfileFields {
        address_line: row.get("address_line"),
        postal_code: row.get("postal_code"),
        public_phone: row.get("public_phone"),
        public_email: row.get("public_email"),
        website_url: row.get("website_url"),
        short_description: row.get("short_description"),
    };
    ClinicDirectoryProfile::try_new(
        row.get("clinic_id"),
        row.get::<Option<String>, _>("locality_id")
            .map(LocalityId::try_new)
            .transpose()
            .map_err(|_| GeographicPersistenceError::InvalidValue)?,
        fields,
        row.get::<DateTime<Utc>, _>("updated_at"),
    )
    .map_err(|_| GeographicPersistenceError::InvalidValue)
}
