# Changelog

All notable changes to RowBeacon are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.9.0] - Unreleased

- Added the native MySQL adapter with verified TLS, catalog browsing, bounded result exports, SQL execution, transaction controls and shared ERD support. See the [MySQL capability matrix](docs/mysql.md#compatibility-and-capabilities).

- Optional Collaboration workspace with browser device sign-in, operating-system keyring storage and user-configured Hub origins.
- Share investigations, findings, reviews, comments, evidence text, reports and playbook instructions with authorized Hub members.

## [0.8.0] - Unreleased

### Added

- Versioned, explicitly approved PostgreSQL automation playbooks with typed parameters, conditions, dependency validation, and run timelines.
- Local schedules with IANA time zones, missed-run policies, persisted occurrences, and optional system tray operation.
- Verification monitoring, scoped snapshot comparisons, deduplicated incidents, linked investigations, aggregate evidence captures, evidence integrity checks, and report drafts.
- An in-app notification centre, opt-in desktop notifications and public HTTPS webhooks with locally protected bearer tokens.
- Approved parameterized record queries, metadata and relationship inspection, aggregate comparisons, investigation notes, observations, and masked evidence capture.
- Workspace concurrency, execution and evidence retention, read-only step diagnostics, and signed webhook delivery.
- On-demand AI playbook proposals and incident explanations, plus opt-in aggregate review steps through the configured v0.7.0 providers.

## [0.7.0] - Unreleased

### Added

- Configure Groq, Ollama, OpenAI, Anthropic Claude, Google Gemini, and custom OpenAI-compatible providers with API keys held in the operating system keyring.
- Discover available models, switch providers within Ask Data conversations, and review usage with optional model-specific estimates.
- Review provider sharing and approve validated SQL before running it through the PostgreSQL read-only query path.
- Use AI assistance for SQL explanations and corrections, visualization suggestions, investigations, verification rules, and evidence-based report drafts.

## [0.6.0] - Unreleased

### Added

- Added a local evidence library with managed content files, SHA-256 integrity records, capture from database records and verification runs, local attachment import, preview, activity history, storage usage and deletion.
- Added redaction preview and immutable derived redaction copies for structured evidence, plus advisory sensitivity suggestions from field names.
- Added evidence link/unlink references on investigation findings without changing finding review status or auto-verifying findings.
- Added five built-in report templates, draft generation from selected findings/evidence/verification runs, draft editing, immutable finalized revisions, revision history and PDF/HTML/JSON exports.
- Added PDF rendering with embedded Noto Sans, text wrapping, tables, Unicode support, pagination and page numbers.
- Added portable ZIP evidence bundles with a versioned manifest and per-entry SHA-256 checksums, hardened import validation, isolated review storage and post-import integrity verification.
- Added Evidence Library/Detail, Reports, Bundles and Storage workspace views, plus capture and evidence-link actions in investigation and verification views.
- Added migration 0008 for evidence, reports, templates, revisions, bundles and imported reviews, with managed `evidence`, `reports`, `bundles` and `reviews` directories.
- Added example report artifacts and an example evidence bundle under `docs/examples/`.

### Security

- Evidence, report and bundle paths are relative and restricted to managed roots with canonical containment checks; writes are atomic.
- Bundle import rejects traversal, absolute paths, symlinks, special files, duplicates, oversized entries/archives, excessive compression ratios, unsupported formats and checksum/size mismatches before accepting a review.
- HTML exports escape content and apply a restrictive CSP. Imported bundles and attachments are untrusted data and are never executed or merged automatically.
- All new Tauri commands are registered in the handler and capability allowlist. Integrity claims are limited to content-match detection; no signatures, trusted timestamps or chain-of-custody claims are made.

## [0.5.0] - Unreleased

- Added versioned PostgreSQL rules with tags, timestamps, immutable configuration history, suites, verification runs and unverified investigation observation links.
- Added verification checks for completeness, duplicates, permitted values, ordering, exact numeric ranges, missing relationships, row counts, and invoice balances, plus mapping-based payment/customer/order/registration templates.
- Added deterministic anomaly detection (threshold, row count, IQR/z-score/MAD numeric outliers, status distribution, snapshot change) with explainable observations, inconclusive handling, bounded samples, restart-safe run history, and investigation linking that records findings only as `observation`.
- Added bounded local snapshots and exact snapshot comparison, plus workspace-scoped dataset comparison for live tables (including cross-connection/schema reads) and snapshots with explicit key matching, ignored columns, exact/trimmed/case-insensitive normalization, and comparison history.
- Added migration 0005 for anomaly definitions/runs and comparison history; expanded live PostgreSQL 16 integration coverage for guardrails, read-only enforcement, persistence, and synthetic anomaly scenarios.

## [0.4.0] - Unreleased

- Added the workspace-scoped PostgreSQL investigation lifecycle and migration 0003.
- Added read-only investigation query execution and metadata, scoped record search, record bookmarks, relationship traversal, and database event timelines.
- Added plain-text notes, findings with explicit verification and evidence, and a separate application activity history.

## [0.3.0] - Unreleased

### Added

- Live PostgreSQL catalog browsing and table inspection with columns, keys, constraints, indexes, relationships and available statistics.
- Server-side filters, sorting and bounded pagination, plus resizable result columns, row selection and cell inspection.
- SQL selection and script execution, execution-scoped cancellation, statement timeouts and explicit transaction controls.
- Local saved queries and searchable execution history with configurable retention and recording.
- CSV and typed JSON exports with row and column selection, cancellation and formula neutralization for spreadsheet text.
- PostgreSQL 16 integration fixtures and CI coverage, including a 100,000-row paging dataset.

### Changed

- Database tools use the PostgreSQL session adapter. Production profiles use database-enforced read-only transactions.
- SQLite migration 0002 adds saved queries, query history and non-sensitive schema refresh metadata.
- The local main window has an explicit allowlist for application IPC commands.

## [0.2.0] - 2026-12-15

### Added

- Local SQLite application database (`rowbeacon.db` under the app data directory)
  with ordered, versioned migrations, WAL mode, foreign keys and a busy timeout.
- Relational local schema for workspaces, connections, connection history and
  scoped settings, including one default workspace and best-effort import of
  legacy v0.1 profiles (without passwords).
- Operating-system credential storage with deterministic keyring references
  (`rowbeacon/<workspace>/<connection>`) so passwords never enter the local
  database; session-only passwords zeroize in memory.
- Typed engine adapter layer and capability definitions. PostgreSQL is the first
  verified adapter with real test/connect, server version, latency, SSL status,
  TLS modes, bounded connection/query timeouts and sanitized error mapping.
- Backend-owned live connection sessions with connect, disconnect, active-session
  and recent-connection queries, plus diagnostic connection history pruned after
  90 days.
- Structured application errors (`{ code, message, retryable }`) across Tauri IPC.
- Staged startup that reports real initialization progress through events.
- Connection wizard support for URL import, engine availability, TLS mode,
  timeouts, read-only flag, color and description; connection list supports test,
  connect/disconnect and session badges.
- Resizable Objects panel in Data Explorer with pointer drag, keyboard resizing
  (`Left`/`Right`, `Home`/`End`, double-click reset) and persisted width.
- Multiple table tabs in Data Explorer with per-tab preview state, switching,
  closing, refreshing and neighbor activation.
- PostgreSQL Compose test fixture (`docker-compose.test.yml`,
  `tests/postgres/init.sql`) with synthetic tables, Rust PostgreSQL integration
  tests gated by `ROWBEACON_POSTGRES_URL`, storage/repository/validation unit
  tests, Vitest frontend tests and CI frontend test steps.
- Restrictive Tauri CSP and narrowed capability permissions.
- Documentation in `docs/database-foundation.md` and the implementation plan in
  `docs/database-foundation-plan.md`.

### Changed

- Connection profiles moved from JSON blobs in `workspace/workspace.sqlite` to
  relational tables, with workspace scoping enforced in SQL.
- Connecting to a database now opens Data Explorer instead of the SQL editor.
- Startup no longer uses the artificial three-second splash delay.
- Errors are returned as sanitized structured errors instead of raw driver
  strings.
- The Data Explorer Objects list fills the panel height and scrolls internally
  instead of stopping mid-panel.
- Application version bumped to 0.2.0.

### Fixed

- SQL editor caret is visible and blinks again by enabling CodeMirror drawn
  selection and cursor rendering.
- Saved connection deletion tolerates missing keyring entries.
- Legacy import runs once instead of on every startup.
- Query execution honors the configured query timeout.

### Security

- Passwords are stored only in the operating-system credential store; only
  credential references live in SQLite. The in-memory credential store is
  restricted to tests and the `test-credentials` feature.
- Connection URLs are parsed in the backend; only PostgreSQL schemes are
  accepted, passwords are returned separately and unsupported security query
  parameters are rejected.
- Raw driver errors are never forwarded to the webview.

## [0.1.0] - 2026-12-15

### Added

- Initial desktop preview built with Tauri 2, React and TypeScript.
- Branded desktop workspace shell with header, sidebar, theme control, overview
  and connection management UI.
- SQL editor powered by CodeMirror with per-engine syntax highlighting and a
  bounded results table.
- Data Explorer with connection/database/schema selectors, object listing and
  table previews with filter, sort, column visibility and CSV export.
- Local interface screens for query history, saved queries, import/export and
  settings.
- Cross-platform desktop build workflow, GPL-3.0 license, contribution
  guidelines and security policy.

[0.2.0]: https://github.com/baobab-software/row-beacon/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/baobab-software/row-beacon/releases/tag/v0.1.0
