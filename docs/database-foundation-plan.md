# Database Foundation — Implementation Plan

Milestone: v0.2.0 — Database Foundation

## Audit summary

The v0.1 desktop workspace already ships a React/Tauri UI and a first-pass Rust backend:

- `src-tauri/src/database/` opens a `sqlx` connection per operation and supports
  PostgreSQL, MySQL, MariaDB, SQLite and SQL Server.
- Profiles are stored as JSON blobs in `workspace/workspace.sqlite`.
- Passwords use the OS keyring with a random key stored beside the profile.
- The frontend wizard, Connections page, Data Explorer and SQL editor already
  call the backend through `src/features/database/service.ts`.
- Startup only calls `prepare_local_storage` and has an artificial 3 s splash.

Gaps against the milestone: no workspaces, no versioned migrations, no
connection history or settings tables, no session manager, no adapter registry
or capability model, no structured errors, no real test metadata, no
workspace scoping, no Docker test environment.

## Approach

Evolve the existing code instead of rewriting it:

1. Keep the proven sqlx driver layer for query execution and Data Explorer.
2. Add a versioned SQLite storage layer (`rowbeacon.db`) with migrations and a
   one-time import of legacy `profiles` rows.
3. Add workspace, connection, history and settings repositories/services.
4. Add a credential abstraction (keyring in production, in-memory in tests)
   keyed by `rowbeacon/<workspace-id>/<connection-id>`.
5. Add engine definitions/capabilities, an adapter trait/registry and a
   PostgreSQL adapter with real connection tests and server metadata.
6. Add a session manager that owns live sessions and is the only source of
   connection status. Query execution keeps its existing stateless path so the
   Data Explorer database-switching behaviour is preserved.
7. Expose typed Tauri commands with a shared `{code,message,retryable}` error
   contract and integrate the existing UI.
8. Add Rust unit/storage tests, gated PostgreSQL integration tests, a Docker
   Compose test database, and documentation.

PostgreSQL is the only engine enabled for new connections; the remaining
roadmap engines stay visible and are marked unavailable.

## Non-goals

MySQL/MariaDB/SQLite/SQL Server adapters, arbitrary query persistence, saved
queries, query history persistence, AI/cloud features, UI redesign.
