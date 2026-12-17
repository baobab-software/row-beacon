use super::model::{Definition, IncidentStatus, Playbook, Recurrence, RuleResult, Severity};
use crate::core::errors::{AppError, AppResult};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{Row, SqlitePool, sqlite::SqliteRow};

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub fn effect_id(parts: &[&str]) -> AppResult<String> {
    let digest = crate::features::evidence::sha256_hex(encode(&parts)?.as_bytes());
    Ok(uuid::Uuid::parse_str(&digest[..32])
        .map_err(|_| AppError::internal())?
        .to_string())
}
pub fn db(_: sqlx::Error) -> AppError {
    AppError::storage()
}
pub fn encode(value: &impl Serialize) -> AppResult<String> {
    serde_json::to_string(value).map_err(|_| AppError::storage())
}

const SELECT: &str = "SELECT p.*,v.version,v.definition,a.scope_hash FROM automation_playbooks p
    JOIN automation_versions v ON v.playbook_id=p.id
    LEFT JOIN automation_approvals a ON a.playbook_id=v.playbook_id AND a.version=v.version";

fn playbook(row: SqliteRow) -> AppResult<Playbook> {
    Ok(Playbook {
        id: row.get("id"),
        version: row.get("version"),
        state: row.get("state"),
        approved: row.get::<Option<String>, _>("scope_hash").is_some(),
        definition: serde_json::from_str(row.get("definition")).map_err(|_| AppError::storage())?,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

pub async fn playbooks(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<Playbook>> {
    sqlx::query(&format!("{SELECT} WHERE p.workspace_id=? AND v.version=p.current_version ORDER BY p.updated_at DESC,p.id"))
        .bind(workspace).fetch_all(pool).await.map_err(db)?.into_iter().map(playbook).collect()
}

pub async fn get(
    pool: &SqlitePool,
    workspace: &str,
    key: &str,
    version: Option<i64>,
) -> AppResult<Playbook> {
    let row = sqlx::query(&format!(
        "{SELECT} WHERE p.workspace_id=? AND p.id=? AND v.version=coalesce(?,p.current_version)"
    ))
    .bind(workspace)
    .bind(key)
    .bind(version)
    .fetch_optional(pool)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::validation("This playbook version is unavailable."))?;
    playbook(row)
}

pub async fn versions(pool: &SqlitePool, workspace: &str, key: &str) -> AppResult<Vec<Playbook>> {
    sqlx::query(&format!(
        "{SELECT} WHERE p.workspace_id=? AND p.id=? ORDER BY v.version DESC"
    ))
    .bind(workspace)
    .bind(key)
    .fetch_all(pool)
    .await
    .map_err(db)?
    .into_iter()
    .map(playbook)
    .collect()
}

pub async fn save(
    pool: &SqlitePool,
    workspace: &str,
    editing: Option<(&str, i64)>,
    definition: Definition,
) -> AppResult<Playbook> {
    definition.validate()?;
    let text = encode(&definition)?;
    if text.len() > 64 * 1024 {
        return Err(AppError::validation("This playbook exceeds 64 KiB."));
    }
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(db)?;
    let valid: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM connections WHERE id=? AND workspace_id=? AND engine='postgresql' AND read_only=1)")
        .bind(&definition.connection_id).bind(workspace).fetch_one(&mut *tx).await.map_err(db)?;
    if !valid {
        return Err(AppError::validation(
            "Select a saved read-only PostgreSQL connection in this workspace.",
        ));
    }
    let (key, version) = if let Some((key, expected)) = editing {
        let updated = sqlx::query("UPDATE automation_playbooks SET current_version=current_version+1,updated_at=? WHERE id=? AND workspace_id=? AND current_version=? AND current_version<100 AND state<>'archived'")
            .bind(now()).bind(key).bind(workspace).bind(expected).execute(&mut *tx).await.map_err(db)?;
        if updated.rows_affected() != 1 {
            return Err(AppError::validation(
                "Reload this playbook before editing, or duplicate it to start another version history.",
            ));
        }
        sqlx::query("UPDATE automation_schedules SET state='needs_review' WHERE playbook_id=? AND state NOT IN ('disabled','completed')")
            .bind(key).execute(&mut *tx).await.map_err(db)?;
        (key.to_owned(), expected + 1)
    } else {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM automation_playbooks WHERE workspace_id=?")
                .bind(workspace)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if count >= 200 {
            return Err(AppError::validation(
                "The workspace has reached its playbook limit.",
            ));
        }
        let key = id();
        sqlx::query("INSERT INTO automation_playbooks VALUES(?,?,1,'disabled',?,?)")
            .bind(key.as_str())
            .bind(workspace)
            .bind(now())
            .bind(now())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        (key, 1)
    };
    sqlx::query("INSERT INTO automation_versions VALUES(?,?,?,?)")
        .bind(&key)
        .bind(version)
        .bind(text)
        .bind(now())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    get(pool, workspace, &key, Some(version)).await
}

pub async fn set_state(
    pool: &SqlitePool,
    workspace: &str,
    key: &str,
    state: &str,
) -> AppResult<()> {
    if !matches!(state, "enabled" | "disabled" | "archived" | "delete") {
        return Err(AppError::validation("Invalid playbook action."));
    }
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(db)?;
    let changed = if state == "delete" {
        sqlx::query("DELETE FROM automation_playbooks WHERE id=? AND workspace_id=? AND NOT EXISTS(SELECT 1 FROM automation_runs WHERE playbook_id=?)")
            .bind(key).bind(workspace).bind(key).execute(&mut *tx).await.map_err(db)?
    } else {
        sqlx::query(
            "UPDATE automation_playbooks SET state=?,updated_at=? WHERE id=? AND workspace_id=?",
        )
        .bind(state)
        .bind(now())
        .bind(key)
        .bind(workspace)
        .execute(&mut *tx)
        .await
        .map_err(db)?
    };
    if changed.rows_affected() == 0 {
        return Err(AppError::validation(
            "This playbook is unavailable or has execution history. Archive it to retain history.",
        ));
    }
    if matches!(state, "disabled" | "archived") {
        sqlx::query("UPDATE automation_schedules SET state='paused' WHERE playbook_id=? AND state='enabled'")
            .bind(key).execute(&mut *tx).await.map_err(db)?;
    }
    tx.commit().await.map_err(db)
}

pub async fn approve(
    pool: &SqlitePool,
    workspace: &str,
    item: &Playbook,
    scope: &str,
) -> AppResult<()> {
    let affected = sqlx::query("INSERT INTO automation_approvals SELECT id,current_version,?,? FROM automation_playbooks WHERE id=? AND workspace_id=? AND current_version=? AND state<>'archived'
        ON CONFLICT(playbook_id,version) DO UPDATE SET scope_hash=excluded.scope_hash, approved_at=excluded.approved_at")
        .bind(scope).bind(now()).bind(&item.id).bind(workspace).bind(item.version).execute(pool).await.map_err(db)?;
    if affected.rows_affected() == 0 {
        return Err(AppError::validation(
            "Approve the current, active playbook version.",
        ));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub playbook_id: String,
    pub version: i64,
    pub connection_id: String,
    pub trigger: String,
    pub due_at: Option<i64>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub status: String,
    pub error_code: Option<String>,
}

pub async fn runs(pool: &SqlitePool, workspace: &str, offset: u32) -> AppResult<Vec<Run>> {
    Ok(sqlx::query("SELECT * FROM automation_runs WHERE workspace_id=? ORDER BY started_at DESC,id DESC LIMIT 50 OFFSET ?")
        .bind(workspace).bind(offset).fetch_all(pool).await.map_err(db)?.into_iter().map(|row| Run {
        id: row.get("id"),
        playbook_id: row.get("playbook_id"),
        version: row.get("version"),
        connection_id: row.get("connection_id"),
        trigger: row.get("trigger"),
        due_at: row.get("due_at"),
        started_at: row.get("started_at"),
        finished_at: row.get("finished_at"),
        status: row.get("status"),
        error_code: row.get("error_code"),
    }).collect())
}

pub async fn timeline(pool: &SqlitePool, workspace: &str, run: &str) -> AppResult<Vec<Value>> {
    let rows = sqlx::query("SELECT s.* FROM automation_step_runs s JOIN automation_runs r ON r.id=s.run_id WHERE r.workspace_id=? AND r.id=? ORDER BY s.position")
        .bind(workspace).bind(run).fetch_all(pool).await.map_err(db)?;
    rows.into_iter().map(|row| {
        let value: Option<String> = row.get("result");
        let value = value.map(|value| serde_json::from_str::<Value>(&value)).transpose().map_err(|_| AppError::storage())?;
        Ok(json!({"stepId":row.get::<String,_>("step_id"),"status":row.get::<String,_>("status"),"startedAt":row.get::<i64,_>("started_at"),
            "finishedAt":row.get::<i64,_>("finished_at"),"result":value,"errorCode":row.get::<Option<String>,_>("error_code"),"attempts":row.get::<i64,_>("attempts")}))
    }).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Incident {
    pub id: String,
    pub playbook_id: String,
    pub connection_id: String,
    pub rule_id: String,
    pub latest_run: String,
    pub verification_run: String,
    pub investigation_id: Option<String>,
    pub severity: String,
    pub status: String,
    pub title: String,
    pub first_detected: i64,
    pub last_detected: i64,
    pub occurrences: i64,
    pub note: String,
    pub resolved_at: Option<i64>,
    pub recurred_from: Option<String>,
}

pub async fn incidents(
    pool: &SqlitePool,
    workspace: &str,
    offset: u32,
) -> AppResult<Vec<Incident>> {
    Ok(sqlx::query("SELECT * FROM automation_incidents WHERE workspace_id=? ORDER BY last_detected DESC,id DESC LIMIT 50 OFFSET ?")
        .bind(workspace).bind(offset).fetch_all(pool).await.map_err(db)?.into_iter().map(|row| Incident {
        id: row.get("id"),
        playbook_id: row.get("playbook_id"),
        connection_id: row.get("connection_id"),
        rule_id: row.get("rule_id"),
        latest_run: row.get("latest_run"),
        verification_run: row.get("verification_run"),
        investigation_id: row.get("investigation_id"),
        severity: row.get("severity"),
        status: row.get("status"),
        title: row.get("title"),
        first_detected: row.get("first_detected"),
        last_detected: row.get("last_detected"),
        occurrences: row.get("occurrences"),
        note: row.get("note"),
        resolved_at: row.get("resolved_at"),
        recurred_from: row.get("recurred_from"),
    }).collect())
}

pub async fn update_incident(
    pool: &SqlitePool,
    workspace: &str,
    key: &str,
    status: IncidentStatus,
    severity: Severity,
    note: &str,
) -> AppResult<()> {
    if note.len() > 2_000 {
        return Err(AppError::validation(
            "Keep incident notes within 2,000 bytes.",
        ));
    }
    let resolution =
        matches!(status, IncidentStatus::Resolved | IncidentStatus::Dismissed).then(now);
    let changed = sqlx::query("UPDATE automation_incidents SET status=?,severity=?,note=?,resolved_at=? WHERE workspace_id=? AND id=?")
        .bind(status.as_str()).bind(severity.as_str()).bind(note).bind(resolution).bind(workspace).bind(key).execute(pool).await.map_err(db)?;
    if changed.rows_affected() != 1 {
        return Err(AppError::validation("This incident is unavailable."));
    }
    Ok(())
}

pub async fn detect(
    pool: &SqlitePool,
    workspace: &str,
    book: &Playbook,
    run: &str,
    step: &str,
    observation: &RuleResult,
    (severity, recurrence): (Severity, Option<Recurrence>),
) -> AppResult<String> {
    let group = crate::features::evidence::sha256_hex(
        &serde_json::to_vec(&(
            &book.id,
            &book.definition.connection_id,
            step,
            &observation.rule_id,
            &observation.scope,
        ))
        .map_err(|_| AppError::internal())?,
    );
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(db)?;
    let prior: Option<(String, String, String)> = sqlx::query_as("SELECT id,fingerprint,status FROM automation_incidents
        WHERE workspace_id=? AND coalesce(group_fingerprint,fingerprint)=? ORDER BY first_detected DESC,rowid DESC LIMIT 1")
        .bind(workspace).bind(&group).fetch_optional(&mut *tx).await.map_err(db)?;
    let (fingerprint, recurred_from) = match prior {
        Some((id, _, status))
            if status == "resolved" && recurrence == Some(Recurrence::LinkedIncident) =>
        {
            (effect_id(&[&group, &id])?, Some(id))
        }
        Some((_, fingerprint, _)) => (fingerprint, None),
        None => (group.clone(), None),
    };
    let key: String = sqlx::query_scalar("INSERT INTO automation_incidents (id,workspace_id,fingerprint,playbook_id,connection_id,rule_id,latest_run,
        verification_run,severity,status,title,first_detected,last_detected,occurrences,group_fingerprint,recurred_from) VALUES(?,?,?,?,?,?,?,?,?,'new','Verification needs review',?,?,0,?,?)
        ON CONFLICT(workspace_id,fingerprint) DO UPDATE SET last_detected=excluded.last_detected,latest_run=excluded.latest_run,
        verification_run=excluded.verification_run,status=CASE WHEN status='resolved' THEN 'new' ELSE status END,
        resolved_at=CASE WHEN status='resolved' THEN NULL ELSE resolved_at END RETURNING id")
        .bind(id()).bind(workspace).bind(fingerprint).bind(&book.id).bind(&book.definition.connection_id)
        .bind(&observation.rule_id).bind(run).bind(&observation.verification_id).bind(severity.as_str()).bind(now()).bind(now()).bind(group).bind(recurred_from)
        .fetch_one(&mut *tx).await.map_err(db)?;
    let added =
        sqlx::query("INSERT INTO automation_occurrences VALUES(?,?,?,?) ON CONFLICT DO NOTHING")
            .bind(&key)
            .bind(run)
            .bind(step)
            .bind(&observation.verification_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
    if added.rows_affected() == 1 {
        sqlx::query("UPDATE automation_incidents SET occurrences=occurrences+1 WHERE id=?")
            .bind(&key)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
    }
    tx.commit().await.map_err(db)?;
    Ok(key)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub id: String,
    pub run_id: Option<String>,
    pub incident_id: Option<String>,
    pub event: String,
    pub severity: String,
    pub created_at: i64,
    pub read_at: Option<i64>,
}

pub async fn notifications(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<Notification>> {
    Ok(sqlx::query("SELECT * FROM automation_notifications WHERE workspace_id=? ORDER BY created_at DESC,id DESC LIMIT 100")
        .bind(workspace).fetch_all(pool).await.map_err(db)?.into_iter().map(|row| Notification {
        id: row.get("id"),
        run_id: row.get("run_id"),
        incident_id: row.get("incident_id"),
        event: row.get("event"),
        severity: row.get("severity"),
        created_at: row.get("created_at"),
        read_at: row.get("read_at"),
    }).collect())
}

pub async fn mark_read(pool: &SqlitePool, workspace: &str, key: Option<&str>) -> AppResult<()> {
    sqlx::query("UPDATE automation_notifications SET read_at=? WHERE workspace_id=? AND read_at IS NULL AND (? IS NULL OR id=?)")
        .bind(now()).bind(workspace).bind(key).bind(key).execute(pool).await.map_err(db)?;
    Ok(())
}

pub async fn notify_incident(
    pool: &SqlitePool,
    workspace: &str,
    run: &str,
    incident: &str,
    cooldown: u32,
) -> AppResult<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(db)?;
    let raised = sqlx::query("INSERT OR IGNORE INTO automation_notifications (id,workspace_id,run_id,incident_id,event,severity,created_at)
        SELECT ?,?,?,id,'incident.detected',severity,? FROM automation_incidents i WHERE id=? AND workspace_id=? AND status<>'dismissed'
        AND NOT EXISTS (SELECT 1 FROM automation_notifications n WHERE n.incident_id=i.id AND n.event='incident.detected' AND n.created_at>?)")
        .bind(id()).bind(workspace).bind(run).bind(now()).bind(incident).bind(workspace).bind(now()-i64::from(cooldown))
        .execute(&mut *tx).await.map_err(db)?;
    if raised.rows_affected() == 1 {
        sqlx::query("WITH detection AS (SELECT id,severity,CASE WHEN occurrences=1 THEN 'incident.created' ELSE 'incident.updated' END AS event
                FROM automation_incidents WHERE id=? AND workspace_id=?)
            INSERT OR IGNORE INTO automation_notifications(id,workspace_id,run_id,incident_id,event,severity,created_at)
            SELECT ?,?,?,d.id,d.event,d.severity,? FROM detection d
            WHERE EXISTS(SELECT 1 FROM automation_notification_settings p JOIN json_each(p.events) e WHERE p.workspace_id=? AND p.desktop_enabled=1 AND e.value=d.event)
               OR EXISTS(SELECT 1 FROM automation_webhooks w JOIN json_each(w.events) e WHERE w.workspace_id=? AND w.enabled=1 AND e.value=d.event)")
            .bind(incident).bind(workspace).bind(id()).bind(workspace).bind(run).bind(now()).bind(workspace).bind(workspace)
            .execute(&mut *tx).await.map_err(db)?;
    }
    tx.commit().await.map_err(db)
}

pub async fn run_event(
    pool: &SqlitePool,
    workspace: &str,
    run: &str,
    event: &str,
) -> AppResult<()> {
    sqlx::query("INSERT INTO automation_notifications(id,workspace_id,run_id,event,severity,created_at)
        SELECT ?,?,?,?,'medium',? WHERE NOT EXISTS(SELECT 1 FROM automation_notifications WHERE workspace_id=? AND run_id=? AND event=?)")
        .bind(id()).bind(workspace).bind(run).bind(event).bind(now()).bind(workspace).bind(run).bind(event)
        .execute(pool).await.map_err(db)?;
    Ok(())
}

pub async fn paused(pool: &SqlitePool, workspace: &str) -> AppResult<bool> {
    Ok(
        sqlx::query_scalar("SELECT paused FROM automation_controls WHERE workspace_id=?")
            .bind(workspace)
            .fetch_optional(pool)
            .await
            .map_err(db)?
            .unwrap_or(false),
    )
}

pub async fn pause(pool: &SqlitePool, workspace: &str, paused: bool) -> AppResult<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(db)?;
    let changed=sqlx::query("INSERT INTO automation_controls VALUES(?,?) ON CONFLICT(workspace_id) DO UPDATE SET paused=excluded.paused WHERE paused<>excluded.paused")
        .bind(workspace).bind(paused).execute(&mut *tx).await.map_err(db)?;
    if paused && changed.rows_affected() == 1 {
        sqlx::query("INSERT INTO automation_notifications(id,workspace_id,event,severity,created_at) VALUES(?,?,'automation.paused','low',?)")
            .bind(id()).bind(workspace).bind(now()).execute(&mut *tx).await.map_err(db)?;
    }
    tx.commit().await.map_err(db)
}
