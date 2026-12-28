# Product Decisions Log

This document records authoritative product decisions using stable identifiers (`PD-*`). Decisions marked **Approved** are binding; items marked **Pending** require explicit confirmation before implementation.

| ID | Decision | Status | Reference |
| :--- | :--- | :--- | :--- |
| `PD-001` | Three mutually exclusive, user-immutable account types: `patient`, `clinic_staff`, `platform_staff`. | Approved | [identity.md](../domain/identity.md), [ADR-0003](../adr/ADR-0003-account-type-separation.md) |
| `PD-002` | Patient and institutional accounts are independent even when sharing an email address; `platform_staff` emails are exclusive across all account types. | Approved | [domain-rules.md](../domain/domain-rules.md) |
| `PD-003` | Patients must be at least 18 years old; date of birth is required at registration; email verification is mandatory before authenticated operations. | Approved | [identity.md](../domain/identity.md) |
| `PD-004` | Phone number is optional at patient registration; personal identification may be requested at first appointment booking if required. | Approved | [identity.md](../domain/identity.md) |
| `PD-005` | Public clinic discovery is accessible without authentication and lists only approved, operational, published clinics. | Approved | [organizations.md](../domain/organizations.md) |
| `PD-006` | `Organization` (legal/institutional entity) is separate from `Clinic` (physical establishment); MVP enforces max 1 clinic per organization. | Approved | [ADR-0004](../adr/ADR-0004-organization-and-clinic-separation.md) |
| `PD-007` | Organizations require administrative approval before becoming operational; clinic publication is independent from approval. | Approved | [organizations.md](../domain/organizations.md) |
| `PD-008` | Institutional roles (`owner`, `secretary`) are contextual to an organization; MVP requires exactly 1 active owner per operational organization. | Approved | [ADR-0005](../adr/ADR-0005-contextual-organization-memberships.md) |
| `PD-009` | Secretary onboarding is strictly invitation-based by an authorized owner of an approved, operational organization. | Approved | [organizations.md](../domain/organizations.md) |
| `PD-010` | Professionals are domain entities managed by institutional staff, not authenticated users in MVP. | Approved | [mvp-scope.md](./mvp-scope.md) |
| `PD-011` | Appointment confirmation mode is configurable per clinic (automatic or manual); detailed booking lifecycle is deferred to Phase 5. | Approved | [roadmap.md](../roadmap.md) |
| `PD-012` | No public admin registration; MFA is mandatory for `platform_staff` before production deployment; sensitive admin actions are audited. | Approved | [security-policy.md](../security/security-policy.md) |
| `PD-013` | Commercial product name and post-pilot monetization model. | Pending | [vision.md](./vision.md) |
| `PD-014` | Production transactional email provider selection. | Pending | [ADR-0013](../adr/ADR-0013-transactional-email-abstraction.md) |
| `PD-015` | Data retention, definitive deletion policies, and Argentina jurisdiction-specific legal/institutional documentation requirements. | Pending (Legal validation) | [data-classification.md](../security/data-classification.md) |
