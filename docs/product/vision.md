# Product Vision

- **Provisional Technical Name:** `appointments` (commercial product name pending)
- **Initial Market:** Argentina (`es-AR`, default timezone `America/Argentina/Buenos_Aires`)
- **Domain:** Kinesiology and physical rehabilitation clinics
- **Status:** Approved baseline (Phase 0)

## Purpose

Provide a production-oriented web platform connecting adult patients with kinesiology and physical rehabilitation clinics in Argentina so patients can discover verified clinics and request appointments, while clinics manage professionals, services, schedules, availability, and bookings through an institutional portal.

## Platform Portals

A single web application serves three distinct portals:

1. **Patient Portal:** Public clinic discovery, adult patient registration and authentication, self-service appointment requests and management.
2. **Institutional Portal:** Clinic onboarding, organization membership management (`owner` and `secretary`), professional/service catalogs, availability, centralized calendar, and appointment management.
3. **Administrative Portal:** Controlled platform administration for organization review/approval, user account governance, and audited operational supervision.

## Strategic Principles

- **Security and privacy by design:** Healthcare-adjacent data minimization; no electronic medical records or diagnoses in MVP.
- **Database-level integrity:** Critical invariants enforced in PostgreSQL as well as application code.
- **Incremental delivery:** Spec-Driven Development (SDD) and Test-Driven Development (TDD) across phased milestones.
- **Internationalization readiness:** Initial UI in Argentine Spanish (`es-AR`) built on an i18n-ready foundation.
- **Business model:** To be evaluated after the pilot phase (`Pending`).
