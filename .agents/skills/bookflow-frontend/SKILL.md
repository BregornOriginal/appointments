---
name: bookflow-frontend
description: >-
  Use this skill when designing, implementing, or testing BookFlow's React, TypeScript,
  and Tailwind CSS web client: public clinic catalog, patient portal, clinic admin panel,
  API client integration, forms, timezone display, and Jest unit tests.
---

# BookFlow Frontend Skill (React + TypeScript + Tailwind CSS + Jest)

Before editing frontend code, read the shared domain rules in [domain-rules.md](../../references/domain-rules.md) and the API contracts in [architecture.md](../../../docs/architecture.md).

## Architecture & Directory Conventions
- Application lives in `frontend/` using React, TypeScript (strict mode), Tailwind CSS, Vite for bundling/dev server, and Jest for unit tests.
- Organize by feature under `src/features/`:
  - `clinics/` — public clinic directory, clinic detail (services & professionals).
  - `appointments/` — availability lookup, booking flow, and patient's own appointments.
  - `clinic-admin/` — clinic profile, publication status, professionals, services, schedules, and clinic appointments.
- Keep shared API contracts in `src/types/api.ts`, HTTP helpers in `src/lib/apiClient.ts`, and timezone/interval helpers in `src/lib/time.ts`.

## TypeScript & API Contract Rules
- Never use `any`; strictly type all props, events, state, and API request/response payloads.
- Keep `src/types/api.ts` strictly aligned with the backend `/api/v1` JSON contracts.
- Never send `patient_id` in booking requests—the server derives patient identity from the authenticated session.
- Treat client-side availability as informational only. Always handle **HTTP 409 (`slot_unavailable`)** gracefully in the UI by informing the user and prompting a slot refresh.

## Timezone & UI Rules
- Format appointment and slot timestamps using the **clinic's IANA timezone** (`clinic.timezone`) via `Intl.DateTimeFormat`, never assuming the browser timezone matches the clinic.
- Style exclusively with Tailwind CSS utility classes.
- Ensure keyboard accessibility, responsive mobile/desktop layout, and explicit loading, empty, and error states.

## Jest Verification
- Write focused unit tests with Jest (`*.test.ts` / `*.test.tsx`) covering:
  - API client error parsing (especially HTTP 409 `slot_unavailable`) and booking payload shape.
  - Clinic timezone formatting and half-open `[start, end)` boundary helpers.
  - Observable user behavior in components and forms.
- Run `npm run typecheck` and `npm run test` from `frontend/`.
