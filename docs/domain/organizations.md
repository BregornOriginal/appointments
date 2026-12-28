# Organizations, Clinics & Memberships Domain

- **Canonical Rules:** `BR-010` through `BR-025` in [domain-rules.md](./domain-rules.md)
- **Related ADRs:** [ADR-0004](../adr/ADR-0004-organization-and-clinic-separation.md), [ADR-0005](../adr/ADR-0005-contextual-organization-memberships.md)

## Organization Lifecycle

```mermaid
stateDiagram-v2
    [*] --> draft: Institutional registration
    draft --> pending_review: Submitted for approval
    pending_review --> approved: Admin approves
    pending_review --> rejected: Admin rejects
    rejected --> pending_review: Corrections submitted
    approved --> suspended: Admin suspends (members keep accounts)
    suspended --> approved: Admin reinstates
    approved --> closed: Administrative closure
    suspended --> closed: Administrative closure
```

## Clinic Publication Independence

- Organization approval (`approved`) is a **precondition** for publishing its clinic, not an automatic trigger.
- An approved organization must complete clinic configuration before publishing.
- Public discovery exposes only clinics where `organization.status == 'approved'` **and** `clinic.published == true`.
- MVP enforces a maximum of **1 clinic per organization**, while the schema supports multiple clinics in future phases.

## Membership Lifecycle

States: `active`, `suspended`, `revoked`.

- Contextual roles: `owner` and `secretary`.
- Operational organizations must maintain **exactly one active `owner`** in MVP (`BR-014`).
- Revoking a membership transitions it to `revoked` without deleting the `User` record or impacting other organization memberships (`BR-025`).

## Invitation Lifecycle & Rules

- Issued exclusively by an active `owner` of an `approved` operational organization (`BR-023`).
- Attributes: target email, organization scope, assigned role (`secretary`), expiration timestamp (`TIMESTAMPTZ`), single-use token digest, revocation timestamp, acceptance timestamp.
- Accepting an invitation requires a verified email matching the invitation email (`BR-024`).
