# RowBeacon database engine

## Application architecture

| Layer | Responsibility |
| --- | --- |
| React and TypeScript | Connection workflows, editor tabs, schema browser, result grids, query library and export controls |
| Tauri application commands | Typed IPC validation, workspace resolution, operation IDs and native save dialogs |
| Database registry and session manager | Adapter-provided capabilities and SQL dialects, active connection lifecycle and workspace-scoped sessions |
| PostgreSQL adapter | Bounded pools, TLS, catalog introspection, query execution, cancellation and transaction state |
| MySQL adapter | Bounded SQLx pools, verified TLS, MySQL catalog and dialect, bounded table browsing and explicit transactions |
| SQLite and OS credential store | Versioned local state and separately stored authentication secrets |

The adapter exposes catalog objects, constraints and foreign-key column pairs for both directions of relationship discovery. Object references include engine, database, schema, name and kind. Overloaded routines use their argument signature in discovery IDs. Primary and unique constraints supply the candidate-key columns needed by a future record identity model.

Query responses carry an execution ID, connection environment, database and schema context, timestamps, statement results and bounded typed cells. Independently submitted queries use separate physical execution contexts. An explicit transaction uses a dedicated PostgreSQL connection and serializes operations on that connection. Cancellation uses `pg_cancel_backend` from a separate same-role connection while the execution is registered. The editor never runs SQL when a saved query or history entry opens.

## Schema graph capture

The workspace-scoped `get_schema_graph` command reads catalog metadata from the active connection. PostgreSQL captures either one schema or all accessible user schemas in a database. MySQL captures the selected database and visible foreign-key endpoints in other databases. The response carries the connection profile ID, engine, database, schema scope and capture time. The adapter exposes this capability through `supportsSchemaGraph`.

Captures include tables, column types and nullability, ordered primary and unique constraints, and declared foreign keys. Foreign keys preserve their source and target column order. A schema capture includes both incoming and outgoing cross-schema references when the role has access to both schemas. The external endpoint retains its object identity and its column pairs. The capture includes full table metadata for objects within the selected scope.

The enforcement status describes the catalog declaration. Validation is reported separately. Ordinary, validated foreign keys with enforcement configured report the source-to-target bounds based on match type and nullability. Other relationships report unknown cardinality. The payload contains no row values, default expressions, connection URLs or credentials. The command rejects captures above 500 tables and referenced endpoints, 20,000 columns or 5,000 constraints so it cannot return a silently truncated graph.

## Local migrations

- **0001** creates workspaces, connection profiles, connection history and scoped settings.
- **0002** adds query history, saved queries and schema refresh bookkeeping. It also marks previously saved Production profiles read-only. The migration updates the version row in the same transaction. Credentials stay in the OS store.
- Local SQLite uses WAL mode and foreign keys. Startup rejects migration failures and schemas newer than this binary. A corrupted local database requires recovery from an existing backup.

Schema nodes are fetched as they expand. The explorer caches loaded nodes in its current connection context and invalidates them on refresh, connection changes or database switches. The persistent cache bookkeeping stores refresh timestamps and counts.

## Bounds and known limitations

- PostgreSQL and MySQL use the same connection lifecycle, workspace storage and operating-system credential store. MySQL required no SQLite migration. See the [PostgreSQL compatibility matrix](postgresql.md#compatibility-matrix) and [MySQL compatibility matrix](mysql.md#compatibility-and-capabilities).
- An explicit transaction accepts a single statement per run and is shared by editor tabs that use the same connection. PostgreSQL script execution accepts up to 100 statement results outside an explicit transaction. Read-only profiles accept one read statement per run.
- SQL results are capped at 5,000 rows per execution and approximately 8 MiB of decoded values before serialization. The default SQL limit is 500. Table previews default to 100, cap at 500 and retrieve one extra row to detect another page. Tables with primary keys use those keys as sort tie-breakers. Paging a keyless object or a source changing between requests can produce unstable ordering.
- Long text has a 64 KiB UTF-8 preview. Binary values include a Base64 preview of up to 1 KiB and a byte count. JSON and JSONB text preserve exact embedded numbers. Typed exports retain precision strings, duplicate column names, SQL NULL markers and preview metadata. Some PostgreSQL extension and composite types remain display-only or unsupported.
- Table definitions are available for views and materialized views. Catalogs are bounded to 5,000 objects per schema request. Arbitrary table DDL reconstruction and schema editing are outside this milestone.
- Exports are bounded to loaded query results or the current table page. Complete query results do not enter local history. History withholds SQL above 4 KiB to avoid reopening partial statements.
- Existing desktop preferences continue to use the shipped interfaces. Connection configuration, scoped application preferences and query libraries are restored across restarts. Unsaved editor text and active database transactions are session state.

## v0.4 investigation priorities

1. Introduce explicit record identity from primary keys and user-selected unique constraints. Include the connection, database, table and ordered key values.
2. Add bounded relationship traversal using stored foreign-key column pairs and parameterized predicates. Preserve the visited object identities and traversal path.
3. Add user-initiated evidence capture with query provenance, result schemas, checksums, timestamps and configurable retention. Keep data capture opt-in.
