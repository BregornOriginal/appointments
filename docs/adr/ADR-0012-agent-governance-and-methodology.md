# ADR-0012: Agent Governance and SDD/TDD Development Methodology

- **Status:** Accepted
- **Date:** 2026-12-16

## Context

The repository is developed collaboratively with AI coding agents. Without clear governance, agents risk duplicating rules, drifting from approved architecture, bypassing security boundaries, or introducing unverified code.

## Decision

Establish a lightweight, version-controlled governance structure:
- Root `AGENTS.md` as the concise global instruction file.
- Root `GEMINI.md` as the Antigravity-specific entry point referencing canonical docs without duplicating business rules.
- Eight focused, project-owned skills under `.agents/skills/` loaded on demand.
- Mandatory SDD + TDD workflow (understand -> review docs -> invariants -> security -> plan -> approval -> tests -> minimal implementation -> verify -> update docs).
- Strict agent security boundaries (no production access, no secret inspection, no autonomous Git mutations, no destructive actions without approval, no third-party agent frameworks or executable hooks).

## Alternatives Considered

- **Third-party agent frameworks / executable hooks:** Rejected to avoid untrusted executable dependencies and hidden automation.
- **Single monolithic instruction file:** Rejected due to context bloat and Antigravity per-file size limits (24 KB).

## Consequences

- **Positive:** Consistent engineering quality, progressive disclosure of domain/tech workflows, clear auditability.
- **Trade-offs:** Documentation and skills must be kept in sync when approved decisions evolve.

## Related Requirements

- `SEC-010` in [security-policy.md](../security/security-policy.md)
- [AGENTS.md](../../AGENTS.md)
- [GEMINI.md](../../GEMINI.md)
