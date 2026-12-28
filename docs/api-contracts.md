# BookFlow API contracts

This document reconciles the registered HTTP routes with `backend/src/http.rs` and `backend/src/error.rs`. The companion [OpenAPI 3.1 specification](openapi.yaml) contains the verified public and administrative route inventory.

## Common contract

- JSON is used for request and response bodies unless a route returns `204`.
- Protected routes require `Authorization: Bearer <jwt>` validated through the configured OIDC issuer/JWKS. `GET /health` is public.
- BookFlow resolves the local user from the authenticated issuer/subject. Appointment requests never accept a patient selector.
- Authorization is deny-by-default. Clinic management routes additionally check local clinic membership/role or global authority.
- Errors use `{ "error": { "code": string, "message": string } }`; mappings are implemented in `backend/src/error.rs`.

## Operation inventory and traceability

The following operations are registered in `http.rs`. Handler names are the implementation anchors; injected application/guarded service types identify the application and authorization boundary.

| Method and path | Handler(s) | Auth / authorization | Success and side effects |
|---|---|---|---|
| `GET /health` | `health` | Public | `200`; no side effect. |
| `GET /api/v1/me` | `me` | Authenticated identity | `200`; identity lookup. |
| `GET, PUT /api/v1/me/profile` | `get_profile`, `put_profile` | Authenticated patient | `200`/`201`; reads or replaces profile. |
| `POST /api/v1/me/provision` | `provision_me` | Authenticated identity | `200`/`201`; creates or returns local identity mapping. |
| `GET, POST /api/v1/appointments` | `list_appointments`, `create_appointment` | Authenticated patient identity | `200`/`201`; list is patient-scoped, create derives patient and computes `ends_at`. |
| `GET /api/v1/clinics`, `GET /api/v1/clinics/{slug}` | `list_clinics`, `get_clinic` | Public | `200`; published clinic/directory reads. |
| `GET /api/v1/clinics/{slug}/availability` | `get_availability` | Public | `200`; validated professional/service/date availability query. |
| `GET, PUT /api/v1/management/clinics/{clinic_id}/directory-profile` | `get_management_directory_profile`, `put_management_directory_profile` | Clinic-authorized actor | `200`; PUT requires all seven keys, with non-null `locality_id` and six nullable fields, and audits the change. Invalid geography returns `400 invalid_request`. A previously assigned retired locality may be retained for unrelated edits. |
| `GET /api/v1/me/memberships` | `list_my_memberships` | Authenticated identity | `200`; no mutation. |
| `GET /api/v1/management/clinics/{clinic_id}` | `get_management_clinic` | Clinic-authorized actor | `200`; no mutation. |
| `GET /api/v1/management/clinics/{clinic_id}/memberships` | `list_management_memberships` | Clinic-authorized actor | `200`; no mutation. |
| `PUT /api/v1/management/clinics/{clinic_id}/memberships/{user_id}` | `put_management_membership` | Membership administrator | `200`; changes membership and audits it. |
| `GET /api/v1/admin/me`, `GET /api/v1/admin/clinics`, `GET /api/v1/admin/clinics/{clinic_id}` | `platform_me`, `platform_clinics`, `platform_clinic_detail` | Global authority | `200`; administrative reads. |
| `POST /api/v1/admin/clinics` | `platform_create_clinic` | Global authority | `201`; creates a draft clinic and its directory profile atomically. Requires `name`, `slug`, `timezone`, `province_id`, and `locality_id`; the selected locality must be available and belong to the province. Invalid geography returns `400 invalid_request`. |

Clinic publication requires an active owner and an associated available locality. Missing or retired geography returns `409 state_conflict` without publishing. Existing published clinics are not automatically unpublished when their locality retires. Legacy clinics without locality require explicit authorized assignment; these application-path checks do not enforce completeness against arbitrary SQL writes.
Creation records the existing global `clinic_create` audit and an initial clinic `clinic_directory_profile_replace` audit in the same transaction. The latter has no previous profile state and records the selected locality and derived province in its resulting state.
| `POST /api/v1/admin/clinics/{clinic_id}/publish`, `/unpublish` | `platform_publish_clinic`, `platform_unpublish_clinic` | Global authority | `200`; returns the complete clinic object `{clinic_id, name, slug, timezone, publication_status, created_at}` and audits state changes. Repeating either operation is idempotent and returns the same `200` clinic response without a duplicate lifecycle audit. |
| `GET /api/v1/admin/clinics/{clinic_id}/owners` | `platform_owners` | Global authority | `200`; owner read. |
| `PUT, DELETE /api/v1/admin/clinics/{clinic_id}/owners/{user_id}` | `platform_assign_owner`, `platform_revoke_owner` | Global authority | `204`; changes ownership and audits it. |
| `GET /api/v1/admin/users/eligible-owners` | `platform_eligible_owners` | Global authority | `200`; eligible-user read. |
| `GET, POST /api/v1/management/clinics/{clinic_id}/professionals` | `list_professionals`, `create_professional` | Clinic operational authorization | `200`/`201`; create is audited. |
| `GET, PATCH /api/v1/management/clinics/{clinic_id}/professionals/{professional_id}` | `get_professional`, `rename_professional` | Clinic operational authorization | `200`; reads/renames professional. |
| `POST /.../professionals/{professional_id}/deactivate`, `/reactivate` | state handlers | Clinic operational authorization | `204`; state change and audit. |
| `GET, POST /api/v1/management/clinics/{clinic_id}/services` | `list_services`, `create_service` | Clinic operational authorization | `200`/`201`; create is audited. |
| `GET, PATCH /.../services/{service_id}` | `get_service`, `update_service` | Clinic operational authorization | `200`; reads/updates service. |
| `POST /.../services/{service_id}/deactivate`, `/reactivate` | state handlers | Clinic operational authorization | `204`; state change and audit. |
| `GET /api/v1/me/memberships/{clinic_id}/professional/services` | `list_my_professional_services` | Professional membership | `200`; no mutation. |
| `GET /.../professionals/{professional_id}/services`, `GET /.../services/{service_id}/professionals` | association list handlers | Clinic operational authorization | `200`; association reads. |
| `PUT, DELETE /.../professionals/{professional_id}/services/{service_id}` | `assign_association`, `remove_association` | Clinic operational authorization | `204`; association and audit changes. |
| `GET /api/v1/me/memberships/{clinic_id}/professional` | `get_my_professional` | Professional membership | `200`; no mutation. |
| `GET, PUT /.../professionals/{professional_id}/schedule` | schedule handlers | Clinic operational authorization | `200`; PUT replaces schedule and audits it. |
| `GET, PUT, DELETE /.../professionals/{professional_id}/account` | account handlers | Clinic operational authorization | `200`/`204`; explicit internal-user linkage. |
| `POST /api/v1/management/accounts` | `create_account` | Provisioning service authorization | `201`; creates account and audit record. |

