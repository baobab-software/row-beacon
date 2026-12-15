<div align="center">

<img width="485" height="120" alt="rowbeacon-dark" src="https://github.com/user-attachments/assets/dc777bdd-89ea-4ade-8d04-44e3ded4816e" />

**Your SQL workspace, simplified.**

A local-first desktop SQL client for connecting to databases, exploring data, and writing SQL with confidence.

Windows · macOS · Linux (target platforms)

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE) [![Desktop builds](https://github.com/baobab-software/row-beacon/actions/workflows/build-desktop.yml/badge.svg)](https://github.com/baobab-software/row-beacon/actions/workflows/build-desktop.yml)

[Releases](https://github.com/baobab-software/row-beacon/releases) · [Report a bug](https://github.com/baobab-software/row-beacon/issues) · [Request a feature](https://github.com/baobab-software/row-beacon/issues/new)

</div>

> **Development status:** RowBeacon is in early development. v0.2.0 adds the database foundation: local workspaces, secure credential storage, versioned migrations, live connection sessions, and a verified PostgreSQL adapter. Other engines and downloadable desktop releases are not yet established.

## What is RowBeacon?

RowBeacon is a desktop SQL client being built by Baobab Software for developers who want a straightforward workspace for database exploration and query execution.

The application uses React and TypeScript in a Tauri webview, with a local Rust backend intended to manage database operations directly. No separate API server is required by this architecture.

## Database support

The following relational database engines are on our roadmap.

| Database | Status |
| --- | --- |
| [PostgreSQL](https://www.postgresql.org/) | Available in v0.2.0 (verified adapter) |
| [MySQL](https://www.mysql.com/) | Coming soon |
| [MariaDB](https://mariadb.org/) | Coming soon |
| [SQLite](https://sqlite.org/) | Coming soon |
| [Microsoft SQL Server](https://www.microsoft.com/en-us/sql-server) | Coming soon |

MongoDB and other non-relational engines are outside the current scope.

### What works today

- Create local workspaces and store connection profiles in a migrated SQLite database.
- Save connection passwords in the operating-system credential store, or keep them for the session only.
- Test a real PostgreSQL connection and see server version, latency and SSL status.
- Open, track and disconnect live sessions, with connection history recorded locally.
- Explore PostgreSQL databases, schemas and tables, run SQL, and export results as CSV.

See [docs/database-foundation.md](docs/database-foundation.md) for the architecture, schema, limitations and next milestone.

## Features

Our planned workspace brings together:

- **Connections:** Save database profiles, test connectivity, and organize environments.
- **SQL Editor:** Write and review SQL in tabs, with syntax highlighting and structured results.
- **Data Explorer:** Browse schemas, tables, views, columns, and relationships.
- **Table previews:** Inspect, filter, sort, and paginate records.
- **Saved queries and history:** Revisit useful SQL and previous executions.
- **Appearance and preferences:** Customize the local desktop workspace.
- **RowBeacon Assist:** Generate proposed SQL from natural-language questions, with explanations and explicit user review before execution.
- **Database conversion:** Assess supported cross-engine mappings, preview compatibility issues, and validate copied data without modifying the source.

These are product goals, not claims of features currently available on the default branch.

## Our approach to UX

A database client should help developers understand and work with data without getting in their way.

RowBeacon is designed around three principles:

- **Clarity:** Keep everyday database tasks easy to discover and avoid unnecessary interface complexity.
- **Responsiveness:** Favor a compact desktop interface, bounded query results, and efficient data browsing.
- **Control:** Keep users in charge of query execution, credentials, and data transfers.

The planned visual language uses a restrained dark palette, the Signal brand mark, and a consistent desktop workspace.

## Privacy and security

RowBeacon is designed as a local-first application. Planned safeguards include operating-system credential storage, read-only workflows by default, TLS verification, bounded results, and query timeouts.

AI assistance will propose SQL for review rather than execute it autonomously. Database conversion will be limited to verified source and destination pairs.

These safeguards must be implemented and tested before relying on RowBeacon with sensitive or production data.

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
npm run tauri dev
```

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
docker compose -f docker-compose.test.yml up -d
export ROWBEACON_POSTGRES_URL='postgres://rowbeacon_test:rowbeacon_test@localhost:5432/rowbeacon_test'
cargo test --manifest-path src-tauri/Cargo.toml
docker compose -f docker-compose.test.yml down -v
```

The fixture uses synthetic data only. Never point it at a database that holds real data.

## Project structure

| Path | Responsibility |
| --- | --- |
| `src/` | React and TypeScript interface |
| `src-tauri/src/` | Rust application backend |
| `src-tauri/capabilities/` | Tauri permission configuration |
| `src-tauri/tauri.conf.json` | Desktop application and packaging configuration |
| `public/` | Static frontend assets |

## Roadmap

- [x] Establish the desktop workspace and shared UI
- [x] Implement connection management and secure credential storage
- [x] Deliver the first complete database adapter (PostgreSQL)
- [x] Implement schema exploration and paginated table previews
- [x] Implement SQL execution and query results
- [ ] Add remaining planned database engines
- [ ] Add RowBeacon Assist
- [ ] Add validated cross-engine database conversion
- [ ] Verify desktop packaging and publish releases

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

More detailed user and developer documentation will be added as the application matures.

## License

RowBeacon is free and open-source software licensed under the GNU General Public License v3.0 only (SPDX: GPL-3.0-only). See [LICENSE](LICENSE) for the full terms. Copyright © 2026 Baobab Software for its own contributions; third-party components retain their respective licenses. All planned first-party features are intended to remain open source.

## Acknowledgements

Built by [Baobab Software](https://github.com/baobab-software).

RowBeacon is built on the Tauri, Rust, React, TypeScript, and Vite ecosystems.
