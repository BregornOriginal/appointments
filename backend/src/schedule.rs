use chrono::{NaiveTime, Timelike};
use thiserror::Error;

use crate::clinic::{ClinicId, ProfessionalId};

/// PostgreSQL's EXTRACT(DOW ...) numbering: Sunday is zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum DayOfWeek {
    Sunday = 0,
    Monday = 1,
    Tuesday = 2,
    Wednesday = 3,
    Thursday = 4,
    Friday = 5,
    Saturday = 6,
}

impl TryFrom<u8> for DayOfWeek {
    type Error = ScheduleError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Sunday),
            1 => Ok(Self::Monday),
            2 => Ok(Self::Tuesday),
            3 => Ok(Self::Wednesday),
            4 => Ok(Self::Thursday),
            5 => Ok(Self::Friday),
            6 => Ok(Self::Saturday),
            _ => Err(ScheduleError::InvalidDay(value)),
        }
    }
}

impl TryFrom<i16> for DayOfWeek {
    type Error = ScheduleError;

    fn try_from(value: i16) -> Result<Self, Self::Error> {
        u8::try_from(value)
            .ok()
            .and_then(|value| Self::try_from(value).ok())
            .ok_or_else(|| ScheduleError::InvalidDay(value.clamp(0, u8::MAX as i16) as u8))
    }
}

