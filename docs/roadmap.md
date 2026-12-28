# Product Roadmap

- **Status:** Approved
- **Cross-Cutting Responsibilities:** Security, testing (TDD/QA), auditing, and administrative controls apply across all phases.

## Product Phases

| Phase | Scope | Status |
| :--- | :--- | :--- |
| **Phase 0** | Product Discovery & Business Rules | **Approved** |
| **Phase 1** | Identity & Access Management (IAM) | **READY** *(1.0–1.7 verified end-to-end)* |
| **Phase 2** | Organizations & Clinics | **READY** *(clinic config, publication & public visibility verified)* |
| **Phase 3** | Professionals & Services | **READY** *(professionals, services & same-clinic associations verified)* |
| **Phase 4** | Scheduling & Availability | **READY** *(GiST recurring schedules, time-offs, DST-safe availability engine, clinic calendar & public slots verified)* |
| **Phase 5** | Appointments | Next |
| **Phase 6** | Clinic Discovery | Planned |
| **Phase 7** | Notifications | Planned |
| **Phase 8** | Administration | Planned |
| **Phase 9** | Integrated QA & Security | Planned |
| **Phase 10** | Pilot Deployment | Planned |

## Phase 1 Implementation Roadmap (IAM)

| Subphase | Scope | Status |
| :--- | :--- | :--- |
| **1.0** | Project Foundation | **READY** *(verified: RSpec, Brakeman, Bundler Audit, Vitest, Playwright, npm audit 0 vulns)* |
| **1.1** | Users, Profiles & Database Constraints | **READY** *(verified: 64 RSpec examples, real PG concurrency, `structure.sql`, 0 security warnings)* |
| **1.2** | Registration, Authentication & Email Verification | **READY** |
| **1.3** | Sessions & Password Recovery | **READY** |
| **1.4** | Organizations, Memberships & Invitations *(operational invitations restricted until org approval is available)* | **READY** |
| **1.5** | Authorization & Basic Administration | **READY** |
| **1.6** | Frontend Portals & User Flows | **READY** |
| **1.7** | Integrated Testing, Auditing & Security Verification | **READY** |
