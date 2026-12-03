# Initial API contracts

All API responses are JSON. These contracts are intentionally narrow and do not constitute a full management API.

## Health

`GET /health` returns `200` and `{ "status": "ok" }`.

## Public clinics

`GET /api/v1/clinics` lists published clinics only.

`GET /api/v1/clinics/{slug}` returns a published clinic with its public professionals and services. A draft clinic is not publicly visible.

`GET /api/v1/clinics/{slug}/availability?professional_id={uuid}&service_id={uuid}&date=YYYY-MM-DD` returns available slots.

## Create appointment

`POST /api/v1/appointments`

```json
{
  "clinic_id": "uuid",
  "professional_id": "uuid",
  "service_id": "uuid",
  "starts_at": "2026-12-03T14:00:00Z"
}
```

The server derives the patient from authenticated identity and calculates `ends_at` from the service duration. A successful response is `201` with the stored appointment and `confirmed` status. A busy interval returns the stable `409 appointment_conflict` error described in `docs/domain-rules.md`.

`GET /api/v1/appointments` requires `Authorization: Bearer <jwt>` and returns the authenticated patient's appointments ordered by `starts_at ASC`. The server never accepts a patient selector from the client.

## Errors

Validation and authorization failures use `{ "error": { "code", "message" } }`. JWTs are generated externally for demonstrations; the frontend never contains the signing secret.
