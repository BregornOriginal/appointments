---
name: security-review
description: >-
  Use this skill when auditing authentication, authorization, tenant isolation,
  privacy/data minimization, database security, or dependency vulnerabilities
  (bundler-audit, Brakeman, npm audit).
---

# Security Review

## Description
Systematic security and privacy review checklist for healthcare-adjacent web features and dependencies.

## Activation Conditions
Activate before approving or finalizing authentication, authorization, multi-tenant, admin, schema, or dependency changes.

## Scope
- AuthN/AuthZ, session/cookie/CSRF hardening, IDOR/tenant isolation, PII/logging hygiene, and dependency/static security audits.

## Required Inputs
- Target code diff, schema/API changes, or dependency lockfiles.

## Relevant Documentation References
- [docs/security/security-policy.md](../../../docs/security/security-policy.md)
- [docs/security/data-classification.md](../../../docs/security/data-classification.md)
- [docs/architecture/permissions-matrix.md](../../../docs/architecture/permissions-matrix.md)

## Workflow
1. Verify session/cookie security (`HttpOnly`, `Secure`, `SameSite`, CSRF, no `localStorage`, no JWT).
2. Verify deny-by-default Pundit policies, tenant scoping, and the 8-step institutional validation pipeline.
3. Verify `public_id` usage (no internal ID leakage on protected endpoints) and anti-enumeration responses.
4. Check data minimization (no clinical records/diagnoses/underage data), parameter log filtering, and audit logging.
5. Run `bundler-audit`, `brakeman`, and `npm audit` (when available) and report severity, affected packages, and remediation.

## Constraints
- Never weaken security controls for development convenience.
- Never inspect or print `.env`, private keys, or production secrets.
- Never force-upgrade dependencies automatically without approval.

## Validation Checklist
- [ ] `SEC-001` through `SEC-010` verified against changes.
- [ ] Cross-organization and privilege-escalation vectors tested.
- [ ] Dependency and static analysis findings documented.

## Expected Output
A prioritized security review report listing verified controls, findings by severity, and recommended remediations.
