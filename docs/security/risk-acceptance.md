# Security Risk Acceptance Register

## BF-SEC-008

- Approval date: 2026-12-03
- Review deadline: 2027-01-02
- Status: Temporarily accepted
- Approved by: Human supervisor

| Risk ID | Dependency | Version | Advisory |
|---|---|---|---|
| RA-001 | libsqlite3-sys | 0.30.1 | RUSTSEC-2026-0459 |
| RA-002 | rsa | 0.9.10 | RUSTSEC-2023-0071 |

### Justification

Both dependencies are present in Cargo.lock but were not observed in the previously inspected release compilation.

BookFlow uses PostgreSQL exclusively. SQLite and MySQL support are not required.

Upgrading SQLx to 0.9.1 requires Rust 1.94.0, exceeding the current Rust 1.88.0 toolchain baseline.

### Conditions

- Keep all remaining security controls enabled.
- Review both exceptions within 30 days.
- Reassess upon changes to Cargo.lock, SQLx, or database-related features.
- Invalidate acceptance if either affected dependency becomes reachable in the production build.
- Remove exceptions when a proportionate remediation becomes available.

### Limitations

Cargo Audit exceptions apply to advisory identifiers, not exact dependency versions.

The review deadline is administrative and is not automatically enforced.

Risk acceptance does not constitute vulnerability remediation or definitive proof of non-exposure.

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
