# Database migration reference: 0014–0019

The SQL files remain authoritative; this reference documents their verified schema evolution and related code/tests.

## 0014 — `geographic_directory.sql`

Adds `georef_snapshots`, singleton `georef_catalog_state`, `geographic_provinces`, `geographic_localities`, and `clinic_directory_profiles`. Snapshot IDs and geographic IDs are text primary keys; localities reference provinces and snapshots; profiles reference clinics and localities. It enforces non-empty values, schema version `1`, unique snapshot content identity, activation-pair consistency, locality department pairing, and `available = (retired_in_snapshot_id IS NULL)`. It adds `geographic_localities_province_name_idx` and `clinic_directory_profiles_locality_idx`. It also creates trigger functions and triggers that make accepted snapshot metadata immutable, protect catalog truncation/deletion, require forward-only catalog activation, protect province/locality identity, and enforce locality retirement ordering and immutability. The migration seeds the catalog singleton with no active snapshot. Related modules are `georef_*`, `geographic.rs`, `geographic_persistence.rs`; relevant tests include `geographic_directory_migrations.rs`, `georef_transaction_*`, and `public_directory_persistence.rs`.

## 0015 — `clinic_directory_profile_audit_enums.sql`

Adds `clinic_directory_profile_replace` to `clinic_operational_audit_operation` and `clinic_directory_profile` to `clinic_operational_audit_target`. This makes directory-profile replacement representable in the existing typed audit vocabulary. It depends on the earlier operational audit enum definitions and is checked by `clinic_directory_profile_audit_migrations.rs`.

## 0016 — `clinic_directory_profile_audit_constraints.sql`

Adds `directory_profile_target_clinic_id UUID` to `clinic_operational_audit`, with a restricted foreign key to `clinics(id)`. It replaces the state and target consistency constraints so directory-profile replacement agrees with target type, operation, clinic, target ID, and JSON previous/resulting state. Related code is the directory-profile handler/application path; migration coverage is in `clinic_directory_profile_audit_migrations.rs`.

## 0017 — `administrative_bootstrap.sql`

Adds enum `administrative_bootstrap_status` (`pending`, `completed`) and singleton table `administrative_bootstrap_state` containing status, optional user, issuer, subject, and completion time. `user_id` references `users(id)` with `ON DELETE RESTRICT`; a consistency constraint requires empty identity fields for pending and all fields for completed. It inserts the initial `global`/`pending` row. Related modules/tests are `global_authority*`, `administrative_bootstrap.rs`, `global_authority_migrations.rs`, and `global_authority_lifecycle.rs`.

## 0018 — `operational_identity_bootstrap.sql`

Adds `operational_identities_completed BOOLEAN NOT NULL DEFAULT FALSE` to `administrative_bootstrap_state`. It depends on 0017 and persists operational bootstrap progress with the global singleton. Related evidence is in bootstrap and identity/account tests.

## 0019 — `account_creation_audit.sql`

Adds enum `account_creation_type` (`clinic_owner`, `professional`, `secretary`) and table `account_creation_audit`. Actor and target users, and optional clinic, are restricted foreign keys. The clinic constraint forbids a clinic for `clinic_owner` and requires one for `professional`/`secretary`; `external_subject` must contain non-whitespace. Related modules are `account_provisioning.rs`, `professional_account*`, and account creation/persistence/concurrency tests.

## Schema evolution and evidence

0014–0016 add the geographic directory and its audit integrity; 0017–0018 add bootstrap state; 0019 adds account-creation auditability. They are an ordered SQLx migration chain and must not be squashed. Migration tests verify selected objects and constraints; they do not prove every runtime path or production deployment state. API traceability is maintained in [api-contracts.md](api-contracts.md).
