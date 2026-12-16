use chrono::{NaiveTime, Timelike};
use sqlx::{PgPool, Postgres, Row, Transaction};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    clinic::{ClinicId, ProfessionalId, ProfessionalName},
    clinic_application::ClinicApplicationError,
    clinic_authorization::{
        Permission, authorize_permission, authorize_professional_schedule_read,
    },
    clinic_persistence::{
        ClinicPersistenceError, classify_sqlx_error, read_memberships_in_transaction,
    },
    identity::UserId,
    professional_account_persistence::{
        ProfessionalAccountError, resolve_linked_professional_for_schedule,
    },
    schedule::{DayOfWeek, ProfessionalWeeklySchedule, WeeklyScheduleInterval},
};

#[derive(Debug, Error)]
pub enum SchedulePersistenceError {
    #[error("schedule persistence failure")]
    Persistence(#[source] ClinicPersistenceError),
    #[error("invalid persisted schedule: {0}")]
    Integrity(String),
    #[error("invalid schedule replacement: {0}")]
    Validation(String),
}

impl From<ClinicPersistenceError> for SchedulePersistenceError {
    fn from(error: ClinicPersistenceError) -> Self {
        Self::Persistence(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PersistedInterval {
    id: Uuid,
    interval: WeeklyScheduleInterval,
}

#[derive(Clone)]
pub struct PostgresScheduleRepository {
    pool: PgPool,
}

impl PostgresScheduleRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn get(
        &self,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
    ) -> Result<Option<ProfessionalWeeklySchedule>, SchedulePersistenceError> {
        let professional_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM professionals WHERE id=$1 AND clinic_id=$2)",
        )
        .bind(professional_id.as_uuid())
        .bind(clinic_id.as_uuid())
        .fetch_one(&self.pool)
        .await
        .map_err(classify_sqlx_error)?;
        if !professional_exists {
            return Ok(None);
        }
        let rows = sqlx::query(
            "SELECT id, day_of_week, start_time::text AS start_text, end_time::text AS end_text
             FROM professional_schedules
             WHERE professional_id=$1
             ORDER BY day_of_week, start_time, end_time, id",
        )
        .bind(professional_id.as_uuid())
        .fetch_all(&self.pool)
        .await
        .map_err(classify_sqlx_error)?;
        hydrate(clinic_id, professional_id, rows)
            .map(Some)
            .map_err(SchedulePersistenceError::Integrity)
    }
}

pub struct GuardedScheduleService {
    pool: PgPool,
}

impl GuardedScheduleService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn read(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
    ) -> Result<ProfessionalWeeklySchedule, ClinicApplicationError> {
        let (mut tx, _linked_professional) = self
            .begin_guarded_read(actor, clinic_id, professional_id)
            .await?;
        let rows = self
            .load_professional_schedule(&mut tx, clinic_id, professional_id, false)
            .await?;
        let result = hydrate(clinic_id, professional_id, rows).map_err(|error| {
            ClinicApplicationError::from(SchedulePersistenceError::Integrity(error))
        })?;
        tx.commit()
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        Ok(result)
    }

    /// Resolve only the authenticated actor's own professional linkage while
    /// holding the clinic coordination lock and using the current membership.
    pub async fn resolve_own_professional(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
    ) -> Result<Option<ProfessionalId>, ClinicApplicationError> {
        Ok(self
            .resolve_own_professional_details(actor, clinic_id)
            .await?
            .map(|(professional_id, _)| professional_id))
    }

