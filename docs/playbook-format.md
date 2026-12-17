# Playbook JSON format 1

A portable definition carries workflow intent. Connections, verification rules, verification suites, and snapshot IDs must be mapped to the destination workspace. Exported files contain local IDs, labels and parameter definitions. The export excludes schedules, approvals, webhook destinations and credentials.

```json
{
  "format": 1,
  "name": "Payment integrity",
  "description": "Review duplicate payment references",
  "category": "Payments",
  "connectionId": "11111111-1111-4111-8111-111111111111",
  "parameters": [],
  "steps": [
    {
      "id": "verify",
      "action": {
        "kind": "verify_rule",
        "ruleId": "22222222-2222-4222-8222-222222222222"
      }
    },
    {
      "id": "detect",
      "when": { "kind": "failed", "step": "verify" },
      "action": {
        "kind": "incident",
        "source": "verify",
        "severity": "high",
        "cooldownSeconds": 3600
      }
    },
    {
      "id": "notify",
      "dependsOn": ["detect"],
      "action": { "kind": "notify", "source": "detect" }
    }
  ]
}
```

| Action | Configuration |
| --- | --- |
| `verify_rule`, `verify_suite` | `ruleId` or `suiteId` on the approved profile |
| `compare_snapshot` | `baselineId` for a complete, approved source |
| `incident` | Earlier verification `source`, `severity`, optional `cooldownSeconds`, and `recurrence` (`reopen` or `linked_incident`) |
| `notify`, `open_investigation` | Earlier incident `source` |
| `capture_summary` | Earlier investigation `source` |
| `check_evidence` | Earlier evidence capture `source`, checked against the stored hash and format |
| `report_draft` | Earlier investigation `source` and `templateId` |

A step may have `dependsOn` and a `when` object. Available conditions are `passed`, `failed`, `violations_exceed`, `dataset_changed`, `step_succeeded`, and `step_failed`. Conditions reference an earlier `step`. The violation threshold also references an integer `parameter`. Technical execution failures are distinct from failed verification outcomes. An absent or inconclusive result cannot satisfy a business condition.

Each input parameter has `name`, `kind`, and for `enumeration` an array of `choices`. Supported kinds are `string`, `integer`, `decimal` (decimal string), `boolean`, `date` (YYYY-MM-DD), `timestamp` (RFC 3339), `uuid`, and `enumeration`. The current interpreter consumes integers for threshold comparisons. Input values are validated in Rust. Limits include 64 KiB per definition, 24 steps, 16 parameters, and 32 verification rules per execution. Unknown action shapes and forward references are rejected.

## Database and investigation actions

| Action | Configuration |
| --- | --- |
| `select_records` | `query` contains `database`, `schema`, `table`, `keyColumn`, `columns`, optional `keyParameter`, and `maxRecords` from 1 to 100. The key must be a supported single-column primary or non-null unique key. The optional key parameter is bound as a PostgreSQL value. |
| `inspect_table` | `database`, `schema` and `table` identify a table whose column metadata and foreign keys can be inspected. |
| `compare_records` | Earlier `before` and `after` read steps with matching data columns and key types. |
| `compare_verifications` | Earlier verification `source` and a completed `baselineRunId` from the same rule configuration. |
| `create_investigation`, `use_investigation` | An investigation `title` or a saved `investigationId` on the approved connection. |
| `record_note`, `record_observation` | Earlier investigation `source` and `text`. An observation also requires `title` and `severity`. |
| `bookmark_records` | Earlier investigation `source` and record read `records`. Up to 20 identifiers become local bookmarks. |
| `capture_records` | Earlier investigation `source` and read `records`, permitted `columns`, optional `maskColumns`, and `maxRecords` within the source read limit. The matching key is excluded. |
| `save_snapshot` | An earlier read `source` and snapshot `name`. This persists the approved matching key and selected columns. |
| `ai_review` | Earlier verification `source`, `providerId`, `consentRevision`, `model`, `mode` (`explain`, `suggest_actions`, or `draft_summary`), and explicit `shareAggregate: true`. |

Record conditions include `records_found`, `no_records`, `count_above`, `count_below`, `numeric_above`, and `numeric_below`. Count comparisons require an integer `parameter`. Numeric conditions require a selected numeric `column` and an integer or exact decimal `parameter`. Numeric comparisons use sums of captured values and treat empty, truncated, and non-finite data as inconclusive. The sum and status distribution comparisons report which columns changed without storing individual values in the timeline.
