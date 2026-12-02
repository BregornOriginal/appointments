---
name: bookflow-database
description: >-
  Use this skill when designing or modifying BookFlow's PostgreSQL schema, migrations,
  foreign keys, check constraints, exclusion constraints, indexes, or concurrency
  guarantees for appointments and clinic resources.
---

# BookFlow Database Skill (PostgreSQL)

Before changing schema or migrations, read the shared domain rules in [domain-rules.md](../../references/domain-rules.md) and the ER diagram in [architecture.md](../../../docs/architecture.md).

## Schema & Integrity Rules
- Use PostgreSQL `timestamptz` (`t.timestamptz`) for all instant columns (`starts_at`, `ends_at`).
- Store monetary amounts as integer cents (`price_cents >= 0`) and durations as positive integers (`duration_minutes > 0`) enforced with database `CHECK` constraints.
- Every foreign key MUST have both a `foreign_key: true` constraint and an index.
- Enforce uniqueness at the database level:
  - `users.email` (case-insensitive / lowercased unique index)
  - `clinics.slug`
  - `professional_services (professional_id, service_id)`
- Enforce `CHECK (ends_at > starts_at)` on `appointments`.

## Concurrency & Non-Overlapping Appointments
- Enable the `btree_gist` extension in a dedicated migration before creating exclusion constraints.
- Never rely solely on application validations or a composite unique index `(professional_id, starts_at)`—a unique index cannot prevent partial overlaps.
- Maintain the partial GiST exclusion constraint on `appointments`:
  ```sql
  ALTER TABLE appointments
  ADD CONSTRAINT appointments_no_overlapping_active_slots
  EXCLUDE USING gist (
    professional_id WITH =,
    tstzrange(starts_at, ends_at, '[)') WITH &&
  )
  WHERE (status IN ('confirmed', 'completed'));
  ```
- Because Rails `schema.rb` may not faithfully dump custom GiST exclusion constraints depending on Rails/adapter settings, prefer `config.active_record.schema_format = :sql` (`db/structure.sql`) once PostgreSQL is running locally, or verify the constraint is preserved in test DB setup.

## Safe Migration Practices
- Never run destructive commands (`db:reset`, `db:drop`) on non-test databases without explicit user authorization.
- For future migrations on large existing tables, use `disable_ddl_transaction!` and `algorithm: :concurrently` when adding indexes.
- Keep migrations reversible (`up`/`down` or reversible DSL) and verify with `bundle exec rails db:migrate` against the test/development database when PostgreSQL is available.