    pub async fn resolve_own_professional_details(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
    ) -> Result<Option<(ProfessionalId, String)>, ClinicApplicationError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
            .bind(clinic_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?
            .ok_or(ClinicApplicationError::NotFound)?;
        let membership = read_memberships_in_transaction(
            &mut tx,
            Some(clinic_id.as_uuid()),
            Some(actor.as_uuid()),
        )
        .await
        .map_err(ClinicApplicationError::from)?
        .into_iter()
        .next();
        authorize_permission(
            actor,
            clinic_id,
            membership.as_ref(),
            Permission::ReadClinic,
        )
        .map_err(|_| ClinicApplicationError::NotFound)?;
        authorize_permission(
            actor,
            clinic_id,
            membership.as_ref(),
            Permission::ReadOwnProfessionalSchedule,
        )
        .map_err(|_| ClinicApplicationError::Forbidden)?;
        let linked = resolve_linked_professional_for_schedule(&mut tx, clinic_id, actor)
            .await
            .map_err(schedule_linkage_error)?;
        let Some(professional_id) = linked else {
            tx.commit()
                .await
                .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
            return Ok(None);
        };
        let row = sqlx::query(
            "SELECT id,clinic_id,display_name AS name FROM professionals WHERE id=$1 AND clinic_id=$2",
        )
                .bind(professional_id.as_uuid())
                .bind(clinic_id.as_uuid())
                .fetch_optional(&mut *tx)
                .await
                .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?
                .ok_or(ClinicApplicationError::NotFound)?;
        let persisted_id: Uuid = row.try_get("id").map_err(|error| {
            ClinicApplicationError::from(ClinicPersistenceError::Integrity(error.to_string()))
        })?;
        let persisted_clinic_id: Uuid = row.try_get("clinic_id").map_err(|error| {
            ClinicApplicationError::from(ClinicPersistenceError::Integrity(error.to_string()))
        })?;
        if persisted_id != professional_id.as_uuid() || persisted_clinic_id != clinic_id.as_uuid() {
            return Err(ClinicApplicationError::from(
                ClinicPersistenceError::Integrity(
                    "linked professional identity does not match the clinic".into(),
                ),
            ));
        }
        let name: String = row.try_get("name").map_err(|error| {
            ClinicApplicationError::from(ClinicPersistenceError::Integrity(error.to_string()))
        })?;
        let name = ProfessionalName::from_persisted(&name).map_err(|error| {
            ClinicApplicationError::from(ClinicPersistenceError::Integrity(error.to_string()))
        })?;
        tx.commit()
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        Ok(Some((professional_id, name.as_str().to_owned())))
    }

    async fn begin_guarded_read(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        requested_professional_id: ProfessionalId,
    ) -> Result<(Transaction<'_, Postgres>, Option<ProfessionalId>), ClinicApplicationError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
            .bind(clinic_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?
            .ok_or(ClinicApplicationError::NotFound)?;
        let membership = read_memberships_in_transaction(
            &mut tx,
            Some(clinic_id.as_uuid()),
            Some(actor.as_uuid()),
        )
        .await
        .map_err(ClinicApplicationError::from)?
        .into_iter()
        .next();
        authorize_permission(
            actor,
            clinic_id,
            membership.as_ref(),
            Permission::ReadClinic,
        )
        .map_err(|_| ClinicApplicationError::NotFound)?;
        if authorize_permission(
            actor,
            clinic_id,
            membership.as_ref(),
            Permission::ReadClinicSchedules,
        )
        .is_ok()
        {
            return Ok((tx, None));
        }
        let linked = resolve_linked_professional_for_schedule(&mut tx, clinic_id, actor)
            .await
            .map_err(schedule_linkage_error)?;
        authorize_professional_schedule_read(
            actor,
            clinic_id,
            membership.as_ref(),
            requested_professional_id,
            linked,
        )
        .map_err(|_| ClinicApplicationError::Forbidden)?;
        Ok((tx, linked))
    }

    pub async fn replace(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
        intervals: Vec<WeeklyScheduleInterval>,
    ) -> Result<ProfessionalWeeklySchedule, ClinicApplicationError> {
        let requested = ProfessionalWeeklySchedule::new(clinic_id, professional_id, intervals)
            .map_err(|error| ClinicApplicationError::Validation(error.to_string()))?;
        let mut tx = self
            .begin_guarded(actor, clinic_id, Permission::ManageProfessionalSchedules)
            .await?;
        let rows = self
            .load_professional_schedule(&mut tx, clinic_id, professional_id, true)
            .await?;
        let existing = persisted_intervals(clinic_id, professional_id, &rows).map_err(|error| {
            ClinicApplicationError::from(SchedulePersistenceError::Integrity(error))
        })?;
        let current = ProfessionalWeeklySchedule::new(
            clinic_id,
            professional_id,
            existing.iter().map(|value| value.interval).collect(),
        )
        .map_err(|error| {
            ClinicApplicationError::from(SchedulePersistenceError::Integrity(error.to_string()))
        })?;
        if current == requested {
            tx.commit()
                .await
                .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
            return Ok(current);
        }

        let resulting = assign_row_ids(&existing, requested.intervals());
        let retained: Vec<Uuid> = resulting.iter().map(|value| value.id).collect();
        for old in existing
            .iter()
            .filter(|value| !retained.contains(&value.id))
        {
            sqlx::query("DELETE FROM professional_schedules WHERE id=$1")
                .bind(old.id)
                .execute(&mut *tx)
                .await
                .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        }
        for value in resulting
            .iter()
            .filter(|value| !existing.iter().any(|old| old.id == value.id))
        {
            sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,$3,$4,$5)")
                .bind(value.id)
                .bind(professional_id.as_uuid())
                .bind(i16::from(u8::from(value.interval.day())))
                .bind(value.interval.start())
                .bind(value.interval.end())
                .execute(&mut *tx)
                .await
                .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        }
        insert_audit(
            &mut tx,
            actor,
            clinic_id,
            professional_id,
            &existing,
            &resulting,
        )
        .await?;
        tx.commit()
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        Ok(requested)
    }

