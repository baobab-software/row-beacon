use crate::core::errors::{AppError, AppResult};
use crate::database::values::{ColumnMeta, DbValue};
use crate::features::query_library::timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Row, Sqlite, SqlitePool, Transaction};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

pub const FORMAT_VERSION: u32 = 1;
pub const APPLICATION_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_CAPTURE_RECORDS: usize = 500;
pub const MAX_CONTENT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_ATTACHMENT_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_STORAGE_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_COLUMNS: usize = 200;
pub const MAX_LIST_LIMIT: u32 = 100;
pub const LOCAL_ACTOR: &str = "local-user";
const PREVIEW_TEXT_LIMIT: usize = 256 * 1024;
const HASH_BUFFER: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceType {
    DatabaseRecords,
    QueryResult,
    TableStructure,
    RelationshipMetadata,
    TimelineEvents,
    DatasetSnapshot,
    ComparisonResult,
    VerificationResult,
    VerificationViolation,
    VerificationSuite,
    BeforeAfterVerification,
    AnomalyObservation,
    InvestigationNote,
    Finding,
    Bookmark,
    ActivityHistory,
    UserExplanation,
    Attachment,
}

impl EvidenceType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DatabaseRecords => "database_records",
            Self::QueryResult => "query_result",
            Self::TableStructure => "table_structure",
            Self::RelationshipMetadata => "relationship_metadata",
            Self::TimelineEvents => "timeline_events",
            Self::DatasetSnapshot => "dataset_snapshot",
            Self::ComparisonResult => "comparison_result",
            Self::VerificationResult => "verification_result",
            Self::VerificationViolation => "verification_violation",
            Self::VerificationSuite => "verification_suite",
            Self::BeforeAfterVerification => "before_after_verification",
            Self::AnomalyObservation => "anomaly_observation",
            Self::InvestigationNote => "investigation_note",
            Self::Finding => "finding",
            Self::Bookmark => "bookmark",
            Self::ActivityHistory => "activity_history",
            Self::UserExplanation => "user_explanation",
            Self::Attachment => "attachment",
        }
    }

    fn parse(value: &str) -> AppResult<Self> {
        serde_json::from_value(Value::String(value.to_owned())).map_err(|_| AppError::storage())
    }

    fn is_structured(self) -> bool {
        self != Self::Attachment
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProvenanceKind {
    ObservedDatabase,
    CapturedByRowbeacon,
    UserProvided,
    InferredRule,
}

impl ProvenanceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ObservedDatabase => "observed_database",
            Self::CapturedByRowbeacon => "captured_by_rowbeacon",
            Self::UserProvided => "user_provided",
            Self::InferredRule => "inferred_rule",
        }
    }

    fn parse(value: &str) -> AppResult<Self> {
        serde_json::from_value(Value::String(value.to_owned())).map_err(|_| AppError::storage())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Sensitivity {
    Unclassified,
    Internal,
    Confidential,
    Restricted,
}

impl Sensitivity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unclassified => "unclassified",
            Self::Internal => "internal",
            Self::Confidential => "confidential",
            Self::Restricted => "restricted",
        }
    }

    fn parse(value: &str) -> AppResult<Self> {
        serde_json::from_value(Value::String(value.to_owned())).map_err(|_| AppError::storage())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RedactionStatus {
    None,
    Redacted,
    NotApplicable,
}

impl RedactionStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Redacted => "redacted",
            Self::NotApplicable => "not_applicable",
        }
    }

    fn parse(value: &str) -> AppResult<Self> {
        serde_json::from_value(Value::String(value.to_owned())).map_err(|_| AppError::storage())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TruncationStatus {
    Complete,
    Truncated,
    Partial,
}

impl TruncationStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Truncated => "truncated",
            Self::Partial => "partial",
        }
    }

    fn parse(value: &str) -> AppResult<Self> {
        serde_json::from_value(Value::String(value.to_owned())).map_err(|_| AppError::storage())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IntegrityStatus {
    Verified,
    Modified,
    Missing,
    Unverified,
    UnsupportedFormat,
}

impl IntegrityStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Modified => "modified",
            Self::Missing => "missing",
            Self::Unverified => "unverified",
            Self::UnsupportedFormat => "unsupported_format",
        }
    }

    fn parse(value: &str) -> AppResult<Self> {
        serde_json::from_value(Value::String(value.to_owned())).map_err(|_| AppError::storage())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Supporting,
    Linked,
    Derived,
}

