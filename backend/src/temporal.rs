use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use jiff::{Timestamp, civil::DateTime as CivilDateTime, tz::TimeZone};

#[derive(Debug, thiserror::Error)]
pub enum TemporalEligibilityError {
    #[error("invalid clinic timezone")]
    InvalidTimezone,
    #[error("invalid local schedule value")]
    InvalidLocalValue,
    #[error("timestamp is outside chrono's supported range")]
    ChronoRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EligibleScheduleOccurrence {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

pub fn validate_timezone(timezone: &str) -> Result<(), TemporalEligibilityError> {
    TimeZone::get(timezone)
        .map(|_| ())
        .map_err(|_| TemporalEligibilityError::InvalidTimezone)
}

/// The sole production resolver for recurring local schedule occurrences.
/// Jiff's bundled IANA database rejects ambiguous and nonexistent local
/// endpoints, and transition inspection rejects intervals crossing an offset
/// change even when both endpoints are individually valid.
pub fn resolve_schedule_occurrence(
    date: NaiveDate,
    start: NaiveTime,
    end: NaiveTime,
    timezone: &str,
) -> Result<Option<EligibleScheduleOccurrence>, TemporalEligibilityError> {
    if start >= end {
        return Ok(None);
    }
    let timezone =
        TimeZone::get(timezone).map_err(|_| TemporalEligibilityError::InvalidTimezone)?;
    let start_local = parse_local_datetime(date, start)?;
    let end_local = parse_local_datetime(date, end)?;
    let start_zoned = timezone
        .to_ambiguous_zoned(start_local)
        .unambiguous()
        .map_err(|_| TemporalEligibilityError::InvalidLocalValue)?;
    let end_zoned = timezone
        .to_ambiguous_zoned(end_local)
        .unambiguous()
        .map_err(|_| TemporalEligibilityError::InvalidLocalValue)?;
    let start_timestamp = start_zoned.timestamp();
    let end_timestamp = end_zoned.timestamp();
    if end_timestamp <= start_timestamp {
        return Ok(None);
    }
    if timezone
        .following(start_timestamp)
        .next()
        .is_some_and(|transition| {
            transition.timestamp() > start_timestamp && transition.timestamp() < end_timestamp
        })
    {
        return Ok(None);
    }
    Ok(Some(EligibleScheduleOccurrence {
        starts_at: to_chrono(start_timestamp)?,
        ends_at: to_chrono(end_timestamp)?,
    }))
}

pub fn local_date_for_instant(
    instant: DateTime<Utc>,
    timezone: &str,
) -> Result<NaiveDate, TemporalEligibilityError> {
    let timezone =
        TimeZone::get(timezone).map_err(|_| TemporalEligibilityError::InvalidTimezone)?;
    let timestamp = from_chrono(instant)?;
    timezone
        .to_datetime(timestamp)
        .date()
        .to_string()
        .parse()
        .map_err(|_| TemporalEligibilityError::ChronoRange)
}

pub fn from_chrono(instant: DateTime<Utc>) -> Result<Timestamp, TemporalEligibilityError> {
    Timestamp::new(instant.timestamp(), instant.timestamp_subsec_nanos() as i32)
        .map_err(|_| TemporalEligibilityError::ChronoRange)
}

fn parse_local_datetime(
    date: NaiveDate,
    time: NaiveTime,
) -> Result<CivilDateTime, TemporalEligibilityError> {
    format!("{date} {time}")
        .parse()
        .map_err(|_| TemporalEligibilityError::InvalidLocalValue)
}

fn to_chrono(timestamp: Timestamp) -> Result<DateTime<Utc>, TemporalEligibilityError> {
    let seconds = timestamp.as_second();
    let nanoseconds = (timestamp.as_nanosecond() - i128::from(seconds) * 1_000_000_000) as u32;
    DateTime::from_timestamp(seconds, nanoseconds).ok_or(TemporalEligibilityError::ChronoRange)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(value: &str) -> NaiveDate {
        value.parse().unwrap()
    }
    fn time(value: &str) -> NaiveTime {
        value.parse().unwrap()
    }

    #[test]
    fn rejects_gap_and_fold_endpoints() {
        assert!(matches!(
            resolve_schedule_occurrence(
                date("2027-03-14"),
                time("02:00:00"),
                time("03:00:00"),
                "America/New_York",
            )
            .unwrap_err(),
            TemporalEligibilityError::InvalidLocalValue
        ));
        assert!(matches!(
            resolve_schedule_occurrence(
                date("2027-11-07"),
                time("01:00:00"),
                time("02:00:00"),
                "America/New_York",
            )
            .unwrap_err(),
            TemporalEligibilityError::InvalidLocalValue
        ));
    }

    #[test]
    fn rejects_transition_spanning_interval_but_preserves_unaffected_interval() {
        assert!(
            resolve_schedule_occurrence(
                date("2027-03-14"),
                time("01:30:00"),
                time("03:30:00"),
                "America/New_York",
            )
            .unwrap()
            .is_none()
        );
        assert!(
            resolve_schedule_occurrence(
                date("2027-03-14"),
                time("04:00:00"),
                time("05:00:00"),
                "America/New_York",
            )
            .unwrap()
            .is_some()
        );
    }
}
