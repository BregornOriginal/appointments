# ADR-0011: Data Minimization and Privacy by Design

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

Operating in the Argentine kinesiology and rehabilitation space involves personal and healthcare-adjacent data. Collecting unnecessary clinical data increases legal, security, and privacy exposure without serving MVP goals.

## Decision

Enforce **privacy by design and data minimization**:
- Strictly exclude electronic medical records, clinical histories, diagnoses, health insurance data, and underage patients (< 18) from the MVP.
- Collect only required registration fields (`birth_date` required, `phone` optional, personal ID deferred until required at first booking).
- Track versioned legal documents (`legal_documents`) and user acceptances (`user_legal_acceptances`), keeping contractual acceptance separate from privacy notice/consent.
- Use controlled account deactivation workflows and audit sensitive administrative actions.
- Document unresolved legal/regulatory items (`PD-015`) explicitly without claiming compliance.

## Alternatives Considered

- **Collecting comprehensive medical intake forms in MVP:** Rejected as out of scope and high-risk.

## Consequences

- **Positive:** Reduced sensitive-data footprint, clearer auditability, safer pilot launch.
- **Trade-offs:** Formal legal review is required before finalizing retention and permanent deletion policies for production.

## Related Requirements

- [data-classification.md](../security/data-classification.md)
- `PD-015` in [product-decisions.md](../product/product-decisions.md)
