# ADR-0001: Modular Monolith Architecture

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

The platform must serve patients, kinesiology clinics, and platform administrators with strong transactional consistency, clear domain boundaries, and low operational overhead for a pilot and production-oriented MVP.

## Decision

Build the backend as a **modular monolith** using Ruby on Rails (API-only) backed by a single PostgreSQL database, organized around explicit domain boundaries (`iam`, `organizations`, `clinics`, `catalog`, `scheduling`, `appointments`, `notifications`) without introducing microservices or distributed transactions.

## Alternatives Considered

- **Microservices architecture:** Rejected due to premature distributed-systems complexity, network failure modes, and slower MVP delivery.
- **Unstructured Rails monolith:** Rejected because cross-domain coupling would hinder tenant isolation and maintainability.

## Consequences

- **Positive:** Single deployment unit, native ACID transactions across domain boundaries, simpler local development and testing.
- **Trade-offs:** Requires discipline (policies, service objects, module boundaries) to prevent unintended coupling as the codebase grows.

## Related Requirements

- [overview.md](../architecture/overview.md)
- [mvp-scope.md](../product/mvp-scope.md)