    async fn load_professional_schedule(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
        for_update: bool,
    ) -> Result<Vec<sqlx::postgres::PgRow>, ClinicApplicationError> {
        let professional_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM professionals WHERE id=$1 AND clinic_id=$2)",
        )
        .bind(professional_id.as_uuid())
        .bind(clinic_id.as_uuid())
        .fetch_one(&mut **tx)
        .await
        .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        if !professional_exists {
            return Err(ClinicApplicationError::NotFound);
        }
        let suffix = if for_update { " FOR UPDATE" } else { "" };
        let query = format!(
            "SELECT id, day_of_week, start_time::text AS start_text, end_time::text AS end_text FROM professional_schedules WHERE professional_id=$1 ORDER BY day_of_week, start_time, end_time, id{suffix}"
        );
        sqlx::query(&query)
            .bind(professional_id.as_uuid())
            .fetch_all(&mut **tx)
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))
    }

    async fn begin_guarded(
        &self,
        actor: UserId,
        clinic_id: ClinicId,
        permission: Permission,
    ) -> Result<Transaction<'_, Postgres>, ClinicApplicationError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *tx)
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?;
        sqlx::query("SELECT id FROM clinics WHERE id=$1 FOR UPDATE")
            .bind(clinic_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))?
            .ok_or(ClinicApplicationError::NotFound)?;
        let membership = read_memberships_in_transaction(
            &mut tx,
            Some(clinic_id.as_uuid()),
            Some(actor.as_uuid()),
        )
        .await
        .map_err(ClinicApplicationError::from)?
        .into_iter()
        .next();
        authorize_permission(
            actor,
            clinic_id,
            membership.as_ref(),
            Permission::ReadClinic,
        )
        .map_err(|_| ClinicApplicationError::NotFound)?;
        authorize_permission(actor, clinic_id, membership.as_ref(), permission)
            .map_err(|_| ClinicApplicationError::Forbidden)?;
        Ok(tx)
    }
}

fn parse_time(value: &str) -> Result<NaiveTime, String> {
    if value.starts_with("24:") {
        return Err("24:00 is not a supported schedule boundary".into());
    }
    let parsed = NaiveTime::parse_from_str(value, "%H:%M:%S%.f")
        .map_err(|error| format!("invalid PostgreSQL TIME {value:?}: {error}"))?;
    if parsed.nanosecond() >= 1_000_000_000 {
        return Err("leap-second schedule values are not supported".into());
    }
    if parsed.nanosecond() % 1_000 != 0 {
        return Err("sub-microsecond schedule precision is not supported".into());
    }
    Ok(parsed)
}

