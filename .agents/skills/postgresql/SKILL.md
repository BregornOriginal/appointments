---
name: postgresql
description: >-
  Use this skill when designing or modifying PostgreSQL schemas, migrations,
  constraints, indexes, public_id UUID columns, temporal column types, or
  database role and environment configurations.
---

# PostgreSQL

## Description
Database design, integrity, and security workflow for PostgreSQL `16.16` using `db/structure.sql`.

## Activation Conditions
Activate when designing tables, writing migrations, adding constraints/indexes, or updating `backend/config/database.yml`.

## Scope
- `backend/db/`, `backend/config/database.yml`, PostgreSQL adapter initializers, and database integrity specs.

## Required Inputs
- Logical data model (`docs/architecture/data-model.md`) and business invariants (`BR-*`).

## Relevant Documentation References
- [docs/architecture/data-model.md](../../../docs/architecture/data-model.md)
- [docs/adr/ADR-0006-bigint-pks-and-selective-public-uuids.md](../../../docs/adr/ADR-0006-bigint-pks-and-selective-public-uuids.md)
- [docs/adr/ADR-0007-date-time-and-timezone-strategy.md](../../../docs/adr/ADR-0007-date-time-and-timezone-strategy.md)
- [docs/adr/ADR-0010-environment-isolation.md](../../../docs/adr/ADR-0010-environment-isolation.md)

## Workflow
1. Use `BIGINT` for all internal PKs and FKs; add native PostgreSQL `UUID` v4 `public_id` (`NOT NULL`, `UNIQUE`, indexed, immutable) only where specified.
2. Use `TIMESTAMPTZ` (UTC) for instants, `DATE` for civil dates, and local `TIME` + clinic IANA timezone for recurring schedules.
3. Enforce critical invariants in PostgreSQL with foreign keys, check constraints, partial unique indexes, and exclusion constraints where justified.
4. Preserve `db/structure.sql` as the schema dump format and wrap multi-step mutations in explicit transactions.
5. Connect with a dedicated non-superuser application role across isolated `development`, `test`, `staging`, and `production` databases.

## Constraints
- Never store UUIDs as strings.
- Never delete/rewrite existing migrations or drop/reset databases without explicit authorization.
- Never introduce premature partitioning, sharding, or replication.

## Validation Checklist
- [ ] All PKs/FKs are `BIGINT`; selective `public_id` columns are native `uuid` + unique index.
- [ ] Temporal columns use `timestamptz`, `date`, or `time` appropriately.
- [ ] Critical business invariants enforced at DB level.
- [ ] `db/structure.sql` updated cleanly (when migrations are authorized).

## Expected Output
Database-level integrity specifications, safe migrations (in Phase 1.1+), and verified PostgreSQL configuration.
