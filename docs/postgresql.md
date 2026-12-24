# Connect RowBeacon to PostgreSQL

1. Open **New Connection**, choose **PostgreSQL**, then enter the host, port, database, username and password. To start from a PostgreSQL URI, choose **Import from URL**.
2. Choose **Verify certificate and hostname** for a remote database and configure connection and query timeouts in seconds. Use the hostname listed on the server certificate.
3. Use **Test Connection** to check authentication, network access and the reported TLS state.
4. Name the connection and select an environment. Production profiles are read-only. Select the system credential-store option if the password should survive a restart.
5. Choose **Save & Connect**. Open **Data Explorer** to expand schemas or inspect a table. Open **SQL Editor** to run selected text or the current tab. Use **Begin transaction**, **Commit** and **Rollback** for explicit transactions.

For local testing, start the bundled Compose fixture following the [development instructions](../README.md#development-checks). Use host `127.0.0.1`, port `5432` unless configured otherwise, and database, username and password `rowbeacon_test`. Choose **Disable TLS** for that fixture. Other databases and production credentials are independent of the fixture.

Use **Query History** to reopen previous SQL without running it. History recording and retention are under **Settings → Query History**. Use **CSV** or **JSON** above a result grid to export the loaded data. A row selection limits the export to those rows. The column options determine whether hidden columns are included.

Use the [ERD workspace](erd.md) to generate, inspect, save, and export PostgreSQL schema diagrams.

## Compatibility matrix

| PostgreSQL | Integration coverage |
| --- | --- |
| 16 | Validated with real PostgreSQL 16.16 fixtures |
| 17 | Included in the CI matrix. Validation pending |
| 18 | Validated with real PostgreSQL 18.7 fixtures |

The suite covers verified TLS, including hostname rejection, and tests `citext`
results alongside SQL NULL and exact numeric values. Other extension types may
have limited display support. See [result and export limits](database-engine.md#bounds-and-known-limitations).