impl Relation {
    fn parse(value: &str) -> AppResult<Self> {
        serde_json::from_value(Value::String(value.to_owned())).map_err(|_| AppError::storage())
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceItem {
    pub id: String,
    pub reference: String,
    pub investigation_id: Option<String>,
    pub evidence_type: EvidenceType,
    pub title: String,
    pub description: String,
    pub provenance_kind: ProvenanceKind,
    pub connection_id: Option<String>,
    pub source_database: Option<String>,
    pub source_schema: Option<String>,
    pub source_object: Option<String>,
    pub source_records: Option<String>,
    pub query_execution_id: Option<String>,
    pub verification_execution_id: Option<String>,
    pub rule_version: Option<i64>,
    pub capture_method: String,
    pub captured_at: String,
    pub source_event_at: Option<String>,
    pub record_count: i64,
    pub content_size: i64,
    pub content_hash: String,
    pub hash_algorithm: String,
    pub format_version: i64,
    pub application_version: String,
    pub sensitivity: Sensitivity,
    pub redaction_status: RedactionStatus,
    pub redaction_method: Option<String>,
    pub truncation_status: TruncationStatus,
    pub derived_from: Option<String>,
    pub content_media_type: String,
    pub last_integrity_status: IntegrityStatus,
    pub last_checked_at: Option<String>,
    pub deleted_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

const ITEM_SELECT: &str = "SELECT i.* FROM evidence_items i";

fn item_row(row: sqlx::sqlite::SqliteRow) -> AppResult<EvidenceItem> {
    Ok(EvidenceItem {
        id: row.get("id"),
        reference: row.get("reference"),
        investigation_id: row.get("investigation_id"),
        evidence_type: EvidenceType::parse(row.get("evidence_type"))?,
        title: row.get("title"),
        description: row.get("description"),
        provenance_kind: ProvenanceKind::parse(row.get("provenance_kind"))?,
        connection_id: row.get("connection_id"),
        source_database: row.get("source_database"),
        source_schema: row.get("source_schema"),
        source_object: row.get("source_object"),
        source_records: row.get("source_records"),
        query_execution_id: row.get("query_execution_id"),
        verification_execution_id: row.get("verification_execution_id"),
        rule_version: row.get("rule_version"),
        capture_method: row.get("capture_method"),
        captured_at: row.get("captured_at"),
        source_event_at: row.get("source_event_at"),
        record_count: row.get("record_count"),
        content_size: row.get("content_size"),
        content_hash: row.get("content_hash"),
        hash_algorithm: row.get("hash_algorithm"),
        format_version: row.get("format_version"),
        application_version: row.get("application_version"),
        sensitivity: Sensitivity::parse(row.get("sensitivity"))?,
        redaction_status: RedactionStatus::parse(row.get("redaction_status"))?,
        redaction_method: row.get("redaction_method"),
        truncation_status: TruncationStatus::parse(row.get("truncation_status"))?,
        derived_from: row.get("derived_from"),
        content_media_type: row
            .get::<Option<String>, _>("content_media_type")
            .unwrap_or_else(|| "application/octet-stream".to_owned()),
        last_integrity_status: IntegrityStatus::parse(row.get("last_integrity_status"))?,
        last_checked_at: row.get("last_checked_at"),
        deleted_at: row.get("deleted_at"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn canonicalize(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut sorted: Vec<(String, Value)> = map.into_iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            let mut out = Map::new();
            for (key, value) in sorted {
                out.insert(key, canonicalize(value));
            }
            Value::Object(out)
        }
        Value::Array(values) => Value::Array(values.into_iter().map(canonicalize).collect()),
        other => other,
    }
}

/// Deterministic compact JSON with lexicographically ordered object keys.
pub fn canonical_bytes(value: &Value) -> AppResult<Vec<u8>> {
    serde_json::to_vec(&canonicalize(value.clone())).map_err(|_| AppError::storage())
}

fn validate_text(value: &str, max: usize, message: &str) -> AppResult<()> {
    if value.len() > max || value.contains('\0') {
        return Err(AppError::validation(message));
    }
    Ok(())
}

fn validate_title(title: &str, description: &str) -> AppResult<()> {
    if title.trim().is_empty() || title.trim().len() > 200 {
        return Err(AppError::validation(
            "Enter a title of up to 200 characters.",
        ));
    }
    if description.len() > 4000 {
        return Err(AppError::validation(
            "Keep the description within 4000 characters.",
        ));
    }
    validate_text(title, 200, "Enter a valid title.")?;
    validate_text(description, 4000, "Enter a valid description.")
}

fn validate_counts(columns: &[ColumnMeta], rows: &[Vec<DbValue>]) -> AppResult<()> {
    if columns.is_empty() || columns.len() > MAX_COLUMNS {
        return Err(AppError::validation("Capture between 1 and 200 columns."));
    }
    if rows.len() > MAX_CAPTURE_RECORDS {
        return Err(AppError::validation(
            "Select at most 500 records for one evidence capture.",
        ));
    }
    if columns.iter().any(|column| {
        column.name.is_empty() || column.name.len() > 200 || column.type_name.len() > 200
    }) {
        return Err(AppError::validation("A captured column name is invalid."));
    }
    if rows.iter().any(|row| row.len() != columns.len()) {
        return Err(AppError::validation(
            "The captured rows do not match the column selection.",
        ));
    }
    Ok(())
}

/// Validate a relative managed path and resolve it under the app data directory.
pub fn resolve_managed(data_dir: &Path, relative: &str) -> AppResult<PathBuf> {
    if relative.is_empty()
        || relative.len() > 512
        || relative.contains('\0')
        || relative.contains('\\')
    {
        return Err(AppError::validation("The stored evidence path is invalid."));
    }
    let path = Path::new(relative);
    if path.is_absolute() {
        return Err(AppError::validation("The stored evidence path is invalid."));
    }
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            _ => return Err(AppError::validation("The stored evidence path is invalid.")),
        }
    }
    let first = clean
        .components()
        .next()
        .and_then(|component| match component {
            Component::Normal(part) => part.to_str(),
            _ => None,
        });
    if !matches!(first, Some("evidence" | "reports" | "bundles" | "reviews")) {
        return Err(AppError::validation(
            "The stored evidence path is outside managed storage.",
        ));
    }
    let base = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    let candidate = base.join(&clean);
    if let Some(parent) = candidate.parent()
        && let Ok(canonical_parent) = std::fs::canonicalize(parent)
        && !canonical_parent.starts_with(&base)
    {
        return Err(AppError::validation(
            "The stored evidence path escapes managed storage.",
        ));
    }
    Ok(candidate)
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> AppResult<()> {
    let parent = path.parent().ok_or_else(AppError::storage)?;
    std::fs::create_dir_all(parent).map_err(|_| AppError::storage())?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(AppError::storage)?;
    let temp = parent.join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| -> std::io::Result<()> {
        let mut file = File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
        return Err(AppError::storage());
    }
    Ok(())
}

pub(crate) fn hash_file(path: &Path) -> AppResult<(String, u64)> {
    let mut file = File::open(path).map_err(|_| AppError::storage())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; HASH_BUFFER];
    let mut total = 0_u64;
    loop {
        let read = file.read(&mut buffer).map_err(|_| AppError::storage())?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > MAX_ATTACHMENT_BYTES {
            return Err(AppError::validation(
                "Evidence content exceeds the supported size limit.",
            ));
        }
        hasher.update(&buffer[..read]);
    }
    Ok((hex::encode(hasher.finalize()), total))
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureQueryInput {
    pub investigation_id: String,
    pub connection_id: String,
    pub database: Option<String>,
    pub schema: Option<String>,
    pub query_execution_id: Option<String>,
    pub title: String,
    pub description: String,
    pub sensitivity: Sensitivity,
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Vec<DbValue>>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentInput {
    pub investigation_id: String,
    pub title: String,
    pub description: String,
    pub sensitivity: Sensitivity,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityReport {
    pub evidence_id: String,
    pub status: IntegrityStatus,
    pub expected_hash: Option<String>,
    pub actual_hash: Option<String>,
    pub content_size: Option<i64>,
    pub checked_at: String,
    pub notes: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub media_type: String,
    pub text: Option<String>,
    pub json: Option<Value>,
    pub byte_length: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidencePage {
    pub rows: Vec<EvidenceItem>,
    pub total: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EvidenceFilter {
    pub search: Option<String>,
    pub investigation_id: Option<String>,
    pub evidence_type: Option<EvidenceType>,
    pub sensitivity: Option<Sensitivity>,
    pub integrity: Option<IntegrityStatus>,
    pub offset: u32,
    pub limit: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceReference {
    pub id: String,
    pub evidence_id: String,
    pub investigation_id: String,
    pub finding_id: Option<String>,
    pub relation: Relation,
    pub created_at: String,
    pub integrity_status: IntegrityStatus,
    pub reference: String,
    pub title: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceActivity {
    pub event_id: String,
    pub evidence_id: String,
    pub event_type: String,
    pub occurred_at: String,
    pub actor: String,
    pub metadata: Option<Value>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceDetail {
    pub item: EvidenceItem,
    pub integrity: IntegrityReport,
    pub preview: Option<Preview>,
    pub references: Vec<EvidenceReference>,
    pub activity: Vec<EvidenceActivity>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextReplacement {
    pub find: String,
    pub replace: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RedactionSpec {
    pub remove_columns: Vec<String>,
    pub mask_columns: Vec<String>,
    pub exclude_rows: Vec<usize>,
    pub replace_text: Vec<TextReplacement>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionSummary {
    pub removed_columns: Vec<String>,
    pub masked_columns: Vec<String>,
    pub excluded_rows: usize,
    pub replaced_text: usize,
    pub remaining_rows: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionPreview {
    pub content: Value,
    pub summary: RedactionSummary,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SensitivitySuggestion {
    pub field: String,
    pub category: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageUsage {
    pub evidence_bytes: u64,
    pub evidence_limit: u64,
    pub report_bytes: u64,
    pub bundle_bytes: u64,
    pub review_bytes: u64,
    pub item_count: i64,
    pub bundle_count: i64,
    pub report_count: i64,
}

struct NewEvidence {
    investigation_id: Option<String>,
    evidence_type: EvidenceType,
    title: String,
    description: String,
    provenance_kind: ProvenanceKind,
    connection_id: Option<String>,
    source_database: Option<String>,
    source_schema: Option<String>,
    source_object: Option<String>,
    source_records: Option<String>,
    query_execution_id: Option<String>,
    verification_execution_id: Option<String>,
    rule_version: Option<i64>,
    capture_method: String,
    captured_at: String,
    source_event_at: Option<String>,
    record_count: i64,
    sensitivity: Sensitivity,
    redaction_status: RedactionStatus,
    redaction_method: Option<String>,
    truncation_status: TruncationStatus,
    derived_from: Option<String>,
    media_type: String,
    bytes: Vec<u8>,
}

pub(crate) async fn next_reference(
    tx: &mut Transaction<'_, Sqlite>,
    workspace: &str,
    kind: &str,
    prefix: &str,
) -> AppResult<String> {
    let current: Option<i64> = sqlx::query_scalar(
        "SELECT next_value FROM document_counters WHERE workspace_id=? AND kind=?",
    )
    .bind(workspace)
    .bind(kind)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|_| AppError::storage())?;
    let next = current.unwrap_or(1);
    if current.is_some() {
        sqlx::query("UPDATE document_counters SET next_value=? WHERE workspace_id=? AND kind=?")
            .bind(next + 1)
            .bind(workspace)
            .bind(kind)
            .execute(&mut **tx)
            .await
            .map_err(|_| AppError::storage())?;
    } else {
        sqlx::query("INSERT INTO document_counters(workspace_id,kind,next_value) VALUES(?,?,?)")
            .bind(workspace)
            .bind(kind)
            .bind(2_i64)
            .execute(&mut **tx)
            .await
            .map_err(|_| AppError::storage())?;
    }
    Ok(format!("{prefix}-{next:05}"))
}

async fn record_activity(
    tx: &mut Transaction<'_, Sqlite>,
    workspace: &str,
    evidence_id: &str,
    event_type: &str,
    occurred_at: &str,
    metadata: Option<Value>,
) -> AppResult<()> {
    let metadata = metadata
        .map(|value| serde_json::to_string(&value))
        .transpose()
        .map_err(|_| AppError::storage())?;
    sqlx::query("INSERT INTO evidence_activity(event_id,workspace_id,evidence_id,event_type,occurred_at,actor,metadata) VALUES(?,?,?,?,?,?,?)")
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(workspace)
        .bind(evidence_id)
        .bind(event_type)
        .bind(occurred_at)
        .bind(LOCAL_ACTOR)
        .bind(metadata)
        .execute(&mut **tx)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn get_item(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<EvidenceItem> {
    let row = sqlx::query(&format!("{ITEM_SELECT} WHERE i.workspace_id=? AND i.id=?"))
        .bind(workspace)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("Evidence is unavailable in this workspace."))?;
    item_row(row)
}

async fn store_evidence(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    new: NewEvidence,
) -> AppResult<EvidenceItem> {
    store_evidence_with_identity(pool, data_dir, workspace, new, None).await
}

async fn store_evidence_with_identity(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    new: NewEvidence,
    identity: Option<String>,
) -> AppResult<EvidenceItem> {
    validate_title(&new.title, &new.description)?;
    if workspace.is_empty()
        || workspace.len() > 128
        || workspace.contains('/')
        || workspace.contains('\\')
        || workspace.contains("..")
    {
        return Err(AppError::validation("Workspace identifier is invalid."));
    }
    let limit = if new.evidence_type == EvidenceType::Attachment {
        MAX_ATTACHMENT_BYTES
    } else {
        MAX_CONTENT_BYTES as u64
    };
    if new.bytes.len() as u64 > limit {
        return Err(AppError::validation(
            "The evidence content exceeds its size limit.",
        ));
    }
    if new.record_count < 0 || new.record_count as usize > MAX_CAPTURE_RECORDS {
        return Err(AppError::validation(
            "Select at most 500 records for one evidence capture.",
        ));
    }
    let now = timestamp();
    let now = if new.captured_at.is_empty() {
        now.clone()
    } else {
        new.captured_at.clone()
    };
    let id = identity
        .clone()
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let content_hash = sha256_hex(&new.bytes);
    let byte_length = new.bytes.len() as i64;
    let extension = if new.media_type == "application/json" {
        "json"
    } else {
        "bin"
    };
    let relative_path = format!("evidence/{workspace}/{id}.{extension}");
    let path = resolve_managed(data_dir, &relative_path)?;
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    if identity.is_some() && sqlx::query_scalar::<_,bool>(
        "SELECT EXISTS(SELECT 1 FROM evidence_items WHERE workspace_id=? AND id=? AND deleted_at IS NULL)",
    ).bind(workspace).bind(&id).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?
    {
        tx.rollback().await.map_err(|_| AppError::storage())?;
        return get_item(pool,workspace,&id).await;
    }
    if let Some(investigation) = &new.investigation_id {
        let allowed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM investigations WHERE id=? AND workspace_id=? AND status<>'archived')")
            .bind(investigation)
            .bind(workspace)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
        if !allowed {
            return Err(AppError::validation(
                "Choose an active investigation in this workspace.",
            ));
        }
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM evidence_items WHERE workspace_id=?")
        .bind(workspace)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    if count >= 10_000 {
        return Err(AppError::validation(
            "This workspace has reached its evidence item limit.",
        ));
    }
    let used: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(content_size),0) FROM evidence_items WHERE workspace_id=? AND deleted_at IS NULL",
    )
    .bind(workspace)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| AppError::storage())?;
    if used as u64 + new.bytes.len() as u64 > MAX_STORAGE_BYTES {
        return Err(AppError::validation(
            "Managed evidence storage is full. Delete unused evidence or remove bundles before capturing more.",
        ));
    }
    if identity.is_some() {
        let (used, limit): (i64, i64) = sqlx::query_as("SELECT
            (SELECT COALESCE(SUM(content_size),0) FROM evidence_items WHERE workspace_id=? AND capture_method IN ('automation_verification_summary','automation_database_records') AND deleted_at IS NULL),
            coalesce((SELECT evidence_limit_mib FROM automation_policy WHERE workspace_id=?),128) * 1048576")
            .bind(workspace).bind(workspace).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?;
        if used + byte_length > limit {
            return Err(AppError::new(
                crate::core::errors::ErrorCode::EvidenceQuotaReached,
                "Automation reached its evidence storage limit.",
            ));
        }
    }
    let reference = next_reference(&mut tx, workspace, "evidence", "RB-EV").await?;
    let integrity = IntegrityStatus::Verified;
    let columns = "id,reference,workspace_id,investigation_id,evidence_type,title,description,provenance_kind,connection_id,source_database,source_schema,source_object,source_records,query_execution_id,verification_execution_id,rule_version,capture_method,captured_at,source_event_at,record_count,content_size,content_hash,hash_algorithm,format_version,application_version,sensitivity,redaction_status,redaction_method,truncation_status,derived_from,content_media_type,last_integrity_status,last_checked_at,deleted_at,created_at,updated_at";
    let placeholders = std::iter::repeat_n("?", 36).collect::<Vec<_>>().join(",");
    sqlx::query(&format!(
        "INSERT INTO evidence_items({columns}) VALUES({placeholders})"
    ))
    .bind(&id)
    .bind(&reference)
    .bind(workspace)
    .bind(&new.investigation_id)
    .bind(new.evidence_type.as_str())
    .bind(new.title.trim())
    .bind(&new.description)
    .bind(new.provenance_kind.as_str())
    .bind(&new.connection_id)
    .bind(&new.source_database)
    .bind(&new.source_schema)
    .bind(&new.source_object)
    .bind(&new.source_records)
    .bind(&new.query_execution_id)
    .bind(&new.verification_execution_id)
    .bind(new.rule_version)
    .bind(&new.capture_method)
    .bind(&new.captured_at)
    .bind(&new.source_event_at)
    .bind(new.record_count)
    .bind(byte_length)
    .bind(&content_hash)
    .bind("sha256")
    .bind(FORMAT_VERSION as i64)
    .bind(APPLICATION_VERSION)
    .bind(new.sensitivity.as_str())
    .bind(new.redaction_status.as_str())
    .bind(&new.redaction_method)
    .bind(new.truncation_status.as_str())
    .bind(&new.derived_from)
    .bind(&new.media_type)
    .bind(integrity.as_str())
    .bind(&now)
    .bind(Option::<String>::None)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::storage())?;
    sqlx::query("INSERT INTO evidence_contents(evidence_id,workspace_id,relative_path,byte_length,content_hash,media_type,encoding,created_at) VALUES(?,?,?,?,?,?,'identity',?)")
        .bind(&id)
        .bind(workspace)
        .bind(&relative_path)
        .bind(byte_length)
        .bind(&content_hash)
        .bind(&new.media_type)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    write_atomic(&path, &new.bytes)?;
    record_activity(
        &mut tx,
        workspace,
        &id,
        "captured",
        &now,
        Some(json!({"method": new.capture_method, "formatVersion": FORMAT_VERSION})),
    )
    .await?;
    sqlx::query("INSERT INTO evidence_integrity_checks(id,workspace_id,evidence_id,checked_at,status,expected_hash,actual_hash,content_size,notes) VALUES(?,?,?,?,?,?,?,?,?)")
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(workspace)
        .bind(&id)
        .bind(&now)
        .bind(integrity.as_str())
        .bind(&content_hash)
        .bind(&content_hash)
        .bind(byte_length)
        .bind("Verified immediately after capture")
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    if tx.commit().await.is_err() {
        let _ = std::fs::remove_file(&path);
        return Err(AppError::storage());
    }
    get_item(pool, workspace, &id).await
}

pub struct AutomationEvidence<'a> {
    pub investigation: &'a str,
    pub verification_run: &'a str,
    pub automation_run: &'a str,
    pub playbook: &'a str,
    pub version: i64,
    pub step: &'a str,
}

pub async fn capture_automation_summary(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    capture: AutomationEvidence<'_>,
) -> AppResult<EvidenceItem> {
    let case = crate::features::investigations::get(pool, workspace, capture.investigation).await?;
    let run = crate::features::verification::run(pool, workspace, capture.verification_run).await?;
    if case.connection_id.as_deref() != Some(run.config.connection_id.as_str())
        || case.status == "archived"
    {
        return Err(AppError::validation(
            "Choose an active investigation on the verification connection.",
        ));
    }
    let outcome = run
        .result
        .as_ref()
        .ok_or_else(|| AppError::validation("Only completed verifications can be captured."))?;
    let now = timestamp();
    let digest = sha256_hex(
        canonical_bytes(&json!([
            workspace,
            capture.automation_run,
            capture.step,
            capture.verification_run
        ]))?
        .as_slice(),
    );
    let id = uuid::Uuid::parse_str(&digest[..32])
        .map_err(|_| AppError::internal())?
        .to_string();
    let bytes = canonical_bytes(&json!({
        "evidenceType": "verification_result",
        "formatVersion": FORMAT_VERSION,
        "capturedAt": now,
        "provenance": {
            "kind": "captured_by_rowbeacon",
            "automationRunId": capture.automation_run, "playbookId": capture.playbook,
            "playbookVersion": capture.version, "stepId": capture.step,
            "verificationExecutionId": run.id, "ruleVersion": run.version,
            "connectionId": run.config.connection_id, "database": run.config.database,
            "schema": run.config.schema, "table": run.config.table,
        },
        "content": {
            "captureScope": "verification_summary",
            "outcome": outcome.outcome, "evaluated": outcome.evaluated, "violations": outcome.violations,
        }
    }))?;
    store_evidence_with_identity(
        pool,
        data_dir,
        workspace,
        NewEvidence {
            investigation_id: Some(capture.investigation.into()),
            evidence_type: EvidenceType::VerificationResult,
            title: "Automated verification summary".into(),
            description: "Aggregate verification outcome with record identifiers omitted.".into(),
            provenance_kind: ProvenanceKind::CapturedByRowbeacon,
            connection_id: Some(run.config.connection_id),
            source_database: Some(run.config.database),
            source_schema: Some(run.config.schema),
            source_object: Some(run.config.table),
            source_records: None,
            query_execution_id: None,
            verification_execution_id: Some(run.id),
            rule_version: Some(run.version),
            capture_method: "automation_verification_summary".into(),
            captured_at: now,
            source_event_at: run.finished_at,
            record_count: 1,
            sensitivity: Sensitivity::Internal,
            redaction_status: RedactionStatus::NotApplicable,
            redaction_method: None,
            truncation_status: TruncationStatus::Complete,
            derived_from: None,
            media_type: "application/json".into(),
            bytes,
        },
        Some(id),
    )
    .await
}

pub async fn capture_query_result(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    input: CaptureQueryInput,
) -> AppResult<EvidenceItem> {
    validate_title(&input.title, &input.description)?;
    validate_counts(&input.columns, &input.rows)?;
    let now = timestamp();
    let columns = serde_json::to_value(&input.columns).map_err(|_| AppError::storage())?;
    let rows = serde_json::to_value(&input.rows).map_err(|_| AppError::storage())?;
    let content = json!({
        "columns": columns,
        "rows": rows,
        "truncated": input.truncated,
    });
    let envelope = json!({
        "evidenceType": EvidenceType::QueryResult.as_str(),
        "formatVersion": FORMAT_VERSION,
        "capturedAt": now,
        "provenance": {
            "kind": ProvenanceKind::CapturedByRowbeacon.as_str(),
            "connectionId": input.connection_id,
            "database": input.database,
            "schema": input.schema,
            "queryExecutionId": input.query_execution_id,
        },
        "content": content,
    });
    let bytes = canonical_bytes(&envelope)?;
    if bytes.len() > MAX_CONTENT_BYTES {
        return Err(AppError::validation(
            "The selected result exceeds the 4 MiB evidence capture limit.",
        ));
    }
    store_evidence(
        pool,
        data_dir,
        workspace,
        NewEvidence {
            evidence_type: EvidenceType::QueryResult,
            title: input.title,
            description: input.description,
            provenance_kind: ProvenanceKind::CapturedByRowbeacon,
            connection_id: Some(input.connection_id),
            source_database: input.database,
            source_schema: input.schema,
            source_object: None,
            source_records: None,
            query_execution_id: input.query_execution_id,
            verification_execution_id: None,
            rule_version: None,
            capture_method: "query_result_capture".to_owned(),
            captured_at: now,
            source_event_at: None,
            record_count: input.rows.len() as i64,
            sensitivity: input.sensitivity,
            redaction_status: RedactionStatus::None,
            redaction_method: None,
            truncation_status: if input.truncated {
                TruncationStatus::Truncated
            } else {
                TruncationStatus::Complete
            },
            derived_from: None,
            media_type: "application/json".to_owned(),
            bytes,
            investigation_id: Some(input.investigation_id),
        },
    )
    .await
}

fn media_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "txt" | "log" | "md" => "text/plain",
        "csv" => "text/csv",
        "json" => "application/json",
        "xml" => "application/xml",
        "html" | "htm" => "text/html",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "zip" => "application/zip",
        "sql" => "application/sql",
        _ => "application/octet-stream",
    }
}

pub async fn capture_attachment_file(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    input: AttachmentInput,
    source: &Path,
) -> AppResult<EvidenceItem> {
    validate_title(&input.title, &input.description)?;
    let metadata = std::fs::symlink_metadata(source)
        .map_err(|_| AppError::validation("Choose a readable attachment file."))?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::validation(
            "Attachments must be regular local files, not folders or symbolic links.",
        ));
    }
    if metadata.len() > MAX_ATTACHMENT_BYTES {
        return Err(AppError::validation("Attachments are limited to 16 MiB."));
    }
    let bytes = std::fs::read(source)
        .map_err(|_| AppError::validation("Choose a readable attachment file."))?;
    if bytes.len() as u64 > MAX_ATTACHMENT_BYTES {
        return Err(AppError::validation("Attachments are limited to 16 MiB."));
    }
    let now = timestamp();
    let media_type = media_type_for(source);
    store_evidence(
        pool,
        data_dir,
        workspace,
        NewEvidence {
            evidence_type: EvidenceType::Attachment,
            title: input.title,
            description: input.description,
            provenance_kind: ProvenanceKind::UserProvided,
            connection_id: None,
            source_database: None,
            source_schema: None,
            source_object: None,
            source_records: None,
            query_execution_id: None,
            verification_execution_id: None,
            rule_version: None,
            capture_method: "user_attachment".to_owned(),
            captured_at: now,
            source_event_at: None,
            record_count: 1,
            sensitivity: input.sensitivity,
            redaction_status: RedactionStatus::NotApplicable,
            redaction_method: None,
            truncation_status: TruncationStatus::Complete,
            derived_from: None,
            media_type: media_type.to_owned(),
            bytes,
            investigation_id: Some(input.investigation_id),
        },
    )
    .await
}

async fn record_integrity_check(
    tx: &mut Transaction<'_, Sqlite>,
    workspace: &str,
    report: &IntegrityReport,
    notes: &str,
) -> AppResult<()> {
    sqlx::query("UPDATE evidence_items SET last_integrity_status=?,last_checked_at=?,updated_at=? WHERE workspace_id=? AND id=?")
        .bind(report.status.as_str())
        .bind(&report.checked_at)
        .bind(&report.checked_at)
        .bind(workspace)
        .bind(&report.evidence_id)
        .execute(&mut **tx)
        .await
        .map_err(|_| AppError::storage())?;
    sqlx::query("INSERT INTO evidence_integrity_checks(id,workspace_id,evidence_id,checked_at,status,expected_hash,actual_hash,content_size,notes) VALUES(?,?,?,?,?,?,?,?,?)")
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(workspace)
        .bind(&report.evidence_id)
        .bind(&report.checked_at)
        .bind(report.status.as_str())
        .bind(&report.expected_hash)
        .bind(&report.actual_hash)
        .bind(report.content_size)
        .bind(notes)
        .execute(&mut **tx)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn check_integrity(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    id: &str,
    log_activity: bool,
) -> AppResult<IntegrityReport> {
    let item = get_item(pool, workspace, id).await?;
    let relative: Option<String> = sqlx::query_scalar(
        "SELECT relative_path FROM evidence_contents WHERE evidence_id=? AND workspace_id=?",
    )
    .bind(id)
    .bind(workspace)
    .fetch_optional(pool)
    .await
    .map_err(|_| AppError::storage())?;
    let checked_at = timestamp();
    let mut actual_hash = None;
    let mut actual_size = None;
    let notes;
    let status = if item.deleted_at.is_some() {
        notes = Some("Evidence was deleted from the active library.");
        IntegrityStatus::Missing
    } else if let Some(relative) = &relative {
        match resolve_managed(data_dir, relative) {
            Ok(path) if path.is_file() => match hash_file(&path) {
                Ok((hash, size)) => {
                    actual_hash = Some(hash.clone());
                    actual_size = Some(size as i64);
                    if size as i64 != item.content_size || hash != item.content_hash {
                        notes = Some(
                            "Stored content no longer matches the recorded SHA-256 hash and size.",
                        );
                        IntegrityStatus::Modified
                    } else if item.format_version != FORMAT_VERSION as i64 {
                        notes = Some("Evidence uses an unsupported format version.");
                        IntegrityStatus::UnsupportedFormat
                    } else if item.evidence_type.is_structured() {
                        match std::fs::read(&path) {
                            Ok(bytes) if bytes.len() <= MAX_CONTENT_BYTES => {
                                match serde_json::from_slice::<Value>(&bytes) {
                                    Ok(value)
                                        if value.get("formatVersion").and_then(Value::as_u64)
                                            == Some(FORMAT_VERSION as u64) =>
                                    {
                                        notes = Some(
                                            "Stored content matches the recorded SHA-256 hash.",
                                        );
                                        IntegrityStatus::Verified
                                    }
                                    Ok(_) => {
                                        notes =
                                            Some("Evidence uses an unsupported format version.");
                                        IntegrityStatus::UnsupportedFormat
                                    }
                                    Err(_) => {
                                        notes =
                                            Some("Stored structured evidence could not be parsed.");
                                        IntegrityStatus::Modified
                                    }
                                }
                            }
                            _ => {
                                notes = Some(
                                    "Stored evidence could not be read within supported limits.",
                                );
                                IntegrityStatus::Modified
                            }
                        }
                    } else {
                        notes = Some("Stored content matches the recorded SHA-256 hash.");
                        IntegrityStatus::Verified
                    }
                }
                Err(_) => {
                    notes = Some("Stored evidence could not be read.");
                    IntegrityStatus::Modified
                }
            },
            _ => {
                notes = Some("The managed content file is missing.");
                IntegrityStatus::Missing
            }
        }
    } else {
        notes = Some("The managed content file is missing.");
        IntegrityStatus::Missing
    };
    let report = IntegrityReport {
        evidence_id: id.to_owned(),
        status,
        expected_hash: Some(item.content_hash.clone()),
        actual_hash,
        content_size: actual_size,
        checked_at: checked_at.clone(),
        notes: notes.map(str::to_owned),
    };
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    record_integrity_check(
        &mut tx,
        workspace,
        &report,
        notes.unwrap_or("Integrity check"),
    )
    .await?;
    if log_activity {
        record_activity(
            &mut tx,
            workspace,
            id,
            "integrity_checked",
            &checked_at,
            Some(json!({"status": status.as_str()})),
        )
        .await?;
    }
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(report)
}

pub async fn preview(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    id: &str,
) -> AppResult<Preview> {
    let report = check_integrity(pool, data_dir, workspace, id, false).await?;
    if report.status != IntegrityStatus::Verified {
        return Err(AppError::validation(match report.status {
            IntegrityStatus::Missing => "Evidence content is missing and cannot be previewed.",
            IntegrityStatus::Modified => "Evidence content was modified and cannot be trusted.",
            IntegrityStatus::UnsupportedFormat => "Evidence uses an unsupported format version.",
            _ => "Verify evidence integrity before previewing it.",
        }));
    }
    let item = get_item(pool, workspace, id).await?;
    let relative: String = sqlx::query_scalar(
        "SELECT relative_path FROM evidence_contents WHERE evidence_id=? AND workspace_id=?",
    )
    .bind(id)
    .bind(workspace)
    .fetch_optional(pool)
    .await
    .map_err(|_| AppError::storage())?
    .ok_or_else(|| AppError::validation("Evidence content is unavailable."))?;
    let path = resolve_managed(data_dir, &relative)?;
    if item.evidence_type.is_structured() {
        let bytes = std::fs::read(&path).map_err(|_| AppError::storage())?;
        if bytes.len() > MAX_CONTENT_BYTES {
            return Err(AppError::validation("Evidence exceeds the preview limit."));
        }
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| AppError::storage())?;
        Ok(Preview {
            media_type: item.content_media_type,
            text: None,
            json: Some(value),
            byte_length: bytes.len() as i64,
        })
    } else {
        let textual = item.content_media_type.starts_with("text/")
            || matches!(
                item.content_media_type.as_str(),
                "application/json" | "application/xml" | "application/sql"
            );
        let mut text = None;
        if textual {
            let file = File::open(&path).map_err(|_| AppError::storage())?;
            let mut bytes = Vec::new();
            file.take((PREVIEW_TEXT_LIMIT + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|_| AppError::storage())?;
            let truncated = bytes.len() > PREVIEW_TEXT_LIMIT;
            bytes.truncate(PREVIEW_TEXT_LIMIT);
            let mut rendered = String::from_utf8_lossy(&bytes).into_owned();
            if truncated {
                rendered.push_str("\n[Preview truncated]");
            }
            text = Some(rendered);
        }
        Ok(Preview {
            media_type: item.content_media_type,
            text,
            json: None,
            byte_length: item.content_size,
        })
    }
}

pub async fn delete_evidence(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    id: &str,
) -> AppResult<()> {
    remove_evidence(pool, data_dir, workspace, id, None).await
}

pub async fn expire_automation_evidence(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    id: &str,
    at: i64,
) -> AppResult<()> {
    remove_evidence(pool, data_dir, workspace, id, Some(at)).await
}

async fn remove_evidence(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    id: &str,
    expiry: Option<i64>,
) -> AppResult<()> {
    let item = get_item(pool, workspace, id).await?;
    if item.deleted_at.is_some() {
        return if expiry.is_some() {
            Ok(())
        } else {
            Err(AppError::validation("Evidence is already deleted."))
        };
    }
    let now = timestamp();
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    if let Some(at) = expiry {
        let eligible: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM evidence_items e JOIN automation_policy p ON p.workspace_id=e.workspace_id WHERE e.workspace_id=? AND e.id=?
            AND e.capture_method IN ('automation_verification_summary','automation_database_records') AND e.deleted_at IS NULL
            AND unixepoch(e.captured_at) < ? - 86400 * p.evidence_days AND NOT EXISTS(SELECT 1 FROM evidence_references r WHERE r.evidence_id=e.id)
            AND NOT EXISTS(SELECT 1 FROM report_evidence_links r WHERE r.evidence_id=e.id)
            AND NOT EXISTS(SELECT 1 FROM evidence_derivations d WHERE d.source_id=e.id))")
            .bind(workspace).bind(id).bind(at).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?;
        if !eligible {
            return Ok(());
        }
    }
    let reason = if expiry.is_some() {
        "Automation evidence expired under the workspace retention policy."
    } else {
        "Evidence deleted at user request."
    };
    let relative: Option<String> = sqlx::query_scalar(
        "SELECT relative_path FROM evidence_contents WHERE evidence_id=? AND workspace_id=?",
    )
    .bind(id)
    .bind(workspace)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| AppError::storage())?;
    sqlx::query("UPDATE evidence_items SET deleted_at=?,last_integrity_status='missing',last_checked_at=?,updated_at=? WHERE workspace_id=? AND id=?")
        .bind(&now)
        .bind(&now)
        .bind(&now)
        .bind(workspace)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    record_activity(
        &mut tx,
        workspace,
        id,
        "deleted",
        &now,
        Some(json!({"retainedReferences": true, "reason": reason})),
    )
    .await?;
    let report = IntegrityReport {
        evidence_id: id.to_owned(),
        status: IntegrityStatus::Missing,
        expected_hash: Some(item.content_hash),
        actual_hash: None,
        content_size: None,
        checked_at: now,
        notes: Some(reason.to_owned()),
    };
    record_integrity_check(&mut tx, workspace, &report, reason).await?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    if let Some(relative) = relative {
        let path = resolve_managed(data_dir, &relative)?;
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(AppError::storage()),
        }
    }
    Ok(())
}

pub async fn list(
    pool: &SqlitePool,
    workspace: &str,
    filter: EvidenceFilter,
) -> AppResult<EvidencePage> {
    let rows = sqlx::query(&format!(
        "{ITEM_SELECT} WHERE i.workspace_id=? AND i.deleted_at IS NULL ORDER BY i.captured_at DESC, i.id DESC LIMIT 5000"
    ))
    .bind(workspace)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())?;
    let search = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_lowercase);
    let mut items = Vec::new();
    for row in rows {
        let item = item_row(row)?;
        if filter
            .investigation_id
            .as_deref()
            .is_some_and(|id| item.investigation_id.as_deref() != Some(id))
            || filter
                .evidence_type
                .is_some_and(|kind| item.evidence_type != kind)
            || filter
                .sensitivity
                .is_some_and(|sensitivity| item.sensitivity != sensitivity)
            || filter
                .integrity
                .is_some_and(|integrity| item.last_integrity_status != integrity)
        {
            continue;
        }
        if let Some(search) = &search {
            let haystack = [
                item.reference.as_str(),
                item.title.as_str(),
                item.description.as_str(),
                item.source_database.as_deref().unwrap_or_default(),
                item.source_schema.as_deref().unwrap_or_default(),
                item.source_object.as_deref().unwrap_or_default(),
                item.content_hash.as_str(),
            ]
            .join(" ")
            .to_lowercase();
            if !haystack.contains(search) {
                continue;
            }
        }
        items.push(item);
    }
    let total = items.len() as i64;
    let offset = filter.offset as usize;
    let limit = if filter.limit == 0 {
        50
    } else {
        filter.limit.min(MAX_LIST_LIMIT) as usize
    };
    let page = items.into_iter().skip(offset).take(limit).collect();
    Ok(EvidencePage { rows: page, total })
}

pub async fn activity(
    pool: &SqlitePool,
    workspace: &str,
    id: &str,
) -> AppResult<Vec<EvidenceActivity>> {
    get_item(pool, workspace, id).await?;
    let rows = sqlx::query("SELECT * FROM evidence_activity WHERE workspace_id=? AND evidence_id=? ORDER BY occurred_at ASC,seq ASC LIMIT 500")
        .bind(workspace)
        .bind(id)
        .fetch_all(pool)
        .await
        .map_err(|_| AppError::storage())?;
    rows.into_iter()
        .map(|row| {
            let metadata: Option<String> = row.get("metadata");
            Ok(EvidenceActivity {
                event_id: row.get("event_id"),
                evidence_id: row.get("evidence_id"),
                event_type: row.get("event_type"),
                occurred_at: row.get("occurred_at"),
                actor: row.get("actor"),
                metadata: metadata
                    .map(|text| serde_json::from_str(&text))
                    .transpose()
                    .map_err(|_| AppError::storage())?,
            })
        })
        .collect()
}

pub async fn detail(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    id: &str,
) -> AppResult<EvidenceDetail> {
    let integrity = check_integrity(pool, data_dir, workspace, id, false).await?;
    let item = get_item(pool, workspace, id).await?;
    let preview = if integrity.status == IntegrityStatus::Verified {
        preview(pool, data_dir, workspace, id).await.ok()
    } else {
        None
    };
    let references = references(pool, workspace, id).await?;
    let activity = activity(pool, workspace, id).await?;
    Ok(EvidenceDetail {
        item,
        integrity,
        preview,
        references,
        activity,
    })
}

fn reference_row(row: sqlx::sqlite::SqliteRow) -> AppResult<EvidenceReference> {
    Ok(EvidenceReference {
        id: row.get("id"),
        evidence_id: row.get("evidence_id"),
        investigation_id: row.get("investigation_id"),
        finding_id: row.get("finding_id"),
        relation: Relation::parse(row.get("relation"))?,
        created_at: row.get("created_at"),
        integrity_status: IntegrityStatus::parse(row.get("last_integrity_status"))?,
        reference: row.get("reference"),
        title: row.get("title"),
    })
}

pub async fn references(
    pool: &SqlitePool,
    workspace: &str,
    evidence_id: &str,
) -> AppResult<Vec<EvidenceReference>> {
    get_item(pool, workspace, evidence_id).await?;
    let rows = sqlx::query("SELECT r.*, e.reference, e.title, e.last_integrity_status FROM evidence_references r JOIN evidence_items e ON e.id=r.evidence_id WHERE r.workspace_id=? AND r.evidence_id=? ORDER BY r.created_at, r.id")
        .bind(workspace)
        .bind(evidence_id)
        .fetch_all(pool)
        .await
        .map_err(|_| AppError::storage())?;
    rows.into_iter().map(reference_row).collect()
}

pub async fn finding_references(
    pool: &SqlitePool,
    workspace: &str,
    investigation_id: &str,
    finding_id: &str,
) -> AppResult<Vec<EvidenceReference>> {
    let rows = sqlx::query("SELECT r.*, e.reference, e.title, e.last_integrity_status FROM evidence_references r JOIN evidence_items e ON e.id=r.evidence_id WHERE r.workspace_id=? AND r.investigation_id=? AND r.finding_id=? ORDER BY r.created_at, r.id")
        .bind(workspace)
        .bind(investigation_id)
        .bind(finding_id)
        .fetch_all(pool)
        .await
        .map_err(|_| AppError::storage())?;
    rows.into_iter().map(reference_row).collect()
}

pub async fn link_finding(
    pool: &SqlitePool,
    workspace: &str,
    evidence_id: &str,
    investigation_id: &str,
    finding_id: &str,
) -> AppResult<()> {
    let evidence = get_item(pool, workspace, evidence_id).await?;
    if evidence.deleted_at.is_some() {
        return Err(AppError::validation(
            "Deleted evidence cannot be linked to a finding.",
        ));
    }
    let now = timestamp();
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let valid: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM investigation_entries e JOIN investigations i ON i.id=e.investigation_id WHERE e.id=? AND e.kind='finding' AND e.investigation_id=? AND i.workspace_id=?)")
        .bind(finding_id)
        .bind(investigation_id)
        .bind(workspace)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    if !valid {
        return Err(AppError::validation(
            "Choose a finding from this investigation.",
        ));
    }
    let inserted = sqlx::query("INSERT OR IGNORE INTO evidence_references(id,workspace_id,evidence_id,investigation_id,finding_id,relation,created_at) VALUES(?,?,?,?,?,'linked',?)")
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(workspace)
        .bind(evidence_id)
        .bind(investigation_id)
        .bind(finding_id)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    if inserted.rows_affected() == 1 {
        record_activity(
            &mut tx,
            workspace,
            evidence_id,
            "linked_finding",
            &now,
            Some(json!({"investigationId": investigation_id, "findingId": finding_id})),
        )
        .await?;
    }
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn unlink_finding(
    pool: &SqlitePool,
    workspace: &str,
    evidence_id: &str,
    investigation_id: &str,
    finding_id: &str,
) -> AppResult<()> {
    let now = timestamp();
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let deleted = sqlx::query("DELETE FROM evidence_references WHERE workspace_id=? AND evidence_id=? AND investigation_id=? AND finding_id=?")
        .bind(workspace)
        .bind(evidence_id)
        .bind(investigation_id)
        .bind(finding_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::validation("The evidence link is unavailable."));
    }
    record_activity(
        &mut tx,
        workspace,
        evidence_id,
        "unlinked_finding",
        &now,
        Some(json!({"investigationId": investigation_id, "findingId": finding_id})),
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(())
}

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0_u64;
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            total = total.saturating_add(dir_size(&entry.path()));
        } else if kind.is_file() {
            total = total.saturating_add(entry.metadata().map(|meta| meta.len()).unwrap_or(0));
        }
    }
    total
}

pub async fn storage_usage(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
) -> AppResult<StorageUsage> {
    let item_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM evidence_items WHERE workspace_id=? AND deleted_at IS NULL",
    )
    .bind(workspace)
    .fetch_one(pool)
    .await
    .map_err(|_| AppError::storage())?;
    let bundle_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM evidence_bundles WHERE workspace_id=?")
            .bind(workspace)
            .fetch_one(pool)
            .await
            .map_err(|_| AppError::storage())?;
    let report_count: i64 = sqlx::query_scalar("SELECT count(*) FROM reports WHERE workspace_id=?")
        .bind(workspace)
        .fetch_one(pool)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(StorageUsage {
        evidence_bytes: dir_size(&data_dir.join("evidence")),
        evidence_limit: MAX_STORAGE_BYTES,
        report_bytes: dir_size(&data_dir.join("reports")),
        bundle_bytes: dir_size(&data_dir.join("bundles")),
        review_bytes: dir_size(&data_dir.join("reviews")),
        item_count,
        bundle_count,
        report_count,
    })
}

pub fn sensitivity_suggestions(fields: &[String]) -> Vec<SensitivitySuggestion> {
    let credential = [
        "password",
        "passwd",
        "passcode",
        "secret",
        "token",
        "apikey",
        "credential",
        "pin",
        "privatekey",
        "accesskey",
    ];
    let personal = [
        "email",
        "phone",
        "mobile",
        "address",
        "ssn",
        "dob",
        "birth",
        "birthday",
        "passport",
        "national",
        "iban",
        "card",
        "creditcard",
        "bank",
        "account",
    ];
    let mut seen = std::collections::BTreeSet::new();
    let mut suggestions = Vec::new();
    for field in fields {
        let normalized: String = field
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() {
                    character.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        if !seen.insert(normalized.clone()) {
            continue;
        }
        let compact = normalized.replace('_', "");
        let tokens: Vec<&str> = normalized
            .split('_')
            .filter(|token| !token.is_empty())
            .collect();
        if credential
            .iter()
            .any(|word| compact.contains(word) || tokens.contains(word))
        {
            suggestions.push(SensitivitySuggestion {
                field: field.clone(),
                category: "credential".to_owned(),
                reason: "Field name suggests credentials or secrets; consider removing or masking this column.".to_owned(),
            });
        } else if personal
            .iter()
            .any(|word| compact.contains(word) || tokens.contains(word))
        {
            suggestions.push(SensitivitySuggestion {
                field: field.clone(),
                category: "personal".to_owned(),
                reason: "Field name suggests personal or financial data; review before sharing."
                    .to_owned(),
            });
        }
    }
    suggestions
}

async fn load_envelope(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    id: &str,
) -> AppResult<(EvidenceItem, Value)> {
    let item = get_item(pool, workspace, id).await?;
    if !item.evidence_type.is_structured() {
        return Err(AppError::validation(
            "Attachments cannot be redacted in place. Attach a sanitized copy instead.",
        ));
    }
    let report = check_integrity(pool, data_dir, workspace, id, false).await?;
    if report.status != IntegrityStatus::Verified {
        return Err(AppError::validation(
            "Verify evidence integrity before redacting it.",
        ));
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
    let path = resolve_managed(data_dir, &relative)?;
    let bytes = std::fs::read(path).map_err(|_| AppError::storage())?;
    if bytes.len() > MAX_CONTENT_BYTES {
        return Err(AppError::validation(
            "Evidence exceeds the redaction limit.",
        ));
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| AppError::storage())?;
    Ok((item, value))
}

fn replace_in_row(
    value: &mut Value,
    replacements: &[TextReplacement],
    count: &mut usize,
    key: Option<&str>,
) {
    if key == Some("kind") {
        return;
    }
    match value {
        Value::String(text) => {
            for replacement in replacements {
                let occurrences = text.matches(&replacement.find).count();
                if occurrences > 0 {
                    *text = text.replace(&replacement.find, &replacement.replace);
                    *count += occurrences;
                }
            }
        }
        Value::Array(values) => {
            for value in values {
                replace_in_row(value, replacements, count, None);
            }
        }
        Value::Object(map) => {
            for (name, value) in map.iter_mut() {
                replace_in_row(value, replacements, count, Some(name));
            }
        }
        _ => {}
    }
}

fn redact_envelope(envelope: &Value, spec: &RedactionSpec) -> AppResult<(Value, RedactionSummary)> {
    if spec.remove_columns.len() > MAX_COLUMNS
        || spec.mask_columns.len() > MAX_COLUMNS
        || spec.replace_text.len() > 20
        || spec.exclude_rows.len() > 100_000
    {
        return Err(AppError::validation(
            "Redaction selection exceeds supported limits.",
        ));
    }
    if spec
        .remove_columns
        .iter()
        .chain(&spec.mask_columns)
        .any(|name| name.is_empty() || name.len() > 200)
        || spec.replace_text.iter().any(|entry| {
            entry.find.is_empty() || entry.find.len() > 512 || entry.replace.len() > 4096
        })
    {
        return Err(AppError::validation("Enter valid redaction values."));
    }
    let remove: std::collections::BTreeSet<&str> =
        spec.remove_columns.iter().map(String::as_str).collect();
    let mask: std::collections::BTreeSet<&str> =
        spec.mask_columns.iter().map(String::as_str).collect();
    if remove.iter().any(|name| mask.contains(name)) {
        return Err(AppError::validation(
            "A column cannot be both removed and masked.",
        ));
    }
    let excluded: std::collections::BTreeSet<usize> = spec.exclude_rows.iter().copied().collect();
    let mut redacted = envelope.clone();
    let content = redacted
        .get_mut("content")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| {
            AppError::validation("This evidence type does not support row redaction.")
        })?;
    let columns = content
        .get("columns")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AppError::validation("This evidence type does not support column redaction.")
        })?
        .clone();
    let mut kept_columns = Vec::new();
    let mut keep_indices = Vec::new();
    let mut removed_columns = Vec::new();
    let mut masked_columns = Vec::new();
    for (index, column) in columns.iter().enumerate() {
        let name = column
            .get("name")
            .and_then(Value::as_str)
            .ok_or(AppError::storage())?;
        if remove.contains(name) {
            removed_columns.push(name.to_owned());
            continue;
        }
        if mask.contains(name) {
            masked_columns.push(name.to_owned());
        }
        kept_columns.push(column.clone());
        keep_indices.push((index, mask.contains(name)));
    }
    let rows = content
        .get("rows")
        .and_then(Value::as_array)
        .ok_or_else(|| AppError::validation("This evidence type does not support row redaction."))?
        .clone();
    let mut kept_rows = Vec::new();
    let mut excluded_rows = 0_usize;
    let mut replaced_text = 0_usize;
    for (row_index, row) in rows.iter().enumerate() {
        if excluded.contains(&row_index) {
            excluded_rows += 1;
            continue;
        }
        let cells = row.as_array().ok_or(AppError::storage())?;
        if cells.len() != columns.len() {
            return Err(AppError::storage());
        }
        let mut next_row = Vec::with_capacity(keep_indices.len());
        for (index, masked) in &keep_indices {
            let cell = cells.get(*index).ok_or_else(AppError::storage)?;
            if *masked {
                next_row.push(json!({
                    "kind": "text",
                    "value": "[REDACTED]",
                    "truncated": false,
                    "length": 10,
                }));
            } else {
                let mut clone = cell.clone();
                replace_in_row(&mut clone, &spec.replace_text, &mut replaced_text, None);
                next_row.push(clone);
            }
        }
        kept_rows.push(Value::Array(next_row));
    }
    let remaining_rows = kept_rows.len();
    content.insert("columns".to_owned(), Value::Array(kept_columns));
    content.insert("rows".to_owned(), Value::Array(kept_rows));
    Ok((
        redacted,
        RedactionSummary {
            removed_columns,
            masked_columns,
            excluded_rows,
            replaced_text,
            remaining_rows,
        },
    ))
}

