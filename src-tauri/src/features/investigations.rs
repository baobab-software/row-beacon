use crate::core::errors::{AppError, AppResult};
use crate::database::metadata::{ConstraintKind, TableStructure};
use crate::database::values::DbValue;
use crate::features::query_library::timestamp;
use serde::{Deserialize, Serialize};
use sqlx::{Row, Sqlite, SqlitePool, Transaction};

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Open,
    InProgress,
    OnHold,
    Resolved,
    Archived,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in_progress",
            Self::OnHold => "on_hold",
            Self::Resolved => "resolved",
            Self::Archived => "archived",
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    Medium,
    High,
    Critical,
}
impl Priority {
    fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvestigationInput {
    pub id: Option<String>,
    pub connection_id: Option<String>,
    pub title: String,
    pub description: String,
    pub objective: String,
    pub status: Status,
    pub priority: Priority,
    pub category: String,
    pub tags: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Investigation {
    pub id: String,
    pub reference: String,
    pub connection_id: Option<String>,
    pub connection_name: Option<String>,
    pub environment: Option<String>,
    pub title: String,
    pub description: String,
    pub objective: String,
    pub status: String,
    pub priority: String,
    pub category: String,
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    pub resolved_at: Option<String>,
    pub archived_at: Option<String>,
    pub finding_count: i64,
}

const SELECT: &str = "SELECT i.*, c.name AS connection_name, c.environment,
    (SELECT count(*) FROM investigation_entries e WHERE e.investigation_id=i.id AND kind='finding') AS finding_count
    FROM investigations i LEFT JOIN connections c ON c.id=i.connection_id";

fn investigation(row: sqlx::sqlite::SqliteRow) -> AppResult<Investigation> {
    let id: String = row.get("id");
    Ok(Investigation {
        reference: format!("INV-{}", id.replace('-', "").to_uppercase()),
        id,
        connection_id: row.get("connection_id"),
        connection_name: row.get("connection_name"),
        environment: row.get("environment"),
        title: row.get("title"),
        description: row.get("description"),
        objective: row.get("objective"),
        status: row.get("status"),
        priority: row.get("priority"),
        category: row.get("category"),
        tags: serde_json::from_str(row.get("tags")).map_err(|_| AppError::storage())?,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        resolved_at: row.get("resolved_at"),
        archived_at: row.get("archived_at"),
        finding_count: row.get("finding_count"),
    })
}

pub async fn list(
    pool: &SqlitePool,
    workspace: &str,
    offset: u32,
) -> AppResult<Vec<Investigation>> {
    sqlx::query(&format!(
        "{SELECT} WHERE i.workspace_id=? ORDER BY i.updated_at DESC,i.id LIMIT 100 OFFSET ?"
    ))
    .bind(workspace)
    .bind(offset)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())?
    .into_iter()
    .map(investigation)
    .collect()
}

pub async fn get(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<Investigation> {
    let row = sqlx::query(&format!("{SELECT} WHERE i.workspace_id=? AND i.id=?"))
        .bind(workspace)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("Investigation unavailable in this workspace."))?;
    investigation(row)
}

pub async fn save(
    pool: &SqlitePool,
    workspace: &str,
    input: InvestigationInput,
) -> AppResult<Investigation> {
    if input.title.trim().is_empty()
        || input.title.len() > 160
        || input.objective.len() > 4096
        || input.description.len() > 8192
        || input.category.is_empty()
        || input.category.len() > 100
        || input.tags.len() > 20
        || input.tags.iter().any(|tag| tag.len() > 60)
    {
        return Err(AppError::validation(
            "Enter a title and keep the investigation fields within their limits.",
        ));
    }
    let now = timestamp();
    let id = input.id.clone().unwrap_or_else(uuid);
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    if let Some(connection) = &input.connection_id {
        let allowed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM connections WHERE id=? AND workspace_id=? AND engine='postgresql' AND read_only=1)")
            .bind(connection).bind(workspace).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?;
        if !allowed {
            return Err(AppError::validation(
                "Select a read-only PostgreSQL connection in this workspace.",
            ));
        }
    }
    let tags = serde_json::to_string(&input.tags).map_err(|_| AppError::storage())?;
    let status = input.status.as_str();
    let changed = if input.id.is_some() {
        let old: Option<String> =
            sqlx::query_scalar("SELECT status FROM investigations WHERE id=? AND workspace_id=?")
                .bind(&id)
                .bind(workspace)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| AppError::storage())?;
        let old = old
            .ok_or_else(|| AppError::validation("Investigation unavailable in this workspace."))?;
        sqlx::query("UPDATE investigations SET connection_id=?,title=?,description=?,objective=?,status=?,priority=?,category=?,tags=?,
            updated_at=?,resolved_at=CASE WHEN ?='resolved' THEN coalesce(resolved_at,?) ELSE resolved_at END,
            archived_at=CASE WHEN ?='archived' THEN coalesce(archived_at,?) ELSE NULL END WHERE id=? AND workspace_id=?")
            .bind(input.connection_id).bind(input.title.trim()).bind(input.description).bind(input.objective)
            .bind(status).bind(input.priority.as_str()).bind(input.category).bind(tags).bind(&now)
            .bind(status).bind(&now).bind(status).bind(&now).bind(&id).bind(workspace)
            .execute(&mut *tx).await.map_err(|_| AppError::storage())?;
        if old == status {
            "Investigation updated".to_owned()
        } else {
            format!("Status changed to {}", status.replace('_', " "))
        }
    } else {
        insert_investigation(&mut tx, &id, workspace, input, &now, &tags).await?;
        "Investigation created".to_owned()
    };
    activity(&mut tx, &id, &changed, &now).await?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    get(pool, workspace, &id).await
}

