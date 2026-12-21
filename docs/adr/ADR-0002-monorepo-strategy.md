# ADR-0002: Monorepo Strategy

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

The platform consists of a Rails API (`backend/`), a React/TypeScript SPA with three portals (`frontend/`), canonical documentation (`docs/`), and project-owned agent instructions and skills (`.agents/`). API contracts and domain rules evolve tightly together.

## Decision

Maintain `backend/`, `frontend/`, `docs/`, and `.agents/` in a **single monorepo** (`/home/bregorn/EducacionIT/appointments`) with shared OpenAPI contracts and synchronized documentation.

## Alternatives Considered

- **Multi-repo (separate backend, frontend, and docs repos):** Rejected due to contract drift, harder atomic reviews, and fragmented agent context.

## Consequences

- **Positive:** Single source of truth for API contracts, ADRs, and skills; simplified local setup and E2E testing.
- **Trade-offs:** Repository tooling must cleanly separate Ruby (`backend/`) and Node.js (`frontend/`) dependencies and lockfiles.

## Related Requirements

- [overview.md](../architecture/overview.md)
- [ADR-0012](./ADR-0012-agent-governance-and-methodology.md)
