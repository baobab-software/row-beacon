use crate::core::errors::{AppError, AppResult};
use crate::features::evidence::{self, IntegrityStatus, next_reference, sha256_hex};
use crate::features::investigations;
use crate::features::query_library::timestamp;
use crate::features::reports;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const BUNDLE_FORMAT: &str = "rowbeacon-evidence-bundle";
pub const BUNDLE_FORMAT_VERSION: u32 = 1;
pub const MAX_BUNDLE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_TOTAL_UNCOMPRESSED: u64 = 64 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 200;
const MAX_COMPRESSION_RATIO: u64 = 100;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleInvestigation {
    pub id: String,
    pub reference: String,
    pub title: String,
    pub status: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleManifestEntry {
    pub path: String,
    pub kind: String,
    pub sha256: String,
    pub byte_size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence_reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleManifest {
    pub format: String,
    pub format_version: u32,
    pub bundle_id: String,
    pub application_version: String,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub investigation: Option<BundleInvestigation>,
    pub entries: Vec<BundleManifestEntry>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBundleInput {
    pub investigation_id: Option<String>,
    pub finding_ids: Option<Vec<String>>,
    pub evidence_ids: Option<Vec<String>>,
    pub report_ids: Option<Vec<String>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleRecord {
    pub id: String,
    pub reference: String,
    pub investigation_id: Option<String>,
    pub file_name: String,
    pub byte_length: i64,
    pub bundle_hash: String,
    pub manifest: BundleManifest,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedReview {
    pub id: String,
    pub bundle_id: String,
    pub format_version: String,
    pub manifest: BundleManifest,
    pub summary: Value,
    pub integrity_status: IntegrityStatus,
    pub source_file_name: Option<String>,
    pub imported_at: String,
    pub last_checked_at: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewVerification {
    pub review_id: String,
    pub status: IntegrityStatus,
    pub checked_at: String,
    pub files_checked: usize,
    pub issues: Vec<String>,
}

struct ParsedBundle {
    manifest: BundleManifest,
    entries: BTreeMap<String, Vec<u8>>,
}

fn validate_entry_path(path: &str) -> AppResult<()> {
    if path.is_empty()
        || path.len() > 256
        || path.contains('\\')
        || path.contains('\0')
        || path.contains(':')
        || path.starts_with('/')
    {
        return Err(AppError::validation(
            "The bundle contains an unsafe entry path.",
        ));
    }
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        return Err(AppError::validation(
            "The bundle contains an absolute entry path.",
        ));
    }
    for component in candidate.components() {
        match component {
            Component::Normal(part) if !part.is_empty() => {
                let text = part.to_string_lossy();
                if text == "." || text == ".." {
                    return Err(AppError::validation(
                        "The bundle contains a path traversal entry.",
                    ));
                }
            }
            _ => {
                return Err(AppError::validation(
                    "The bundle contains a path traversal entry.",
                ));
            }
        }
    }
    Ok(())
}

fn validate_checksum(value: &str) -> AppResult<()> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(AppError::validation(
            "The bundle manifest contains an invalid SHA-256 checksum.",
        ));
    }
    Ok(())
}

fn read_archive(bytes: &[u8]) -> AppResult<ParsedBundle> {
    if bytes.len() > MAX_BUNDLE_BYTES {
        return Err(AppError::validation(
            "The bundle archive exceeds the 64 MiB import limit.",
        ));
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| AppError::validation("The selected file is not a readable ZIP bundle."))?;
    if archive.len() > MAX_ENTRIES + 1 {
        return Err(AppError::validation(
            "The bundle contains more files than the supported limit.",
        ));
    }
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut total = 0_u64;
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|_| AppError::validation("The bundle archive is corrupted."))?;
        if file.is_dir() {
            return Err(AppError::validation(
                "The bundle contains a directory entry; only regular files are accepted.",
            ));
        }
        let name = file.name().to_owned();
        validate_entry_path(&name)?;
        if files.contains_key(&name) {
            return Err(AppError::validation(
                "The bundle contains duplicate entry names.",
            ));
        }
        if let Some(mode) = file.unix_mode() {
            let kind = mode & 0o170_000;
            if kind == 0o120_000 || (kind != 0 && kind != 0o100_000) {
                return Err(AppError::validation(
                    "The bundle contains a symbolic link or special file entry.",
                ));
            }
        }
        let declared_size = file.size();
        let compressed_size = file.compressed_size();
        if declared_size > MAX_ENTRY_BYTES {
            return Err(AppError::validation(
                "A bundle entry exceeds the per-file size limit.",
            ));
        }
        if declared_size > 0
            && (compressed_size == 0
                || declared_size > compressed_size.saturating_mul(MAX_COMPRESSION_RATIO))
        {
            return Err(AppError::validation(
                "A bundle entry has a suspicious compression ratio.",
            ));
        }
        total = total
            .checked_add(declared_size)
            .filter(|total| *total <= MAX_TOTAL_UNCOMPRESSED)
            .ok_or_else(|| {
                AppError::validation("The bundle expands beyond the supported size limit.")
            })?;
        let mut data = Vec::with_capacity(declared_size.min(1024 * 1024) as usize);
        file.by_ref()
            .take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(|_| {
                AppError::validation("The bundle archive could not be decompressed safely.")
            })?;
        if data.len() as u64 != declared_size {
            return Err(AppError::validation(
                "A bundle entry does not match its declared size.",
            ));
        }
        files.insert(name, data);
    }
    let manifest_bytes = files
        .remove("manifest.json")
        .ok_or_else(|| AppError::validation("The bundle is missing its manifest.json file."))?;
    if manifest_bytes.len() > 1024 * 1024 {
        return Err(AppError::validation("The bundle manifest is too large."));
    }
    let manifest: BundleManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|_| AppError::validation("The bundle manifest is invalid."))?;
    if manifest.format != BUNDLE_FORMAT || manifest.format_version != BUNDLE_FORMAT_VERSION {
        return Err(AppError::validation(
            "The bundle format or format version is not supported.",
        ));
    }
    if manifest.bundle_id.is_empty() || manifest.bundle_id.len() > 128 {
        return Err(AppError::validation(
            "The bundle manifest identifier is invalid.",
        ));
    }
    if manifest.entries.len() > MAX_ENTRIES {
        return Err(AppError::validation(
            "The bundle manifest lists too many entries.",
        ));
    }
    let mut listed = BTreeSet::new();
    for entry in &manifest.entries {
        validate_entry_path(&entry.path)?;
        if entry.path == "manifest.json" || !listed.insert(entry.path.as_str()) {
            return Err(AppError::validation(
                "The bundle manifest contains duplicate or reserved paths.",
            ));
        }
        validate_checksum(&entry.sha256)?;
        let data = files.get(&entry.path).ok_or_else(|| {
            AppError::validation("The bundle is missing a file listed in its manifest.")
        })?;
        if data.len() as u64 != entry.byte_size || sha256_hex(data) != entry.sha256 {
            return Err(AppError::validation(
                "A bundle file does not match its manifest checksum or size.",
            ));
        }
    }
    if listed.len() != files.len() {
        return Err(AppError::validation(
            "The bundle contains files that are not listed in its manifest.",
        ));
    }
    Ok(ParsedBundle {
        manifest,
        entries: files,
    })
}