async fn insert_investigation(
    tx: &mut Transaction<'_, Sqlite>,
    id: &str,
    workspace: &str,
    input: InvestigationInput,
    now: &str,
    tags: &str,
) -> AppResult<()> {
    let status = input.status.as_str();
    sqlx::query("INSERT INTO investigations VALUES(?,?,?,?,?,?,?,?,?,?,?, ?,?,?)")
        .bind(id)
        .bind(workspace)
        .bind(input.connection_id)
        .bind(input.title.trim())
        .bind(input.description)
        .bind(input.objective)
        .bind(status)
        .bind(input.priority.as_str())
        .bind(input.category)
        .bind(tags)
        .bind(now)
        .bind(now)
        .bind((input.status == Status::Resolved).then_some(now))
        .bind((input.status == Status::Archived).then_some(now))
        .execute(&mut **tx)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn associate_automation_run(
    pool: &SqlitePool,
    workspace: &str,
    case: &str,
    run: &str,
    connection: &str,
    create: Option<InvestigationInput>,
) -> AppResult<()> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let active: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM investigations WHERE id=? AND workspace_id=? AND connection_id=? AND status<>'archived')")
        .bind(case).bind(workspace).bind(connection).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?;
    if !active {
        let input = create.ok_or_else(|| {
            AppError::validation("This investigation is unavailable on the approved connection.")
        })?;
        let now = timestamp();
        insert_investigation(&mut tx, case, workspace, input, &now, "[]").await?;
        activity(&mut tx, case, "Investigation created by automation", &now).await?;
    }
    sqlx::query("UPDATE verification_runs SET investigation_id=? WHERE workspace_id=? AND investigation_id IS NULL AND automation_run_id=?")
        .bind(case).bind(workspace).bind(run).execute(&mut *tx).await.map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())
}

