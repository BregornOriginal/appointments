# Phase 4 Implementation Summary — Scheduling & Availability

- **Status:** `READY`
- **Canonical References:** [ADR-0006](../adr/ADR-0006-bigint-pks-and-selective-public-uuids.md), [ADR-0007](../adr/ADR-0007-date-time-and-timezone-strategy.md), [ADR-0009](../adr/ADR-0009-pundit-authorization-and-tenant-isolation.md), [permissions-matrix.md](../architecture/permissions-matrix.md), [openapi.yaml](../api/openapi.yaml)

## Implemented Capabilities

1. **Per-Clinic Scheduling Settings (`clinics`):**
   - `slot_interval_minutes` (`INTEGER`, default `15`, `5..120`, multiple of `5`, independent of service duration).
   - `availability_horizon_days` (`INTEGER`, default `30`, `1..365`).
2. **Recurring Weekly Schedules (`professional_schedules`):**
   - Native PostgreSQL local `TIME` columns (`00:00:00`–`24:00:00` via `LocalWallTimeType`), `day_of_week` (`0..6`), immutable `public_id` (`UUID`).
   - Concurrency-safe overlap prevention via PostgreSQL **`btree_gist` exclusion constraint** (`professional_schedules_no_overlap` on `professional_id WITH =, day_of_week WITH =, int4range(EXTRACT(EPOCH FROM start_time)::integer, EXTRACT(EPOCH FROM end_time)::integer, '[)') WITH && WHERE active = TRUE`), allowing contiguous intervals (`[09:00, 12:00)` + `[12:00, 15:00)`).
   - Overnight schedules (`start_time > end_time`) are atomically split across consecutive days (`day` `start..24:00` + `(day + 1) % 7` `00:00..end`) via `Scheduling::CreateSchedule`.
3. **Time-Offs / Blocks (`professional_time_offs`):**
   - Supports partial-day, full-day, and multi-day absences stored as UTC `TIMESTAMPTZ` (`ends_at > starts_at`).
   - Internal `reason` is restricted strictly to institutional endpoints and is **never exposed** on public endpoints.
4. **Centralized Availability Engine (`Availability::ListSlots` & `Availability::TimezoneWindow`):**
   - Merges contiguous working intervals (including split overnight continuations across midnight).
   - Handles DST spring-forward gaps and fall-back overlaps deterministically via `TZInfo::Timezone`.
   - Steps slots by `clinic.slot_interval_minutes` and emits only slots where the full `service.duration_minutes` fits continuously without overlapping `professional_time_offs` or injected `occupied_intervals` (Phase 5 hook for appointments).
   - Enforces `availability_horizon_days` and filters past slots (`starts_at <= now`) on public availability queries.
5. **Centralized Clinic Calendar (`Availability::BuildClinicCalendar`) & Frontend UI:**
   - Institutional Portal tab **"Agenda y Calendario (Fase 4)"** for managing recurring schedules, time-offs, and viewing the centralized weekly clinic calendar (`owner` & `secretary` of `approved` organizations).
   - Public clinic detail page (`/clinicas/:slug`) interactive availability lookup displaying real UTC slots formatted in the clinic's IANA timezone (no booking button until Phase 5).
