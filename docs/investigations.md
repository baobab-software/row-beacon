# Investigating PostgreSQL data in RowBeacon

1. Create a PostgreSQL connection with **Open this connection in read-only mode** enabled. Use a dedicated PostgreSQL role with SELECT grants on the required tables.
2. Open **Investigations**, create an investigation, and associate the read-only connection. Connect from the investigation overview.
3. In **Records** enter one database, schema, table, column and matching value. Choose exact matching for IDs and references. Open the matching record. If the table has no supported unique identity, the match remains visible in the grid without a record link.
4. Expand one of the record's incoming or outgoing relationships. Select a related row to trace the connection in the graph. Use breadcrumbs to revisit a record or pin one live result in memory for comparison.
5. Use **Queries** to run or reopen named SELECT statements. For aggregate calls use the supported qualified functions, such as `pg_catalog.count(*)`. Prior executions include result column metadata and can be bookmarked.
6. Add notes and a finding. Select supporting notes, executions or bookmarks and use **Verify with selected evidence**. An execution alone does not change a finding's status.
7. In **Timeline** select a table and date or timestamp column. An optional label column names events. The date range uses an inclusive start and exclusive end. The **Activity** tab separately shows application events.
8. Change the investigation to **Resolved** when finished, or **Archived** to disable live access. The investigation remains available after restarting.

## Synthetic investigation scenarios

Load [the development fixture](../README.md#development-checks) and use the synthetic account `rowbeacon_readonly` with its fixture password of the same name.

| Scenario | Start here | Expected finding |
| --- | --- | --- |
| Duplicate payment | `public.payments.payment_reference` equals `SYN-PAY-DUP-001` | Multiple payment records share the value. Inspect the invoice links and bookmark representative rows. |
| Missing order | `investigation_demo.reconciliation.payment_reference` equals `INVESTIGATION-MISSING-ORDER` | The payment reference is present and `order_id` is NULL. |
| Failed registration | `investigation_demo.registrations.email` equals `incomplete@example.test` | The registration exists and has no onboarding completion timestamp. |
| Balance mismatch | `investigation_demo.reconciliation.payment_reference` equals `INVESTIGATION-BALANCE` | Expected cents are 9,000 and recorded cents are 6,000. |
| Relationship complexity | Inspect `investigation_demo.order_items` or search `investigation_demo.handoffs.id` for `1` | Item reviews use a composite foreign key. Two declared handoff relationships form a cycle. |

## Storage and boundaries

Migration 0003 adds workspace-owned investigations, typed entries and explicit finding references. Deletes cascade with the investigation. Individual evidence deletion requires removing the supporting link first. Activity retains at most 2,000 entries per investigation. The record browser uses 25-row pages and the graph caps at 100 distinct nodes and 200 edges. Browser graph state and editor drafts are session state. SQL execution metadata, notes, findings, bookmarks and investigation details survive restarts.

The current workflow associates one profile per investigation and searches one selected column per request. Captured row snapshots, database-object bookmarks, configurable retention, automatic note saving, persisted graph layouts, and native cancellation for record browsing are still pending. The record browser can dismiss a pending result and enforces a request timeout. SQL execution can be cancelled through the existing PostgreSQL cancel path. Windows and macOS native verification remains pending.
