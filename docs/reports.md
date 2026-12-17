# Reports

Reports turn selected investigation material into a reviewable, exportable record. The report engine is deterministic and local: it does not summarize with AI, infer conclusions or invent values.

## Built-in templates

| Template                     | Focus                                                                                          |
| ---------------------------- | ---------------------------------------------------------------------------------------------- |
| Incident Investigation       | Objective, scope, environments, methodology, timeline, observations, findings, resolution      |
| Data Verification            | Rule definitions, execution outcomes, violations and expected-versus-actual values              |
| Payment Reconciliation       | Configured scope, expected/observed totals, discrepancies and relevant transactions             |
| Deployment Verification      | Baseline/follow-up comparison, resolved, persistent and newly identified violations             |
| Data Comparison              | Sources, capture times, matching keys and added/removed/changed/unmatched records               |

Templates are seeded by migration 0008 and versioned. Report drafts record the template ID and version they were generated from.

## Workflow

1. Open **Reports** and choose **New report**.
2. Select an investigation, a template and optionally a title.
3. Select the findings and evidence to include. Verification runs linked to the investigation are included as factual snapshots.
4. Generate the draft. Sections are populated from recorded facts and clearly marked limitations.
5. Edit the title and section text in the draft.
6. Save the draft or finalize it.
7. Export a finalized report as PDF, HTML or JSON.
8. Start a new revision to edit a finalized report again.

## Finalization and revisions

- A draft can be saved repeatedly.
- Finalizing creates a revision with a canonical content hash and marks the report finalized.
- Finalized revision content is immutable. Editing requires **Start new revision**, which creates a new draft while preserving the previous revision.
- The revision history shows the revision number, status, timestamps, included finding/evidence IDs, content hash and the full snapshot.
- Drafts can be deleted before their first finalization. Reports with revisions are retained for history.

A content hash identifies the revision snapshot. It does not prove who wrote the report or that a third party received it.

## Exports

| Format | Contents                                                                                                        |
| ------ | --------------------------------------------------------------------------------------------------------------- |
| PDF    | Embedded Noto Sans, wrapped text, tables, pagination, Unicode, page numbers and a limitations statement         |
| HTML   | Escaped content, restrictive CSP, inline styles, metadata and revision hash                                     |
| JSON   | Report metadata, revision, template version, sections, findings, evidence and verification run snapshots        |

Each export writes a managed copy under `reports/{workspace}/{id}-r{revision}.{ext}` and then the user-selected destination. If the destination cannot be written, the operation reports an error.

## What reports do not do

- They do not decide whether a finding is verified. Finding status is copied as recorded and reflects explicit user review.
- They do not claim that verification rules prove business correctness, accounting settlement or regulatory compliance.
- They do not include unselected findings or evidence.
- They do not hide evidence integrity problems. Invalid or missing evidence should be verified or excluded before finalization and export.
- They do not provide digital signatures, trusted timestamps or notarization.

## Limits

- Report titles: 200 characters.
- Draft content is stored as JSON in local SQLite.
- The PDF renderer uses a single embedded font family and manual layout. Extremely large reports are bounded by the amount of selected content rather than an explicit page cap.
- Built-in templates are fixed; custom template authoring is not available in v0.6.0.

## Example artifacts

See [`docs/examples/rowbeacon-example-report.pdf`](examples/rowbeacon-example-report.pdf), [`rowbeacon-example-report.html`](examples/rowbeacon-example-report.html) and [`rowbeacon-example-report.json`](examples/rowbeacon-example-report.json). They are generated from synthetic test data and contain no real customer information.
