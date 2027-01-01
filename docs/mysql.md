# MySQL in RowBeacon

Choose **New Connection → MySQL**, enter a name, host, database and username, and supply the password. The default port is 3306. You can import a `mysql://` URL. Check the environment, TLS settings and timeouts, then test and save the profile. Select the saved profile to connect, disconnect or reconnect. RowBeacon stores the password in the operating-system credential store.

MySQL treats schemas and databases as the same namespace. Select a database in Data Explorer, SQL Editor or ERD. A foreign-key link can open a table in another database if the connected account can see it.

## Compatibility and capabilities

| Area | MySQL support |
| --- | --- |
| Versions | MySQL 8.0 and 8.4 are the supported server series. MariaDB and other series are outside the supported range. |
| Connections | Named profiles, connection URLs, health checks, bounded pools, connection and query timeouts, TLS status and server version. |
| Catalog | Visible user databases, tables, views, routines, columns, defaults, generated and auto-increment columns, keys and indexes. Table listings include engine and collation. Trigger details and routine source are unavailable. |
| Data Explorer | Server-side paging, supported filters, sorting, column selection, foreign-key navigation and the shared cell viewer and CSV/typed JSON exports. The exports cover the loaded page. |
| SQL Editor | SELECT, INSERT, UPDATE, DELETE and plain EXPLAIN for SELECT on writable profiles, with confirmation before execution. The editor retains the shared query history, saved queries and exports. |
| Transactions | Begin, Commit and Rollback on a dedicated connection. Use transactional tables. One statement per run inside a transaction. |
| Cancellation | The timeout discards the execution connection. The editor Stop action is unavailable for MySQL, and closing a connection does not confirm server-side interruption. |
| ERD | Declared foreign keys, primary and unique keys, ordered composite column pairs, self-references and visible cross-database endpoints. Cardinality is shown as unknown. Uses shared snapshots and exports. |
| Investigations, verification and schedules | MySQL record investigation, verification rules, comparisons, anomaly detection and automation steps are unavailable. ERD snapshots and exports retain engine provenance. MySQL investigation-linked ERD evidence, query-result evidence and reports are unavailable. |
| Ask Data | The selected connection supplies the MySQL dialect. Explanations and SQL suggestions are text only, with the existing opt-in for sharing schema metadata. The approval and execution workflow is unavailable for MySQL. |

## TLS and protected profiles

Use **Verify full** with a host name in the server certificate and a root trusted by the operating system. Certificate failure stops the connection. Configure the trusted root through the platform trust store. The wizard does not include a custom CA picker. Verify CA omits hostname validation. Require encrypts without validating the server certificate. Prefer can connect without encryption if TLS is unavailable. Disable uses plaintext.

For a protected profile, including Production, connect with a dedicated account with direct SELECT grants on the required databases or InnoDB tables. RowBeacon rejects grant patterns it cannot establish as read-only, including additional privileges and role-based grants. Protected browsing uses read-only transactions and permits InnoDB base tables. Views and ad hoc SQL are unavailable in this mode. Use the database account's permissions as the primary access boundary.

## Queries, paging and values

A script on a writable profile runs supported statements in order and stops on the first error. Statements completed before an error may already have committed. RowBeacon rejects DDL, transaction commands typed into the editor, stored programs, executable comments, and client commands such as `DELIMITER`. Use the transaction controls. After a timeout or connection loss the outcome of a write can be uncertain. RowBeacon does not retry it.

Paging uses the primary key or a suitable non-null unique index as a sort tie-breaker. Keyless objects and data changing between requests can lead to repeated or missing rows. Browse requests and SQL results use the shared row and byte limits.

Typed JSON preserves exact signed and unsigned integers, decimal strings, SQL NULL, and the JSON null token. It includes preview metadata for clipped text and binary values. Oversized JSON shows a size marker. TIME preserves signed durations, TIMESTAMP uses UTC, and DATETIME preserves the local wall-clock value. Invalid zero dates and unsupported types use display markers. TINYINT(1) retains its integer value. Spatial values are unsupported.

## Integration tests

Run on a Linux host with Docker, OpenSSL, and the RowBeacon Rust build dependencies. The script starts an isolated server on a dynamically assigned loopback port and cleans up the container and generated test certificates.

```bash
MYSQL_TEST_VERSION=8.0 bash tests/mysql/run-integration.sh
MYSQL_TEST_VERSION=8.4 bash tests/mysql/run-integration.sh
```

To use an existing synthetic fixture, load `tests/mysql/init.sql` and set `ROWBEACON_MYSQL_URL`, `ROWBEACON_MYSQL_READONLY_URL`, and `ROWBEACON_MYSQL_TLS_URL`. The TLS fixture must trust the supplied test CA and use a certificate valid for localhost only. See the [database architecture](database-engine.md) and [ERD guide](erd.md).
