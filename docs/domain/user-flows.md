# High-Level User Flows

> **Status:** Functional specifications for upcoming phases. None of these flows are implemented in Phase 1.0.

## 1. Patient Registration & Verification (Phase 1.2)

```mermaid
sequenceDiagram
    participant P as Patient Browser
    participant API as Rails API (/api/v1)
    participant Mail as Action Mailer

    P->>API: POST /api/v1/patient/registrations (email, password, dob >= 18y, legal acceptances)
    API->>API: Validate age >= 18, email uniqueness for patient & non-admin
    API->>Mail: Enqueue single-use expiring verification email
    API-->>P: 201 Created (pending_verification)
    P->>API: POST /api/v1/patient/confirmations (token)
    API-->>P: 200 OK (email verified -> active)
```

## 2. Institutional Onboarding & Approval (Phase 1.4 / Phase 2)

```mermaid
sequenceDiagram
    participant Rep as Representative (clinic_staff)
    participant API as Rails API (/api/v1)
    participant Admin as Platform Admin

    Rep->>API: Register clinic_staff + verify email
    Rep->>API: Create Organization (draft) -> becomes initial owner
    Rep->>API: Submit Organization for review (pending_review)
    Admin->>API: Review & approve Organization (approved) [audited]
    Rep->>API: Configure Clinic & publish (Phase 2)
```

## 3. Secretary Invitation Flow (Phase 1.4 / Operational after approval)

```mermaid
sequenceDiagram
    participant Owner as Organization Owner
    participant API as Rails API (/api/v1)
    participant Sec as Invited Secretary

    Owner->>API: POST /api/v1/organizations/:public_id/invitations (email, role: secretary)
    API->>API: Verify owner role + organization approved/operational
    API-->>Sec: Single-use expiring invitation email
    Sec->>API: Accept invitation (verified matching email, account_type: clinic_staff)
    API->>API: Create active organization_membership (secretary) & consume invitation
```