fn summary_for(manifest: &BundleManifest, entries: &BTreeMap<String, Vec<u8>>) -> Value {
    let evidence_count = manifest
        .entries
        .iter()
        .filter(|entry| entry.kind == "evidence")
        .count();
    let report_count = manifest
        .entries
        .iter()
        .filter(|entry| entry.kind == "report")
        .count();
    let finding_count = entries
        .get("findings.json")
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
        .and_then(|value| value.as_array().map(Vec::len))
        .unwrap_or(0);
    let verification_run_count = entries
        .get("verification_runs.json")
        .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
        .and_then(|value| value.as_array().map(Vec::len))
        .unwrap_or(0);
    let total_bytes: u64 = manifest.entries.iter().map(|entry| entry.byte_size).sum();
    json!({
        "bundleId": manifest.bundle_id,
        "formatVersion": manifest.format_version,
        "applicationVersion": manifest.application_version,
        "createdAt": manifest.created_at,
        "investigationReference": manifest.investigation.as_ref().map(|item| item.reference.clone()),
        "investigationTitle": manifest.investigation.as_ref().map(|item| item.title.clone()),
        "evidenceCount": evidence_count,
        "reportCount": report_count,
        "findingCount": finding_count,
        "verificationRunCount": verification_run_count,
        "entryCount": manifest.entries.len(),
        "totalBytes": total_bytes,
    })
}

fn add_entry(
    entries: &mut BTreeMap<String, Vec<u8>>,
    manifest_entries: &mut Vec<BundleManifestEntry>,
    path: String,
    kind: &str,
    bytes: Vec<u8>,
    configure: impl FnOnce(&mut BundleManifestEntry),
) -> AppResult<()> {
    if entries.contains_key(&path) {
        return Err(AppError::storage());
    }
    let sha256 = sha256_hex(&bytes);
    let byte_size = bytes.len() as u64;
    entries.insert(path.clone(), bytes);
    let mut entry = BundleManifestEntry {
        path,
        kind: kind.to_owned(),
        sha256,
        byte_size,
        evidence_id: None,
        evidence_reference: None,
        media_type: None,
        report_id: None,
        report_reference: None,
        revision: None,
    };
    configure(&mut entry);
    manifest_entries.push(entry);
    Ok(())
}

