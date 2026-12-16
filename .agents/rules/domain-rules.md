# BookFlow Shared Domain Rules

Single source of truth for domain invariants shared across `bookflow-backend`, `bookflow-database`, and `bookflow-frontend`.

## Organizational Scope (v1)
- A **Clinic** is an independent organization with no branches/locations in v1.
- Each **Professional** belongs to exactly one clinic.
- Each **Service** belongs to exactly one clinic; its `duration_minutes` and `price_cents` are owned and configured by that clinic.
- A **Professional** can offer one or more **Services** belonging to their same clinic (many-to-many via `professional_services`).
- Every **Appointment** links one `clinic`, one `patient` (`User`), one `professional`, and one `service` from that exact same clinic. The professional must offer that service.

## Clinic Publication Lifecycle
- `draft`: default state while the clinic configures profile, professionals, services, and schedules. Hidden from public listings and public booking.
- `published`: visible in the public clinic directory and open for patient bookings.

## Roles & Authorization
- `patient`: authenticates and manages only their own appointments. Can browse published clinics, services, professionals, and availability.
- `clinic_admin`: belongs to a clinic (as owner/admin) and manages that clinic's profile, publication status, professionals, services, schedules, and appointments.
- Authorization is always enforced on the server for every read and write.
- **Patient identity rule**: when a patient creates an appointment, the server derives `patient_id` exclusively from the authenticated session (`current_user`). Client-supplied `patient_id` is never trusted or accepted for patient self-booking.

## Time, Intervals & Timezones
- Every clinic defines an IANA `timezone` (e.g., `America/Argentina/Buenos_Aires`, `UTC`).
- Appointment `starts_at` and `ends_at` are stored as timezone-aware instants (`timestamptz` in PostgreSQL, ISO-8601 UTC strings in JSON).
- Intervals are **half-open**: `[starts_at, ends_at)`. Start is inclusive, end is exclusive. Two appointments may touch at the boundary (e.g., `10:00–10:30` and `10:30–11:00`) without overlapping.
- `ends_at` is computed on the server at booking time from `starts_at + service.duration_minutes` and persisted on the appointment (along with `duration_minutes_snapshot` and `price_cents_snapshot`).

## Appointment Statuses & Occupancy
| Status | Occupies Professional Availability? | Notes |
| :--- | :--- | :--- |
| `confirmed` | **Yes** | Initial status upon creation (auto-confirmed in v1). |
| `completed` | **Yes** | Preserves historical slot occupancy. |
| `cancelled` | **No** | Releases the time range for new bookings. |

## Concurrency & Conflict Contract
- Non-overlapping appointments for the same professional over `[starts_at, ends_at)` for occupying statuses (`confirmed`, `completed`) MUST be enforced by a PostgreSQL exclusion constraint (`btree_gist`), in addition to application validations.
- Booking conflicts (detected by validation or PostgreSQL `exclusion_violation` `23P01`) MUST return **HTTP 409 Conflict** with this stable JSON payload:

```json
{
  "error": {
    "code": "slot_unavailable",
    "message": "The selected time slot is no longer available.",
    "details": {
      "professional_id": 12,
      "starts_at": "2026-12-10T13:00:00Z",
      "ends_at": "2026-12-10T13:30:00Z"
    }
  }
}
```
