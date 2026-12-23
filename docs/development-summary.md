# BookFlow development summary

## Purpose and recovery point

This document consolidates the accepted academic development history for the delivery branch. Historical milestone specifications and execution records were removed from the working tree after their relevant conclusions were preserved here; they remain recoverable from Git. The pre-cleanup baseline is preserved by the annotated tag `bookflow-pre-delivery-cleanup`, pointing to commit `d29d4ec04ff7b0f8fd75c482aef34345673ca846`.

## Functional evolution

- The foundation established the React frontend, Rust HTTP API, PostgreSQL persistence, Docker Compose runtime, and authenticated patient operations.
- M3 added the authenticated patient profile aggregate and patient isolation.
- M4 established clinic-scoped authorization, explicit membership roles, and application/persistence boundaries. Patient appointment operations remain independent of clinic membership.
- M5 added global administration and clinic lifecycle capabilities with deny-by-default authorization and auditability.
- M6 added clinic operational management for professionals, services, associations, schedules, account linkage, and the corresponding frontend workspace, while preserving explicit identity provisioning and ownership boundaries.
- M7 added the accepted academic-scope geographic directory and preparation capabilities. Geographic acquisition remains operator-controlled and is not a runtime startup dependency.

## Accepted architecture and contracts

The application remains a small monorepo with React, Rust, PostgreSQL, and Keycloak for local OIDC. PostgreSQL is the final concurrency boundary for appointment interval overlap using timezone-aware instants and `[start, end)` semantics. Appointment creation derives the patient from authenticated identity; clients do not submit `patient_id`. Conflicts use HTTP `409` with stable code `appointment_conflict`.

Clinic authorization is local and explicit. Keycloak authenticates identity but does not replace local clinic memberships. Authorization is deny-by-default. Professional account linkage is explicit and must use authoritative internal identifiers; names, emails, usernames, or external subjects are not lookup substitutes.

Migrations remain an ordered historical chain and are intentionally not squashed. The current architecture, API, domain, Docker, quality, ADR, and security documents are the active documentation set.

## Final functional and quality results

The accepted baseline passed the seven-job GitHub Actions workflow, run `50965603424`, covering frontend quality/build/test/coverage/security and backend quality/build/audit/license/ban/source checks. This summary records the accepted repository evidence only; it does not claim production readiness.

## Academic limitations and deferred work

The accepted scope is academic and does not establish production readiness. Known limitations include local/demo OIDC credentials and HTTP configuration, limited UI polish, deferred richer appointment and management workflows, absence of payment or price-snapshot behavior, and explicit operational dependencies for geographic acquisition and provenance. Some proposed M7 operational authorization, official data acquisition, importer enablement, and production deployment concerns remain unresolved or deferred.

The M5 and M6 isolated UAT configurations remain available for historical operation. They use separate Compose overrides, ports, volumes, and in the M6 case a dedicated Keycloak realm. They are not the canonical local startup path.

## Current delivery references

- `architecture.md` — system boundaries and components.
- `api-contracts.md` and `domain-rules.md` — active API and domain contracts.
- `docker.md` — canonical local Compose operation.
- `quality.md` — local and CI quality commands and accepted CI reference.
- `adr/` and `security/` — active architectural and security records.
- `m6-uat-guide.md` and `m6-uat-environment-record.md` — retained historical UAT operation references.

## Local academic demonstration identities

The canonical local realm contains fictional, local-only accounts. Keycloak
authenticates them; it does not grant BookFlow permissions through realm roles.

| Profile | Username | Password |
|---|---|---|
| Patient | `patient` | `local-only-password` |
| Global administrator | `global-admin` | `global-admin-local-only` |
| Clinic owner | `clinic-owner` | `clinic-owner-local-only` |
| Secretary | `secretary` | `secretary-local-only` |
| Professional | `professional` | `professional-local-only` |

The supported manual sequence is:

1. Start the canonical Compose project and log in once with each identity. The
   normal authenticated request to `POST /api/v1/me/provision` creates the local
   identity mapping. Do not insert identity rows directly into PostgreSQL.
2. As `global-admin`, use the existing `bookflow-admin` CLI after provisioning:
   `bookflow-admin grant --user-id <global-admin-user-id> --operator-id academic-demo`.
   Verify with `bookflow-admin list`. The internal user ID must come from the
   authenticated application, not from the Keycloak username or subject.
3. In the frontend Platform Administration view, create a clinic through the
   platform workflow, record `<clinic-id>`, and assign `clinic-owner` through
   the owner workflow. The equivalent REST resources are
   `POST /api/v1/admin/clinics` and
   `PUT /api/v1/admin/clinics/<clinic-id>/owners/<user-id>`.
4. As `clinic-owner`, use the Operational workspace to create a professional
   and service, associate them, and save the professional schedule. The REST
   resources are under `/api/v1/management/clinics/<clinic-id>/professionals`,
   `/services`, the professional-service association route, and
   `/professionals/<professional-id>/schedule`.
5. As `clinic-owner`, use Staff to assign the already-provisioned secretary an
   active `secretary` membership and the professional an active `professional`
   membership. Then use the explicit professional account-link workflow for
   the professional's internal user ID. Membership and linkage are application
   workflows; Keycloak roles are not substitutes.
6. As `patient`, use the public clinic and availability views and create an
   appointment through `POST /api/v1/appointments`. The request contains the
   clinic, professional, service, and start time; it never contains
   `patient_id`.

The frontend supports platform clinic/owner administration, operational
professional/service/association/schedule management, staff membership and
professional linkage, public availability, and patient booking. The CLI only
supports global-authority `grant`, `revoke`, and `list`. The current application
does not provide a CLI for clinic creation or operational setup; those actions
must use the authenticated frontend/API workflows above.
