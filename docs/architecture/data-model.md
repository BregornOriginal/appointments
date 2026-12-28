# Data Model (Phase 1 IAM Foundation)

> **Status:** All Phase 1 IAM tables (`users`, `profiles`, `patient_profiles`, `legal_documents`, `user_legal_acceptances`, `audit_events`, `user_sessions`, `organizations`, `organization_memberships`, `organization_invitations`, `platform_memberships`), Phase 2 (`clinics`), Phase 3 (`professionals`, `services`, `professional_services`), and Phase 4 (`professional_schedules` with PostgreSQL `btree_gist` exclusion constraint + `professional_time_offs`) are implemented in PostgreSQL migrations and reflected in `backend/db/structure.sql`.

- **Related ADRs:** [ADR-0006](../adr/ADR-0006-bigint-pks-and-selective-public-uuids.md), [ADR-0007](../adr/ADR-0007-date-time-and-timezone-strategy.md)

## Database Standards

- **Internal Keys:** PostgreSQL `BIGINT` for all primary keys (`id`) and foreign keys (`*_id`).
- **Selective Public Identifiers:** Native PostgreSQL `UUID` v4 in column `public_id` (NOT NULL, UNIQUE, indexed, immutable after creation). Applied selectively to externally exposed entities (`users`, `organizations`, `clinics`, `professionals`, `appointments`). Never stored as `varchar`/`text`.
- **Temporal Types:**
  - `TIMESTAMPTZ` (UTC) for all instants (`created_at`, `updated_at`, `expires_at`, `revoked_at`, `accepted_at`, `starts_at`, `ends_at`).
  - `DATE` for civil dates (e.g., `birth_date`).
  - `TIME` for recurring local clinic schedules (interpreted via clinic IANA `timezone`, default `America/Argentina/Buenos_Aires`).
- **Schema Format:** `db/structure.sql` to preserve PostgreSQL-native check constraints, partial unique indexes, and exclusion constraints.

## Phase 1 IAM Entities

| Entity | Public UUID? | Purpose & Key Invariants |
| :--- | :---: | :--- |
| `users` | Yes (`public_id`) | Authentication identity (`account_type`, normalized `email`, `status`, `confirmed_at`, Devise `:database_authenticatable`/`:confirmable`/`:recoverable` columns, `suspended_at`, `deactivated_at`). Immutable `public_id` & `account_type` enforced by DB trigger. Unique `(lower(email), account_type)` for `patient`/`clinic_staff`; globally exclusive email for `platform_staff` serialized via `pg_advisory_xact_lock` trigger (`BR-001`, `BR-002`). |
| `profiles` | No | Common personal profile attributes (`user_id` FK unique `ON DELETE RESTRICT`, `first_name`, `last_name`, optional `phone`). |
| `patient_profiles` | No | Patient-specific data (`user_id` FK unique `ON DELETE RESTRICT`, DB-enforced `account_type = 'patient'`, required `birth_date` `DATE` with age >= 18 invariant in `America/Argentina/Buenos_Aires` civil date, optional identification triad `document_type`/`document_number`/`document_country` with strict all-or-nothing parity `CHECK`). |
| `organizations` | Yes (`public_id`) | Legal/institutional entity (`legal_name`, `display_name`, `status` in `draft\|pending_review\|approved\|rejected\|suspended\|closed`). Separate from `clinics` (Phase 2). *(Scheduled for Phase 1.4)* |
| `organization_memberships` | No | Contextual role linking `user_id` (`clinic_staff`) and `organization_id` with `role` (`owner\|secretary`) and `status` (`active\|suspended\|revoked`). Partial unique index enforcing at most 1 active `owner` per operational organization in MVP (`BR-014`). *(Scheduled for Phase 1.4)* |
| `organization_invitations` | Evaluate in 1.4 | Owner-issued single-use expiring invitations (`organization_id`, `invited_by_user_id`, `email`, `role`, `token_digest`, `expires_at`, `accepted_at`, `revoked_at`). *(Scheduled for Phase 1.4)* |
| `platform_memberships` | No | Granular administrative authorization for `platform_staff` users (`user_id`, `role`, `status`, `granted_by_user_id`). *(Scheduled for Phase 1.5)* |
| `user_sessions` | No | Revocable server-side session records (`user_id`, `session_token_digest`, `expires_at`, `revoked_at`, `last_seen_at`, user-agent/IP metadata minimized). *(Scheduled for Phase 1.3)* |
| `legal_documents` | No | Versioned terms of service (`terms_of_service`), privacy notices (`privacy_notice`), and explicit consents (`data_consent`) with exact version `content`, DB-verified SHA-256 `content_digest`, `version`, `locale`, `published_at`, and `effective_at` (`effective_at >= published_at` when published). Immutable once published via DB trigger. |
| `user_legal_acceptances` | No | Immutable record of user acceptance (`user_id`, `legal_document_id`, `accepted_at`, `created_at`), DB-enforcing non-future `accepted_at` (`<= clock_timestamp()`), published & effective document at `accepted_at`, unique `(user_id, legal_document_id)`, and `BEFORE UPDATE OR DELETE` immutability trigger. |
| `audit_events` | No | Append-only audit log of sensitive administrative and security events (`actor_user_id` nullable FK, `action`, `outcome` in `success\|failure\|denied`, optional `request_id`, paired `target_type`/`target_id`, sanitized `metadata` JSONB object, `occurred_at` `TIMESTAMPTZ`). `UPDATE` always blocked; `DELETE` follows deny-by-default DB role authorization (`PG::InsufficientPrivilege` for all non-superuser application roles regardless of name, even if `SET LOCAL` is attempted), reserving future controlled retention purges (`PD-015`) strictly for a PostgreSQL superuser or dedicated `appointments_audit_purger` role with `SET LOCAL appointments.allow_audit_event_purge = 'on'`. Future optional FKs: `actor_session_id` (Phase 1.3) and `organization_id` (Phase 1.4). |

## Phase 1 Conceptual ER Diagram

```mermaid
erDiagram
    USERS ||--o| PROFILES : has
    USERS ||--o| PATIENT_PROFILES : has_patient_profile
    USERS ||--o{ USER_SESSIONS : holds
    USERS ||--o{ USER_LEGAL_ACCEPTANCES : accepts
    LEGAL_DOCUMENTS ||--o{ USER_LEGAL_ACCEPTANCES : versioned_by
    USERS ||--o{ ORGANIZATION_MEMBERSHIPS : belongs_to
    ORGANIZATIONS ||--o{ ORGANIZATION_MEMBERSHIPS : has
    ORGANIZATIONS ||--o{ ORGANIZATION_INVITATIONS : issues
    USERS ||--o{ ORGANIZATION_INVITATIONS : invited_by
    USERS ||--o| PLATFORM_MEMBERSHIPS : authorized_as
    USERS |o--o{ AUDIT_EVENTS : acts_in
```
