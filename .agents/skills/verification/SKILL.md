---
name: verification
description: >-
  Use this skill before completing any task or phase to run all relevant
  verification checks (typecheck, unit/request/E2E tests, builds, security
  audits) and compile an honest evidence-based completion report.
---

# Verification

## Description
Final quality gate ensuring every claimed deliverable, test, build, and constraint is empirically verified before reporting completion.

## Activation Conditions
Activate at the end of every phase, subphase, or feature before presenting final results to the user.

## Scope
- Running backend, frontend, E2E, and security verification commands and auditing documentation/DoD compliance.

## Required Inputs
- List of modified files, acceptance criteria, and phase Definition of Done.

## Relevant Documentation References
- [AGENTS.md](../../../AGENTS.md)
- [docs/roadmap.md](../../../docs/roadmap.md)
- [docs/implementation/phase-01-iam.md](../../../docs/implementation/phase-01-iam.md)

## Workflow
1. Inspect `git status` to verify only authorized, scoped files were touched and no secrets were exposed.
2. Run backend checks (`bundle exec rspec`, `bundle exec brakeman`, `bundle exec bundle-audit`) when runtime/network allows.
3. Run frontend checks (`npm run typecheck`, `npm run test`, `npm run build`, `npm audit`, Playwright E2E) when runtime/network allows.
4. Cross-check deliverables against the phase Definition of Done.
5. Classify final status honestly (`READY`, `READY WITH PENDING VALIDATIONS`, or `BLOCKED`).

## Constraints
- Never claim an unexecuted test passed or an unverified feature is operational.
- Clearly separate verified facts, pending validations, and blockers.

## Validation Checklist
- [ ] Only authorized files modified; zero unauthorized deletions.
- [ ] All runnable checks executed with exact results reported.
- [ ] Pending commands requiring user execution/approval listed explicitly.

## Expected Output
An evidence-backed verification report with exact command outcomes, pending validations, and final readiness status.
