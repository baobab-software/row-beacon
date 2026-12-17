# Data verification

Open **Verification**, choose **New rule**, and select a PostgreSQL connection configured read-only with a dedicated SELECT-only role. Connect to load catalog choices or enter the database, schema, table, and columns manually. The SQL preview shows application-generated SQL with parameter placeholders. Runtime validation checks the actual source relation, column types and record key before evaluation.

## Rule builder

Rules retain an immutable version whenever the saved configuration changes. Each rule records its ID, name, description, check type, connection, database, schema, table, checked column, key column, check settings, permitted violations, severity (`informational`, `low`, `medium`, `high` or `critical`), tags, enabled and archived flags, version, and created/updated timestamps. Historical runs join to the exact rule version that produced them, including after editing the rule or restarting RowBeacon.

The rule builder includes four starting templates: **Payment integrity**, **Customer completeness**, **Order integrity**, and **Registration integrity**. Templates only choose a starting check type, title and description. You must map the connection, schema, table, columns and related targets yourself; no table or column names are hardcoded or assumed.

| Rule                   | What counts as a violation                                                                                     |
| ---------------------- | -------------------------------------------------------------------------------------------------------------- |
| Missing values         | NULL or empty after trimming PostgreSQL's default space character                                              |
| Duplicate values       | Each row sharing a non-NULL checked value                                                                      |
| Allowed values         | A non-NULL value outside the exact configured list                                                             |
| Numeric range          | A non-NULL exact numeric value outside the inclusive bounds                                                    |
| Column order           | A populated value greater than the second populated date, timestamp or exact numeric column                    |
| Missing related record | A non-NULL source value with no equal target key                                                               |
| Balance after payments | A stored balance outside the tolerance around invoice total minus the sum of payments with the included status |
| Expected row count     | One threshold departure when the visible count is outside the inclusive range                                  |

Balance checks use PostgreSQL numeric arithmetic. Use one currency and comparable units, with refunds and credits represented as signed amounts under an explicitly included status. The check skips rows with missing required source values. Use a separate missing-values rule to detect those. Empty row-level checks are inconclusive. The expected row count rule can explicitly accept zero.

## Results and investigations

Results separate PostgreSQL execution errors, cancellations, and business rule outcomes. They retain the original rule version, evaluated count and violation count. At most 50 violating keys are stored, and overlength keys are omitted. Counts cover rows visible to the configured role in the selected permanent base table. Inherited children and partitioned views of a table are outside the current scope.

Use **Verification** from an investigation to run checks against its associated connection and review linked results. **Create observation** records the run and its original rule version as evidence, and creates an unverified finding with status `observation`. Use **Compare runs** to compare complete violation-key sets from the same rule version. Missing keys in a follow-up can include deleted records. The result describes the observed scope at each run.

Suites run the current versions of enabled rules sequentially and retain per-rule results. Archive rules to retire them while preserving suite membership and run history. Rules can be deleted once they have no suite membership or run history. Unlinked, finished runs can be deleted; stale running executions are marked failed after restart recovery.

## Anomaly detection

Open the **Anomalies** tab to define deterministic statistical observations. Anomalies are explanations about a dataset, not verified errors. A definition can be edited, deleted, and run repeatedly; its run history survives restarts and can be linked to an investigation. Linking a run with an observation creates a note and a finding whose status is `observation`, with a reference to the note. RowBeacon never changes that finding to verified automatically.

| Method              | Behavior                                                                                                                                                                                                                                                                                                                                                                                 |
| ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Threshold           | Compares a non-NULL exact numeric column (`smallint`, `integer`, `bigint`, or `numeric`) against a finite decimal threshold using `>` or `<`. The expected value is the inclusive opposite bound.                                                                                                                                                                                        |
| Row count           | Reports one observation when the visible row count is below the minimum or above the maximum. If the count is within bounds but below the configured minimum sample size, the outcome is inconclusive.                                                                                                                                                                                   |
| Numeric outlier     | Uses the interquartile range (`1.5 × IQR` by default), z-score (`mean ± z × standard deviation`), or median absolute deviation (`MAD`). The multiplier must be greater than zero. Minimum sample must be at least three. Zero dispersion is reported as inconclusive rather than flagging normal rows.                                                                                   |
| Status distribution | Expects a set of status values on a `text` or `varchar` column. Unexpected statuses are observations. With a minimum share percentage, expected statuses below that share of non-NULL rows are also observations; without it, an expected status that is absent is an observation. More than 100 distinct status values is bounded and reported as incomplete/inconclusive where needed. |
| Snapshot change     | Compares two complete local snapshots with matching ordered columns, key types and column types using the configured key. It reports added, missing, or changed records when the count exceeds the maximum changed records or optional maximum changed percentage. Incomplete snapshots are rejected. This method runs locally against stored snapshots.                                 |