pub async fn export_bundle(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    input: ExportBundleInput,
    destination: Option<&Path>,
) -> AppResult<BundleRecord> {
    let investigation = match input.investigation_id.as_deref() {
        Some(id) => Some(investigations::get(pool, workspace, id).await?),
        None => None,
    };
    let requested_findings: Option<BTreeSet<String>> =
        input.finding_ids.map(|ids| ids.into_iter().collect());
    let requested_evidence: Option<BTreeSet<String>> =
        input.evidence_ids.map(|ids| ids.into_iter().collect());
    let requested_reports: Option<BTreeSet<String>> =
        input.report_ids.map(|ids| ids.into_iter().collect());

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut manifest_entries: Vec<BundleManifestEntry> = Vec::new();

    if let Some(case) = &investigation {
        let investigation_value = json!({
            "id": case.id,
            "reference": case.reference,
            "title": case.title,
            "description": case.description,
            "objective": case.objective,
            "status": case.status,
            "priority": case.priority,
            "category": case.category,
            "tags": case.tags,
            "createdAt": case.created_at,
            "updatedAt": case.updated_at,
            "resolvedAt": case.resolved_at,
            "archivedAt": case.archived_at,
        });
        add_entry(
            &mut files,
            &mut manifest_entries,
            "investigation.json".to_owned(),
            "investigation",
            evidence::canonical_bytes(&investigation_value)?,
            |_| {},
        )?;

        let rows = sqlx::query("SELECT id,body,created_at,updated_at FROM investigation_entries WHERE investigation_id=? AND kind='finding' ORDER BY created_at DESC,id DESC LIMIT 1000")
            .bind(&case.id)
            .fetch_all(pool)
            .await
            .map_err(|_| AppError::storage())?;
        let mut findings = Vec::new();
        let mut selected_findings = 0;
        for row in rows {
            let id: String = row.get("id");
            let body: String = row.get("body");
            if requested_findings
                .as_ref()
                .is_some_and(|selected| !selected.contains(&id))
            {
                continue;
            }
            selected_findings += 1;
            let parsed: Value = serde_json::from_str(&body).map_err(|_| AppError::storage())?;
            findings.push(json!({
                "id": id,
                "createdAt": row.get::<String, _>("created_at"),
                "updatedAt": row.get::<String, _>("updated_at"),
                "body": parsed,
            }));
        }
        if let Some(requested) = &requested_findings
            && selected_findings != requested.len()
        {
            return Err(AppError::validation(
                "A selected finding is unavailable in this investigation.",
            ));
        }
        add_entry(
            &mut files,
            &mut manifest_entries,
            "findings.json".to_owned(),
            "findings",
            evidence::canonical_bytes(&Value::Array(findings))?,
            |_| {},
        )?;

        let runs =
            crate::features::verification::runs(pool, workspace, Some(&case.id), None, || {
                Ok(vec![])
            })
            .await?;
        let run_values = runs
            .into_iter()
            .map(|run| serde_json::to_value(&run).map_err(|_| AppError::storage()))
            .collect::<AppResult<Vec<_>>>()?;
        add_entry(
            &mut files,
            &mut manifest_entries,
            "verification_runs.json".to_owned(),
            "verification_runs",
            evidence::canonical_bytes(&Value::Array(run_values))?,
            |_| {},
        )?;
    } else if requested_findings
        .as_ref()
        .is_some_and(|ids| !ids.is_empty())
    {
        return Err(AppError::validation(
            "Choose an investigation before selecting findings.",
        ));
    }

    let mut candidate_ids = Vec::new();
    if let Some(case) = &investigation {
        let rows = sqlx::query("SELECT DISTINCT i.id FROM evidence_items i LEFT JOIN evidence_references r ON r.evidence_id=i.id AND r.investigation_id=? WHERE i.workspace_id=? AND i.deleted_at IS NULL AND (i.investigation_id=? OR r.id IS NOT NULL) ORDER BY i.captured_at DESC,i.id DESC LIMIT 2000")
            .bind(&case.id)
            .bind(workspace)
            .bind(&case.id)
            .fetch_all(pool)
            .await
            .map_err(|_| AppError::storage())?;
        candidate_ids = rows
            .into_iter()
            .map(|row| row.get::<String, _>("id"))
            .collect();
    } else if let Some(requested) = &requested_evidence {
        candidate_ids = requested.iter().cloned().collect();
    }
    let mut selected_evidence = 0;
    for id in &candidate_ids {
        if requested_evidence
            .as_ref()
            .is_some_and(|selected| !selected.contains(id))
        {
            continue;
        }
        let item = evidence::get_item(pool, workspace, id).await?;
        if item.deleted_at.is_some() {
            continue;
        }
        let integrity = evidence::check_integrity(pool, data_dir, workspace, id, false).await?;
        if integrity.status != IntegrityStatus::Verified {
            return Err(AppError::validation(format!(
                "Evidence {} failed integrity verification and cannot be bundled.",
                item.reference
            )));
        }
        let relative: String = sqlx::query_scalar(
            "SELECT relative_path FROM evidence_contents WHERE evidence_id=? AND workspace_id=?",
        )
        .bind(id)
        .bind(workspace)
        .fetch_optional(pool)
        .await
        .map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("Evidence content is unavailable."))?;
        let path = evidence::resolve_managed(data_dir, &relative)?;
        let bytes = std::fs::read(&path).map_err(|_| AppError::storage())?;
        let extension = if item.content_media_type == "application/json" {
            "json"
        } else {
            "bin"
        };
        let entry_path = format!("evidence/{id}.{extension}");
        let reference = item.reference.clone();
        let media_type = item.content_media_type.clone();
        add_entry(
            &mut files,
            &mut manifest_entries,
            entry_path,
            "evidence",
            bytes,
            |entry| {
                entry.evidence_id = Some(id.clone());
                entry.evidence_reference = Some(reference);
                entry.media_type = Some(media_type);
            },
        )?;
        selected_evidence += 1;
    }
    if let Some(requested) = &requested_evidence
        && selected_evidence != requested.len()
    {
        return Err(AppError::validation(
            "A selected evidence item is unavailable in this workspace.",
        ));
    }

    let mut report_ids = Vec::new();
    if let Some(requested) = &requested_reports {
        report_ids = requested.iter().cloned().collect();
    } else if let Some(case) = &investigation {
        let rows = sqlx::query("SELECT id FROM reports WHERE workspace_id=? AND investigation_id=? AND current_revision>=1 ORDER BY updated_at DESC,id DESC LIMIT 100")
            .bind(workspace)
            .bind(&case.id)
            .fetch_all(pool)
            .await
            .map_err(|_| AppError::storage())?;
        report_ids = rows
            .into_iter()
            .map(|row| row.get::<String, _>("id"))
            .collect();
    }
    let mut selected_reports = 0;
    for report_id in &report_ids {
        let report = reports::get(pool, workspace, report_id).await?;
        if report.current_revision < 1 {
            return Err(AppError::validation(
                "Finalize a selected report before exporting a bundle.",
            ));
        }
        let bytes = reports::render_json(pool, workspace, report_id).await?;
        let path = format!(
            "reports/{}-r{}.json",
            report.reference, report.current_revision
        );
        let reference = report.reference.clone();
        let revision = report.current_revision;
        add_entry(
            &mut files,
            &mut manifest_entries,
            path,
            "report",
            bytes,
            |entry| {
                entry.report_id = Some(report_id.clone());
                entry.report_reference = Some(reference);
                entry.revision = Some(revision);
            },
        )?;
        selected_reports += 1;
    }
    if let Some(requested) = &requested_reports
        && selected_reports != requested.len()
    {
        return Err(AppError::validation(
            "A selected report is unavailable in this workspace.",
        ));
    }

    let id = uuid::Uuid::new_v4().to_string();
    let created_at = timestamp();
    let manifest = BundleManifest {
        format: BUNDLE_FORMAT.to_owned(),
        format_version: BUNDLE_FORMAT_VERSION,
        bundle_id: id.clone(),
        application_version: APP_VERSION.to_owned(),
        created_at: created_at.clone(),
        investigation: investigation.as_ref().map(|case| BundleInvestigation {
            id: case.id.clone(),
            reference: case.reference.clone(),
            title: case.title.clone(),
            status: case.status.clone(),
        }),
        entries: manifest_entries,
    };
    let manifest_bytes = evidence::canonical_bytes(
        &serde_json::to_value(&manifest).map_err(|_| AppError::storage())?,
    )?;
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file("manifest.json", options)
        .map_err(|_| AppError::storage())?;
    writer
        .write_all(&manifest_bytes)
        .map_err(|_| AppError::storage())?;
    for entry in &manifest.entries {
        let data = files.get(&entry.path).ok_or_else(AppError::storage)?;
        writer
            .start_file(entry.path.as_str(), options)
            .map_err(|_| AppError::storage())?;
        writer.write_all(data).map_err(|_| AppError::storage())?;
    }
    let archive_bytes = writer
        .finish()
        .map_err(|_| AppError::storage())?
        .into_inner();
    if archive_bytes.len() > MAX_BUNDLE_BYTES {
        return Err(AppError::validation(
            "The evidence bundle exceeds the 64 MiB size limit.",
        ));
    }
    let parsed = read_archive(&archive_bytes)?;
    if parsed.manifest.bundle_id != manifest.bundle_id {
        return Err(AppError::storage());
    }
    let bundle_hash = sha256_hex(&archive_bytes);
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let reference = next_reference(&mut tx, workspace, "bundle", "RB-BND").await?;
    let file_name = format!("rowbeacon-{}.zip", reference.to_lowercase());
    let relative_path = format!("bundles/{workspace}/{id}.zip");
    let managed_path = evidence::resolve_managed(data_dir, &relative_path)?;
    evidence::write_atomic(&managed_path, &archive_bytes)?;
    if let Some(destination) = destination
        && let Err(error) = evidence::write_atomic(destination, &archive_bytes)
    {
        let _ = std::fs::remove_file(&managed_path);
        return Err(error);
    }
    let manifest_json = serde_json::to_string(&manifest).map_err(|_| AppError::storage())?;
    let insert = sqlx::query("INSERT INTO evidence_bundles(id,reference,workspace_id,investigation_id,file_name,relative_path,byte_length,bundle_hash,manifest,created_at) VALUES(?,?,?,?,?,?,?,?,?,?)")
        .bind(&id)
        .bind(&reference)
        .bind(workspace)
        .bind(manifest.investigation.as_ref().map(|case| case.id.clone()))
        .bind(&file_name)
        .bind(&relative_path)
        .bind(archive_bytes.len() as i64)
        .bind(&bundle_hash)
        .bind(&manifest_json)
        .bind(&created_at)
        .execute(&mut *tx)
        .await;
    if insert.is_err() {
        let _ = std::fs::remove_file(&managed_path);
        if let Some(destination) = destination {
            let _ = std::fs::remove_file(destination);
        }
        return Err(AppError::storage());
    }
    if tx.commit().await.is_err() {
        let _ = std::fs::remove_file(&managed_path);
        if let Some(destination) = destination {
            let _ = std::fs::remove_file(destination);
        }
        return Err(AppError::storage());
    }
    Ok(BundleRecord {
        id,
        reference,
        investigation_id: manifest.investigation.as_ref().map(|case| case.id.clone()),
        file_name,
        byte_length: archive_bytes.len() as i64,
        bundle_hash,
        manifest,
        created_at,
    })
}