pub async fn open_automation_case(
    pool: &SqlitePool,
    workspace: &str,
    incident: &str,
    automation_run: &str,
    input: InvestigationInput,
) -> AppResult<Option<String>> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let row = sqlx::query("SELECT investigation_id,connection_id,status FROM automation_incidents WHERE id=? AND workspace_id=?")
        .bind(incident).bind(workspace).fetch_optional(&mut *tx).await.map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("This incident is unavailable for investigation."))?;
    if row.get::<String, _>("status") == "dismissed" {
        return Ok(None);
    }
    let connection: String = row.get("connection_id");
    if input.connection_id.as_deref() != Some(connection.as_str()) {
        return Err(AppError::validation(
            "Use the incident's approved connection.",
        ));
    }
    let allowed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM connections WHERE id=? AND workspace_id=? AND engine='postgresql' AND read_only=1)")
        .bind(&connection).bind(workspace).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?;
    if !allowed {
        return Err(AppError::validation("Select a saved read-only connection."));
    }
    let id = if let Some(existing) = row.get::<Option<String>, _>("investigation_id") {
        existing
    } else {
        let id = uuid();
        let now = timestamp();
        insert_investigation(&mut tx, &id, workspace, input, &now, "[]").await?;
        activity(&mut tx, &id, "Investigation created by automation", &now).await?;
        sqlx::query(
            "UPDATE automation_incidents SET investigation_id=? WHERE id=? AND workspace_id=?",
        )
        .bind(&id)
        .bind(incident)
        .bind(workspace)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
        id
    };
    sqlx::query("UPDATE verification_runs SET investigation_id=? WHERE workspace_id=? AND investigation_id IS NULL
        AND id IN (SELECT verification_run FROM automation_occurrences WHERE incident_id=? AND run_id=?)")
        .bind(&id).bind(workspace).bind(incident).bind(automation_run).execute(&mut *tx).await.map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(Some(id))
}

