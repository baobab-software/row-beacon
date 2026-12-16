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