fn persisted_intervals(
    clinic_id: ClinicId,
    professional_id: ProfessionalId,
    rows: &[sqlx::postgres::PgRow],
) -> Result<Vec<PersistedInterval>, String> {
    rows.iter()
        .map(|row| {
            let id: Uuid = row.try_get("id").map_err(|error| error.to_string())?;
            let day: i16 = row
                .try_get("day_of_week")
                .map_err(|error| error.to_string())?;
            let start: String = row
                .try_get("start_text")
                .map_err(|error| error.to_string())?;
            let end: String = row.try_get("end_text").map_err(|error| error.to_string())?;
            let interval = WeeklyScheduleInterval::new(
                DayOfWeek::try_from(day).map_err(|error| error.to_string())?,
                parse_time(&start)?,
                parse_time(&end)?,
            )
            .map_err(|error| error.to_string())?;
            Ok(PersistedInterval { id, interval })
        })
        .collect::<Result<Vec<_>, _>>()
        .and_then(|values| {
            ProfessionalWeeklySchedule::new(
                clinic_id,
                professional_id,
                values.iter().map(|value| value.interval).collect(),
            )
            .map(|_| values)
            .map_err(|error| error.to_string())
        })
}

fn hydrate(
    clinic_id: ClinicId,
    professional_id: ProfessionalId,
    rows: Vec<sqlx::postgres::PgRow>,
) -> Result<ProfessionalWeeklySchedule, String> {
    let values = persisted_intervals(clinic_id, professional_id, &rows)?;
    ProfessionalWeeklySchedule::new(
        clinic_id,
        professional_id,
        values.iter().map(|value| value.interval).collect(),
    )
    .map_err(|error| error.to_string())
}

fn schedule_linkage_error(error: ProfessionalAccountError) -> ClinicApplicationError {
    match error {
        ProfessionalAccountError::Persistence(error) => ClinicApplicationError::from(error),
        ProfessionalAccountError::Integrity(message) => {
            ClinicApplicationError::Persistence(ClinicPersistenceError::Integrity(message))
        }
        ProfessionalAccountError::NotFound => ClinicApplicationError::NotFound,
        ProfessionalAccountError::Forbidden => ClinicApplicationError::Forbidden,
        ProfessionalAccountError::Validation(error) => {
            ClinicApplicationError::Validation(error.to_string())
        }
        ProfessionalAccountError::Conflict => ClinicApplicationError::BusinessConflict,
    }
}

fn assign_row_ids(
    existing: &[PersistedInterval],
    requested: &[WeeklyScheduleInterval],
) -> Vec<PersistedInterval> {
    requested
        .iter()
        .map(|interval| PersistedInterval {
            id: existing
                .iter()
                .find(|old| old.interval == *interval)
                .map(|old| old.id)
                .unwrap_or_else(Uuid::new_v4),
            interval: *interval,
        })
        .collect()
}

fn audit_state(values: &[PersistedInterval]) -> serde_json::Value {
    serde_json::Value::Array(
        values
            .iter()
            .map(|value| {
                serde_json::json!({
                    "id": value.id,
                    "day_of_week": u8::from(value.interval.day()),
                    "start_time": value.interval.start().format("%H:%M:%S%.6f").to_string(),
                    "end_time": value.interval.end().format("%H:%M:%S%.6f").to_string(),
                })
            })
            .collect(),
    )
}

async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: UserId,
    clinic_id: ClinicId,
    professional_id: ProfessionalId,
    previous: &[PersistedInterval],
    resulting: &[PersistedInterval],
) -> Result<(), ClinicApplicationError> {
    sqlx::query("INSERT INTO clinic_operational_audit(actor_user_id,clinic_id,operation,target_type,target_id,schedule_professional_id,previous_state,resulting_state) VALUES($1,$2,'professional_schedule_replace'::clinic_operational_audit_operation,'professional_schedule',$3,$3,$4,$5)")
        .bind(actor.as_uuid())
        .bind(clinic_id.as_uuid())
        .bind(professional_id.as_uuid())
        .bind(audit_state(previous))
        .bind(audit_state(resulting))
        .execute(&mut **tx)
        .await
        .map_err(|error| ClinicApplicationError::from(classify_sqlx_error(error)))
        .map(|_| ())
}

impl From<SchedulePersistenceError> for ClinicApplicationError {
    fn from(error: SchedulePersistenceError) -> Self {
        match error {
            SchedulePersistenceError::Persistence(error) => Self::from(error),
            SchedulePersistenceError::Integrity(message) => {
                Self::Persistence(ClinicPersistenceError::Integrity(message))
            }
            SchedulePersistenceError::Validation(message) => Self::Validation(message),
        }
    }
}
