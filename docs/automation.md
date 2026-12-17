# Investigation automation

## Build and approve a playbook

1. Create a read-only PostgreSQL profile using a dedicated login granted access to the required tables or views. In Verification, enable the checks you want to run.
2. In Automation → Playbooks, create a new playbook, select the connection and add a verification rule or suite. The builder lays steps out in their execution order. Each explicit dependency and condition source must point to an earlier step.
3. Add an incident step with the verification step as its source. Use **Verification found violations** to run that branch only after a business failure. Add notification and investigation steps as needed. To retain aggregate evidence, add **Capture verification summary** after the investigation step. Add **Check captured evidence integrity** to verify the capture against its stored hash and format. A draft report step can use the linked investigation.
4. Save the draft. Review and approve the exact version, then enable it. A changed workflow or rule requires approval of the new scope. Template selection and JSON import populate the builder for review. AI proposals take the same path.
5. Choose **Run** and enter the declared parameters. Open History to inspect the result and timeline. Use **Cancel** to request cancellation. PostgreSQL verification cancellation goes through the existing adapter.

## Schedule and monitor

Open **Schedule** from an enabled, approved playbook. Choose the first local start, an IANA time zone and a cadence. Daily, weekly and monthly schedules stay on the selected local clock. At a daylight-saving gap the occurrence is skipped. When a wall clock time repeats, the earlier instant is used. If a selected monthly day is absent, that month is skipped. Hourly and custom intervals use elapsed time.

A schedule may skip missed runs, run only the newest missed occurrence, or request review. A 90-second grace window covers ordinary scheduling delays. A missed occurrence marked for review requires an explicit schedule edit or a manual run. A playbook edit pauses scheduling of the previous version pending review. The schedule table shows the last claimed occurrence and the next due time.

Keep RowBeacon open, or use **Keep running in system tray** on a supported desktop. Closing or exiting stops scheduling. Sleep and offline periods can cause misses. Pause prevents new runs. Active runs can be cancelled from History. Credentials needed after restart must be available to the running profile through the system keyring.

Use Monitoring to follow the latest scheduled runs and associated incidents. A snapshot comparison captures a bounded follow-up using the baseline's connection, database, schema, table, key and columns. It records aggregate change counts and the comparison time. The comparison identifies changes between observations.

## Review incidents and notifications

Review an incident's scope, detection count, latest run and linked investigation. Acknowledgement and changes to severity, notes, resolution or dismissal are explicit actions. Use the incident step to reopen a resolved incident on the next matching occurrence or create a linked incident. Dismissed incidents retain their history and suppress notifications. Incidents group by playbook, connection, rule, incident step, and the saved rule configuration.

Notifications appear in the toolbar and in Automation → Notifications. Set optional desktop filters there and review the [webhook guide](webhooks.md) before enabling remote delivery. Evidence summaries include automation, playbook and verification references plus outcome counts. They omit record keys, raw rows and database credentials. Choose **Explain with AI** on an incident and review the provider endpoint before sending its aggregate counts.

## Reproduce the payment scenario

Import the [payment integrity playbook](playbooks/payment-integrity.json) and map its sample connection and suite IDs to your eligible read-only profile and saved payment verification suite. Use the disposable PostgreSQL fixture from [PostgreSQL setup](postgresql.md). Never set the test URL to a production or shared database. The integration test creates `analytics.automation_payments`, grants the fixture's read-only role SELECT, and uses a duplicate reference rule.

| Stage | Expected result |
| --- | --- |
| Save an enabled playbook without approval | Execution is blocked |
| Approve and run with two unique references | Verification passes, with zero incidents |
| Schedule an interval and introduce a duplicate from the fixture harness | The next scheduled check detects violations, opens one linked investigation, captures aggregate evidence, and sends one in-app notification |
| Submit the same scheduler tick twice | One occurrence is claimed |
| Leave the inconsistency for the next occurrence | The same incident reaches two detections and the cooldown suppresses another notification |
| Correct the duplicate from the harness | The next check passes. The incident remains open until a user resolves it |
| Edit the verification rule | The earlier approval no longer permits execution |

Run the specific test with `ROWBEACON_POSTGRES_URL` set to the disposable fixture.

```sh
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib \
  approved_payment_playbook_runs_on_postgres_and_deduplicates_incidents -- --nocapture
```

## Approved database reads and evidence

Choose **Run an approved record query** to configure a table, its matching key, the columns to read, and a maximum of 100 rows. A typed key parameter can restrict the read to one record. Counts and comparison summaries appear in History. **Inspect table metadata and relationships** shows column types and foreign key references for the configured target.

Use an investigation step before adding notes, observations, bookmarks, or record evidence. Choose exactly which columns and how many rows to capture. Select columns to mask before the evidence is written. An explicit snapshot step retains the matching key and selected columns for later comparison. Use the integrity step to check captured evidence against its stored hash and format.

**Execution preview** shows step order and dependencies, with Rust validation available before saving. Test eligible read-only steps independently once a version is approved and enabled. History offers an independent retry for an eligible failed step on the same current approved version. Independent executions record their own timeline and bypass the full workflow's branches and side effects.

## Execution limits and optional AI

Use **Automation → Overview → Execution limits and retention** to set workspace concurrency, history retention, and managed evidence size and retention. One run per connection and four total runs across the app limit overlap. Automation keeps the latest execution linked from each incident and preserves unread notifications. Evidence expiry is opt-in and preserves finding, report, and derivation references. Expired evidence retains its audit record. Review the workload before using frequent schedules on production tables.

AI review steps are optional. Selecting a provider and approving aggregate sharing allows scheduled runs of that version to send counts and outcomes to the selected endpoint. The provider configuration revision is checked at execution. Responses are labeled as drafts and cannot drive workflow conditions or change incident state.