impl From<DayOfWeek> for u8 {
    fn from(value: DayOfWeek) -> Self {
        value as u8
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ScheduleError {
    #[error("invalid day of week: {0}")]
    InvalidDay(u8),
    #[error("schedule interval must have start before end")]
    InvalidInterval,
    #[error("schedule contains a duplicate interval")]
    DuplicateInterval,
    #[error("schedule intervals overlap")]
    OverlappingIntervals,
    #[error("schedule time has finer than microsecond precision")]
    SubMicrosecondPrecision,
    #[error("schedule time contains a leap second")]
    LeapSecond,
    #[error("schedule time cannot be 24:00")]
    EndOfDay,
    #[error("schedule professional identity cannot change")]
    IdentityChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WeeklyScheduleInterval {
    day: DayOfWeek,
    start: NaiveTime,
    end: NaiveTime,
}

impl WeeklyScheduleInterval {
    pub fn new(day: DayOfWeek, start: NaiveTime, end: NaiveTime) -> Result<Self, ScheduleError> {
        if start >= end {
            return Err(ScheduleError::InvalidInterval);
        }
        for value in [start, end] {
            if value.nanosecond() >= 1_000_000_000 {
                return Err(ScheduleError::LeapSecond);
            }
            if value.nanosecond() % 1_000 != 0 {
                return Err(ScheduleError::SubMicrosecondPrecision);
            }
            if value == NaiveTime::from_hms_opt(0, 0, 0).unwrap() && value == end && start != value
            {
                return Err(ScheduleError::EndOfDay);
            }
        }
        Ok(Self { day, start, end })
    }

    pub fn day(&self) -> DayOfWeek {
        self.day
    }

    pub fn start(&self) -> NaiveTime {
        self.start
    }

    pub fn end(&self) -> NaiveTime {
        self.end
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfessionalWeeklySchedule {
    clinic_id: ClinicId,
    professional_id: ProfessionalId,
    intervals: Vec<WeeklyScheduleInterval>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleReplacementTransition {
    NoOp,
    Replaced(ProfessionalWeeklySchedule),
}

impl ProfessionalWeeklySchedule {
    pub fn new(
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
        intervals: Vec<WeeklyScheduleInterval>,
    ) -> Result<Self, ScheduleError> {
        let intervals = normalize(intervals)?;
        Ok(Self {
            clinic_id,
            professional_id,
            intervals,
        })
    }

    pub fn clinic_id(&self) -> ClinicId {
        self.clinic_id
    }

    pub fn professional_id(&self) -> ProfessionalId {
        self.professional_id
    }

    pub fn intervals(&self) -> &[WeeklyScheduleInterval] {
        &self.intervals
    }

    pub fn replace(
        &mut self,
        clinic_id: ClinicId,
        professional_id: ProfessionalId,
        intervals: Vec<WeeklyScheduleInterval>,
    ) -> Result<ScheduleReplacementTransition, ScheduleError> {
        if clinic_id != self.clinic_id || professional_id != self.professional_id {
            return Err(ScheduleError::IdentityChanged);
        }
        let candidate = Self::new(clinic_id, professional_id, intervals)?;
        if candidate == *self {
            return Ok(ScheduleReplacementTransition::NoOp);
        }
        *self = candidate.clone();
        Ok(ScheduleReplacementTransition::Replaced(candidate))
    }
}

fn normalize(
    mut intervals: Vec<WeeklyScheduleInterval>,
) -> Result<Vec<WeeklyScheduleInterval>, ScheduleError> {
    intervals.sort_unstable();
    for pair in intervals.windows(2) {
        let current = pair[0];
        let next = pair[1];
        if current == next {
            return Err(ScheduleError::DuplicateInterval);
        }
        if current.day == next.day && next.start < current.end {
            return Err(ScheduleError::OverlappingIntervals);
        }
    }
    Ok(intervals)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn professional() -> ProfessionalId {
        ProfessionalId::new(Uuid::from_u128(1))
    }

    fn clinic() -> ClinicId {
        ClinicId::new(Uuid::from_u128(2))
    }

    fn time(value: &str) -> NaiveTime {
        NaiveTime::parse_from_str(value, "%H:%M").unwrap()
    }

    fn interval(day: DayOfWeek, start: &str, end: &str) -> WeeklyScheduleInterval {
        WeeklyScheduleInterval::new(day, time(start), time(end)).unwrap()
    }

    #[test]
    fn day_of_week_matches_existing_database_numbering() {
        assert_eq!(u8::from(DayOfWeek::Sunday), 0);
        assert_eq!(DayOfWeek::try_from(4u8), Ok(DayOfWeek::Thursday));
        assert_eq!(DayOfWeek::try_from(7u8), Err(ScheduleError::InvalidDay(7)));
    }

    #[test]
    fn normalizes_multiple_intervals_deterministically() {
        let schedule = ProfessionalWeeklySchedule::new(
            clinic(),
            professional(),
            vec![
                interval(DayOfWeek::Tuesday, "13:00", "14:00"),
                interval(DayOfWeek::Monday, "09:00", "10:00"),
                interval(DayOfWeek::Tuesday, "09:00", "10:00"),
            ],
        )
        .unwrap();
        assert_eq!(schedule.intervals()[0].day(), DayOfWeek::Monday);
        assert_eq!(schedule.intervals()[1].start(), time("09:00"));
    }

    #[test]
    fn rejects_invalid_duplicate_and_overlapping_intervals() {
        assert_eq!(
            WeeklyScheduleInterval::new(DayOfWeek::Monday, time("10:00"), time("10:00")),
            Err(ScheduleError::InvalidInterval)
        );
        let duplicate = interval(DayOfWeek::Monday, "09:00", "10:00");
        assert_eq!(
            ProfessionalWeeklySchedule::new(clinic(), professional(), vec![duplicate, duplicate]),
            Err(ScheduleError::DuplicateInterval)
        );
        assert_eq!(
            ProfessionalWeeklySchedule::new(
                clinic(),
                professional(),
                vec![
                    interval(DayOfWeek::Monday, "09:00", "11:00"),
                    interval(DayOfWeek::Monday, "10:00", "12:00"),
                ],
            ),
            Err(ScheduleError::OverlappingIntervals)
        );
        for candidate in [
            vec![
                interval(DayOfWeek::Monday, "09:00", "12:00"),
                interval(DayOfWeek::Monday, "10:00", "11:00"),
            ],
            vec![
                interval(DayOfWeek::Monday, "09:00", "11:00"),
                interval(DayOfWeek::Monday, "10:30", "12:00"),
            ],
        ] {
            assert_eq!(
                ProfessionalWeeklySchedule::new(clinic(), professional(), candidate),
                Err(ScheduleError::OverlappingIntervals)
            );
        }
    }

    #[test]
    fn rejects_submicrosecond_and_leap_second_values() {
        let submicro = NaiveTime::from_hms_nano_opt(9, 0, 0, 1_001).unwrap();
        assert_eq!(
            WeeklyScheduleInterval::new(DayOfWeek::Monday, time("09:00"), submicro),
            Err(ScheduleError::SubMicrosecondPrecision)
        );
        let leap = NaiveTime::from_hms_nano_opt(23, 59, 59, 1_000_000_000).unwrap();
        assert_eq!(
            WeeklyScheduleInterval::new(DayOfWeek::Monday, time("23:00"), leap),
            Err(ScheduleError::LeapSecond)
        );
    }

    #[test]
    fn accepts_adjacent_intervals_and_empty_schedule() {
        let schedule = ProfessionalWeeklySchedule::new(
            clinic(),
            professional(),
            vec![
                interval(DayOfWeek::Monday, "09:00", "10:00"),
                interval(DayOfWeek::Monday, "10:00", "11:00"),
            ],
        )
        .unwrap();
        assert_eq!(schedule.intervals().len(), 2);
        assert!(
            ProfessionalWeeklySchedule::new(clinic(), professional(), vec![])
                .unwrap()
                .intervals()
                .is_empty()
        );
    }

    #[test]
    fn replacement_is_noop_for_equivalent_schedule_and_preserves_identity() {
        let mut schedule = ProfessionalWeeklySchedule::new(
            clinic(),
            professional(),
            vec![
                interval(DayOfWeek::Monday, "09:00", "10:00"),
                interval(DayOfWeek::Tuesday, "13:00", "14:00"),
            ],
        )
        .unwrap();
        assert_eq!(
            schedule
                .replace(
                    clinic(),
                    professional(),
                    vec![
                        interval(DayOfWeek::Monday, "09:00", "10:00"),
                        interval(DayOfWeek::Tuesday, "13:00", "14:00"),
                    ],
                )
                .unwrap(),
            ScheduleReplacementTransition::NoOp
        );
        assert_eq!(
            schedule.replace(ClinicId::new(Uuid::from_u128(9)), professional(), vec![],),
            Err(ScheduleError::IdentityChanged)
        );
    }

    #[test]
    fn equivalent_replacement_normalizes_order_and_effective_replacement_updates_state() {
        let mut schedule = ProfessionalWeeklySchedule::new(
            clinic(),
            professional(),
            vec![
                interval(DayOfWeek::Tuesday, "13:00", "14:00"),
                interval(DayOfWeek::Monday, "09:00", "10:00"),
            ],
        )
        .unwrap();
        let before = schedule.clone();
        assert_eq!(
            schedule
                .replace(
                    clinic(),
                    professional(),
                    vec![
                        interval(DayOfWeek::Monday, "09:00", "10:00"),
                        interval(DayOfWeek::Tuesday, "13:00", "14:00"),
                    ],
                )
                .unwrap(),
            ScheduleReplacementTransition::NoOp
        );
        assert_eq!(schedule, before);
        let transition = schedule.replace(clinic(), professional(), vec![]).unwrap();
        assert!(matches!(
            transition,
            ScheduleReplacementTransition::Replaced(ref value) if value.intervals().is_empty()
        ));
        assert!(schedule.intervals().is_empty());
        assert_eq!(schedule.clinic_id(), clinic());
        assert_eq!(schedule.professional_id(), professional());
        assert_eq!(
            schedule.replace(clinic(), professional(), vec![]).unwrap(),
            ScheduleReplacementTransition::NoOp
        );
    }

    #[test]
    fn invalid_replacement_leaves_existing_schedule_unchanged() {
        let mut schedule = ProfessionalWeeklySchedule::new(
            clinic(),
            professional(),
            vec![interval(DayOfWeek::Monday, "09:00", "10:00")],
        )
        .unwrap();
        let before = schedule.clone();
        assert_eq!(
            schedule.replace(
                clinic(),
                professional(),
                vec![
                    interval(DayOfWeek::Monday, "09:00", "11:00"),
                    interval(DayOfWeek::Monday, "10:00", "12:00"),
                ],
            ),
            Err(ScheduleError::OverlappingIntervals)
        );
        assert_eq!(schedule, before);
    }
}