fn bundle_row(row: sqlx::sqlite::SqliteRow) -> AppResult<BundleRecord> {
    let manifest: String = row.get("manifest");
    Ok(BundleRecord {
        id: row.get("id"),
        reference: row.get("reference"),
        investigation_id: row.get("investigation_id"),
        file_name: row.get("file_name"),
        byte_length: row.get("byte_length"),
        bundle_hash: row.get("bundle_hash"),
        manifest: serde_json::from_str(&manifest).map_err(|_| AppError::storage())?,
        created_at: row.get("created_at"),
    })
}

pub async fn list_bundles(
    pool: &SqlitePool,
    workspace: &str,
    offset: u32,
) -> AppResult<Vec<BundleRecord>> {
    let rows = sqlx::query("SELECT * FROM evidence_bundles WHERE workspace_id=? ORDER BY created_at DESC,id DESC LIMIT 100 OFFSET ?")
        .bind(workspace)
        .bind(offset)
        .fetch_all(pool)
        .await
        .map_err(|_| AppError::storage())?;
    rows.into_iter().map(bundle_row).collect()
}

pub async fn delete_bundle(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    id: &str,
) -> AppResult<()> {
    let row =
        sqlx::query("SELECT relative_path FROM evidence_bundles WHERE workspace_id=? AND id=?")
            .bind(workspace)
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|_| AppError::storage())?
            .ok_or_else(|| AppError::validation("Bundle is unavailable in this workspace."))?;
    let relative: String = row.get("relative_path");
    sqlx::query("DELETE FROM evidence_bundles WHERE workspace_id=? AND id=?")
        .bind(workspace)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    let path = evidence::resolve_managed(data_dir, &relative)?;
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(AppError::storage()),
    }
    Ok(())
}

