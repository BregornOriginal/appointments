---
name: bookflow-database
description: Use when changing BookFlow PostgreSQL migrations, SQLx queries, schema constraints, indexes, or appointment availability behavior.
---

# BookFlow database

Read `docs/domain-rules.md` first. Use `timestamptz` and `[)` ranges. Preserve the PostgreSQL exclusion constraint for `confirmed` and `completed` appointments; application validation is not a substitute.