pub async fn redaction_preview(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    id: &str,
    spec: &RedactionSpec,
) -> AppResult<RedactionPreview> {
    let (_, envelope) = load_envelope(pool, data_dir, workspace, id).await?;
    let (content, summary) = redact_envelope(&envelope, spec)?;
    Ok(RedactionPreview { content, summary })
}

#[allow(clippy::too_many_arguments)]
pub async fn redact_evidence(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    id: &str,
    spec: &RedactionSpec,
    title: String,
    description: String,
    sensitivity: Sensitivity,
) -> AppResult<EvidenceItem> {
    let (source, envelope) = load_envelope(pool, data_dir, workspace, id).await?;
    let (redacted, summary) = redact_envelope(&envelope, spec)?;
    validate_title(&title, &description)?;
    let now = timestamp();
    let bytes = canonical_bytes(&redacted)?;
    if bytes.len() > MAX_CONTENT_BYTES {
        return Err(AppError::validation(
            "The redacted evidence exceeds the 4 MiB capture limit.",
        ));
    }
    let derived = store_evidence(
        pool,
        data_dir,
        workspace,
        NewEvidence {
            investigation_id: source.investigation_id.clone(),
            evidence_type: source.evidence_type,
            title,
            description,
            provenance_kind: source.provenance_kind,
            connection_id: source.connection_id.clone(),
            source_database: source.source_database.clone(),
            source_schema: source.source_schema.clone(),
            source_object: source.source_object.clone(),
            source_records: source.source_records.clone(),
            query_execution_id: source.query_execution_id.clone(),
            verification_execution_id: source.verification_execution_id.clone(),
            rule_version: source.rule_version,
            capture_method: "redacted_copy".to_owned(),
            captured_at: now.clone(),
            source_event_at: source.source_event_at.clone(),
            record_count: summary.remaining_rows as i64,
            sensitivity,
            redaction_status: RedactionStatus::Redacted,
            redaction_method: Some("user_redaction_v1".to_owned()),
            truncation_status: source.truncation_status,
            derived_from: Some(source.id.clone()),
            media_type: "application/json".to_owned(),
            bytes,
        },
    )
    .await?;
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    sqlx::query("INSERT INTO evidence_derivations(derived_id,source_id,workspace_id,method,created_at) VALUES(?,?,?,?,?)")
        .bind(&derived.id)
        .bind(&source.id)
        .bind(workspace)
        .bind("user_redaction_v1")
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    if let Some(investigation_id) = &source.investigation_id {
        sqlx::query("INSERT OR IGNORE INTO evidence_references(id,workspace_id,evidence_id,investigation_id,finding_id,relation,created_at) VALUES(?,?,?,?,NULL,'derived',?)")
            .bind(uuid::Uuid::new_v4().to_string())
            .bind(workspace)
            .bind(&derived.id)
            .bind(investigation_id)
            .bind(&now)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    }
    record_activity(
        &mut tx,
        workspace,
        &source.id,
        "redacted_copy_created",
        &now,
        Some(json!({"derivedId": derived.id, "summary": summary})),
    )
    .await?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(derived)
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureRecordsInput {
    pub investigation_id: String,
    pub connection_id: String,
    pub database: String,
    pub schema: String,
    pub table: String,
    pub title: String,
    pub description: String,
    pub sensitivity: Sensitivity,
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Vec<DbValue>>,
    pub truncated: bool,
}

pub async fn capture_database_records(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    input: CaptureRecordsInput,
) -> AppResult<EvidenceItem> {
    capture_records(pool, data_dir, workspace, input, None).await
}

pub struct AutomationRecordProvenance<'a> {
    pub run: &'a str,
    pub playbook: &'a str,
    pub version: i64,
    pub step: &'a str,
    pub masked_columns: &'a [String],
}