fn review_row(row: sqlx::sqlite::SqliteRow) -> AppResult<ImportedReview> {
    let manifest: String = row.get("manifest");
    let summary: String = row.get("summary");
    Ok(ImportedReview {
        id: row.get("id"),
        bundle_id: row.get("bundle_id"),
        format_version: row.get("format_version"),
        manifest: serde_json::from_str(&manifest).map_err(|_| AppError::storage())?,
        summary: serde_json::from_str(&summary).map_err(|_| AppError::storage())?,
        integrity_status: serde_json::from_value(Value::String(row.get("integrity_status")))
            .map_err(|_| AppError::storage())?,
        source_file_name: row.get("source_file_name"),
        imported_at: row.get("imported_at"),
        last_checked_at: row.get("last_checked_at"),
    })
}

pub async fn get_review(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<ImportedReview> {
    let row = sqlx::query("SELECT * FROM imported_bundle_reviews WHERE workspace_id=? AND id=?")
        .bind(workspace)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("Imported bundle review is unavailable."))?;
    review_row(row)
}

pub async fn list_reviews(
    pool: &SqlitePool,
    workspace: &str,
    offset: u32,
) -> AppResult<Vec<ImportedReview>> {
    let rows = sqlx::query("SELECT * FROM imported_bundle_reviews WHERE workspace_id=? ORDER BY imported_at DESC,id DESC LIMIT 100 OFFSET ?")
        .bind(workspace)
        .bind(offset)
        .fetch_all(pool)
        .await
        .map_err(|_| AppError::storage())?;
    rows.into_iter().map(review_row).collect()
}

fn valid_workspace_segment(workspace: &str) -> AppResult<()> {
    if workspace.is_empty()
        || workspace.len() > 128
        || workspace.contains('/')
        || workspace.contains('\\')
        || workspace.contains("..")
        || workspace.contains(':')
    {
        return Err(AppError::validation("Workspace identifier is invalid."));
    }
    Ok(())
}

fn sanitize_source_name(name: Option<String>) -> Option<String> {
    let name = name?;
    let name = name.trim();
    if name.is_empty()
        || name.len() > 255
        || name.contains('\0')
        || name.contains('/')
        || name.contains('\\')
    {
        return None;
    }
    Some(name.to_owned())
}

