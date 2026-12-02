# AGENTS.md — BookFlow Global Guidelines

## Language & Communication
- **Repository**: Always use **English** for all files, code, identifiers, comments, documentation, migrations, and tests.
- **User Replies**: Always respond to the user in **Spanish (castellano)**.

## Scope & Safety
- Work strictly inside this repository folder. Never run commands affecting paths or tasks outside this workspace without explicit permission.
- Never create git commits, push branches, open pull requests, deploy, or interact with external platforms/services.
- Never expose, print, or commit `.env` contents, credentials, or secrets.
- Never run destructive commands against non-test databases without explicit authorization.
- If installing dependencies requires external network access, prepare the configuration files and report the pending step.

## Approved Stack
- **Backend**: Ruby on Rails (API-only), PostgreSQL, RSpec.
- **Frontend**: React, TypeScript, Tailwind CSS, Jest.
- Do not introduce technologies outside this stack without explaining the need first.

## Project Skills & References
Consult the shared domain rules and local skills before working on a specific area:
- Shared domain rules: `.agents/references/domain-rules.md`
- Architecture overview: `docs/architecture.md`
- Backend skill: `.agents/skills/bookflow-backend/SKILL.md`
- Database skill: `.agents/skills/bookflow-database/SKILL.md`
- Frontend skill: `.agents/skills/bookflow-frontend/SKILL.md`

## General Workflow & Verification
- Before editing multiple files in a new feature, present a brief plan and wait for confirmation unless the user explicitly requested full execution.
- Keep changes tightly scoped, DRY, and aligned with the JSON API contract between backend and frontend.
- Run relevant backend (`bundle exec rspec`), database, and frontend (`npm run typecheck`, `npm run test`) checks when available and report results and limitations clearly.
