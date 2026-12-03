---

## BF-SEC-009

- Risk ID: RA-003
- Dependency: chrono
- Version: 0.4.45
- Advisory: RUSTSEC-2026-0543
- Classification: Unmaintained dependency
- Approval date: 2026-12-03
- Review deadline: 2027-01-02
- Status: Temporarily accepted
- Approved by: Human supervisor

### Justification

Chrono is an active production dependency used by the domain, application, HTTP and persistence layers.

SQLx 0.8.6 also uses Chrono through its enabled chrono feature.

The advisory concerns maintenance status and does not itself establish an exploitable vulnerability.

Replacing Chrono requires changes to temporal types, serialization, persistence mappings, business rules and associated tests.

Immediate migration is considered disproportionate to the current advisory.

### Conditions

- Ignore only RUSTSEC-2026-0543.
- Keep all other security controls enabled.
- Review the exception by 2027-01-02.
- Reassess immediately if a new vulnerability affecting Chrono is disclosed.
- Reassess upon dependency or toolchain changes.
- Evaluate migration as an independent engineering task.
- Remove the exception when an appropriate remediation becomes available.

### Limitations

Chrono remains an active, unmaintained dependency.

Risk acceptance does not constitute remediation.

The review deadline is not automatically enforced.

The compatibility of replacement libraries has not yet been validated.
