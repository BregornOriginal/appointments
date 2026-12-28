---
name: test-driven-development
description: >-
  Use this skill when planning or writing automated tests (RSpec, FactoryBot,
  Vitest, React Testing Library, Playwright) following Test-Driven Development
  before and during feature implementation.
---

# Test-Driven Development

## Description
Enforces Red–Green–Refactor TDD across backend (RSpec/FactoryBot), frontend (Vitest/RTL), and E2E (Playwright) layers.

## Activation Conditions
Activate whenever adding or modifying behavior, bug fixes, policies, constraints, or user flows.

## Scope
- Test design, synthetic fixtures, test execution, and coverage of happy paths, edge cases, and authorization denials.

## Required Inputs
- Acceptance criteria and affected `BR-*` / `SEC-*` invariants.

## Relevant Documentation References
- [docs/domain/domain-rules.md](../../../docs/domain/domain-rules.md)
- [docs/security/security-policy.md](../../../docs/security/security-policy.md)
- [docs/security/data-classification.md](../../../docs/security/data-classification.md)

## Workflow
1. Translate acceptance criteria and invariants into failing tests first (Red).
2. Cover positive paths, validation failures, boundary conditions, and unauthorized/cross-tenant denials.
3. Implement the smallest correct production change to pass tests (Green).
4. Refactor while keeping tests green and readable (Refactor).
5. Use exclusively synthetic test fixtures—never real patient or production data.

## Constraints
- Never weaken assertions or alter tests solely to force an incorrect implementation to pass.
- Never claim tests passed unless actually executed and observed.

## Validation Checklist
- [ ] Tests cover both functional requirements and security/authorization boundaries.
- [ ] Synthetic data only (zero real PII).
- [ ] Full relevant test command executed and output reported verbatim.

## Expected Output
Focused, deterministic automated tests verifying every acceptance criterion and security invariant.
