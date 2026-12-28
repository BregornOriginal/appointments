# Domain rules

## Shared booking semantics

- A clinic is one independent organization. Branches are out of scope.
- Clinic creation requires an available locality and its matching province. The locality ID is stored in the clinic directory profile; province is derived from the geographic catalog. Creation remains draft and atomic with profile and audit writes.
- Directory profile replacement cannot remove a clinic's geographic association. An assigned retired locality retains its identity and may be retained during unrelated profile edits, but cannot be selected as a new association. Publishing a draft requires an active owner and an available associated locality; existing published clinics are not automatically unpublished on retirement.
- Existing clinics without locality require explicit authorized assignment. Geographic validation is enforced on application paths, not against arbitrary direct SQL writes.
- A clinic has an IANA time-zone identifier. Appointment instants are stored as timezone-aware instants (`timestamptz`).
- Appointment intervals use `[start, end)`: adjacent appointments are valid; intersecting intervals are not.
- The end instant is calculated from the service duration at booking time and both instants are persisted.
- A professional belongs to exactly one clinic. A service belongs to exactly one clinic. A professional may only offer services from that clinic.
- An appointment always relates a clinic, patient, professional, and service belonging to that same clinic.
- The patient is derived from authenticated identity; clients must not submit `patient_id`.
- New bookings are `confirmed`. `confirmed` and `completed` appointments occupy availability. `cancelled` appointments do not.
- Application validation provides useful errors. PostgreSQL is the final concurrency guarantee through a temporal exclusion constraint.
- A unique `(professional_id, starts_at)` index is insufficient because it cannot reject partial overlaps.

## Error contract

Conflicting availability returns HTTP `409` with the stable code `appointment_conflict`:

```json
{
  "error": {
    "code": "appointment_conflict",
    "message": "The selected professional is unavailable for this interval."
  }
}
```
