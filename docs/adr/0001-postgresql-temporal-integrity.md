# ADR 0001: enforce availability in PostgreSQL

## Status

Accepted.

## Decision

Appointments use `timestamptz` start and end columns. PostgreSQL stores a generated `[)` `tstzrange` and an exclusion constraint on `(professional_id, appointment_range)` for `confirmed` and `completed` rows.

## Consequences

The database rejects race-condition overlaps that application prechecks cannot reliably prevent. SQLx migrations require PostgreSQL and the `btree_gist` extension. Cancelled rows do not participate in the constraint.
