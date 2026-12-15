# Database Foundation

Milestone: **v0.2.0 — Database Foundation**

This document describes what shipped in the v0.2.0 backend and how to verify
it. The planning document is [database-foundation-plan.md](./database-foundation-plan.md).

## What changed

RowBeacon now owns its state in a versioned local SQLite database instead of a
single JSON blob:

| Concern | v0.1 | v0.2 |
| --- | --- | --- |
| Local storage | `workspace/workspace.sqlite`, JSON `profiles` rows | `app_data_dir/rowbeacon.db`, relational tables |
| Schema changes | none | ordered, versioned migrations |
| Workspaces | implicit | `workspaces`, active workspace setting |
| Credentials | random keyring key stored beside the profile | deterministic `rowbeacon/<workspace>/<connection>` keyring reference |
| Connection status | UI-only | session manager owned by the backend |
| Engine support | five engines wired | PostgreSQL is verified and selectable; the rest are visible but unavailable |
| Errors | strings and raw driver messages | `{ code, message, retryable }` |
| Startup | artificial 3 s splash | real staged initialization |

## Architecture

```
src-tauri/src/
├── core/            errors, application state, startup stages
├── storage/         SQLite pool, migrations
├── security/        keyring/session credential manager, redaction helpers
├── database/
│   ├── model.rs         Engine, SslMode, ConnectionConfig, Target, query types
│   ├── capabilities.rs  per-engine capability definitions
│   ├── adapter.rs       DatabaseAdapter / DatabaseConnection traits
│   ├── registry.rs      adapter registry (PostgreSQL only)
│   ├── adapters/postgres real connect, test, server metadata
│   ├── session_manager.rs live session state
│   └── driver.rs        existing stateless query / catalog driver
├── features/
│   ├── workspaces/   models, repository, service
│   ├── connections/  models, repository, service, validation, legacy import
│   └── settings/     key/value settings scoped to application or workspace
└── commands/        Tauri command surface (startup, workspaces, connections, query)
```

### Design decisions

- **One internal database.** `rowbeacon.db` is opened with WAL, foreign keys and
  a busy timeout. Migrations are applied at startup from
  `src-tauri/migrations/`.
- **Workspace scoping is enforced in SQL.** Every connection and history query
  includes `workspace_id`, so a connection cannot be read or mutated through
  another workspace.
- **Credentials never enter SQLite.** Only the keyring reference is stored.
  Passwords kept “for this session” live in a zeroizing in-memory map and are
  gone when the process exits.
- **The session manager owns status.** The UI never guesses whether a
  connection is open; it reads `sessionStatus` from the backend.
- **Query execution stays stateless.** Each query/catalog operation resolves
  credentials and opens a short-lived connection. This keeps Data Explorer
  database switching and the existing SQL editor behaviour intact.
- **PostgreSQL is the only registered adapter.** The other engines keep their
  capability definitions and logos, are disabled in the wizard, and are
  rejected by the backend with `UNSUPPORTED_ENGINE`.

## Database schema

Migration `0001_initial.sql` creates:

- `workspaces` — id, name, description, `is_default`, timestamps.
- `connections` — workspace, profile metadata, endpoint, SSL mode, timeout,
  read-only flag, credential reference, last connected timestamp.
- `connection_history` — diagnostic connection attempts with status, duration
  and a sanitized error code. Pruned to 90 days at startup.
- `settings` — `(scope, scope_id, key)` with a JSON value, used for the active
  workspace and future preferences.
- `schema_migrations` — applied migration versions.

A default workspace is inserted by the migration, and `ensure_default` repairs
local databases that somehow lost it.

## Commands

Startup and workspace:

- `initialize_application`, `get_application_status`, `load_workspace`,
  `prepare_local_storage`
- `list_workspaces`, `get_active_workspace`, `create_workspace`,
  `update_workspace`, `set_active_workspace`

Connections:

- `list_connections`, `get_connection`, `create_connection`,
  `update_connection`, `save_connection` (v0.1-compatible upsert),
  `duplicate_connection`, `delete_connection`, `remove_connection`
