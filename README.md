<div align="center">

<img width="485" height="120" alt="rowbeacon-dark" src="https://github.com/user-attachments/assets/dc777bdd-89ea-4ade-8d04-44e3ded4816e" />

**Your SQL workspace, simplified.**

A local-first desktop workspace for investigating data, exploring schema relationships, and verifying SQL results.

Windows · macOS · Linux (target platforms)

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE) [![Desktop builds](https://github.com/baobab-software/row-beacon/actions/workflows/build-desktop.yml/badge.svg)](https://github.com/baobab-software/row-beacon/actions/workflows/build-desktop.yml)

[Releases](https://github.com/baobab-software/row-beacon/releases) · [Report a bug](https://github.com/baobab-software/row-beacon/issues) · [Request a feature](https://github.com/baobab-software/row-beacon/issues/new)

</div>

> **Development status:** RowBeacon is in early development. The v0.8.0 work adds versioned investigation automation to the PostgreSQL desktop client. Release status and supported installers are listed on GitHub.

## What is RowBeacon?

RowBeacon is a desktop SQL client being built by Baobab Software for developers who want a straightforward workspace for database exploration and query execution.

The application uses React and TypeScript in a Tauri webview, with a local Rust backend intended to manage database operations directly. No separate API server is required by this architecture.

## Database support

The following relational database engines are on our roadmap.

| Database                                                           | Status                                                                    |
| ------------------------------------------------------------------ | ------------------------------------------------------------------------- |
| [PostgreSQL](https://www.postgresql.org/)                          | Supported. See the [PostgreSQL compatibility matrix](docs/postgresql.md#compatibility-matrix). |
| [MySQL](https://www.mysql.com/)                                    | Supported for MySQL 8.0 and 8.4. See the [MySQL compatibility matrix](docs/mysql.md#compatibility-and-capabilities). |
| [MariaDB](https://mariadb.org/)                                    | Coming soon                                                               |
| [SQLite](https://sqlite.org/)                                      | Coming soon                                                               |
| [Microsoft SQL Server](https://www.microsoft.com/en-us/sql-server) | Coming soon                                                               |

MongoDB and other non-relational engines are outside the current scope.

### PostgreSQL workspace

- Save and test PostgreSQL profiles, including connection URLs, TLS settings, timeouts and operating-system credential storage.
- Explore schemas, tables, views, materialized views, sequences and routines. Inspect table keys, relationships, constraints, indexes and statistics.
- Browse bounded pages with server-side filters and sorting. Inspect cells, choose visible columns and copy values.
- Execute SQL selections, supported scripts and explicit transactions. Cancel an individual execution and review its results and timing.
- Export loaded results or selected rows to CSV or typed JSON using a local save dialog.
- Reopen saved queries and local execution history in the editor. Configure retention and disable history recording.

See the [PostgreSQL connection guide](docs/postgresql.md), [v0.3 architecture and limitations](docs/database-engine.md), and [implementation plan](docs/v0.3.0-plan.md).

## Investigation workspace

Investigations bring together scoped record search, relationship traversal, database event timelines, query executions, bookmarks, notes and findings. See the [investigation guide](docs/investigations.md) for the synthetic scenarios and the [v0.4 development notes](docs/v0.4.0-release.md) for release verification and remaining work.

## Verification workspace

Define versioned read-only PostgreSQL checks, run suites, review violation keys, inspect deterministic anomaly observations, compare datasets across tables/schemas/connections or local snapshots, and link evidence to investigations without auto-verifying findings. See the [verification guide](docs/verification.md) and [v0.5.0 development notes](docs/v0.5.0-release.md).

## Evidence and reporting

Capture database records, verification outcomes and local attachments into managed local storage with SHA-256 integrity records. Redaction creates immutable derived copies; original evidence is never modified. Link evidence to findings without changing their review status, generate reports from selected findings and evidence, finalize immutable revisions, and export PDF, HTML or JSON. Portable ZIP bundles carry a versioned manifest and per-entry checksums, and imports are extracted into isolated review storage for verification. All processing is local. Integrity checks detect content mismatch only; they do not provide signatures, trusted timestamps, notarization or a formal chain of custody. See the [evidence guide](docs/evidence.md), [report guide](docs/reports.md), [bundle guide](docs/evidence-bundle.md) and [v0.6.0 development notes](docs/v0.6.0-release.md).

## Investigation automation

Build and approve a read-only verification playbook, schedule it locally, and review incidents, evidence summaries, and execution timelines. The scheduler runs while RowBeacon is active. See the [automation guide](docs/automation.md), [playbook format](docs/playbook-format.md), and [v0.8.0 development notes](docs/v0.8.0-release.md).

## Ask Data

Use Groq, Ollama, OpenAI, Anthropic Claude, Google Gemini or a custom OpenAI-compatible endpoint for query suggestions and explanations, investigation help, verification suggestions, and evidence-based report drafts. Review what the selected provider receives, then approve the proposed read-only SQL before execution. See the [AI provider guide](docs/v0.7.0-release.md).

## Our approach to UX

A database client should help developers understand and work with data without getting in their way.

RowBeacon is designed around three principles:

- **Clarity:** Keep everyday database tasks easy to discover and avoid unnecessary interface complexity.
- **Responsiveness:** Favor a compact desktop interface, bounded query results, and efficient data browsing.
- **Control:** Keep users in charge of query execution, credentials, and data transfers.

The visual language uses a restrained dark palette, the Signal brand mark, and a consistent desktop workspace.

## Privacy and security

RowBeacon stores profiles, settings and query metadata locally and uses the operating-system credential store for saved passwords. New PostgreSQL profiles default to certificate and hostname verification. Production profiles run in PostgreSQL read-only transactions. See [Security](SECURITY.md) for trust boundaries and operational guidance.

## Download

Desktop packages are intended for Windows (EXE/MSI, x64), Linux (DEB/RPM/AppImage, x64), and macOS (DMG, Apple Silicon and Intel). The [desktop build workflow](.github/workflows/build-desktop.yml) builds installers on pushes to main, pull requests, manual runs, and version tags. Version tags matching the application version create a draft GitHub release after successful builds, including a source archive and SHA-256 checksums. Builds are unsigned until signing is configured.

Follow the [GitHub releases page](https://github.com/baobab-software/row-beacon/releases) for published builds. In the meantime, developers can run the project from source.

## Getting started

### Prerequisites

- Node.js and npm
- Rust and Cargo
- Platform-specific [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)

### Run locally

```bash
git clone https://github.com/baobab-software/row-beacon.git
cd row-beacon
npm install
npm run dev:desktop
```

For local GitHub sign-in, copy `.env.example` to `.env.local` in the desktop checkout and start the local Hub. See the [collaboration setup](docs/collaboration.md).

### Build

```bash
npm run tauri build
```

### Development checks

`npm install` sets up the Husky pre-commit hook. It checks staged whitespace, runs ESLint and Prettier, builds the frontend, and checks Rust formatting and compilation. ESLint, Prettier, and the build checks run against the working tree.

```bash
npm run lint
npm run format:check
npm run format
npm run build
npm test
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

PostgreSQL integration tests need the Compose fixture and an explicit URL:

```bash
docker compose -f docker-compose.test.yml up --wait -d
export ROWBEACON_POSTGRES_URL='postgres://rowbeacon_test:rowbeacon_test@localhost:5432/rowbeacon_test'
cargo test --locked --manifest-path src-tauri/Cargo.toml -- --nocapture
docker compose -f docker-compose.test.yml down -v
```

The fixture includes synthetic customers, orders, invoices, payments, transactions, support tickets and a 100,000-row pagination table. Compose initializes the data when it creates the test volume. The final command deletes that fixture volume. Use a different local port by setting `ROWBEACON_TEST_DB_PORT` and updating the URL.

Run the isolated MySQL 8.0 and 8.4 fixtures using the [MySQL integration test instructions](docs/mysql.md#integration-tests).

## Project structure

| Path                        | Responsibility                                  |
| --------------------------- | ----------------------------------------------- |
| `src/`                      | React and TypeScript interface                  |
| `src-tauri/src/`            | Rust application backend                        |
| `src-tauri/capabilities/`   | Tauri permission configuration                  |
| `src-tauri/tauri.conf.json` | Desktop application and packaging configuration |
| `public/`                   | Static frontend assets                          |

## Roadmap

- [x] Establish the desktop workspace and shared UI
- [x] Implement connection management and secure credential storage
- [x] Deliver the first complete database adapter (PostgreSQL)
- [x] Implement schema exploration and paginated table previews
- [x] Implement SQL execution and query results
- [ ] Add remaining planned database engines
- [x] Build investigation workspaces with record identity, relationship traversal and query provenance
- [x] Add explicit evidence capture with reproducible result schemas
- [x] Add immutable reports, local exports and portable verified evidence bundles
- [x] Add local verification playbooks, schedules, incidents, and notification channels
- [ ] Expand the supported automation steps and verify cross-platform background delivery
- [ ] Verify and publish signed desktop installers

## Contributing

Feedback, bug reports, and feature suggestions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md), [SECURITY.md](SECURITY.md), and [ATTRIBUTIONS.md](ATTRIBUTIONS.md).

To propose a code change:

1. Fork this repository.
2. Create a feature branch.
3. Implement and test your changes.
4. Open a pull request explaining the change and its verification steps.

Include screenshots for interface changes. Use isolated test databases and never commit real credentials or production data.

## Documentation and support

Use [GitHub Issues](https://github.com/baobab-software/row-beacon/issues) for bug reports, feature requests, and development discussions.

See [CONTRIBUTING.md](CONTRIBUTING.md) for the development workflow and [the release notes](docs/v0.3.0-release.md) for milestone verification.

## License

RowBeacon is free and open-source software licensed under the GNU General Public License v3.0 only (SPDX: GPL-3.0-only). See [LICENSE](LICENSE) for the full terms. Copyright © 2026 Baobab Software for its own contributions; third-party components retain their respective licenses. All planned first-party features are intended to remain open source.

## Acknowledgements

Built by [Baobab Software](https://github.com/baobab-software).

RowBeacon is built on the Tauri, Rust, React, TypeScript, and Vite ecosystems.

## Optional collaboration

RowBeacon Desktop builds independently and personal workspaces require no Hub account. Collaboration connects to your organization’s separate `row-beacon-hub` deployment. Better Auth and GitHub OAuth run only in the Hub; the desktop talks to it through Rust Tauri commands and stores the resulting session credential in the OS keyring. For local development, set `ROWBEACON_HUB_URL=http://localhost:3000` in `.env.local` to match the Hub’s `BETTER_AUTH_URL` and GitHub callback `http://localhost:3000/api/auth/callback/github`. See the [Hub client guide](docs/collaboration.md) for sign-in, troubleshooting and credential boundaries.
