# Canonical Domain Rules

This file is the **single source of truth** for business invariants (`BR-*`). Other documents and agent skills must reference these IDs rather than duplicating rules.

> **Precedence:** Rules in this document supersede legacy BookFlow prototype rules in `.agents/rules/domain-rules.md`.

## Account & Identity Invariants

- **`BR-001` (Account Type Exclusivity):** Every account has exactly one account type (`patient`, `clinic_staff`, or `platform_staff`). Users cannot change their account type.
- **`BR-002` (Email Scoping):**
  - `patient` and `clinic_staff` accounts are independent and may share the same email address across those two account types (unique per `(email, account_type)`).
  - `platform_staff` email addresses must be globally exclusive across all account types.
- **`BR-003` (Explicit Account Type Authentication):** Authentication and account recovery flows must explicitly identify the target `account_type`.
- **`BR-004` (Adult Patients Only):** Patients must be at least 18 years old at registration. Date of birth (`DATE`) is required.
- **`BR-005` (Mandatory Email Verification):** Patients and institutional users must verify their email before performing authenticated operations.
- **`BR-006` (Patient Self-Service Isolation):** Patients can only view and manage their own personal data and appointments, and can request controlled account deactivation.

## Organization & Clinic Invariants

- **`BR-010` (Organization–Clinic Separation):** An `Organization` represents the legal/institutional entity; a `Clinic` represents a physical establishment operated by an organization. MVP enforces at most **one clinic per organization**.
- **`BR-011` (Initial Representative as Owner):** The institutional representative registering an organization becomes its initial `owner`.
- **`BR-012` (Approval Before Operation):** Organizations must be administratively approved (`approved`) before becoming operational. Rejected organizations (`rejected`) may correct data and request re-review.
- **`BR-013` (Publication Independence):** Clinic publication is independent of organization approval. Only clinics belonging to an `approved` operational organization **and** explicitly published appear in public discovery.
- **`BR-014` (Single Active Owner in MVP):** Each operational organization must have exactly one active `owner` during the MVP. Ownership transfers and complex closures are handled administratively.
- **`BR-015` (Non-Cascading Suspension):** Suspending an organization must not automatically suspend the user accounts of its members.

## Membership & Invitation Invariants

- **`BR-020` (Contextual Institutional Roles):** Institutional roles (`owner`, `secretary`) are scoped to a specific organization. A `clinic_staff` user may belong to multiple organizations with different roles.
- **`BR-021` (Owner Permission Inheritance):** Owners inherit all operational permissions of secretaries and additionally manage institutional data, secretary invitations/revocations, and closure requests.
- **`BR-022` (Secretary Restrictions):** Secretaries cannot modify ownership, invite or revoke other secretaries, modify protected institutional data, or access unrelated organizations.
- **`BR-023` (Invitation Preconditions):** Invitations must be issued by an active `owner` of an `approved` and operational organization. Operational invitations remain restricted until organization approval is available.
- **`BR-024` (Invitation Security):** Invitations must expire, be single-use, be revocable, require a verified matching email address, and grant access strictly to the issuing organization.
- **`BR-025` (Non-Destructive Revocation):** Revoking a membership must not delete the user account or affect memberships in other organizations.

## Platform Administration & Professionals

- **`BR-030` (Controlled Admin Provisioning):** No public `platform_staff` registration exists. Only explicitly authorized administrators may provision new administrative accounts.
- **`BR-031` (Audited Governance & Least Privilege):** Sensitive administrative actions (organization approval/rejection/suspension, user suspension, role/ownership changes) must be audited. Administrators do not automatically receive unrestricted access to sensitive patient data.
- **`BR-032` (Professionals as Domain Entities):** Professionals are managed by authorized institutional staff and do not authenticate during MVP.

## Appointments (Deferred to Phase 5)

- **`BR-040` (Configurable Confirmation):** Appointment confirmation is configurable per clinic (`automatic` or `manual`). Detailed booking lifecycle, availability calculation, and concurrency constraints will be specified before Phase 4/5 implementation.