- `test_connection` → real `{ success, serverVersion, latency, sslStatus, error }`
- `connect_database` / `open_connection`, `disconnect_database`,
  `get_connection_status`, `list_active_sessions`,
  `list_recent_connections`
- `get_database_capabilities`, `parse_connection_url`,
  `check_credential_availability`

Query and explorer commands are unchanged, so the existing SQL editor and Data
Explorer keep working.

## Security

- TLS defaults to `verify-full`; `disable`, `prefer`, `require` and
  `verify-ca` are explicit choices.
- Connection URLs are parsed by the backend. Only `postgres://` /
  `postgresql://` are accepted, unsupported query parameters are rejected, and
  the password is returned separately from the config.
- Driver errors are mapped to stable application errors. Raw driver messages
  are logged only as a code, never forwarded to the webview.
- The Tauri capability set is limited to window controls, the opener and the
  file open/save dialog. A restrictive CSP is configured.
- The in-memory credential provider is compiled only for tests or with the
  `test-credentials` feature and is never used in release builds.

## Testing

Rust:

```bash
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
```

PostgreSQL integration tests are skipped unless `ROWBEACON_POSTGRES_URL` is
set:

```bash
docker compose -f docker-compose.test.yml up -d
export ROWBEACON_POSTGRES_URL='postgres://rowbeacon_test:rowbeacon_test@localhost:5432/rowbeacon_test'
cargo test --manifest-path src-tauri/Cargo.toml
```

The Compose fixture creates a `rowbeacon_test` database and user plus synthetic
`customers`, `orders` and `analytics.events` tables. Never point the fixture at
a database that holds real data. Tear it down with:

```bash
docker compose -f docker-compose.test.yml down -v
```

Frontend:

```bash
npm test
npm run build
npm run lint
npm run format:check
```

## Manual verification

1. Start PostgreSQL with the Compose fixture.
2. Launch the app and open **Connections → New Connection**.
3. Choose PostgreSQL, enter `localhost:5432`, `rowbeacon_test`, user
   `rowbeacon_test`, password `rowbeacon_test`.
4. **Test Connection** shows the server version, latency and SSL status.
5. Save the connection, choose **Save & Connect**, then open Data Explorer.
6. Disconnect, restart the app, and confirm the profile is still listed and can
   reconnect (save the password to skip re-entry).

## Known limitations

- PostgreSQL is the only engine with a registered adapter. MySQL, MariaDB,
  SQLite and SQL Server connection code still exists in `driver.rs` but is not
  reachable for new connections.
- Saved passwords require a working OS keyring. If the keyring is unavailable,
  saving with “remember password” returns `CREDENTIAL_STORAGE_UNAVAILABLE`;
  session-only passwords still work.
- If a saved connection has no stored password, connecting returns an
  authentication error. The UI does not yet prompt for a missing password.
- Workspace management is backend-only; the UI still uses the active workspace.
- `connection_history` is diagnostic and pruned to 90 days. It is not an audit
  log.
- Query execution uses short-lived connections rather than the live session, by
  design, to preserve database switching.
- Legacy v0.1 profiles are imported on a best-effort basis without passwords.
- Migration transactions are executed as one multi-statement SQL script. A
  failure leaves the affected connection in an open transaction until the pool
  closes; startup then fails fast.

## Technical debt

- `driver.rs` still returns `String` errors; `commands/query.rs` sanitizes them,
  but the driver should return `AppError` directly.
- Connection history is written from the service layer; moving it into the
  session manager would keep history and session state in one place.
- The UI does not yet surface recent history, capability badges or workspace
  switching.
- Credential storage and startup have no dedicated integration test because
  they depend on the OS keyring and a Tauri app handle.
- Frontend tests cover pure helpers only; component and end-to-end UI tests are
  still missing.

## Next milestone

**v0.3.0 — Query Workspace:** use live sessions for query execution, add
cancellation through the session, persist query history and saved queries,
surface connection history and capabilities in the UI, and add a frontend test
runner with component tests for the wizard and connection list.
