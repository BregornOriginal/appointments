# Continuous integration

The GitHub Actions workflow installs its own Node and Rust toolchains. It runs formatting, linting, tests, coverage, dependency audits, and build verification independently of developer machine setup.

CI failures identify the failed job and command. Running the same documented command locally (or the Rust Docker quality service) is the expected reproduction path. Remote execution requires a push and is therefore not performed by this scaffold task.
