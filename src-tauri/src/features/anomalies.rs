//! Deterministic, explainable anomaly detection.
//!
//! An anomaly is an observation about a dataset, never a verified error. Every
//! observation states its method, observed value, expected threshold and, where
//! the dataset provides one, a record reference. Definitions and runs are
//! workspace scoped and bounded. Source database access is read-only and is
//! implemented by the database adapter.

use crate::core::errors::{AppError, AppResult};
use crate::database::query::validate_identifier;
use crate::features::query_library::timestamp;
use crate::features::verification::{
    RESULT_BYTE_LIMIT, SNAPSHOT_ROW_LIMIT, SnapshotData, SnapshotSpec,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::{BTreeMap, BTreeSet};

pub const OBSERVATION_LIMIT: usize = 50;
pub const RUN_TIMEOUT_MS: u32 = 15_000;
pub const MAX_DEFINITIONS: i64 = 200;
pub const MAX_RUNS: i64 = 1000;
const STALE_RUN_MINUTES: i64 = 10;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThresholdOperator {
    GreaterThan,
    LessThan,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OutlierStatistic {
    Iqr,
    ZScore,
    Mad,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum AnomalyMethod {
    Threshold {
        operator: ThresholdOperator,
        threshold: String,
    },
    RowCount {
        minimum: Option<u32>,
        maximum: Option<u32>,
    },
    NumericOutlier {
        statistic: OutlierStatistic,
        threshold: String,
    },
    StatusDistribution {
        expected: Vec<String>,
        minimum_share_percent: Option<String>,
    },
    SnapshotChange {
        baseline_snapshot_id: String,
        followup_snapshot_id: String,
        column: Option<String>,
        maximum_changed_records: u32,
        maximum_changed_percent: Option<String>,
    },
}

impl AnomalySpec {
    pub fn method_name(&self) -> &'static str {
        match self.method {
            AnomalyMethod::Threshold { .. } => "threshold",
            AnomalyMethod::RowCount { .. } => "row_count",
            AnomalyMethod::NumericOutlier { .. } => "numeric_outlier",
            AnomalyMethod::StatusDistribution { .. } => "status_distribution",
            AnomalyMethod::SnapshotChange { .. } => "snapshot_change",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AnomalySpec {
    pub name: String,
    pub description: String,
    pub connection_id: String,
    pub database: String,
    pub schema: String,
    pub table: String,
    #[serde(default)]
    pub key_column: Option<String>,
    #[serde(default)]
    pub column: Option<String>,
    pub method: AnomalyMethod,
    pub minimum_sample: u32,
}

fn decimal(value: &str, label: &str) -> AppResult<f64> {
    if value.is_empty()
        || value.len() > 80
        || value.contains('\0')
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'.'))
    {
        return Err(AppError::validation(format!(
            "Enter a finite decimal value for {label}."
        )));
    }
    let parsed = value
        .parse::<f64>()
        .map_err(|_| AppError::validation(format!("Enter a finite decimal value for {label}.")))?;
    if !parsed.is_finite() {
        return Err(AppError::validation(format!(
            "Enter a finite decimal value for {label}."
        )));
    }
    Ok(parsed)
}

fn required_identifier(value: &Option<String>, label: &str) -> AppResult<String> {
    let value = value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::validation(format!("Choose {label}.")))?;
    validate_identifier(value, label)?;
    Ok(value.to_owned())
}

pub fn validate(spec: &AnomalySpec) -> AppResult<()> {
    if spec.name.trim().is_empty()
        || spec.name.len() > 120
        || spec.description.len() > 3000
        || uuid::Uuid::parse_str(&spec.connection_id).is_err()
        || spec.minimum_sample > 1_000_000
    {
        return Err(AppError::validation(
            "Enter valid anomaly details and a connection.",
        ));
    }
    validate_identifier(&spec.database, "database")?;
    validate_identifier(&spec.schema, "schema")?;
    validate_identifier(&spec.table, "table")?;
    if let Some(column) = &spec.key_column {
        validate_identifier(column, "key")?;
    }
    if let Some(column) = &spec.column {
        validate_identifier(column, "column")?;
    }
    match &spec.method {
        AnomalyMethod::Threshold {
            operator: _,
            threshold,
        } => {
            required_identifier(&spec.column, "a numeric column")?;
            required_identifier(&spec.key_column, "a key column")?;
            decimal(threshold, "the threshold")?;
        }
        AnomalyMethod::RowCount { minimum, maximum } => {
            if minimum.is_none() && maximum.is_none() {
                return Err(AppError::validation(
                    "Enter a minimum or maximum expected row count.",
                ));
            }
            if let (Some(minimum), Some(maximum)) = (minimum, maximum)
                && minimum > maximum
            {
                return Err(AppError::validation(
                    "The minimum row count must not exceed the maximum.",
                ));
            }
        }
        AnomalyMethod::NumericOutlier {
            statistic,
            threshold,
        } => {
            required_identifier(&spec.column, "a numeric column")?;
            required_identifier(&spec.key_column, "a key column")?;
            let limit = decimal(threshold, "the outlier threshold")?;
            if limit <= 0.0 || limit > 1000.0 {
                return Err(AppError::validation(
                    "The outlier threshold must be greater than zero and at most 1000.",
                ));
            }
            if spec.minimum_sample < 3 {
                return Err(AppError::validation(
                    "Statistical outlier detection requires a minimum sample of at least three.",
                ));
            }
            let _ = statistic;
        }
        AnomalyMethod::StatusDistribution {
            expected,
            minimum_share_percent,
        } => {
            required_identifier(&spec.column, "a status column")?;
            required_identifier(&spec.key_column, "a key column")?;
            if expected.is_empty()
                || expected.len() > 40
                || expected
                    .iter()
                    .any(|value| value.is_empty() || value.len() > 256 || value.contains('\0'))
                || expected.iter().collect::<BTreeSet<_>>().len() != expected.len()
            {
                return Err(AppError::validation(
                    "Enter between 1 and 40 distinct expected status values.",
                ));
            }
            if let Some(share) = minimum_share_percent {
                let share = decimal(share, "the minimum share")?;
                if !(0.0..=100.0).contains(&share) {
                    return Err(AppError::validation(
                        "The minimum status share must be between 0 and 100 percent.",
                    ));
                }
            }
        }
        AnomalyMethod::SnapshotChange {
            baseline_snapshot_id,
            followup_snapshot_id,
            column,
            maximum_changed_percent,
            ..
        } => {
            if spec.minimum_sample > SNAPSHOT_ROW_LIMIT as u32 {
                return Err(AppError::validation(
                    "Snapshot changes can evaluate at most 100 baseline records.",
                ));
            }
            if uuid::Uuid::parse_str(baseline_snapshot_id).is_err()
                || uuid::Uuid::parse_str(followup_snapshot_id).is_err()
                || baseline_snapshot_id == followup_snapshot_id
            {
                return Err(AppError::validation(
                    "Choose two different local snapshots for change detection.",
                ));
            }
            if let Some(column) = column {
                validate_identifier(column, "column")?;
            }
            if let Some(percent) = maximum_changed_percent {
                let percent = decimal(percent, "the maximum changed percentage")?;
                if !(0.0..=100.0).contains(&percent) {
                    return Err(AppError::validation(
                        "The changed percentage threshold must be between 0 and 100.",
                    ));
                }
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnomalyObservation {
    pub method: String,
    pub reason: String,
    pub observed: String,
    pub expected: String,
    pub record_reference: Option<String>,
    pub column: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnomalyOutcome {
    /// `observations`, `no_observations` or `inconclusive`.
    pub outcome: String,
    pub evaluated: i64,
    pub total_anomalies: i64,
    pub observations: Vec<AnomalyObservation>,
    pub truncated: bool,
    pub note: Option<String>,
    pub elapsed_ms: u64,
    pub limits: String,
}

impl AnomalyOutcome {
    pub fn limits() -> String {
        format!(
            "At most {OBSERVATION_LIMIT} observations captured; {RUN_TIMEOUT_MS} ms statement timeout."
        )
    }

    pub fn inconclusive(evaluated: i64, note: impl Into<String>, elapsed_ms: u64) -> Self {
        Self {
            outcome: "inconclusive".to_owned(),
            evaluated,
            total_anomalies: 0,
            observations: Vec::new(),
            truncated: false,
            note: Some(note.into()),
            elapsed_ms,
            limits: Self::limits(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnomalyDefinition {
    pub id: String,
    pub spec: AnomalySpec,
    pub created_at: String,
    pub updated_at: String,
}

fn definition_row(row: sqlx::sqlite::SqliteRow) -> AppResult<AnomalyDefinition> {
    Ok(AnomalyDefinition {
        id: row.get("id"),
        spec: serde_json::from_str(row.get("spec")).map_err(|_| AppError::storage())?,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

pub async fn definitions(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<AnomalyDefinition>> {
    sqlx::query("SELECT id,spec,created_at,updated_at FROM verification_anomalies WHERE workspace_id=? ORDER BY updated_at DESC,id LIMIT 200")
        .bind(workspace)
        .fetch_all(pool)
        .await
        .map_err(|_| AppError::storage())?
        .into_iter()
        .map(definition_row)
        .collect()
}

pub async fn definition(
    pool: &SqlitePool,
    workspace: &str,
    id: &str,
) -> AppResult<AnomalyDefinition> {
    definition_row(
        sqlx::query("SELECT id,spec,created_at,updated_at FROM verification_anomalies WHERE workspace_id=? AND id=?")
            .bind(workspace)
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|_| AppError::storage())?
            .ok_or_else(|| AppError::validation("Anomaly definition is unavailable."))?,
    )
}

pub async fn save_definition(
    pool: &SqlitePool,
    workspace: &str,
    id: Option<String>,
    spec: AnomalySpec,
) -> AppResult<AnomalyDefinition> {
    validate(&spec)?;
    let encoded = serde_json::to_string(&spec).map_err(|_| AppError::storage())?;
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM connections WHERE workspace_id=? AND id=? AND engine='postgresql' AND read_only=1)",
    )
    .bind(workspace)
    .bind(&spec.connection_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| AppError::storage())?;
    if !allowed {
        return Err(AppError::validation(
            "Choose a read-only PostgreSQL profile in this workspace.",
        ));
    }
    if let AnomalyMethod::SnapshotChange {
        baseline_snapshot_id,
        followup_snapshot_id,
        ..
    } = &spec.method
    {
        let mut sources = Vec::new();
        for id in [baseline_snapshot_id, followup_snapshot_id] {
            let (source, payload): (String, String) = sqlx::query_as(
                "SELECT source,payload FROM verification_snapshots WHERE workspace_id=? AND id=?",
            )
            .bind(workspace)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?
            .ok_or_else(|| AppError::validation("Snapshot is unavailable."))?;
            sources.push((
                serde_json::from_str(&source).map_err(|_| AppError::storage())?,
                serde_json::from_str(&payload).map_err(|_| AppError::storage())?,
            ));
        }
        validate_snapshot_sources(
            &spec,
            (&sources[0].0, &sources[0].1),
            (&sources[1].0, &sources[1].1),
        )?;
    }
    let now = timestamp();
    let id = if let Some(id) = id {
        let updated = sqlx::query(
            "UPDATE verification_anomalies SET spec=?,updated_at=? WHERE workspace_id=? AND id=?",
        )
        .bind(&encoded)
        .bind(&now)
        .bind(workspace)
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
        if updated.rows_affected() != 1 {
            return Err(AppError::validation("Anomaly definition is unavailable."));
        }
        id
    } else {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM verification_anomalies WHERE workspace_id=?")
                .bind(workspace)
                .fetch_one(&mut *tx)
                .await
                .map_err(|_| AppError::storage())?;
        if count >= MAX_DEFINITIONS {
            return Err(AppError::validation(
                "Delete unused anomaly definitions to free local storage.",
            ));
        }
        let id = uuid::Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO verification_anomalies VALUES(?,?,?,?,?)")
            .bind(&id)
            .bind(workspace)
            .bind(&encoded)
            .bind(&now)
            .bind(&now)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
        id
    };
    tx.commit().await.map_err(|_| AppError::storage())?;
    definition(pool, workspace, &id).await
}

pub async fn delete_definition(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<()> {
    let removed = sqlx::query("DELETE FROM verification_anomalies WHERE workspace_id=? AND id=?")
        .bind(workspace)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    if removed.rows_affected() == 0 {
        return Err(AppError::validation("Anomaly definition is unavailable."));
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnomalyRun {
    pub id: String,
    pub anomaly_id: Option<String>,
    pub investigation_id: Option<String>,
    pub spec: AnomalySpec,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub status: String,
    pub result: Option<AnomalyOutcome>,
    pub error: Option<String>,
}

fn run_row(row: sqlx::sqlite::SqliteRow) -> AppResult<AnomalyRun> {
    let result: Option<String> = row.get("result");
    Ok(AnomalyRun {
        id: row.get("id"),
        anomaly_id: row.get("anomaly_id"),
        investigation_id: row.get("investigation_id"),
        spec: serde_json::from_str(row.get("spec")).map_err(|_| AppError::storage())?,
        started_at: row.get("started_at"),
        finished_at: row.get("finished_at"),
        status: row.get("status"),
        result: result
            .map(|value| serde_json::from_str(&value))
            .transpose()
            .map_err(|_| AppError::storage())?,
        error: row.get("error"),
    })
}

const RUN_SELECT: &str = "SELECT id,anomaly_id,investigation_id,spec,started_at,finished_at,status,result,error FROM verification_anomaly_runs";

pub async fn runs(
    pool: &SqlitePool,
    workspace: &str,
    investigation: Option<&str>,
    before: Option<(&str, &str)>,
    active: impl FnOnce() -> AppResult<Vec<String>>,
) -> AppResult<Vec<AnomalyRun>> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let active = serde_json::to_string(&active()?).map_err(|_| AppError::storage())?;
    let cutoff = (chrono::Utc::now() - chrono::Duration::minutes(STALE_RUN_MINUTES))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    sqlx::query("UPDATE verification_anomaly_runs SET status='failed',finished_at=?,error='Anomaly run ended without a completed result.' WHERE workspace_id=? AND status='running' AND started_at < ? AND id NOT IN (SELECT value FROM json_each(?))")
        .bind(timestamp())
        .bind(workspace)
        .bind(cutoff)
        .bind(active)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    let before_started_at = before.map(|cursor| cursor.0);
    let before_id = before.map(|cursor| cursor.1);
    sqlx::query(&format!(
        "{RUN_SELECT} WHERE workspace_id=? AND ( ? IS NULL OR investigation_id=? ) AND ( ? IS NULL OR started_at < ? OR ( started_at = ? AND id < ? ) ) ORDER BY started_at DESC,id DESC LIMIT 100"
    ))
    .bind(workspace)
    .bind(investigation)
    .bind(investigation)
    .bind(before_started_at)
    .bind(before_started_at)
    .bind(before_started_at)
    .bind(before_id)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())?
    .into_iter()
    .map(run_row)
    .collect()
}

pub async fn run(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<AnomalyRun> {
    run_row(
        sqlx::query(&format!("{RUN_SELECT} WHERE workspace_id=? AND id=?"))
            .bind(workspace)
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|_| AppError::storage())?
            .ok_or_else(|| AppError::validation("Anomaly run is unavailable."))?,
    )
}

pub async fn start_run(
    pool: &SqlitePool,
    workspace: &str,
    spec: &AnomalySpec,
    anomaly_id: Option<&str>,
    id: &str,
    investigation: Option<&str>,
) -> AppResult<()> {
    validate(spec)?;
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    if let Some(case) = investigation {
        let allowed: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM investigations WHERE id=? AND workspace_id=? AND connection_id=? AND status<>'archived')",
        )
        .bind(case)
        .bind(workspace)
        .bind(&spec.connection_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
        if !allowed {
            return Err(AppError::validation(
                "Choose an active investigation using this connection.",
            ));
        }
    }
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM verification_anomaly_runs WHERE workspace_id=?")
            .bind(workspace)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    if count >= MAX_RUNS {
        return Err(AppError::validation(
            "Delete unused anomaly runs to free local verification storage.",
        ));
    }
    let encoded = serde_json::to_string(spec).map_err(|_| AppError::storage())?;
    sqlx::query("INSERT INTO verification_anomaly_runs(id,workspace_id,anomaly_id,investigation_id,spec,started_at,status) VALUES(?,?,?,?,?,?,'running')")
        .bind(id)
        .bind(workspace)
        .bind(anomaly_id)
        .bind(investigation)
        .bind(encoded)
        .bind(timestamp())
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn finish_run(
    pool: &SqlitePool,
    id: &str,
    status: &str,
    result: Option<&AnomalyOutcome>,
    error: Option<&str>,
) -> AppResult<()> {
    let result = result
        .map(|outcome| {
            let mut outcome = outcome.clone();
            if let Some(note) = &mut outcome.note
                && let Some((boundary, _)) = note.char_indices().nth(1024)
            {
                note.truncate(boundary);
                note.push('…');
                outcome.truncated = true;
            }
            loop {
                let json = serde_json::to_string(&outcome).map_err(|_| AppError::storage())?;
                if json.len() <= RESULT_BYTE_LIMIT {
                    break Ok(json);
                }
                if outcome.observations.pop().is_none() {
                    break Err(AppError::storage());
                }
                outcome.truncated = true;
            }
        })
        .transpose()?;
    let finished_at = timestamp();
    for attempt in 0..3 {
        let updated = sqlx::query("UPDATE verification_anomaly_runs SET finished_at=?,status=?,result=?,error=? WHERE id=? AND status='running'")
            .bind(&finished_at)
            .bind(status)
            .bind(&result)
            .bind(error)
            .bind(id)
            .execute(pool)
            .await;
        match updated {
            Ok(rows) if rows.rows_affected() == 1 => return Ok(()),
            Err(sqlx::Error::Database(error))
                if attempt < 2
                    && error
                        .code()
                        .and_then(|code| code.parse::<i32>().ok())
                        .is_some_and(|code| matches!(code & 0xff, 5 | 6)) =>
            {
                tokio::time::sleep(std::time::Duration::from_millis(100 << attempt)).await;
            }
            _ => return Err(AppError::storage()),
        }
    }
    Err(AppError::storage())
}

pub async fn delete_run(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<()> {
    let removed = sqlx::query(
        "DELETE FROM verification_anomaly_runs WHERE id=? AND workspace_id=? AND investigation_id IS NULL AND status<>'running'",
    )
    .bind(id)
    .bind(workspace)
    .execute(pool)
    .await
    .map_err(|_| AppError::storage())?;
    if removed.rows_affected() == 0 {
        return Err(AppError::validation(
            "Only unlinked, finished anomaly runs can be deleted.",
        ));
    }
    Ok(())
}

/// Links a finished anomaly run to an investigation in the same workspace and
/// connection. A finding is always recorded with status `observation` so a
/// statistical observation is never represented as a verified error.
pub async fn link_run(
    pool: &SqlitePool,
    workspace: &str,
    run_id: &str,
    investigation_id: &str,
    create_observation: bool,
) -> AppResult<()> {
    use crate::features::investigations::{self, EntryBody};
    let run = run(pool, workspace, run_id).await?;
    let result = run
        .result
        .as_ref()
        .ok_or_else(|| AppError::validation("Choose a completed anomaly run."))?;
    if create_observation && result.outcome != "observations" {
        return Err(AppError::validation(
            "Choose a run that observed anomalies.",
        ));
    }
    let case = investigations::get(pool, workspace, investigation_id).await?;
    if case.status == "archived"
        || case.connection_id.as_deref() != Some(run.spec.connection_id.as_str())
    {
        return Err(AppError::validation(
            "Choose an active investigation using this connection.",
        ));
    }
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let updated = sqlx::query(
        "UPDATE verification_anomaly_runs SET investigation_id=? WHERE id=? AND workspace_id=?
        AND (investigation_id IS NULL OR investigation_id=?) AND EXISTS(SELECT 1 FROM investigations
            WHERE id=? AND workspace_id=? AND connection_id=? AND status<>'archived')",
    )
    .bind(investigation_id)
    .bind(&run.id)
    .bind(workspace)
    .bind(investigation_id)
    .bind(investigation_id)
    .bind(workspace)
    .bind(&run.spec.connection_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::storage())?;
    if updated.rows_affected() != 1 {
        return Err(AppError::validation(
            "The run link or investigation is unavailable.",
        ));
    }
    if create_observation {
        let claimed = sqlx::query("UPDATE verification_anomaly_runs SET observation_investigation_id=? WHERE id=? AND observation_investigation_id IS NOT ?")
            .bind(investigation_id)
            .bind(&run.id)
            .bind(investigation_id)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
        if claimed.rows_affected() == 0 {
            return Ok(());
        }
        let sample = result
            .observations
            .first()
            .map(|item| {
                format!(
                    " First observation: {} — observed {}, expected {}, record {}.",
                    item.reason,
                    item.observed,
                    item.expected,
                    item.record_reference.as_deref().unwrap_or("not recorded")
                )
            })
            .unwrap_or_default();
        let text = format!(
            "Anomaly run {} · {} method · {} observations out of {} records.{} Anomaly observations are statistical signals, not verified errors.",
            run.id,
            run.spec.method_name(),
            result.total_anomalies,
            result.evaluated,
            sample
        );
        let title: String = format!("Anomaly observation: {}", run.spec.name)
            .chars()
            .take(40)
            .collect();
        let note = investigations::append_verification_evidence(
            &mut tx,
            investigation_id,
            EntryBody::Note { text: text.clone() },
        )
        .await?;
        let finding = investigations::append_verification_evidence(
            &mut tx,
            investigation_id,
            EntryBody::Finding {
                title,
                description: text,
                severity: "low".to_owned(),
                status: "observation".to_owned(),
                references: vec![note.clone()],
            },
        )
        .await?;
        sqlx::query("INSERT INTO investigation_finding_references VALUES(?,?)")
            .bind(finding)
            .bind(note)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    }
    investigations::record_anomaly_activity(&mut tx, investigation_id, create_observation).await?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(())
}

fn validate_snapshot_sources(
    spec: &AnomalySpec,
    (old, old_data): (&SnapshotSpec, &SnapshotData),
    (new, new_data): (&SnapshotSpec, &SnapshotData),
) -> AppResult<()> {
    if [old, new].iter().any(|source| {
        source.connection_id != spec.connection_id
            || source.database != spec.database
            || source.schema != spec.schema
            || source.table != spec.table
    }) || spec
        .key_column
        .as_ref()
        .is_some_and(|key| key != &old.key_column)
    {
        return Err(AppError::validation(
            "Snapshots must use the same source connection, database, schema and table as the anomaly definition.",
        ));
    }
    if old_data.truncated || new_data.truncated {
        return Err(AppError::validation(
            "Compare complete snapshots only; capture a narrower selection.",
        ));
    }
    if old.key_column != new.key_column
        || old_data.key_type != new_data.key_type
        || old_data.filter_key(old) != new_data.filter_key(new)
    {
        return Err(AppError::validation(
            "Snapshots must share the same key column and record key filter.",
        ));
    }
    if old.columns != new.columns || old_data.column_types != new_data.column_types {
        return Err(AppError::validation(
            "Snapshots must capture matching ordered columns and types.",
        ));
    }
    if let AnomalyMethod::SnapshotChange {
        column: Some(column),
        ..
    } = &spec.method
        && !old.columns.contains(column)
    {
        return Err(AppError::validation(
            "Choose a column captured in both snapshots.",
        ));
    }
    let max_sample = if old.key_filter.is_some() {
        1
    } else {
        SNAPSHOT_ROW_LIMIT as u32
    };
    if spec.minimum_sample > max_sample {
        return Err(AppError::validation(format!(
            "This snapshot selection can evaluate at most {max_sample} baseline records."
        )));
    }
    Ok(())
}

/// Executes change detection between two complete local snapshots.
pub async fn detect_snapshot_change(
    pool: &SqlitePool,
    workspace: &str,
    spec: &AnomalySpec,
) -> AppResult<AnomalyOutcome> {
    use crate::features::verification;
    let started = std::time::Instant::now();
    let AnomalyMethod::SnapshotChange {
        baseline_snapshot_id,
        followup_snapshot_id,
        column,
        maximum_changed_records,
        maximum_changed_percent,
    } = &spec.method
    else {
        return Err(AppError::validation(
            "This anomaly method requires a database connection.",
        ));
    };
    let (old_spec, old) = verification::snapshot(pool, workspace, baseline_snapshot_id).await?;
    let (new_spec, new) = verification::snapshot(pool, workspace, followup_snapshot_id).await?;
    validate_snapshot_sources(spec, (&old_spec, &old), (&new_spec, &new))?;
    let compared: Vec<(usize, &String)> = old_spec
        .columns
        .iter()
        .enumerate()
        .filter(|(_, name)| column.as_deref().is_none_or(|selected| selected == *name))
        .collect();
    let old_key_type = old.key_type.clone();
    let map =
        |data: verification::SnapshotData| -> AppResult<BTreeMap<String, Vec<Option<String>>>> {
            let mut records = BTreeMap::new();
            for mut row in data.rows {
                if row.len() != old_spec.columns.len() + 1 {
                    return Err(AppError::storage());
                }
                let key = row.remove(0).ok_or_else(AppError::storage)?;
                let key = crate::features::comparison::canonical_key(&old_key_type, key);
                if records.insert(key, row).is_some() {
                    return Err(AppError::validation(
                        "Snapshot keys are not unique; reliable matching is not possible.",
                    ));
                }
            }
            Ok(records)
        };
    let baseline = map(old)?;
    let followup = map(new)?;
    let evaluated = baseline.len() as i64;
    if evaluated < i64::from(spec.minimum_sample) {
        return Ok(AnomalyOutcome::inconclusive(
            evaluated,
            format!(
                "Insufficient baseline records: observed {evaluated}, required {}.",
                spec.minimum_sample
            ),
            started.elapsed().as_millis() as u64,
        ));
    }

    enum Change {
        Added,
        Missing,
        Changed(Vec<(usize, String, Option<String>, Option<String>)>),
    }
    let mut changes: Vec<(String, Change)> = Vec::new();
    for (key, before) in &baseline {
        match followup.get(key) {
            None => changes.push((key.clone(), Change::Missing)),
            Some(after) => {
                let mut columns = Vec::new();
                for (index, _) in &compared {
                    if before[*index] != after[*index] {
                        columns.push((
                            *index,
                            old_spec.columns[*index].clone(),
                            before[*index].clone(),
                            after[*index].clone(),
                        ));
                    }
                }
                if !columns.is_empty() {
                    changes.push((key.clone(), Change::Changed(columns)));
                }
            }
        }
    }
    for key in followup.keys() {
        if !baseline.contains_key(key) {
            changes.push((key.clone(), Change::Added));
        }
    }
    changes.sort_by(|left, right| left.0.cmp(&right.0));
    let changed_records = changes.len() as i64;
    let percent = (evaluated > 0).then(|| changed_records as f64 * 100.0 / evaluated as f64);
    let percent_limit = maximum_changed_percent
        .as_deref()
        .map(|value| value.parse::<f64>().unwrap_or(f64::MAX));
    let exceeds_records = changed_records > i64::from(*maximum_changed_records);
    if !exceeds_records && percent.is_none() && percent_limit.is_some() {
        return Ok(AnomalyOutcome::inconclusive(
            evaluated,
            format!(
                "Observed {changed_records} changed records. A percentage cannot be calculated for an empty baseline."
            ),
            started.elapsed().as_millis() as u64,
        ));
    }
    let exceeds_percent = percent
        .zip(percent_limit)
        .is_some_and(|(percent, limit)| percent > limit);
    let observed_change = match percent {
        Some(percent) => format!("{changed_records} changed records ({percent:.2}% of baseline)"),
        None => format!("{changed_records} changed records"),
    };
    let expected = match percent_limit {
        Some(limit) => {
            format!("At most {maximum_changed_records} changed records and {limit}% changed")
        }
        None => format!("At most {maximum_changed_records} changed records"),
    };
    if !exceeds_records && !exceeds_percent {
        return Ok(AnomalyOutcome {
            outcome: "no_observations".to_owned(),
            evaluated,
            total_anomalies: 0,
            observations: Vec::new(),
            truncated: false,
            note: Some(format!(
                "Observed {observed_change} within the configured threshold."
            )),
            elapsed_ms: started.elapsed().as_millis() as u64,
            limits: AnomalyOutcome::limits(),
        });
    }
    let truncated = changes.len() > OBSERVATION_LIMIT;
    let observations = changes
        .into_iter()
        .take(OBSERVATION_LIMIT)
        .map(|(key, change)| match change {
            Change::Added => AnomalyObservation {
                method: "snapshot_change".to_owned(),
                reason: format!(
                    "Record added since baseline; {observed_change} exceed the configured threshold."
                ),
                observed: "present in follow-up".to_owned(),
                expected: expected.clone(),
                record_reference: Some(key),
                column: column.clone(),
            },
            Change::Missing => AnomalyObservation {
                method: "snapshot_change".to_owned(),
                reason: format!(
                    "Record missing since baseline; {observed_change} exceed the configured threshold."
                ),
                observed: "absent in follow-up".to_owned(),
                expected: expected.clone(),
                record_reference: Some(key),
                column: column.clone(),
            },
            Change::Changed(columns) => {
                let observed = columns
                    .iter()
                    .map(|(_, name, before, after)| {
                        format!(
                            "{name}: {} -> {}",
                            before.as_deref().unwrap_or("NULL"),
                            after.as_deref().unwrap_or("NULL")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                AnomalyObservation {
                    method: "snapshot_change".to_owned(),
                    reason: format!(
                        "Record values changed since baseline; {observed_change} exceed the configured threshold."
                    ),
                    observed,
                    expected: expected.clone(),
                    record_reference: Some(key),
                    column: column
                        .clone()
                        .or_else(|| columns.first().map(|(_, name, _, _)| name.clone())),
                }
            }
        })
        .collect();
    Ok(AnomalyOutcome {
        outcome: "observations".to_owned(),
        evaluated,
        total_anomalies: changed_records,
        observations,
        truncated,
        note: Some(format!(
            "Observed {observed_change}, exceeding the configured threshold."
        )),
        elapsed_ms: started.elapsed().as_millis() as u64,
        limits: AnomalyOutcome::limits(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn spec() -> AnomalySpec {
        AnomalySpec {
            name: "Unexpected settled payment amount".to_owned(),
            description: "Settled payments should not exceed 500000 cents.".to_owned(),
            connection_id: "00000000-0000-0000-0000-000000000002".to_owned(),
            database: "rowbeacon_test".to_owned(),
            schema: "public".to_owned(),
            table: "payments".to_owned(),
            key_column: Some("id".to_owned()),
            column: Some("amount_cents".to_owned()),
            method: AnomalyMethod::Threshold {
                operator: ThresholdOperator::GreaterThan,
                threshold: "500000".to_owned(),
            },
            minimum_sample: 10,
        }
    }

    #[test]
    fn rejects_unbounded_or_unsafe_configuration() {
        let mut invalid = spec();
        invalid.method = AnomalyMethod::NumericOutlier {
            statistic: OutlierStatistic::Iqr,
            threshold: "1.5".to_owned(),
        };
        invalid.minimum_sample = 2;
        assert!(validate(&invalid).is_err());

        let mut invalid = spec();
        invalid.method = AnomalyMethod::Threshold {
            operator: ThresholdOperator::GreaterThan,
            threshold: "1;DROP TABLE payments".to_owned(),
        };
        assert!(validate(&invalid).is_err());

        let mut invalid = spec();
        invalid.method = AnomalyMethod::StatusDistribution {
            expected: vec!["settled".to_owned(), "settled".to_owned()],
            minimum_share_percent: None,
        };
        assert!(validate(&invalid).is_err());

        let mut invalid = spec();
        invalid.method = AnomalyMethod::SnapshotChange {
            baseline_snapshot_id: "00000000-0000-0000-0000-000000000010".to_owned(),
            followup_snapshot_id: "00000000-0000-0000-0000-000000000010".to_owned(),
            column: None,
            maximum_changed_records: 1,
            maximum_changed_percent: None,
        };
        assert!(validate(&invalid).is_err());
        assert!(validate(&spec()).is_ok());
    }

    #[tokio::test]
    async fn persists_definitions_and_run_history_across_reopening() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("rowbeacon.db");
        let storage = crate::storage::Storage::open(&path).await.unwrap();
        let pool = storage.pool();
        let workspace = "00000000-0000-0000-0000-000000000001";
        let definition = spec();
        sqlx::query(
            "INSERT INTO connections(id,workspace_id,name,engine,read_only,created_at,updated_at)
             VALUES(?,?,'Fixture','postgresql',1,'2026-01-01','2026-01-01')",
        )
        .bind(&definition.connection_id)
        .bind(workspace)
        .execute(pool)
        .await
        .unwrap();
        let mut large = definition.clone();
        large.method = AnomalyMethod::StatusDistribution {
            expected: (0..40)
                .map(|n| format!("{n:02}{}", "\u{1}".repeat(254)))
                .collect(),
            minimum_share_percent: None,
        };
        let large = save_definition(pool, workspace, None, large).await.unwrap();
        delete_definition(pool, workspace, &large.id).await.unwrap();
        let saved = save_definition(pool, workspace, None, definition.clone())
            .await
            .unwrap();
        let execution = "00000000-0000-0000-0000-000000000020";
        start_run(
            pool,
            workspace,
            &definition,
            Some(&saved.id),
            execution,
            None,
        )
        .await
        .unwrap();
        let outcome = AnomalyOutcome {
            outcome: "observations".to_owned(),
            evaluated: 12,
            total_anomalies: 1,
            observations: vec![AnomalyObservation {
                method: "threshold".to_owned(),
                reason: "Value exceeds the configured threshold.".to_owned(),
                observed: "600000".to_owned(),
                expected: "<= 500000".to_owned(),
                record_reference: Some("7".to_owned()),
                column: Some("amount_cents".to_owned()),
            }],
            truncated: false,
            note: None,
            elapsed_ms: 3,
            limits: AnomalyOutcome::limits(),
        };
        finish_run(pool, execution, "completed", Some(&outcome), None)
            .await
            .unwrap();
        storage.close().await;
        let reopened = crate::storage::Storage::open(&path).await.unwrap();
        let runs = runs(reopened.pool(), workspace, None, None, || Ok(Vec::new()))
            .await
            .unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].spec, definition);
        assert_eq!(runs[0].result.as_ref().unwrap().observations.len(), 1);
        assert_eq!(
            runs[0].result.as_ref().unwrap().observations[0]
                .record_reference
                .as_deref(),
            Some("7")
        );
        assert!(
            run(reopened.pool(), "other-workspace", execution)
                .await
                .is_err()
        );
        delete_definition(reopened.pool(), workspace, &saved.id)
            .await
            .unwrap();
        let after_delete = run(reopened.pool(), workspace, execution).await.unwrap();
        assert!(after_delete.anomaly_id.is_none());
        assert_eq!(after_delete.spec, definition);
    }

    #[tokio::test]
    async fn links_runs_and_records_observations_without_verifying_findings() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("rowbeacon.db");
        let storage = crate::storage::Storage::open(&path).await.unwrap();
        let pool = storage.pool();
        let workspace = "00000000-0000-0000-0000-000000000001";
        let definition = spec();
        sqlx::query(
            "INSERT INTO connections(id,workspace_id,name,engine,read_only,created_at,updated_at)
             VALUES(?,?,'Fixture','postgresql',1,'2026-01-01','2026-01-01')",
        )
        .bind(&definition.connection_id)
        .bind(workspace)
        .execute(pool)
        .await
        .unwrap();
        let case = "00000000-0000-0000-0000-000000000030";
        sqlx::query(
            "INSERT INTO investigations(id,workspace_id,connection_id,title,description,objective,status,priority,category,tags,created_at,updated_at)
             VALUES(?,?,?,'Anomaly review','','','open','medium','','[]','2026-01-01','2026-01-01')",
        )
        .bind(case)
        .bind(workspace)
        .bind(&definition.connection_id)
        .execute(pool)
        .await
        .unwrap();
        let saved = save_definition(pool, workspace, None, definition.clone())
            .await
            .unwrap();
        let execution = "00000000-0000-0000-0000-000000000031";
        start_run(
            pool,
            workspace,
            &definition,
            Some(&saved.id),
            execution,
            None,
        )
        .await
        .unwrap();
        let outcome = AnomalyOutcome {
            outcome: "observations".to_owned(),
            evaluated: 12,
            total_anomalies: 1,
            observations: vec![AnomalyObservation {
                method: "threshold".to_owned(),
                reason: "Value exceeds the configured threshold 500000.".to_owned(),
                observed: "600000".to_owned(),
                expected: "<= 500000".to_owned(),
                record_reference: Some("7".to_owned()),
                column: Some("amount_cents".to_owned()),
            }],
            truncated: false,
            note: None,
            elapsed_ms: 3,
            limits: AnomalyOutcome::limits(),
        };
        finish_run(pool, execution, "completed", Some(&outcome), None)
            .await
            .unwrap();
        link_run(pool, workspace, execution, case, false)
            .await
            .unwrap();
        link_run(pool, workspace, execution, case, true)
            .await
            .unwrap();
        link_run(pool, workspace, execution, case, true)
            .await
            .unwrap();
        let linked = run(pool, workspace, execution).await.unwrap();
        assert_eq!(linked.investigation_id.as_deref(), Some(case));
        let findings =
            crate::features::investigations::entries(pool, workspace, case, "finding", 0)
                .await
                .unwrap();
        assert_eq!(findings.len(), 1);
        let crate::features::investigations::EntryBody::Finding {
            status, references, ..
        } = &findings[0].body
        else {
            panic!("expected finding");
        };
        assert_eq!(status, "observation");
        assert_eq!(references.len(), 1);
        let notes = crate::features::investigations::entries(pool, workspace, case, "note", 0)
            .await
            .unwrap();
        assert_eq!(notes.len(), 1);
        assert!(
            matches!(&notes[0].body, crate::features::investigations::EntryBody::Note { text } if text.contains("not verified errors"))
        );
        assert!(
            link_run(pool, "other workspace", execution, case, false)
                .await
                .is_err()
        );
    }
}
