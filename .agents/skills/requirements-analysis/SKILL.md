---
name: requirements-analysis
description: >-
  Use this skill when analyzing new features, clarifying business invariants,
  defining acceptance criteria, or validating scope against the approved MVP
  roadmap before architecture or implementation begins.
---

# Requirements Analysis

## Description
Structured Spec-Driven Development (SDD) intake for functional requirements, invariants, authorization impact, and acceptance criteria.

## Activation Conditions
Activate when starting a new phase/subphase, refining a user story, evaluating scope changes, or resolving domain ambiguities.

## Scope
- Functional requirements, user flows, edge cases, and business invariants (`BR-*`).
- Excludes low-level code implementation and database migration execution.

## Required Inputs
- Feature request or phase milestone.
- Target user actor(s) (`patient`, `clinic_staff`, `platform_staff`, or unauthenticated).

## Relevant Documentation References
- [docs/product/mvp-scope.md](../../../docs/product/mvp-scope.md)
- [docs/product/product-decisions.md](../../../docs/product/product-decisions.md)
- [docs/domain/domain-rules.md](../../../docs/domain/domain-rules.md)
- [docs/roadmap.md](../../../docs/roadmap.md)

## Workflow
1. Verify the request belongs to the current approved phase and is not out of MVP scope.
2. Map applicable canonical rules (`BR-*`, `PD-*`) and identify any conflicts or missing decisions.
3. Enumerate affected actors, lifecycle transitions, and authorization/privacy implications.
4. Draft concrete, testable acceptance criteria (happy paths, edge cases, denial paths).
5. Surface unresolved questions explicitly for user confirmation.

## Constraints
- Never silently invent new business requirements or override approved decisions.
- Distinguish approved facts from proposals and open questions.

## Validation Checklist
- [ ] In-scope for current phase verified.
- [ ] All affected `BR-*` and `PD-*` IDs referenced.
- [ ] Acceptance criteria are unambiguous and testable.
- [ ] Out-of-scope items (e.g., clinical records, payments, minors) remain excluded.

## Expected Output
A concise specification summary listing impacted invariants, affected modules, acceptance criteria, and explicit open questions.
