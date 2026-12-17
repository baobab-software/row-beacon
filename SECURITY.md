# Security Policy

RowBeacon is in early development; no stable release is currently designated as supported. Please report suspected vulnerabilities privately using GitHub's private vulnerability reporting feature if enabled, or contact a maintainer privately. Do not publish credentials, customer data, exploit details or sensitive logs in public issues. Include affected version or commit, impact, reproduction steps using an isolated environment, and suggested mitigation if available. Coordinate disclosure with maintainers.

## PostgreSQL connection boundaries

- Keep the default `verify-full` TLS mode for remote servers. The certificate must match the configured hostname and chain to a trusted authority. Explicitly selected legacy TLS modes have weaker guarantees. The local synthetic fixture uses `disable`.
- Use a database role with only the grants needed for the task. RowBeacon starts read-only work in PostgreSQL read-only transactions and forces saved Production profiles to use those transactions. Role privileges still govern interactions with external systems, extensions, functions and foreign servers.
- Arbitrary user SQL executes under the configured PostgreSQL login. RowBeacon asks for confirmation for changes it can identify, multi-statement scripts and unrecognized statement shapes. A function invoked by a read-shaped query can have effects depending on the database role and server configuration.
- RowBeacon uses bound values for generated SQL and quotes validated identifiers. SQLSTATE categories are shown with curated error messages. Raw PostgreSQL details can include sensitive values and stay outside the UI and history.
- Passwords are stored by the operating-system keyring or retained in process memory for the session. The local history database stores SQL text by default. RowBeacon withholds known credential-bearing patterns and redacts the associated saved password. Disable history when investigating sensitive data or when SQL can contain secrets unknown to RowBeacon. Saved queries are explicit local storage of SQL text.
- Result exports use an explicit local destination. CSV fields that can be interpreted as formulas are neutralized. Typed JSON preserves numeric strings and SQL NULL markers.

The application commands are exposed only to the local main webview through its Tauri capability. Rust validates inputs and resolves database sessions against the active workspace. See [Tauri capabilities](https://v2.tauri.app/security/capabilities/), [OWASP SQL injection prevention](https://cheatsheetseries.owasp.org/cheatsheets/SQL_Injection_Prevention_Cheat_Sheet.html), [OWASP secrets management](https://cheatsheetseries.owasp.org/cheatsheets/Secrets_Management_Cheat_Sheet.html) and [OWASP CSV injection](https://owasp.org/www-community/attacks/CSV_Injection).

## Investigation workspace

Investigation storage is scoped to the active local workspace. Live requests require an associated PostgreSQL profile marked read-only and reject roles with elevated PostgreSQL privileges or membership in predefined PostgreSQL roles. Investigation SQL runs in its own PostgreSQL read-only transaction and accepts a restricted SELECT language. Use a dedicated account with explicit SELECT grants on the required tables. PostgreSQL permissions still govern effects of custom types, operators, views, extensions, row-security policies, and functions reached indirectly.

Record search and traversal use bound predicates and identifiers validated against server metadata. Foreign-key predicates come from declared constraints and live source records. Plain-text notes render as text. Execution metadata preserves result schemas and sanitized SQL without automatically writing query result values. Bookmarked key values and user-entered notes can contain personal data and are stored locally until removed.

See [OWASP SQL injection prevention](https://cheatsheetseries.owasp.org/cheatsheets/SQL_Injection_Prevention_Cheat_Sheet.html) and [PostgreSQL transaction access modes](https://www.postgresql.org/docs/16/sql-set-transaction.html).

## Verification and snapshots

Verification, anomaly detection, snapshots, and live dataset comparison use the same workspace-scoped read-only PostgreSQL session policy as investigations. SQL is generated from fixed application templates and quoted catalog identifiers validated against locked metadata, and configured values, thresholds, key filters and comparison inputs are bound as parameters. Each evaluation or capture uses an independent read-only transaction with statement and lock timeouts. Rule evaluation and live anomaly detection support cancellation through the running execution registry; snapshot capture and dataset comparison are additionally bounded in rows, columns, and storage and time-limited by their transaction timeouts. Unsupported types, non-unique keys, missing targets, invalid identifiers and over-limit inputs fail closed. PostgreSQL permissions, row-security policies and trusted server-side objects still govern the results and any effects of server code invoked indirectly.

Verification run history stores configured values (including rule tags), result metadata and bounded violating keys. Anomaly definitions and runs store configured thresholds, observed samples and bounded record references; statistical observations are never automatically marked as verified errors. Comparison history stores source metadata, normalization/ignore options, captured times and compacted bounded sample keys. Snapshots store explicitly selected columns and keys locally with confirmation and include-list selection; keep credentials out of rule values, choose only necessary columns, and protect the local host data directory. Application findings created from verification or anomaly links use status `observation` and remain unverified until a user explicitly verifies them in the investigation workspace.

## Evidence, reports and bundles

Evidence metadata is scoped to the active local workspace. Content files are stored in managed local directories and referenced by relative paths; absolute paths, traversal components and canonical escapes are rejected. Writes are atomic. Evidence is plaintext by default and is not encrypted by RowBeacon, so protect the operating-system account, application data directory and backups.

SHA-256 integrity checks compare stored bytes with the recorded digest and size. They detect modification or loss relative to that record. They do not prove authorship, trusted time, authenticity, notarization or a formal chain of custody, and RowBeacon does not claim tamper-proof storage. Redaction creates a new derived item with its own digest; the original evidence is not modified. Redaction is only as complete as the supplied column, row and text rules, so review the preview and exported content before sharing it.

Reports are generated from recorded facts and explicitly marked limitations. Finalized revisions are immutable in the application database, but this is not a signature or a trusted timestamp. HTML exports escape report content and apply a restrictive CSP. PDF output renders text through an embedded font rather than interpreting HTML.

Bundle import treats the ZIP as untrusted. The importer rejects traversal, absolute paths, directory entries, symlinks, special files, duplicate paths, reserved manifest mismatches, missing or unlisted entries, unsupported formats, oversized entries or archives, excessive compression ratios and checksum or size mismatches before extracting into a new isolated review directory. Imported content is never merged into the active workspace and is never executed. Review verification recomputes each file's digest and reports modified, missing or unexpected files. Bundles are not signed or encrypted; checksums establish consistency with the manifest only.

Verification outcomes, evidence links and report generation never mark a finding as verified automatically. Finding verification remains an explicit user action in the investigation workspace. Every new evidence, report and bundle command is registered in the Tauri handler and the local capability allowlist, and inputs are validated in Rust against the active workspace.

## Automation

See the [automation threat model](docs/automation-security.md) for workflow approval, background execution, file imports, webhook destinations, and AI sharing.
