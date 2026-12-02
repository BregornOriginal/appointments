# BookFlow — Initial Architecture

BookFlow is a multi-clinic appointment management application built with **Ruby on Rails (API-only)**, **PostgreSQL**, **RSpec**, **React**, **TypeScript**, **Tailwind CSS**, and **Jest**.

Shared domain invariants are maintained in [`.agents/references/domain-rules.md`](../.agents/references/domain-rules.md).

---

## 1. Repository & Module Structure

```text
appointments/
├── AGENTS.md
├── .agents/
│   ├── references/domain-rules.md
│   └── skills/
│       ├── bookflow-backend/SKILL.md
│       ├── bookflow-database/SKILL.md
│       └── bookflow-frontend/SKILL.md
├── docs/
│   └── architecture.md
├── backend/                          # Ruby on Rails API-only + PostgreSQL + RSpec
│   ├── app/
│   │   ├── controllers/api/v1/       # Thin HTTP controllers & error translation
│   │   ├── models/                   # ActiveRecord models & domain validations
│   │   ├── serializers/              # Explicit JSON contract serializers
│   │   └── services/                 # Business use-cases (booking, availability)
│   ├── config/                       # Rails config, database.yml, routes, CORS
│   ├── db/migrate/                   # PostgreSQL migrations & exclusion constraint
│   └── spec/                         # RSpec model, service, and request specs
└── frontend/                         # React + TypeScript + Tailwind CSS + Jest
    ├── src/
    │   ├── types/api.ts              # Strict TypeScript API contracts
    │   ├── lib/                      # Typed API client & timezone/interval utils
    │   └── features/
    │       ├── clinics/              # Public directory & clinic detail API/UI
    │       ├── appointments/         # Availability, booking & patient appointments
    │       └── clinic-admin/         # Clinic profile, staff, services & schedule admin
    └── ...                           # Vite, TypeScript, Tailwind & Jest configs
```

---

## 2. Core Entities, Relationships & Responsibilities

