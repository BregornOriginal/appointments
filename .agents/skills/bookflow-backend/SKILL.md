---
name: bookflow-backend
description: Use when implementing or reviewing BookFlow Rust HTTP handlers, application services, domain rules, error mapping, or API contracts.
---

# BookFlow backend

Read `docs/domain-rules.md` first. Keep HTTP, application, domain, and persistence responsibilities separate. Derive patients from authenticated identity and preserve the documented `409 appointment_conflict` response. Do not bypass database temporal integrity.