pub async fn remove(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<()> {
    let mut tx = pool.begin().await.map_err(|_| AppError::storage())?;
    sqlx::query("DELETE FROM investigation_finding_references WHERE finding_id IN
        (SELECT e.id FROM investigation_entries e JOIN investigations i ON i.id=e.investigation_id WHERE i.id=? AND i.workspace_id=?)")
        .bind(id).bind(workspace).execute(&mut *tx).await.map_err(|_| AppError::storage())?;
    sqlx::query("DELETE FROM investigations WHERE id=? AND workspace_id=?")
        .bind(id)
        .bind(workspace)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(())
}

fn uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecordRef {
    pub connection_id: String,
    pub database: String,
    pub schema: String,
    pub table: String,
    pub key: Vec<KeyPart>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct KeyPart {
    pub column: String,
    pub value: String,
}

pub fn key_columns(structure: &TableStructure) -> Option<&[String]> {
    structure
        .constraints
        .iter()
        .find(|constraint| constraint.kind == ConstraintKind::PrimaryKey)
        .or_else(|| {
            structure.constraints.iter().find(|constraint| {
                constraint.kind == ConstraintKind::Unique
                    && !constraint.columns.is_empty()
                    && constraint.columns.iter().all(|name| {
                        structure
                            .columns
                            .iter()
                            .any(|col| &col.name == name && !col.nullable)
                    })
            })
        })
        .map(|constraint| constraint.columns.as_slice())
}

pub fn exact_value(value: &DbValue) -> Option<String> {
    match value {
        DbValue::Integer { .. }
        | DbValue::Decimal { .. }
        | DbValue::Uuid { .. }
        | DbValue::Bool { .. }
        | DbValue::Date { .. }
        | DbValue::Timestamp { .. }
        | DbValue::Text {
            truncated: false, ..
        } => value.to_plain_text().filter(|value| value.len() <= 4096),
        _ => None,
    }
}

#[derive(Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum EntryBody {
    Activity {
        message: String,
    },
    Note {
        text: String,
    },
    Bookmark {
        record: RecordRef,
        notes: String,
    },
    QueryBookmark {
        query_id: String,
        name: String,
        execution_id: String,
    },
    Finding {
        title: String,
        description: String,
        severity: String,
        status: String,
        references: Vec<String>,
    },
    Query {
        name: String,
        execution_id: String,
        connection_id: String,
        database: String,
        schema: Option<String>,
        sql: String,
        elapsed_ms: u64,
        status: String,
        rows: usize,
        columns: Vec<crate::database::values::ColumnMeta>,
    },
}

impl EntryBody {
    fn kind(&self) -> &'static str {
        match self {
            Self::Activity { .. } => "activity",
            Self::Note { .. } => "note",
            Self::Bookmark { .. } | Self::QueryBookmark { .. } => "bookmark",
            Self::Finding { .. } => "finding",
            Self::Query { .. } => "query",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub body: EntryBody,
    pub created_at: String,
    pub updated_at: String,
}

pub async fn entries(
    pool: &SqlitePool,
    workspace: &str,
    id: &str,
    kind: &str,
    offset: u32,
) -> AppResult<Vec<Entry>> {
    let rows = sqlx::query("SELECT e.* FROM investigation_entries e JOIN investigations i ON i.id=e.investigation_id
        WHERE i.workspace_id=? AND i.id=? AND e.kind=? ORDER BY e.created_at DESC,e.id LIMIT 100 OFFSET ?")
        .bind(workspace).bind(id).bind(kind).bind(offset).fetch_all(pool).await.map_err(|_| AppError::storage())?;
    rows.into_iter()
        .map(|row| {
            Ok(Entry {
                id: row.get("id"),
                body: serde_json::from_str(row.get("body")).map_err(|_| AppError::storage())?,
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
            })
        })
        .collect()
}

async fn activity(
    tx: &mut Transaction<'_, Sqlite>,
    id: &str,
    message: &str,
    now: &str,
) -> AppResult<()> {
    let body = serde_json::to_string(&EntryBody::Activity {
        message: message.to_owned(),
    })
    .map_err(|_| AppError::storage())?;
    sqlx::query("INSERT INTO investigation_entries VALUES(?,?,'activity',?,?,?)")
        .bind(uuid())
        .bind(id)
        .bind(body)
        .bind(now)
        .bind(now)
        .execute(&mut **tx)
        .await
        .map_err(|_| AppError::storage())?;
    sqlx::query("DELETE FROM investigation_entries WHERE id IN (SELECT id FROM investigation_entries
        WHERE investigation_id=? AND kind='activity' ORDER BY created_at DESC,id DESC LIMIT -1 OFFSET 2000)")
        .bind(id).execute(&mut **tx).await.map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn save_entry(
    pool: &SqlitePool,
    workspace: &str,
    case: &str,
    id: Option<String>,
    body: EntryBody,
    verify: bool,
) -> AppResult<String> {
    let identity = id.map_or(EntryIdentity::New, EntryIdentity::Existing);
    save_entry_with_identity(pool, workspace, case, identity, body, verify).await
}

enum EntryIdentity {
    New,
    Existing(String),
    Automation(String),
}

pub async fn save_automation_entry(
    pool: &SqlitePool,
    workspace: &str,
    case: &str,
    id: String,
    body: EntryBody,
) -> AppResult<String> {
    save_entry_with_identity(
        pool,
        workspace,
        case,
        EntryIdentity::Automation(id),
        body,
        false,
    )
    .await
}

async fn save_entry_with_identity(
    pool: &SqlitePool,
    workspace: &str,
    case: &str,
    identity: EntryIdentity,
    body: EntryBody,
    verify: bool,
) -> AppResult<String> {
    let payload = serde_json::to_string(&body).map_err(|_| AppError::storage())?;
    if payload.len() > 32768 {
        return Err(AppError::validation(
            "The investigation entry is too large.",
        ));
    }
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let active: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM investigations WHERE id=? AND workspace_id=? AND status<>'archived')")
        .bind(case).bind(workspace).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?;
    if !active {
        return Err(AppError::validation(
            "Open an active investigation to save entries.",
        ));
    }
    if let EntryBody::QueryBookmark { query_id, .. } = &body {
        let found: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM investigation_entries WHERE investigation_id=? AND kind='query' AND id=?)"
        ).bind(case).bind(query_id).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?;
        if !found {
            return Err(AppError::validation("The execution is unavailable."));
        }
    }
    let now = timestamp();
    let kind = body.kind();
    let updating = matches!(&identity, EntryIdentity::Existing(_));
    let id = match identity {
        EntryIdentity::New => uuid(),
        EntryIdentity::Existing(id) => id,
        EntryIdentity::Automation(id) => {
            let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM investigation_entries WHERE id=? AND investigation_id=? AND kind=?)")
                .bind(&id).bind(case).bind(kind).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?;
            if exists {
                return Ok(id);
            }
            id
        }
    };
    if updating {
        let result = sqlx::query("UPDATE investigation_entries SET body=?,updated_at=? WHERE id=? AND investigation_id=? AND kind=?")
            .bind(&payload).bind(&now).bind(&id).bind(case).bind(kind).execute(&mut *tx).await.map_err(|_| AppError::storage())?;
        if result.rows_affected() != 1 {
            return Err(AppError::validation("Investigation entry unavailable."));
        }
    } else {
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM investigation_entries WHERE investigation_id=? AND kind=?",
        )
        .bind(case)
        .bind(kind)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
        if count >= 1000 {
            return Err(AppError::validation(
                "Delete unused entries before adding more.",
            ));
        }
        sqlx::query("INSERT INTO investigation_entries VALUES(?,?,?,?,?,?)")
            .bind(&id)
            .bind(case)
            .bind(kind)
            .bind(&payload)
            .bind(&now)
            .bind(&now)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    }
    let mut message = if updating {
        format!("{kind} updated")
    } else {
        format!("{kind} added")
    };
    if let EntryBody::Finding {
        title,
        severity,
        status,
        references,
        ..
    } = &body
    {
        if title.trim().is_empty()
            || title.len() > 160
            || !matches!(
                severity.as_str(),
                "informational" | "low" | "medium" | "high" | "critical"
            )
            || !matches!(
                status.as_str(),
                "observation" | "under_review" | "verified" | "rejected"
            )
            || references.len() > 30
        {
            return Err(AppError::validation("Enter valid finding details."));
        }
        if status == "verified" {
            if !verify || references.is_empty() {
                return Err(AppError::validation(
                    "Verify explicitly and attach supporting evidence.",
                ));
            }
            message = "Finding verified".to_owned();
        }
        sqlx::query("DELETE FROM investigation_finding_references WHERE finding_id=?")
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
        for reference in references {
            let result = sqlx::query("INSERT OR IGNORE INTO investigation_finding_references
                SELECT ?, id FROM investigation_entries WHERE id=? AND investigation_id=? AND kind IN ('query','bookmark','note')")
                .bind(&id).bind(reference).bind(case).execute(&mut *tx).await.map_err(|_| AppError::storage())?;
            if result.rows_affected() != 1 {
                return Err(AppError::validation(
                    "Choose distinct references from this investigation.",
                ));
            }
        }
    }
    activity(&mut tx, case, &message, &now).await?;
    sqlx::query("UPDATE investigations SET updated_at=? WHERE id=?")
        .bind(&now)
        .bind(case)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(id)
}

pub async fn delete_entry(
    pool: &SqlitePool,
    workspace: &str,
    case: &str,
    id: &str,
) -> AppResult<()> {
    let mut tx = pool.begin().await.map_err(|_| AppError::storage())?;
    let result = sqlx::query("DELETE FROM investigation_entries WHERE id=? AND investigation_id=? AND kind<>'activity'
        AND investigation_id IN (SELECT id FROM investigations WHERE workspace_id=? AND status<>'archived')
        AND NOT EXISTS (SELECT 1 FROM investigation_entries AS bookmark WHERE bookmark.investigation_id=?
          AND bookmark.kind='bookmark' AND json_extract(bookmark.body,'$.queryId')=?)")
        .bind(id).bind(case).bind(workspace).bind(case).bind(id).execute(&mut *tx).await
        .map_err(|_| AppError::validation("Remove supporting links before deleting this entry."))?;
    if result.rows_affected() != 1 {
        return Err(AppError::validation("Investigation entry unavailable."));
    }
    let now = timestamp();
    activity(&mut tx, case, "Investigation entry removed", &now).await?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(())
}

pub(crate) async fn append_verification_evidence(
    tx: &mut Transaction<'_, Sqlite>,
    case: &str,
    body: EntryBody,
) -> AppResult<String> {
    let kind = body.kind();
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM investigation_entries WHERE investigation_id=? AND kind=?",
    )
    .bind(case)
    .bind(kind)
    .fetch_one(&mut **tx)
    .await
    .map_err(|_| AppError::storage())?;
    if count >= 1000 {
        return Err(AppError::validation(
            "Delete unused investigation entries before adding more evidence.",
        ));
    }
    let id = uuid();
    let now = timestamp();
    let payload = serde_json::to_string(&body).map_err(|_| AppError::storage())?;
    sqlx::query("INSERT INTO investigation_entries VALUES(?,?,?,?,?,?)")
        .bind(&id)
        .bind(case)
        .bind(kind)
        .bind(payload)
        .bind(&now)
        .bind(&now)
        .execute(&mut **tx)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(id)
}

pub(crate) async fn record_anomaly_activity(
    tx: &mut Transaction<'_, Sqlite>,
    case: &str,
    finding: bool,
) -> AppResult<()> {
    let now = timestamp();
    activity(
        tx,
        case,
        if finding {
            "Anomaly observation added"
        } else {
            "Anomaly run linked"
        },
        &now,
    )
    .await?;
    sqlx::query("UPDATE investigations SET updated_at=? WHERE id=?")
        .bind(now)
        .bind(case)
        .execute(&mut **tx)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(())
}

pub(crate) async fn record_verification_activity(
    tx: &mut Transaction<'_, Sqlite>,
    case: &str,
    finding: bool,
) -> AppResult<()> {
    let now = timestamp();
    activity(
        tx,
        case,
        if finding {
            "Verification observation added"
        } else {
            "Verification run linked"
        },
        &now,
    )
    .await?;
    sqlx::query("UPDATE investigations SET updated_at=? WHERE id=?")
        .bind(now)
        .bind(case)
        .execute(&mut **tx)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn resumes_and_requires_evidence_for_explicit_verification() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rowbeacon.db");
        let workspace = "00000000-0000-0000-0000-000000000001";
        let storage = crate::storage::Storage::open(&path).await.unwrap();
        let record = save(
            storage.pool(),
            workspace,
            InvestigationInput {
                id: None,
                connection_id: None,
                title: "Duplicate payment".to_owned(),
                description: String::new(),
                objective: "Check the invoice".to_owned(),
                status: Status::Open,
                priority: Priority::High,
                category: "Duplicate records".to_owned(),
                tags: vec![],
            },
        )
        .await
        .unwrap();
        let kind = |references| EntryBody::Finding {
            title: "Duplicate reference".to_owned(),
            description: "Two records".to_owned(),
            severity: "high".to_owned(),
            status: "verified".to_owned(),
            references,
        };
        assert!(
            save_entry(
                storage.pool(),
                workspace,
                &record.id,
                None,
                kind(vec![]),
                true
            )
            .await
            .is_err()
        );
        let note = save_entry(
            storage.pool(),
            workspace,
            &record.id,
            None,
            EntryBody::Note {
                text: "Compared against the synthetic ledger".to_owned(),
            },
            false,
        )
        .await
        .unwrap();
        assert!(
            save_entry(
                storage.pool(),
                workspace,
                &record.id,
                None,
                kind(vec![note.clone()]),
                false
            )
            .await
            .is_err()
        );
        let finding = save_entry(
            storage.pool(),
            workspace,
            &record.id,
            None,
            kind(vec![note.clone()]),
            true,
        )
        .await
        .unwrap();
        assert!(
            delete_entry(storage.pool(), workspace, &record.id, &note)
                .await
                .is_err()
        );
        storage.close().await;
        let storage = crate::storage::Storage::open(&path).await.unwrap();
        assert!(
            get(storage.pool(), "wrong workspace", &record.id)
                .await
                .is_err()
        );
        assert_eq!(
            get(storage.pool(), workspace, &record.id)
                .await
                .unwrap()
                .finding_count,
            1
        );
        assert_eq!(
            entries(storage.pool(), workspace, &record.id, "finding", 0)
                .await
                .unwrap()[0]
                .id,
            finding
        );
        assert!(
            !entries(storage.pool(), workspace, &record.id, "activity", 0)
                .await
                .unwrap()
                .is_empty()
        );
        remove(storage.pool(), workspace, &record.id).await.unwrap();
        assert!(get(storage.pool(), workspace, &record.id).await.is_err());
    }
}