pub async fn import_bundle(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    source: &Path,
    source_file_name: Option<String>,
) -> AppResult<ImportedReview> {
    valid_workspace_segment(workspace)?;
    let metadata = std::fs::symlink_metadata(source)
        .map_err(|_| AppError::validation("Choose a readable bundle file."))?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::validation(
            "Import a regular ZIP bundle file, not a directory or symbolic link.",
        ));
    }
    if metadata.len() > MAX_BUNDLE_BYTES as u64 {
        return Err(AppError::validation(
            "The bundle archive exceeds the 64 MiB import limit.",
        ));
    }
    let bytes = std::fs::read(source)
        .map_err(|_| AppError::validation("Choose a readable bundle file."))?;
    let parsed = read_archive(&bytes)?;
    let review_id = uuid::Uuid::new_v4().to_string();
    let relative_dir = format!("reviews/{workspace}/{review_id}");
    let imported_at = timestamp();
    let summary = summary_for(&parsed.manifest, &parsed.entries);
    let manifest_json = serde_json::to_string(&parsed.manifest).map_err(|_| AppError::storage())?;
    let summary_json = serde_json::to_string(&summary).map_err(|_| AppError::storage())?;
    let cleanup = |relative_dir: &str| {
        if let Ok(path) = evidence::resolve_managed(data_dir, relative_dir) {
            let _ = std::fs::remove_dir_all(path);
        }
    };
    for (relative, data) in &parsed.entries {
        let target = format!("{relative_dir}/{relative}");
        let path = match evidence::resolve_managed(data_dir, &target) {
            Ok(path) => path,
            Err(error) => {
                cleanup(&relative_dir);
                return Err(error);
            }
        };
        if let Err(error) = evidence::write_atomic(&path, data) {
            cleanup(&relative_dir);
            return Err(error);
        }
    }
    let source_file_name = sanitize_source_name(source_file_name).or_else(|| {
        source
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| sanitize_source_name(Some(name.to_owned())))
    });
    let insert = sqlx::query("INSERT INTO imported_bundle_reviews(id,workspace_id,bundle_id,format_version,manifest,summary,relative_path,integrity_status,source_file_name,imported_at,last_checked_at) VALUES(?,?,?,?,?,?,?,'verified',?,?,?)")
        .bind(&review_id)
        .bind(workspace)
        .bind(&parsed.manifest.bundle_id)
        .bind(parsed.manifest.format_version.to_string())
        .bind(&manifest_json)
        .bind(&summary_json)
        .bind(&relative_dir)
        .bind(&source_file_name)
        .bind(&imported_at)
        .bind(&imported_at)
        .execute(pool)
        .await;
    if insert.is_err() {
        cleanup(&relative_dir);
        return Err(AppError::storage());
    }
    get_review(pool, workspace, &review_id).await
}

fn collect_review_files(current: &Path, prefix: &str, output: &mut BTreeSet<String>) -> bool {
    let Ok(entries) = std::fs::read_dir(current) else {
        return false;
    };
    for entry in entries.flatten() {
        if output.len() > 1000 {
            return false;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return false;
        };
        let Ok(kind) = entry.file_type() else {
            return false;
        };
        let relative = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        if kind.is_symlink() {
            return false;
        } else if kind.is_dir() {
            if !collect_review_files(&entry.path(), &relative, output) {
                return false;
            }
        } else if kind.is_file() {
            output.insert(relative);
        } else {
            return false;
        }
    }
    true
}

pub async fn verify_review(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    review_id: &str,
) -> AppResult<ReviewVerification> {
    let row = sqlx::query("SELECT * FROM imported_bundle_reviews WHERE workspace_id=? AND id=?")
        .bind(workspace)
        .bind(review_id)
        .fetch_optional(pool)
        .await
        .map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("Imported bundle review is unavailable."))?;
    let relative_dir: String = row.get("relative_path");
    let manifest_json: String = row.get("manifest");
    let manifest: BundleManifest =
        serde_json::from_str(&manifest_json).map_err(|_| AppError::storage())?;
    let checked_at = timestamp();
    let mut issues = Vec::new();
    let mut missing = false;
    let mut modified = false;
    let mut unsupported = false;
    let mut files_checked = 0;
    let base = evidence::resolve_managed(data_dir, &relative_dir)?;
    if manifest.format != BUNDLE_FORMAT || manifest.format_version != BUNDLE_FORMAT_VERSION {
        unsupported = true;
        issues.push("The bundle manifest uses an unsupported format version.".to_owned());
    }
    let mut expected = BTreeSet::new();
    for entry in &manifest.entries {
        expected.insert(entry.path.clone());
        let target = format!("{relative_dir}/{}", entry.path);
        let Ok(path) = evidence::resolve_managed(data_dir, &target) else {
            modified = true;
            issues.push(format!("Entry {} has an unsafe stored path.", entry.path));
            continue;
        };
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            missing = true;
            issues.push(format!("Entry {} is missing.", entry.path));
            continue;
        };
        if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
            modified = true;
            issues.push(format!("Entry {} is no longer a regular file.", entry.path));
            continue;
        }
        match evidence::hash_file(&path) {
            Ok((hash, size)) => {
                files_checked += 1;
                if size != entry.byte_size || hash != entry.sha256 {
                    modified = true;
                    issues.push(format!("Entry {} was modified after import.", entry.path));
                }
            }
            Err(_) => {
                modified = true;
                issues.push(format!("Entry {} could not be read.", entry.path));
            }
        }
    }
    let mut actual = BTreeSet::new();
    if !collect_review_files(&base, "", &mut actual) {
        modified = true;
        issues
            .push("The review directory contains symbolic links or unsupported files.".to_owned());
    }
    for extra in actual.difference(&expected) {
        modified = true;
        issues.push(format!(
            "Unexpected file {extra} was found in the review directory."
        ));
    }
    let status = if unsupported {
        IntegrityStatus::UnsupportedFormat
    } else if missing {
        IntegrityStatus::Missing
    } else if modified {
        IntegrityStatus::Modified
    } else {
        IntegrityStatus::Verified
    };
    sqlx::query("UPDATE imported_bundle_reviews SET integrity_status=?,last_checked_at=? WHERE workspace_id=? AND id=?")
        .bind(status.as_str())
        .bind(&checked_at)
        .bind(workspace)
        .bind(review_id)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(ReviewVerification {
        review_id: review_id.to_owned(),
        status,
        checked_at,
        files_checked,
        issues,
    })
}

