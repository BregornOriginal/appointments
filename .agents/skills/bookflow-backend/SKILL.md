---
name: bookflow-backend
description: >-
  Use this skill when designing, implementing, or reviewing BookFlow's Ruby on Rails API:
  controllers, services, authentication, clinic/patient authorization, JSON contracts,
  appointment booking/status transitions, availability calculation, or RSpec tests.
---

# BookFlow Backend Skill (Ruby on Rails API + RSpec)

Before making backend changes, read the shared domain rules in [domain-rules.md](../../references/domain-rules.md) and the API contracts in [architecture.md](../../../docs/architecture.md).

## Architecture Conventions
- Rails API-only application located in `backend/`, versioned under `/api/v1`.
- Keep controllers thin: parse params, enforce authentication/authorization, delegate business logic to `app/services/`, and render via explicit serializers in `app/serializers/`.
- Never expose raw ActiveRecord models with `render json: record`; always serialize explicit JSON contracts.
- Keep `patient_id` derived strictly from `current_user` on patient booking endpoints; never permit `patient_id` in booking params.

## Authentication & Authorization
- Enforce authentication on all patient and clinic-admin endpoints; only public directory/availability endpoints allow unauthenticated reads, and only for `published` clinics.
- Scope every query by actor:
  - `patient`: `current_user.appointments` only.
  - `clinic_admin`: `current_user.managed_clinic` resources only.
- Return `401 Unauthorized` when unauthenticated and `403 Forbidden` when authenticated without permission.

## Booking & Availability Rules
- Compute `ends_at = starts_at + service.duration_minutes.minutes` inside `Appointments::Book` and persist snapshots (`duration_minutes_snapshot`, `price_cents_snapshot`).
- Validate that `clinic` is `published`, `professional` and `service` belong to `clinic`, and `professional` offers `service`.
- Create appointments with `status: :confirmed`.
- Rescue PostgreSQL exclusion constraint violations (`PG::ExclusionViolation` / SQLSTATE `23P01`) and application overlap errors as `Appointments::SlotUnavailableError`, rendering **HTTP 409** using the stable `slot_unavailable` JSON shape from `domain-rules.md`.
- Calculate availability slots in the clinic's `timezone`, returning ISO-8601 UTC instants and excluding `confirmed` and `completed` intervals under half-open `[start, end)` semantics.

## RSpec Verification
- Write focused specs in `backend/spec/` covering:
  - Half-open boundary slots (`10:00-10:30` + `10:30-11:00` allowed; partial overlaps rejected).
  - Concurrent booking conflict -> HTTP 409 `slot_unavailable`.
  - Cross-clinic / unassigned-service rejection -> HTTP 422.
  - `patient_id` tampering ignored (always uses authenticated patient).
  - Role and clinic authorization boundaries.
  - Clinic timezone day-boundary conversions and status transitions (`cancelled` frees slot, `completed` keeps slot occupied).
- Run `bundle exec rspec` (and `bundle exec rubocop` if configured) from `backend/`.