pub async fn capture_records(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    input: CaptureRecordsInput,
    automation: Option<AutomationRecordProvenance<'_>>,
) -> AppResult<EvidenceItem> {
    validate_title(&input.title, &input.description)?;
    validate_counts(&input.columns, &input.rows)?;
    if input.table.trim().is_empty()
        || input.table.len() > 200
        || input.database.len() > 200
        || input.schema.len() > 200
        || input.table.contains('\0')
    {
        return Err(AppError::validation("Enter valid source table metadata."));
    }
    let now = timestamp();
    let columns = serde_json::to_value(&input.columns).map_err(|_| AppError::storage())?;
    let rows = serde_json::to_value(&input.rows).map_err(|_| AppError::storage())?;
    let mut envelope = json!({
        "evidenceType": EvidenceType::DatabaseRecords.as_str(),
        "formatVersion": FORMAT_VERSION,
        "capturedAt": now,
        "provenance": {
            "kind": ProvenanceKind::ObservedDatabase.as_str(),
            "connectionId": input.connection_id,
            "database": input.database,
            "schema": input.schema,
            "table": input.table,
        },
        "content": {
            "columns": columns,
            "rows": rows,
            "truncated": input.truncated,
        },
    });
    let mut masked = false;
    let identity = if let Some(automation) = automation {
        masked = !automation.masked_columns.is_empty();
        envelope["provenance"]["automationRunId"] = json!(automation.run);
        envelope["provenance"]["playbookId"] = json!(automation.playbook);
        envelope["provenance"]["playbookVersion"] = json!(automation.version);
        envelope["provenance"]["stepId"] = json!(automation.step);
        envelope["content"]["maskedColumns"] = json!(automation.masked_columns);
        Some(crate::features::automation::repository::effect_id(&[
            workspace,
            automation.run,
            automation.step,
            &input.investigation_id,
        ])?)
    } else {
        None
    };
    let bytes = canonical_bytes(&envelope)?;
    if bytes.len() > MAX_CONTENT_BYTES {
        return Err(AppError::validation(
            "The selected records exceed the 4 MiB evidence capture limit.",
        ));
    }
    store_evidence_with_identity(
        pool,
        data_dir,
        workspace,
        NewEvidence {
            investigation_id: Some(input.investigation_id),
            evidence_type: EvidenceType::DatabaseRecords,
            title: input.title,
            description: input.description,
            provenance_kind: ProvenanceKind::ObservedDatabase,
            connection_id: Some(input.connection_id),
            source_database: Some(input.database),
            source_schema: Some(input.schema),
            source_object: Some(input.table),
            source_records: None,
            query_execution_id: None,
            verification_execution_id: None,
            rule_version: None,
            capture_method: if identity.is_some() {
                "automation_database_records"
            } else {
                "database_records_capture"
            }
            .to_owned(),
            captured_at: now,
            source_event_at: None,
            record_count: input.rows.len() as i64,
            sensitivity: input.sensitivity,
            redaction_status: if masked {
                RedactionStatus::Redacted
            } else {
                RedactionStatus::None
            },
            redaction_method: masked.then(|| "Column masking before storage".to_owned()),
            truncation_status: if input.truncated {
                TruncationStatus::Truncated
            } else {
                TruncationStatus::Complete
            },
            derived_from: None,
            media_type: "application/json".to_owned(),
            bytes,
        },
        identity,
    )
    .await
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationEvidenceInput {
    pub investigation_id: String,
    pub run_id: String,
    pub title: String,
    pub description: String,
    pub sensitivity: Sensitivity,
}

pub async fn capture_verification_result(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    input: VerificationEvidenceInput,
) -> AppResult<EvidenceItem> {
    validate_title(&input.title, &input.description)?;
    let investigation =
        crate::features::investigations::get(pool, workspace, &input.investigation_id).await?;
    if investigation.status == "archived" {
        return Err(AppError::validation(
            "Choose an active investigation for verification evidence.",
        ));
    }
    let run = crate::features::verification::run(pool, workspace, &input.run_id).await?;
    if let Some(linked) = &run.investigation_id {
        if linked != &input.investigation_id {
            return Err(AppError::validation(
                "This verification run belongs to another investigation.",
            ));
        }
    } else if investigation.connection_id.as_deref() != Some(run.config.connection_id.as_str()) {
        return Err(AppError::validation(
            "Choose an investigation using this verification rule's connection.",
        ));
    }
    if run.result.is_none() {
        return Err(AppError::validation(
            "Choose a completed verification run with a recorded result.",
        ));
    }
    let now = timestamp();
    let result = run.result.as_ref();
    let envelope = json!({
        "evidenceType": EvidenceType::VerificationResult.as_str(),
        "formatVersion": FORMAT_VERSION,
        "capturedAt": now,
        "provenance": {
            "kind": ProvenanceKind::CapturedByRowbeacon.as_str(),
            "connectionId": run.config.connection_id,
            "database": run.config.database,
            "schema": run.config.schema,
            "table": run.config.table,
            "verificationExecutionId": run.id,
            "ruleVersion": run.version,
        },
        "content": {
            "rule": {
                "id": run.rule_id,
                "version": run.version,
                "name": run.config.name,
                "description": run.config.description,
                "severity": run.config.severity,
                "database": run.config.database,
                "schema": run.config.schema,
                "table": run.config.table,
                "column": run.config.column,
                "keyColumn": run.config.key_column,
                "check": run.config.check,
                "permittedViolations": run.config.permitted_violations,
                "tags": run.config.tags,
            },
            "run": {
                "id": run.id,
                "status": run.status,
                "startedAt": run.started_at,
                "finishedAt": run.finished_at,
                "result": result,
                "error": run.error,
            },
        },
    });
    let bytes = canonical_bytes(&envelope)?;
    if bytes.len() > MAX_CONTENT_BYTES {
        return Err(AppError::validation(
            "The verification evidence exceeds the 4 MiB capture limit.",
        ));
    }
    store_evidence(
        pool,
        data_dir,
        workspace,
        NewEvidence {
            investigation_id: Some(input.investigation_id),
            evidence_type: EvidenceType::VerificationResult,
            title: input.title,
            description: input.description,
            provenance_kind: ProvenanceKind::CapturedByRowbeacon,
            connection_id: Some(run.config.connection_id),
            source_database: Some(run.config.database),
            source_schema: Some(run.config.schema),
            source_object: Some(run.config.table),
            source_records: None,
            query_execution_id: None,
            verification_execution_id: Some(run.id),
            rule_version: Some(run.version),
            capture_method: "verification_result_capture".to_owned(),
            captured_at: now,
            source_event_at: run.finished_at,
            record_count: 1,
            sensitivity: input.sensitivity,
            redaction_status: RedactionStatus::NotApplicable,
            redaction_method: None,
            truncation_status: TruncationStatus::Complete,
            derived_from: None,
            media_type: "application/json".to_owned(),
            bytes,
        },
    )
    .await
}

pub async fn capture_schema_diagram(
    pool: &SqlitePool,
    data_dir: &Path,
    workspace: &str,
    investigation_id: &str,
    snapshot: crate::database::schema_graph::SchemaGraphCapture,
) -> AppResult<EvidenceItem> {
    let case = crate::features::investigations::get(pool, workspace, investigation_id).await?;
    if case.connection_id.as_deref() != Some(snapshot.connection_id.as_str())
        || case.status == "archived"
    {
        return Err(AppError::validation(
            "Choose an active investigation on this connection.",
        ));
    }
    let now = timestamp();
    let graph = &snapshot.graph;
    let bytes = canonical_bytes(&json!({
        "evidenceType": "relationship_metadata",
        "formatVersion": FORMAT_VERSION,
        "capturedAt": now,
        "provenance": {
            "kind": "captured_by_rowbeacon",
            "connectionId": snapshot.connection_id,
            "engine": graph.engine,
            "database": graph.database,
            "schema": graph.schema,
            "metadataCapturedAt": graph.captured_at,
        },
        "content": { "schemaGraph": graph }
    }))?;
    store_evidence(
        pool,
        data_dir,
        workspace,
        NewEvidence {
            investigation_id: Some(investigation_id.into()),
            evidence_type: EvidenceType::RelationshipMetadata,
            title: "Entity relationship diagram".into(),
            description: "Schema-only catalog snapshot.".into(),
            provenance_kind: ProvenanceKind::CapturedByRowbeacon,
            connection_id: Some(snapshot.connection_id),
            source_database: Some(graph.database.clone()),
            source_schema: graph.schema.clone(),
            source_object: None,
            source_records: None,
            query_execution_id: None,
            verification_execution_id: None,
            rule_version: None,
            capture_method: "schema_diagram".into(),
            captured_at: now,
            source_event_at: Some(graph.captured_at.clone()),
            record_count: graph.tables.len() as i64,
            sensitivity: Sensitivity::Internal,
            redaction_status: RedactionStatus::NotApplicable,
            redaction_method: None,
            truncation_status: TruncationStatus::Complete,
            derived_from: None,
            media_type: "application/json".into(),
            bytes,
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Storage;

    fn column(name: &str, type_name: &str) -> ColumnMeta {
        ColumnMeta {
            name: name.to_owned(),
            type_name: type_name.to_owned(),
        }
    }

    async fn fixture() -> (tempfile::TempDir, Storage, String, String) {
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
        let investigation = crate::features::investigations::save(
            storage.pool(),
            &workspace,
            crate::features::investigations::InvestigationInput {
                id: None,
                connection_id: Some("conn-1".to_owned()),
                title: "Duplicate payment".to_owned(),
                description: String::new(),
                objective: "Check duplicate payments".to_owned(),
                status: crate::features::investigations::Status::Open,
                priority: crate::features::investigations::Priority::High,
                category: "Duplicate records".to_owned(),
                tags: vec![],
            },
        )
        .await
        .unwrap();
        (dir, storage, workspace, investigation.id)
    }

    #[tokio::test]
    async fn schema_diagram_revisions_preserve_provenance_and_integrity() {
        use crate::database::{
            model::Engine,
            schema_graph::{SchemaGraph, SchemaGraphCapture},
        };
        let (_dir, storage, workspace, investigation) = fixture().await;
        let snapshot = || SchemaGraphCapture {
            connection_id: "conn-1".to_owned(),
            graph: SchemaGraph {
                engine: Engine::Postgresql,
                database: "fixture".to_owned(),
                schema: Some("public".to_owned()),
                captured_at: "2026-01-01T00:00:00Z".to_owned(),
                tables: vec![],
                relationships: vec![],
            },
        };
        let first = capture_schema_diagram(
            storage.pool(),
            storage.data_dir(),
            &workspace,
            &investigation,
            snapshot(),
        )
        .await
        .unwrap();
        let mut revised = snapshot();
        revised.graph.captured_at = "2026-01-02T00:00:00Z".to_owned();
        let second = capture_schema_diagram(
            storage.pool(),
            storage.data_dir(),
            &workspace,
            &investigation,
            revised,
        )
        .await
        .unwrap();
        assert_ne!(first.id, second.id);
        assert_ne!(first.content_hash, second.content_hash);
        assert_eq!(first.evidence_type, EvidenceType::RelationshipMetadata);
        let report = check_integrity(
            storage.pool(),
            storage.data_dir(),
            &workspace,
            &first.id,
            false,
        )
        .await
        .unwrap();
        assert_eq!(
            report.expected_hash.as_deref(),
            Some(first.content_hash.as_str())
        );
        assert_eq!(report.actual_hash, report.expected_hash);
        let (_, envelope) =
            load_envelope(storage.pool(), storage.data_dir(), &workspace, &first.id)
                .await
                .unwrap();
        assert_eq!(envelope["provenance"]["engine"], "postgresql");
        assert_eq!(
            envelope["provenance"]["metadataCapturedAt"],
            "2026-01-01T00:00:00Z"
        );
        assert!(
            capture_schema_diagram(
                storage.pool(),
                storage.data_dir(),
                "wrong-workspace",
                &investigation,
                snapshot()
            )
            .await
            .is_err()
        );
    }

    #[test]
    fn sha256_matches_known_digest() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn canonical_bytes_are_deterministic_and_compact() {
        let content = serde_json::json!({"b": 2, "a": 1});
        assert_eq!(
            String::from_utf8(canonical_bytes(&content).unwrap()).unwrap(),
            r#"{"a":1,"b":2}"#
        );
    }

    #[tokio::test]
    async fn capture_verify_tamper_and_missing() {
        let (dir, storage, workspace, investigation) = fixture().await;
        let data_dir = dir.path();
        let item = capture_query_result(
            storage.pool(),
            data_dir,
            &workspace,
            CaptureQueryInput {
                investigation_id: investigation.clone(),
                connection_id: "conn-1".to_owned(),
                database: Some("synthetic".to_owned()),
                schema: Some("public".to_owned()),
                query_execution_id: Some("exec-1".to_owned()),
                title: "Duplicate payments".to_owned(),
                description: "Selected rows".to_owned(),
                sensitivity: Sensitivity::Confidential,
                columns: vec![column("id", "int8"), column("name", "text")],
                rows: vec![vec![
                    DbValue::integer("9007199254740993"),
                    DbValue::text("Alice"),
                ]],
                truncated: false,
            },
        )
        .await
        .unwrap();
        assert!(item.reference.starts_with("RB-EV-"));
        assert_eq!(item.last_integrity_status, IntegrityStatus::Verified);

        let report = check_integrity(storage.pool(), data_dir, &workspace, &item.id, false)
            .await
            .unwrap();
        assert_eq!(report.status, IntegrityStatus::Verified);

        let relative: String =
            sqlx::query_scalar("SELECT relative_path FROM evidence_contents WHERE evidence_id=?")
                .bind(&item.id)
                .fetch_one(storage.pool())
                .await
                .unwrap();
        let path = resolve_managed(data_dir, &relative).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.extend_from_slice(b" ");
        std::fs::write(&path, bytes).unwrap();
        let report = check_integrity(storage.pool(), data_dir, &workspace, &item.id, false)
            .await
            .unwrap();
        assert_eq!(report.status, IntegrityStatus::Modified);

        std::fs::remove_file(&path).unwrap();
        let report = check_integrity(storage.pool(), data_dir, &workspace, &item.id, false)
            .await
            .unwrap();
        assert_eq!(report.status, IntegrityStatus::Missing);

        let preview = preview(storage.pool(), data_dir, &workspace, &item.id).await;
        assert!(preview.is_err());
    }

    #[tokio::test]
    async fn redaction_creates_new_derived_item_without_original_data() {
        let (dir, storage, workspace, investigation) = fixture().await;
        let data_dir = dir.path();
        let item = capture_query_result(
            storage.pool(),
            data_dir,
            &workspace,
            CaptureQueryInput {
                investigation_id: investigation,
                connection_id: "conn-1".to_owned(),
                database: Some("synthetic".to_owned()),
                schema: None,
                query_execution_id: None,
                title: "Customer rows".to_owned(),
                description: String::new(),
                sensitivity: Sensitivity::Restricted,
                columns: vec![
                    column("id", "int8"),
                    column("email", "text"),
                    column("password_hash", "text"),
                ],
                rows: vec![vec![
                    DbValue::integer("1"),
                    DbValue::text("secret@example.com"),
                    DbValue::text("hunter2"),
                ]],
                truncated: false,
            },
        )
        .await
        .unwrap();
        let suggestions = sensitivity_suggestions(&[
            "email".to_owned(),
            "password_hash".to_owned(),
            "id".to_owned(),
        ]);
        assert_eq!(suggestions.len(), 2);

        let spec = RedactionSpec {
            remove_columns: vec!["password_hash".to_owned()],
            mask_columns: vec!["email".to_owned()],
            exclude_rows: vec![],
            replace_text: vec![],
        };
        let preview_result =
            redaction_preview(storage.pool(), data_dir, &workspace, &item.id, &spec)
                .await
                .unwrap();
        assert_eq!(
            preview_result.summary.removed_columns,
            vec!["password_hash"]
        );
        assert!(!preview_result.content.to_string().contains("hunter2"));
        assert!(
            !preview_result
                .content
                .to_string()
                .contains("secret@example.com")
        );

        let derived = redact_evidence(
            storage.pool(),
            data_dir,
            &workspace,
            &item.id,
            &spec,
            "Customer rows (redacted)".to_owned(),
            "Redacted copy".to_owned(),
            Sensitivity::Confidential,
        )
        .await
        .unwrap();
        assert_ne!(derived.id, item.id);
        assert_eq!(derived.derived_from.as_deref(), Some(item.id.as_str()));
        assert_eq!(derived.redaction_status, RedactionStatus::Redacted);
        assert_ne!(derived.content_hash, item.content_hash);

        let original = get_item(storage.pool(), &workspace, &item.id)
            .await
            .unwrap();
        assert_eq!(original.content_hash, item.content_hash);
        let original_preview = preview(storage.pool(), data_dir, &workspace, &item.id)
            .await
            .unwrap();
        assert!(
            original_preview
                .json
                .unwrap()
                .to_string()
                .contains("hunter2")
        );
        let derived_preview = preview(storage.pool(), data_dir, &workspace, &derived.id)
            .await
            .unwrap();
        let text = derived_preview.json.unwrap().to_string();
        assert!(!text.contains("hunter2"));
        assert!(!text.contains("secret@example.com"));
        assert!(text.contains("[REDACTED]"));
    }

    #[tokio::test]
    async fn attachment_capture_and_redaction_guard() {
        let (dir, storage, workspace, investigation) = fixture().await;
        let data_dir = dir.path();
        let source = dir.path().join("supporting-log.txt");
        std::fs::write(&source, b"log line one\n").unwrap();
        let item = capture_attachment_file(
            storage.pool(),
            data_dir,
            &workspace,
            AttachmentInput {
                investigation_id: investigation,
                title: "Application log".to_owned(),
                description: "Relevant log excerpt".to_owned(),
                sensitivity: Sensitivity::Internal,
            },
            &source,
        )
        .await
        .unwrap();
        assert_eq!(item.evidence_type, EvidenceType::Attachment);
        let preview_result = preview(storage.pool(), data_dir, &workspace, &item.id)
            .await
            .unwrap();
        assert!(preview_result.text.unwrap().contains("log line one"));

        let err = redact_evidence(
            storage.pool(),
            data_dir,
            &workspace,
            &item.id,
            &RedactionSpec::default(),
            "x".to_owned(),
            String::new(),
            Sensitivity::Internal,
        )
        .await;
        assert!(err.is_err());
    }

    #[tokio::test]
    async fn linking_finding_keeps_history_after_delete() {
        let (dir, storage, workspace, investigation) = fixture().await;
        let data_dir = dir.path();
        let item = capture_query_result(
            storage.pool(),
            data_dir,
            &workspace,
            CaptureQueryInput {
                investigation_id: investigation.clone(),
                connection_id: "conn-1".to_owned(),
                database: None,
                schema: None,
                query_execution_id: None,
                title: "Rows".to_owned(),
                description: String::new(),
                sensitivity: Sensitivity::Unclassified,
                columns: vec![column("id", "int8")],
                rows: vec![vec![DbValue::integer("7")]],
                truncated: false,
            },
        )
        .await
        .unwrap();
        let finding_id = crate::features::investigations::save_entry(
            storage.pool(),
            &workspace,
            &investigation,
            None,
            crate::features::investigations::EntryBody::Finding {
                title: "Duplicate payment confirmed".to_owned(),
                description: "Two rows share a reference".to_owned(),
                severity: "high".to_owned(),
                status: "observation".to_owned(),
                references: vec![],
            },
            false,
        )
        .await
        .unwrap();
        link_finding(
            storage.pool(),
            &workspace,
            &item.id,
            &investigation,
            &finding_id,
        )
        .await
        .unwrap();
        let links = references(storage.pool(), &workspace, &item.id)
            .await
            .unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].finding_id.as_deref(), Some(finding_id.as_str()));

        delete_evidence(storage.pool(), data_dir, &workspace, &item.id)
            .await
            .unwrap();
        assert!(
            list(storage.pool(), &workspace, EvidenceFilter::default(),)
                .await
                .unwrap()
                .rows
                .is_empty()
        );
        let links = references(storage.pool(), &workspace, &item.id)
            .await
            .unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].integrity_status, IntegrityStatus::Missing);
        let detail = detail(storage.pool(), data_dir, &workspace, &item.id)
            .await
            .unwrap();
        assert_eq!(detail.integrity.status, IntegrityStatus::Missing);
    }
}
