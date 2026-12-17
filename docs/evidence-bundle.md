# Evidence bundles

An evidence bundle is a portable ZIP package containing a manifest, selected investigation material and SHA-256 checksums. Bundles are designed for local hand-off and offline review, not for trusted exchange or legal chain of custody.

## Export

Choose **Bundles → Export bundle**, select an investigation and the findings, evidence and finalized reports to include, then choose a destination. Export:

1. Re-verifies selected evidence integrity and refuses evidence that is missing or modified.
2. Includes the investigation metadata, selected findings, selected evidence content, selected finalized reports and linked verification runs.
3. Writes `manifest.json` with the format, version, bundle ID, application version, creation time and one entry per file.
4. Records each entry's path, kind, SHA-256 digest and byte length.
5. Writes an atomic managed copy under `bundles/{workspace}/{id}.zip` and the selected destination.

The bundle record stores the archive SHA-256 and manifest in SQLite. Deleting the bundle record removes the managed copy; external copies are unaffected.

## Archive layout

```text
manifest.json
investigation.json
findings.json
verification-runs.json
evidence/<evidence-id>.json
reports/<report-reference>-r<revision>.json
```

Attachments are stored as their original bytes with the recorded media type. Structured evidence remains canonical JSON.

## Import and review

**Import bundle** validates the selected ZIP before extracting anything. On success it creates an isolated review under:

```text
reviews/{workspace}/{review-id}/
```

The review stores the manifest, a summary, the source file name, import time and integrity status. Import never merges evidence into the active workspace, never overwrites existing evidence and never executes archive content.

## Validation protections

The importer rejects:

- absolute paths, parent traversal and path components that escape the review directory,
- directory entries, symlinks and special files,
- duplicate paths,
- a reserved or missing `manifest.json`,
- unsupported bundle format or version,
- manifest entries that are missing from the archive or archive files not listed in the manifest,
- entries over 16 MiB, archives over 64 MiB, more than 200 entries, more than 64 MiB total uncompressed size,
- compression ratios above 100:1,
- checksum or size mismatches.

Extraction is bounded and writes only inside the new review directory.

## Review verification

**Verify integrity** recomputes each extracted file's SHA-256 and compares it with the manifest. It reports:

- **Verified** — every listed file matches.
- **Modified** — a file exists but does not match.
- **Missing** — a listed file is absent.
- **Unsupported format** — the stored format version is not supported.

Unexpected files are reported as issues. A review can be deleted with explicit confirmation, which removes its isolated extracted files and metadata.

## Limits and security notes

- Bundles are not encrypted or signed. Treat them as ordinary local archives and protect the destination.
- Checksums detect accidental or deliberate modification relative to the manifest. They do not prove who created the bundle or that its contents are authentic.
- Imported content is untrusted. Review it before relying on it, and never open attachments with privileged applications.
- Bundles can contain personal, financial or credential data. Capture only necessary columns and redact before exporting.
- There is no merge workflow in v0.6.0.

## Example artifact

[`docs/examples/rowbeacon-example-evidence-bundle.zip`](examples/rowbeacon-example-evidence-bundle.zip) is generated from synthetic test data. It contains one investigation, one finding, one evidence item and one finalized report.
