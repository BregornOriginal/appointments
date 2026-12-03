# Quality commands

Run commands from the repository root:

| Command | Purpose |
| --- | --- |
| `npm run quality:format` | Check frontend formatting and backend formatting in Docker. |
| `npm run quality:lint` | Run ESLint and Clippy. |
| `npm run quality:security` | Run npm audit, cargo audit, and cargo deny. |
| `npm run quality:test` | Run Jest and Rust tests. |
| `npm run quality:coverage` | Produce frontend and Rust coverage reports. |
| `npm run quality:all` | Execute the aggregate quality gate. |

Node tooling runs locally through npm. The Rust commands execute in the `backend-quality` Docker Compose service, so a local Rust installation is optional. The Rust quality image is not the production runtime image.

Coverage thresholds are intentionally not fixed before a baseline exists. The acceptance criterion for this scaffold is focused coverage of the booking interval and database exclusion rules; the actual measured result is reported after execution.
