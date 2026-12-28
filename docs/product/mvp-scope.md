# MVP Scope

- **Status:** Approved (Phase 0)
- **Canonical Reference:** [Product Decisions](./product-decisions.md), [Roadmap](../roadmap.md)

## In Scope (MVP Objectives)

1. Adult patient registration, email verification, and authentication.
2. Public clinic discovery (no authentication required).
3. Institutional registration and administrative approval workflow.
4. Contextual organization membership management (`owner`, `secretary`) with owner-issued invitations.
5. Professional and service management per clinic.
6. Individual professional availability management.
7. Centralized clinic calendar aggregating professional schedules.
8. Appointment booking and lifecycle management.
9. Per-clinic configurable appointment confirmation (automatic or manual).
10. Transactional email notifications via Action Mailer abstraction.
11. Platform administration portal with audited sensitive actions.

## Explicitly Out of Scope for MVP

- Native mobile applications.
- Online payments, subscriptions, and monetization.
- Health insurance (*obras sociales* / *prepagas*) integrations.
- Electronic medical records, clinical histories, or medical diagnoses.
- Underage patients (under 18 years old).
- Multiple branches/clinics per organization (architecture supports future multi-clinic; MVP enforces max 1 clinic per organization).
- Professional authentication (professionals are domain entities, not authenticated users in MVP).
- Recurring treatments.
- Advanced geolocation.
- Marketing automation.
- Microservices or distributed systems.

## Current Phase Boundary (Phase 1.0)

Phase 1.0 covers **Project Foundation only** (documentation, ADRs, agent governance, runtime/tooling configuration, database isolation setup, testing baselines, and minimal health checks). No Phase 1.1+ business features are implemented or claimed as operational in Phase 1.0.
