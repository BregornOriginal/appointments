# Data Model (Phase 1 IAM Foundation)

> **Status:** Conceptual and logical specification for Phase 1. **No migrations or ActiveRecord models for these Phase 1 IAM entities are generated during Phase 1.0.** Legacy BookFlow tables in `backend/db/` remain untouched until explicitly scheduled for migration/replacement in Phase 1.1+.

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
| `users` | Yes (`public_id`) | Authentication identity (`account_type`, normalized `email`, `status`, `confirmed_at`, password digest). Unique `(lower(email), account_type)` for `patient`/`clinic_staff`; globally unique email for `platform_staff`. |
| `profiles` | No | Common personal profile attributes (`user_id` FK unique, `first_name`, `last_name`, optional `phone`). |
| `patient_profiles` | No | Patient-specific data (`user_id` FK unique, required `birth_date` `DATE` with age >= 18 invariant, optional identification fields requested when required at first booking). |
| `organizations` | Yes (`public_id`) | Legal/institutional entity (`legal_name`, `display_name`, `status` in `draft\|pending_review\|approved\|rejected\|suspended\|closed`). Separate from `clinics` (Phase 2). |
| `organization_memberships` | No | Contextual role linking `user_id` (`clinic_staff`) and `organization_id` with `role` (`owner\|secretary`) and `status` (`active\|suspended\|revoked`). Partial unique index enforcing at most 1 active `owner` per operational organization in MVP (`BR-014`). |
| `organization_invitations` | Evaluate in 1.4 | Owner-issued single-use expiring invitations (`organization_id`, `invited_by_user_id`, `email`, `role`, `token_digest`, `expires_at`, `accepted_at`, `revoked_at`). |
| `platform_memberships` | No | Granular administrative authorization for `platform_staff` users (`user_id`, `role`, `status`, `granted_by_user_id`). |
| `user_sessions` | No | Revocable server-side session records (`user_id`, `session_token_digest`, `expires_at`, `revoked_at`, `last_seen_at`, user-agent/IP metadata minimized). |
| `legal_documents` | No | Versioned terms of service, privacy notices, and consent texts (`document_type`, `version`, `locale`, `effective_at`, `content_digest`). |
| `user_legal_acceptances` | No | Immutable record of user acceptance (`user_id`, `legal_document_id`, `accepted_at`), keeping contractual acceptance separate from privacy/consent acknowledgments. |
| `audit_events` | No | Append-only audit log of sensitive administrative and security events (`actor_user_id`, `action`, `target_type`, `target_id`, `metadata_jsonb` sanitized, `occurred_at`). |

## Phase 1 Conceptual ER Diagram

```mermaid
erDiagram
    USERS ||--o| PROFILES : "has"
    USERS ||--o| PATIENT_PROFILES : "has (patient)"
    USERS ||--o{ USER_SESSIONS : "holds"
    USERS ||--o{ USER_LEGAL_ACCEPTANCES : "accepts"
    LEGAL_DOCUMENTS ||--o{ USER_LEGAL_ACCEPTANCES : "versioned_by"
    USERS ||--o{ ORGANIZATION_MEMBERSHIPS : "belongs_to (clinic_staff)"
    ORGANIZATIONS ||--o{ ORGANIZATION_MEMBERSHIPS : "has"
    ORGANIZATIONS ||--o{ ORGANIZATION_INVITATIONS : "issues"
    USERS ||--o{ ORGANIZATION_INVITATIONS : "invited_by (owner)"
    USERS ||--o| PLATFORM_MEMBERSHIPS : "authorized_as (platform_staff)"
    USERS ||--o{ AUDIT_EVENTS : "acts_in"
```