Path abbreviations (`/...`) expand the immediately preceding `/api/v1/management/clinics/{clinic_id}` prefix. Exact path, parameter, request, response, status, and error details are defined in `openapi.yaml` where externally verifiable.

## Errors, constraints, and verification

`ApiError` maps `not_found` to `404`, invalid requests and schedule/past-time violations to `400`, forbidden to `403`, duplicate accounts and appointment conflicts to `409`, and internal failures to `500`. `ClinicApiError` additionally maps business and concurrency conflicts to `409`. Appointment creation preserves the domain rules in `docs/domain-rules.md`, including authenticated patient derivation and PostgreSQL temporal conflict enforcement.

The route-to-handler mapping is verified directly from `http.rs`; error codes/statuses are verified in `error.rs`; application, authorization, persistence, and test relationships are anchored by the injected service types and `backend/tests/`. Private DTOs, pagination defaults, and some handler-specific validation messages are not generated into a public schema, so the OpenAPI document marks those response shapes as source-derived rather than guessing. A test’s existence is not treated as complete coverage.

## Evidence matrix

| Capability | Implementation | API | Database | Tests | Execution evidence | Status |
|---|---|---|---|---|---|---|
| OIDC identity validation | `backend/src/auth.rs`, `backend/src/identity/` | `/api/v1/me`, `/provision` | identity migrations | `http_auth.rs`, `identity_persistence.rs` | Historical CI only | PARTIALLY_VERIFIED |
| Patient booking | `backend/src/application.rs`, `domain.rs` | appointments routes | appointment schema and exclusion rules | `appointment_rules.rs`, `http_postgres.rs` | Historical CI only | PARTIALLY_VERIFIED |
| Clinic authorization | `backend/src/clinic_authorization.rs`, `clinic_application.rs` | management routes | memberships/audit schema | `clinic_authorization` unit tests, `http_clinic_auth.rs`, `guarded_membership_mutations.rs` | Historical CI only | TEST_VERIFIED |
| Platform administration | `backend/src/platform_administration.rs` | `/api/v1/admin/*` | global-authority migrations | `platform_administration.rs`, `http_platform_auth.rs`, `global_authority_*` | Historical CI only | TEST_VERIFIED |
| Geographic directory | `backend/src/georef_*`, `geographic*.rs` | public directory/profile routes | migration 0014 and audit extensions | `geographic_directory_migrations.rs`, `public_directory_persistence.rs` | No current execution recorded | PARTIALLY_VERIFIED |
| Account creation/linkage | `account_provisioning.rs`, `professional_account*.rs` | account routes | migration 0019 | account creation/account persistence tests | Historical CI only | PARTIALLY_VERIFIED |

The matrix records evidence level, not a claim of complete coverage.

## Independent recovery instructions

Expected branch: `feat/bookflow-rust-foundation`. Read in this order: `AGENTS.md`,
`docs/architecture.md`, `docs/domain-rules.md`, this file, `openapi.yaml`,
`database-migrations-0014-0019.md`, `docs/quality.md`, then the source and tests
listed below. Route registration and handlers are in `backend/src/http.rs`;
authentication is in `backend/src/auth.rs`; local identity is in
`backend/src/identity/`; clinic authorization is in
`backend/src/clinic_authorization.rs`; persistence is in the corresponding
`*_persistence.rs` modules; migrations are in `backend/migrations/`; tests are
in `backend/tests/`; and CI is `.github/workflows/quality.yml`.

Outstanding work is precise DTO extraction, operation-by-operation test
mapping, a locally executed OpenAPI validator, and current execution evidence.
Preserve authenticated patient derivation, deny-by-default clinic isolation,
typed audit integrity, ordered migrations, and PostgreSQL temporal guarantees.
