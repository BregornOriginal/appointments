# Data Classification & Privacy Baseline

- **Status:** Approved Foundation (Phase 1.0)
- **Related ADR:** [ADR-0011](../adr/ADR-0011-data-minimization-and-privacy.md)
- **Context:** Healthcare-adjacent appointments platform in Argentina (kinesiology & physical rehabilitation).

## Data Minimization Rule

Collect only the minimum personal data strictly required to register adult patients, verify institutional representatives, and schedule appointments. **Electronic medical records, clinical histories, and medical diagnoses are strictly prohibited in the MVP.**

## Classification Tiers

| Tier | Examples | Handling & Storage Requirements |
| :--- | :--- | :--- |
| **Public** | Published clinic name, address, public services, professional display name, public availability slots | Exposed via unauthenticated read endpoints only when organization is `approved` and clinic is `published`. |
| **Internal Operational** | Organization draft/review state, internal `BIGINT` IDs, non-sensitive configuration | Restricted to authorized `clinic_staff` (tenant-scoped) or `platform_staff`. Internal IDs not exposed where `public_id` is defined. |
| **Confidential / PII** | Email, full name, optional phone, `birth_date`, optional personal ID (DNI), legal acceptance timestamps | Strict access control (`patient` self-only or scoped operational need); never logged in plaintext; synthetic fixtures only in dev/test. |
| **Restricted / Secrets** | Password digests, session/confirmation/recovery/invitation token digests, encryption keys, `.env` credentials | One-way hashed or encrypted; never logged, never returned in API responses, never committed. |
| **Prohibited (MVP)** | Medical diagnoses, clinical histories, health insurance records, data of minors (< 18 years) | Must not be collected or stored. |

## Legal & Regulatory Items Pending Validation

> **Compliance Notice:** This document establishes engineering privacy safeguards and **does not claim legal or regulatory compliance**.

The following items remain **Pending Legal Validation** (`PD-015`):
- Data retention periods and definitive deletion/anonymization workflows (including alignment with Argentine Personal Data Protection Law — Ley 25.326).
- Jurisdiction-specific institutional verification documents required to approve clinics in Argentina.
- Separation and wording of contractual terms of service vs. privacy notices and explicit consents.
