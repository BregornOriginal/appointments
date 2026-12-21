# Identity Domain

- **Canonical Rules:** `BR-001` through `BR-006`, `BR-030`, `BR-031` in [domain-rules.md](./domain-rules.md)
- **Related ADRs:** [ADR-0003](../adr/ADR-0003-account-type-separation.md), [ADR-0008](../adr/ADR-0008-server-side-session-authentication.md)

## Account Types

| Account Type | Registration Path | Email Uniqueness Rule | Portal |
| :--- | :--- | :--- | :--- |
| `patient` | Public registration (age >= 18, DOB required) | Unique within `patient`; cannot collide with `platform_staff` | Patient Portal |
| `clinic_staff` | Institutional onboarding or owner invitation | Unique within `clinic_staff`; cannot collide with `platform_staff` | Institutional Portal |
| `platform_staff` | Controlled provisioning by authorized admin only | Globally unique across all account types | Administrative Portal |

## Functional User Lifecycle

```mermaid
stateDiagram-v2
    [*] --> pending_verification: Registration / Provisioning
    pending_verification --> active: Email verified
    active --> suspended: Admin suspension (sessions revoked)
    suspended --> active: Admin reactivation
    active --> deactivated: Controlled deactivation workflow
    pending_verification --> deactivated: Controlled deactivation
```

> **Implementation note:** `pending_verification` is a functional state. Technical implementation in Phase 1.1+ may represent email verification (`confirmed_at`) separately from account status (`active`, `suspended`, `deactivated`).

## Session & Account Security Requirements (Target for Phase 1.2–1.3)

- Revocable server-side sessions backed by `user_sessions` and secure `HttpOnly` cookies.
- Multiple concurrent sessions supported, with individual and bulk revocation.
- Immediate session invalidation upon account suspension, password change, or password recovery.
- Session rotation after authentication.
- Protection against account enumeration and rate limiting on sensitive auth endpoints.
- MFA mandatory for `platform_staff` before production deployment.