Every observation includes the detection method, a plain-language reason, the observed value, the expected range/threshold/status, and a record reference when available. Observation samples are capped at 50; total counts cover the full evaluated scope. Outcomes are `observations`, `no_observations`, or `inconclusive` with an explanatory note. Definitions are capped at 200 per workspace and retained runs at 1000. Switching the anomaly to another method or connection requires saving a valid definition; unsafe identifiers and unbounded parameters are rejected by backend validation.

## Snapshots and dataset comparison

Enter a source table, a single non-null unique key, and one to six additional columns. Skip sensitive columns by omitting them. An optional key limits capture to one record. Confirm before storing the values locally. Snapshots retain capture time and column types, and regular app workflows only create, read or delete them. Each capture retains at most 100 rows and omits rows with oversized values. The workspace limit is 50 snapshots and 16 MiB of serialized snapshot data.

Open **Dataset compare** for richer comparison. Each side can be a live PostgreSQL table from any read-only profile in the workspace or a local snapshot. A live side is read in its own read-only transaction, so the two sides can come from the same connection, different databases/schemas/tables, or different connections. The capture is bounded to 1000 rows and 12 compared columns, with an optional exact single-record key filter. Values are bounded to 1024 characters; if a source exceeds a bound, the capture is marked truncated and comparison is refused with guidance to narrow the selection.

Choose a single non-null unique key column and ordered compared columns (excluding the key). Matching requires the same key type and compatible column types. An ignore list skips selected columns when detecting changes. Value comparison supports `exact`, `trimmed` (trims surrounding whitespace), and `case_insensitive` (trims and lowercases). Results report added, missing, changed and unchanged records, record the capture times, normalization and ignored columns, and include the caveat that each source was read independently at potentially different times. Persisted comparison history is workspace-scoped, bounded to 200 records, and compacted to at most 20 sample keys per category in stored results; the immediate result view can show up to 50 samples. Deleting comparisons removes local metadata only.

The **Snapshots** tab also keeps the original exact snapshot-to-snapshot compare for two complete local captures from the same read-only profile, database, schema, table, key column and record key filter with matching ordered column mappings. Snapshot-change anomalies likewise reject captures from another source or effective filter, and the two captures must match the anomaly definition's source profile, database, schema, table and configured key so evidence from another connection cannot be linked.

## Synthetic examples

Start the PostgreSQL test fixture using the README development instructions. Use the synthetic `rowbeacon_readonly` login, and enable read-only on the saved profile.

- **Duplicate payment** — run a duplicate check on `public.payments.payment_reference` using `id`. The repeated `SYN-PAY-DUP-001` value produces multiple violations.
- **Missing registration** — run a missing-values check on `investigation_demo.registrations.onboarding_completed_at` using `id`. The fixture record violates the rule.
- **Invoice discrepancy** — check `investigation_demo.verification_invoices.balance_cents` using `id` as both record and join key. Use `total_cents` as invoice total. Map payments in `investigation_demo.verification_payments` using `invoice_id`, `amount_cents`, and `status`. Include `settled` and set tolerance to zero. Invoice 1 violates the rule and invoice 2 passes. The failed payment is excluded.
- **Threshold anomaly** — target `analytics.anomaly_metrics` with key `id`, column `metric`, minimum sample 5, threshold `greater_than 1000`. Record 40 (`10000`) is reported with its record reference and expected bound `<= 1000`.
- **Outlier anomaly** — use `numeric_outlier` on the same column with IQR multiplier `1.5`, z-score multiplier `3`, or MAD multiplier `3`. Record 40 is the outlier. Running any of these methods on `constant_metric` reports zero dispersion as `inconclusive` instead of flagging records.
- **Status distribution** — target `analytics.anomaly_metrics.status` with expected status `active` and minimum share `50`. The unexpected `legacy` rows are observed, while `active` (90%) satisfies the share threshold.
- **Snapshot change** — capture two complete snapshots of the same narrow selection, for example `investigation_demo.registrations` keyed by `id` with `onboarding_completed_at`, then define a `snapshot_change` anomaly with maximum changed records `0`. Changes observed between the captures are reported only when the changed-record/percentage limits are exceeded.
- **Dataset comparison** — capture `analytics.anomaly_metrics` columns `metric,status` keyed by `id` as a snapshot, then compare it with the live `analytics.anomaly_metrics` table using exact matching. Both have 40 unchanged records. Use the ignore list or trimmed/case-insensitive normalization when only those differences should be ignored.

## Current boundaries

The builder supports one built-in check per rule. Nested AND/OR predicate groups, composite verification identities, user-supplied SQL or arbitrary query-result captures, and policy-driven configurable retention remain outside v0.5.0. Dataset comparison is a bounded single capture per source (1000 rows, 12 columns), not an unbounded cursor-chunked scan; larger selections must be narrowed with key filters or snapshots. Anomaly methods are single-column or single-status statistical checks without time-series baselines, seasonality, or automatic alerting. Application state exposes fixed resource bounds and requires explicit confirmation for local capture and deletion. Complete native desktop end-to-end verification and Windows/macOS packaging checks remain pending.