| Entity | Responsibilities | Key Attributes & Constraints |
| :--- | :--- | :--- |
| **User** | Authenticated actor (`patient` or `clinic_admin`). | `email` (unique, lowercased), `password_digest`, `full_name`, `role` (`patient` \| `clinic_admin`). |
| **Clinic** | Independent organization (no branches in v1). Owns professionals, services, schedules, and appointments. | `admin_user_id` (FK -> `users`), `name`, `slug` (unique), `description`, `timezone` (IANA), `status` (`draft` \| `published`). |
| **Professional** | Practitioner belonging to a single clinic. | `clinic_id` (FK -> `clinics`), `full_name`, `specialty`, `active`. |
| **Service** | Bookable service owned by a clinic with clinic-defined duration and price. | `clinic_id` (FK -> `clinics`), `name`, `duration_minutes` (`> 0`), `price_cents` (`>= 0`), `active`. |
| **ProfessionalService** | Join entity defining which services a professional offers within their clinic. | `professional_id` (FK), `service_id` (FK), unique `(professional_id, service_id)`. |
| **ProfessionalSchedule** | Weekly recurring working windows for a professional (interpreted in the clinic's `timezone`). | `professional_id` (FK), `day_of_week` (`0..6`), `start_time`, `end_time` (`end_time > start_time`). |
| **Appointment** | Time-bound reservation linking clinic, patient, professional, and service. | `clinic_id`, `patient_id`, `professional_id`, `service_id`, `starts_at` (`timestamptz`), `ends_at` (`timestamptz`), `status` (`confirmed` \| `completed` \| `cancelled`), `duration_minutes_snapshot`, `price_cents_snapshot`, GiST exclusion constraint over `[starts_at, ends_at)` for `confirmed`/`completed`. |

---

## 3. Entity-Relationship Diagram

```mermaid
erDiagram
    USERS ||--o| CLINICS : "administers (clinic_admin)"
    USERS ||--o{ APPOINTMENTS : "books as patient"
    CLINICS ||--o{ PROFESSIONALS : "employs"
    CLINICS ||--o{ SERVICES : "offers"
    CLINICS ||--o{ APPOINTMENTS : "hosts"
    PROFESSIONALS ||--o{ PROFESSIONAL_SERVICES : "provides"
    SERVICES ||--o{ PROFESSIONAL_SERVICES : "assigned_to"
    PROFESSIONALS ||--o{ PROFESSIONAL_SCHEDULES : "works"
    PROFESSIONALS ||--o{ APPOINTMENTS : "attends"
    SERVICES ||--o{ APPOINTMENTS : "booked_for"

    USERS {
        bigint id PK
        string email UK
        string password_digest
        string full_name
        string role "patient | clinic_admin"
    }

    CLINICS {
        bigint id PK
        bigint admin_user_id FK
        string name
        string slug UK
        text description
        string timezone "IANA e.g. America/Argentina/Buenos_Aires"
        string status "draft | published"
    }

    PROFESSIONALS {
        bigint id PK
        bigint clinic_id FK
        string full_name
        string specialty
        boolean active
    }

    SERVICES {
        bigint id PK
        bigint clinic_id FK
        string name
        integer duration_minutes
        integer price_cents
        boolean active
    }

    PROFESSIONAL_SERVICES {
        bigint id PK
        bigint professional_id FK
        bigint service_id FK
    }

    PROFESSIONAL_SCHEDULES {
        bigint id PK
        bigint professional_id FK
        integer day_of_week "0..6"
        time start_time
        time end_time
    }

    APPOINTMENTS {
        bigint id PK
        bigint clinic_id FK
        bigint patient_id FK
        bigint professional_id FK
        bigint service_id FK
        timestamptz starts_at
        timestamptz ends_at
        string status "confirmed | completed | cancelled"
        integer duration_minutes_snapshot
        integer price_cents_snapshot
    }
```

---

## 4. Initial Roles & Authorization Matrix

| Role | Capabilities | Server Enforcement |
| :--- | :--- | :--- |
| **Public (Unauthenticated)** | List `published` clinics, view published clinic details (services & active professionals), query availability slots for published clinics. | Draft clinics return `404 Not Found`. |
| **Patient (`patient`)** | All public reads + create appointments for themselves + list/view/cancel their own appointments. | `patient_id` is always set from `current_user`. Cannot read or mutate another patient's appointments (`403`/`404`). |
| **Clinic Admin (`clinic_admin`)** | Manage only their own clinic's profile, `draft`/`published` status, professionals, services, schedules, and clinic appointments. | Every clinic-scoped query filters by `current_user.managed_clinic`. Cross-clinic access returns `403 Forbidden`. |

---

## 5. Booking Flow: From Availability Lookup to Confirmed Appointment

```mermaid
sequenceDiagram
    participant Client as React Client
    participant API as Rails API (/api/v1)
    participant Svc as Appointments::Book
    participant DB as PostgreSQL

    Client->>API: GET /api/v1/clinics/:slug/availability?professional_id&service_id&date
    API->>DB: Load published clinic, professional schedule & occupying appointments (confirmed, completed)
    DB-->>API: Schedule + occupied [starts_at, ends_at) intervals
    API-->>Client: 200 OK (informational available slots in clinic timezone + UTC ISO-8601)

    Client->>API: POST /api/v1/appointments (Bearer token, clinic_id, professional_id, service_id, starts_at)
    API->>API: Authenticate user -> derive patient = current_user (ignore any client patient_id)
    API->>Svc: Appointments::Book.call(patient:, clinic:, professional_id:, service_id:, starts_at:)
    Svc->>Svc: Validate clinic published, same-clinic ownership, professional offers service
    Svc->>Svc: Compute ends_at = starts_at + service.duration_minutes
    Svc->>DB: INSERT INTO appointments (..., status='confirmed')
    alt Slot is free
        DB-->>Svc: Row persisted
        Svc-->>API: Appointment (confirmed)
        API-->>Client: 201 Created (appointment JSON)
    else Concurrent overlap (PG exclusion_violation 23P01) or overlap validation
        DB-->>Svc: PG::ExclusionViolation
        Svc-->>API: Raise Appointments::SlotUnavailableError
        API-->>Client: 409 Conflict (error.code = "slot_unavailable")
    end
```

---

## 6. Initial JSON API Contracts (`/api/v1`)

All timestamps use **ISO-8601 UTC** (`Z`). Clients display them in `clinic.timezone`.

### 6.1 List Published Clinics
`GET /api/v1/clinics`

Response `200 OK`:
```json
{
  "data": [
    {
      "id": 1,
      "slug": "central-health-clinic",
      "name": "Central Health Clinic",
      "description": "General medicine and dermatology.",
      "timezone": "America/Argentina/Buenos_Aires",
      "status": "published"
    }
  ]
}
```

### 6.2 Clinic Detail (Services & Professionals)
`GET /api/v1/clinics/:slug`

Response `200 OK`:
```json
{
  "data": {
    "id": 1,
    "slug": "central-health-clinic",
    "name": "Central Health Clinic",
    "description": "General medicine and dermatology.",
    "timezone": "America/Argentina/Buenos_Aires",
    "status": "published",
    "services": [
      {
        "id": 10,
        "name": "General Consultation",
        "duration_minutes": 30,
        "price_cents": 25000,
        "active": true
      }
    ],
    "professionals": [
      {
        "id": 5,
        "full_name": "Dr. Clara Mendez",
        "specialty": "General Medicine",
        "active": true,
        "service_ids": [10]
      }
    ]
  }
}
```

### 6.3 Query Availability
`GET /api/v1/clinics/:slug/availability?professional_id=5&service_id=10&date=2026-12-10`

Response `200 OK`:
```json
{
  "data": {
    "clinic_id": 1,
    "timezone": "America/Argentina/Buenos_Aires",
    "professional_id": 5,
    "service_id": 10,
    "duration_minutes": 30,
    "date": "2026-12-10",
    "slots": [
      {
        "starts_at": "2026-12-10T12:00:00Z",
        "ends_at": "2026-12-10T12:30:00Z"
      },
      {
        "starts_at": "2026-12-10T12:30:00Z",
        "ends_at": "2026-12-10T13:00:00Z"
      }
    ]
  }
}
```

### 6.4 Create Appointment (Authenticated Patient)
`POST /api/v1/appointments`
Headers: `Authorization: Bearer <token>`

Request body (`patient_id` is NOT accepted):
```json
{
  "appointment": {
    "clinic_id": 1,
    "professional_id": 5,
    "service_id": 10,
    "starts_at": "2026-12-10T12:00:00Z"
  }
}
```

Response `201 Created`:
```json
{
  "data": {
    "id": 42,
    "clinic_id": 1,
    "clinic_timezone": "America/Argentina/Buenos_Aires",
    "patient_id": 7,
    "professional_id": 5,
    "service_id": 10,
    "starts_at": "2026-12-10T12:00:00Z",
    "ends_at": "2026-12-10T12:30:00Z",
    "status": "confirmed",
    "duration_minutes_snapshot": 30,
    "price_cents_snapshot": 25000
  }
}
```

Response `409 Conflict` (slot occupied / concurrent race):
```json
{
  "error": {
    "code": "slot_unavailable",
    "message": "The selected time slot is no longer available.",
    "details": {
      "professional_id": 5,
      "starts_at": "2026-12-10T12:00:00Z",
      "ends_at": "2026-12-10T12:30:00Z"
    }
  }
}
```

Response `422 Unprocessable Entity` (validation / cross-clinic / unassigned service):
```json
{
  "error": {
    "code": "validation_error",
    "message": "Appointment could not be created.",
    "details": {
      "service": ["is not offered by the selected professional"]
    }
  }
}
```

### 6.5 List Authenticated Patient's Appointments
`GET /api/v1/appointments`
Headers: `Authorization: Bearer <token>`

Response `200 OK`:
```json
{
  "data": [
    {
      "id": 42,
      "clinic_id": 1,
      "clinic_timezone": "America/Argentina/Buenos_Aires",
      "patient_id": 7,
      "professional_id": 5,
      "service_id": 10,
      "starts_at": "2026-12-10T12:00:00Z",
      "ends_at": "2026-12-10T12:30:00Z",
      "status": "confirmed",
      "duration_minutes_snapshot": 30,
      "price_cents_snapshot": 25000
    }
  ]
}
```