pub async fn delete_review(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    review_id: &str,
) -> AppResult<()> {
    let row = sqlx::query(
        "SELECT relative_path FROM imported_bundle_reviews WHERE workspace_id=? AND id=?",
    )
    .bind(workspace)
    .bind(review_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AppError::storage())?
    .ok_or_else(|| AppError::validation("Imported bundle review is unavailable."))?;
    let relative: String = row.get("relative_path");
    sqlx::query("DELETE FROM imported_bundle_reviews WHERE workspace_id=? AND id=?")
        .bind(workspace)
        .bind(review_id)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    let path = evidence::resolve_managed(data_dir, &relative)?;
    match std::fs::remove_dir_all(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(AppError::storage()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::values::{ColumnMeta, DbValue};
    use crate::features::evidence::{
        self, CaptureQueryInput, EvidenceItem, Sensitivity, capture_query_result,
    };
    use crate::features::investigations::{
        self, EntryBody, Investigation, InvestigationInput, Priority, Status,
    };
    use crate::features::reports::{self, GenerateInput};
    use crate::storage::Storage;

    async fn fixture() -> (
        tempfile::TempDir,
        Storage,
        String,
        Investigation,
        String,
        EvidenceItem,
        EvidenceItem,
        String,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(&dir.path().join("rowbeacon.db"))
            .await
            .unwrap();
        let workspace = "00000000-0000-0000-0000-000000000001".to_owned();
        sqlx::query(
            "INSERT INTO connections (id, workspace_id, name, engine, read_only, created_at, updated_at)
             VALUES ('conn-1', ?, 'Synthetic read-only', 'postgresql', 1, '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .bind(&workspace)
        .execute(storage.pool())
        .await
        .unwrap();
        let investigation = investigations::save(
            storage.pool(),
            &workspace,
            InvestigationInput {
                id: None,
                connection_id: Some("conn-1".to_owned()),
                title: "Bundle investigation".to_owned(),
                description: "Synthetic scope".to_owned(),
                objective: "Verify bundle round trip".to_owned(),
                status: Status::Open,
                priority: Priority::High,
                category: "Other".to_owned(),
                tags: vec![],
            },
        )
        .await
        .unwrap();
        let finding = investigations::save_entry(
            storage.pool(),
            &workspace,
            &investigation.id,
            None,
            EntryBody::Finding {
                title: "Selected finding".to_owned(),
                description: "Recorded observation".to_owned(),
                severity: "high".to_owned(),
                status: "observation".to_owned(),
                references: vec![],
            },
            false,
        )
        .await
        .unwrap();
        let capture = |title: String| {
            let pool = storage.pool().clone();
            let workspace = workspace.clone();
            let investigation = investigation.id.clone();
            let dir_path = dir.path().to_path_buf();
            async move {
                capture_query_result(
                    &pool,
                    &dir_path,
                    &workspace,
                    CaptureQueryInput {
                        investigation_id: investigation,
                        connection_id: "conn-1".to_owned(),
                        database: Some("synthetic".to_owned()),
                        schema: Some("public".to_owned()),
                        query_execution_id: Some("exec-1".to_owned()),
                        title,
                        description: "Selected rows".to_owned(),
                        sensitivity: Sensitivity::Confidential,
                        columns: vec![ColumnMeta {
                            name: "id".to_owned(),
                            type_name: "int8".to_owned(),
                        }],
                        rows: vec![vec![DbValue::integer("42")]],
                        truncated: false,
                    },
                )
                .await
                .unwrap()
            }
        };
        let selected = capture("Selected evidence".to_owned()).await;
        let excluded = capture("Excluded evidence".to_owned()).await;
        let report = reports::generate(
            storage.pool(),
            &workspace,
            GenerateInput {
                investigation_id: Some(investigation.id.clone()),
                template_id: "incident_investigation".to_owned(),
                title: Some("Bundle report".to_owned()),
                finding_ids: Some(vec![finding.clone()]),
                evidence_ids: Some(vec![selected.id.clone()]),
            },
        )
        .await
        .unwrap();
        let report = reports::finalize(storage.pool(), &workspace, &report.id)
            .await
            .unwrap();
        (
            dir,
            storage,
            workspace,
            investigation,
            finding,
            selected,
            excluded,
            report.id,
        )
    }

    #[tokio::test]
    async fn export_respects_selection_and_import_review_detects_tamper() {
        let (dir, storage, workspace, investigation, finding, selected, excluded, report_id) =
            fixture().await;
        let destination = dir.path().join("example-bundle.zip");
        let bundle = export_bundle(
            storage.pool(),
            dir.path(),
            &workspace,
            ExportBundleInput {
                investigation_id: Some(investigation.id.clone()),
                finding_ids: Some(vec![finding]),
                evidence_ids: Some(vec![selected.id.clone()]),
                report_ids: Some(vec![report_id]),
            },
            Some(&destination),
        )
        .await
        .unwrap();
        assert_eq!(bundle.reference, "RB-BND-00001");
        assert!(destination.is_file());
        let archive_bytes = std::fs::read(&destination).unwrap();
        assert_eq!(evidence::sha256_hex(&archive_bytes), bundle.bundle_hash);
        let parsed = read_archive(&archive_bytes).unwrap();
        assert!(
            parsed
                .entries
                .contains_key(&format!("evidence/{}.json", selected.id))
        );
        assert!(
            !parsed
                .entries
                .contains_key(&format!("evidence/{}.json", excluded.id))
        );
        assert!(parsed.entries.contains_key("reports/RB-RPT-00001-r1.json"));
        let imported = import_bundle(
            storage.pool(),
            dir.path(),
            &workspace,
            &destination,
            Some("example-bundle.zip".to_owned()),
        )
        .await
        .unwrap();
        assert_eq!(imported.bundle_id, bundle.id);
        assert_eq!(imported.summary["evidenceCount"], 1);
        assert_eq!(imported.summary["reportCount"], 1);
        let verified = verify_review(storage.pool(), dir.path(), &workspace, &imported.id)
            .await
            .unwrap();
        assert_eq!(verified.status, IntegrityStatus::Verified);
        let extracted = dir
            .path()
            .join("reviews")
            .join(&workspace)
            .join(&imported.id)
            .join("evidence")
            .join(format!("{}.json", selected.id));
        let mut data = std::fs::read(&extracted).unwrap();
        data.extend_from_slice(b" ");
        std::fs::write(&extracted, data).unwrap();
        let tampered = verify_review(storage.pool(), dir.path(), &workspace, &imported.id)
            .await
            .unwrap();
        assert_eq!(tampered.status, IntegrityStatus::Modified);
        assert!(!tampered.issues.is_empty());
        std::fs::remove_file(&extracted).unwrap();
        let missing = verify_review(storage.pool(), dir.path(), &workspace, &imported.id)
            .await
            .unwrap();
        assert_eq!(missing.status, IntegrityStatus::Missing);
        delete_review(storage.pool(), dir.path(), &workspace, &imported.id)
            .await
            .unwrap();
        assert!(
            list_reviews(storage.pool(), &workspace, 0)
                .await
                .unwrap()
                .is_empty()
        );
        delete_bundle(storage.pool(), dir.path(), &workspace, &bundle.id)
            .await
            .unwrap();
        assert!(
            list_bundles(storage.pool(), &workspace, 0)
                .await
                .unwrap()
                .is_empty()
        );
    }

    fn zip_bytes(entries: &[(&str, Vec<u8>, Option<u32>)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data, permissions) in entries {
            let options = if let Some(mode) = permissions {
                options.unix_permissions(*mode)
            } else {
                options
            };
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn valid_manifest(entries: Vec<BundleManifestEntry>) -> Vec<u8> {
        serde_json::to_vec(&BundleManifest {
            format: BUNDLE_FORMAT.to_owned(),
            format_version: BUNDLE_FORMAT_VERSION,
            bundle_id: "bundle-test".to_owned(),
            application_version: "0.6.0".to_owned(),
            created_at: "2026-01-01T00:00:00.000Z".to_owned(),
            investigation: None,
            entries,
        })
        .unwrap()
    }

    fn manifest_entry(path: &str, sha256: String, byte_size: u64) -> BundleManifestEntry {
        BundleManifestEntry {
            path: path.to_owned(),
            kind: "evidence".to_owned(),
            sha256,
            byte_size,
            evidence_id: None,
            evidence_reference: None,
            media_type: None,
            report_id: None,
            report_reference: None,
            revision: None,
        }
    }

    #[test]
    fn rejects_traversal_symlink_ratio_checksum_and_duplicate_paths() {
        let archive = zip_bytes(&[("../escape.txt", b"escape".to_vec(), None)]);
        assert!(read_archive(&archive).is_err());

        let archive = zip_bytes(&[("/absolute.txt", b"escape".to_vec(), None)]);
        assert!(read_archive(&archive).is_err());

        let archive = zip_bytes(&[("link", b"target".to_vec(), Some(0o120_777))]);
        assert!(read_archive(&archive).is_err());

        // A 1.5 MB run of zeroes deflates far beyond a 100:1 compression ratio.
        let zeros = vec![0_u8; 1_500_000];
        let manifest = valid_manifest(vec![manifest_entry(
            "data.bin",
            sha256_hex(&zeros),
            zeros.len() as u64,
        )]);
        let archive = zip_bytes(&[("manifest.json", manifest, None), ("data.bin", zeros, None)]);
        assert!(read_archive(&archive).is_err());

        let manifest = valid_manifest(vec![manifest_entry("data.txt", "0".repeat(64), 5)]);
        let archive = zip_bytes(&[
            ("manifest.json", manifest, None),
            ("data.txt", b"hello".to_vec(), None),
        ]);
        assert!(read_archive(&archive).is_err());

        let duplicate = manifest_entry("same.txt", sha256_hex(b"hello"), 5);
        let manifest = valid_manifest(vec![duplicate.clone(), duplicate]);
        let archive = zip_bytes(&[
            ("manifest.json", manifest, None),
            ("same.txt", b"hello".to_vec(), None),
        ]);
        assert!(read_archive(&archive).is_err());

        assert!(validate_entry_path("evidence/../../escape").is_err());
        assert!(validate_entry_path("evidence/valid.json").is_ok());
    }
}
