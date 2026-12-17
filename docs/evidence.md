# Evidence library

The Evidence Library stores captured facts as local managed files with SQLite metadata. Every item has a stable reference (`RB-EV-…`), a content type, provenance, sensitivity, a SHA-256 digest and an integrity status.

## What can be captured

| Type                   | Source                                                             |
| ---------------------- | ------------------------------------------------------------------ |
| `database_records`     | Inspected records or bounded record sets from an investigation     |
| `query_result`         | Bounded query output selected in an investigation                  |
| `verification_result`  | A stored verification run outcome and rule version                 |
| `attachment`           | A local file chosen by the user                                    |
| Investigation context  | Notes, findings, bookmarks, activity and other recorded references |

The current UI exposes record capture, verification-result capture and local attachment import. Other evidence types are represented in the schema for later workflows.

## Capture limits

- Structured content: 4 MiB.
- Records: 500 per capture.
- Columns: 200 per capture.
- Attachment: 16 MiB.
- Workspace evidence quota: 256 MiB.
- Titles: 200 characters. Descriptions: 4,000 characters.

Capture fails closed when limits, paths or metadata validation fail. Content is written atomically, and the metadata transaction is rolled back if the write or commit fails.

## Integrity

Each capture stores:

- the SHA-256 digest of the exact stored bytes,
- the byte length and media type,
- the evidence format version and the RowBeacon application version,
- the capture time and source metadata,
- the initial integrity check.

“Verify integrity” re-reads the managed file, hashes it and compares the result with the recorded digest. Statuses are:

- **Verified** — the stored bytes match the recorded digest.
- **Modified** — the file exists but no longer matches.
- **Missing** — the managed file is absent.
- **Unsupported format** — the stored format version is not supported.
- **Unverified** — no check has succeeded yet.

These checks detect content mismatch. They do **not** prove who created the content, when a trusted third party saw it, or that the storage is tamper-proof. RowBeacon does not claim a formal forensic chain of custody.

## Redaction

Structured evidence can be redacted through a preview-first flow:

1. Remove named columns.
2. Mask named columns with `[REDACTED]`.
3. Exclude zero-based row indexes.
4. Replace text using explicit find/replace pairs.

Redaction creates a **new derived evidence item** with its own reference and SHA-256 digest. The original item and file remain unchanged. The new item records `derivedFrom`, the redaction method and the redaction summary. Attachments are not redacted in place; attach a sanitized copy instead.

Sensitivity suggestions use field-name heuristics for credential-like and personal/financial fields. Suggestions are advisory and may miss sensitive values or produce false positives. Review the content before sharing it.

## Finding links

Evidence can be linked to a finding from either the finding card or the evidence detail view. Linking records a reference with relation `linked`; unlinking removes that reference and records activity. Linking does not change the finding review status, and verification outcomes never mark a finding as verified automatically. A finding becomes verified only through an explicit user action in the investigation workspace.

## Activity and deletion

Each evidence item records activity such as capture, integrity check, redaction-copy creation, link/unlink and deletion. Deleting evidence removes the managed content file and marks the metadata deleted; existing report and bundle references remain visible as missing rather than silently disappearing.

## Security notes

- Managed content is local plaintext by default. Protect the operating-system account and application data directory.
- Captured rows and attachments may contain personal, financial or credential data. Choose the narrowest columns, set sensitivity accurately, and redact before exporting.
- Imported attachments are untrusted data. RowBeacon never executes them.
- The evidence store is not a backup. Use filesystem backups and test restores separately.
