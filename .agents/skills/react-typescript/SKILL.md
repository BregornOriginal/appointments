---
name: react-typescript
description: >-
  Use this skill when building or reviewing the React, TypeScript (strict),
  Vite, Tailwind CSS, React Router, Vitest, React Testing Library, and
  Playwright frontend application under frontend/.
---

# React & TypeScript

## Description
Standards and workflow for the single SPA hosting the Patient, Institutional, and Administrative portals under `frontend/`.

## Activation Conditions
Activate when modifying `frontend/` components, routing, API clients, i18n (`es-AR`), styling, Vitest unit/component tests, or Playwright E2E specs.

## Scope
- `frontend/` source code, Vite configuration (`/api` proxy), i18n, Vitest, and Playwright suites.

## Required Inputs
- Approved feature specification and `/api/v1` contract (`docs/api/openapi.yaml`).

## Relevant Documentation References
- [docs/architecture/overview.md](../../../docs/architecture/overview.md)
- [docs/architecture/permissions-matrix.md](../../../docs/architecture/permissions-matrix.md)
- [docs/adr/ADR-0008-server-side-session-authentication.md](../../../docs/adr/ADR-0008-server-side-session-authentication.md)

## Workflow
1. Maintain TypeScript `strict: true` with explicit API contract types matching `docs/api/openapi.yaml`.
2. Organize UI cleanly across the three portals (Patient, Institutional, Administrative) using React Router 7.
3. Communicate with `/api/v1` via same-origin requests (`credentials: 'include'`, Vite `/api` proxy in dev) with CSRF support once auth is implemented.
4. Keep UI copy in Argentine Spanish (`es-AR`) sourced through the i18n layer for future multi-locale support.
5. Write Vitest + React Testing Library tests for components/utilities and Playwright specs for critical journeys.

## Constraints
- Never store credentials, session tokens, or JWTs in `localStorage` or `sessionStorage`.
- Treat frontend route guards strictly as UX controls, never as security boundaries.
- Never hardcode business authorization decisions without backend enforcement.

## Validation Checklist
- [ ] `npm run typecheck` passes with zero errors.
- [ ] `npm run test` (Vitest) and `npm run build` pass (or pending limitation reported).
- [ ] UI strings externalized for `es-AR` i18n.
- [ ] No auth tokens stored in browser storage.

## Expected Output
Type-safe, accessible, i18n-ready React/TypeScript frontend code with passing unit and E2E tests.
