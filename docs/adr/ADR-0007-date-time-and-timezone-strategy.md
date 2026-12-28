# ADR-0007: Date, Time, and Timezone Strategy

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

Appointment scheduling, recurring professional schedules, and adult age verification require unambiguous separation between temporal instants, civil dates, and local wall-clock business hours across timezones (initially `America/Argentina/Buenos_Aires`).

## Decision

- Store temporal instants using PostgreSQL `TIMESTAMPTZ` with application and database sessions normalized to UTC.
- Serialize temporal instants as ISO 8601 UTC strings in JSON APIs.
- Use PostgreSQL `DATE` for civil dates (including `birth_date`).
- Use PostgreSQL local `TIME` for recurring business schedules, paired with an IANA timezone identifier on the clinic (`America/Argentina/Buenos_Aires` initial default).
- Convert recurring local availability into concrete `TIMESTAMPTZ` instants when generating appointment slots.
- Explicitly configure Rails (`ActiveRecord` PostgreSQL adapter) so timestamps default to `timestamptz` and preserve schema fidelity via `db/structure.sql`.

## Alternatives Considered

- **Default Rails `timestamp without time zone`:** Rejected because it relies on implicit session timezone assumptions and risks subtle DST/timezone bugs.

## Consequences

- **Positive:** Unambiguous instant representation, clean DST/timezone handling, accurate civil date comparisons.
- **Trade-offs:** Requires explicit PostgreSQL adapter configuration and `structure.sql` discipline.

## Related Requirements

- [data-model.md](../architecture/data-model.md)
- [overview.md](../architecture/overview.md)
