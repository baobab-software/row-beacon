use super::repository as repo;
use crate::{
    core::errors::{AppError, AppResult},
    features::evidence,
    storage::Storage,
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Policy {
    pub concurrent_runs: i64,
    pub history_days: i64,
    pub evidence_limit_mib: i64,
    pub evidence_days: Option<i64>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            concurrent_runs: 2,
            history_days: 90,
            evidence_limit_mib: 128,
            evidence_days: None,
        }
    }
}

impl Policy {
    pub fn validate(self) -> AppResult<()> {
        if !(1..=4).contains(&self.concurrent_runs)
            || !(7..=3650).contains(&self.history_days)
            || !(1..=1024).contains(&self.evidence_limit_mib)
            || self
                .evidence_days
                .is_some_and(|days| !(7..=3650).contains(&days))
        {
            return Err(AppError::validation(
                "Choose 1 to 4 concurrent executions, 7 to 3650 retention days, and an automation evidence limit of 1 to 1024 MiB.",
            ));
        }
        Ok(())
    }
}

pub async fn get(pool: &SqlitePool, workspace: &str) -> AppResult<Policy> {
    let settings = sqlx::query_as::<_, (i64, i64, i64, Option<i64>)>("SELECT concurrent_runs,history_days,evidence_limit_mib,evidence_days FROM automation_policy WHERE workspace_id=?")
        .bind(workspace).fetch_optional(pool).await.map_err(repo::db)?;
    Ok(settings
        .map(
            |(concurrent_runs, history_days, evidence_limit_mib, evidence_days)| Policy {
                concurrent_runs,
                history_days,
                evidence_limit_mib,
                evidence_days,
            },
        )
        .unwrap_or_default())
}

pub async fn save(pool: &SqlitePool, workspace: &str, value: Policy) -> AppResult<Policy> {
    value.validate()?;
    sqlx::query("INSERT INTO automation_policy VALUES(?,?,?,?,?) ON CONFLICT(workspace_id) DO UPDATE SET
        concurrent_runs=excluded.concurrent_runs,history_days=excluded.history_days,evidence_limit_mib=excluded.evidence_limit_mib,evidence_days=excluded.evidence_days")
        .bind(workspace).bind(value.concurrent_runs).bind(value.history_days).bind(value.evidence_limit_mib).bind(value.evidence_days)
        .execute(pool).await.map_err(repo::db)?;
    Ok(value)
}

pub async fn prune(storage: &Storage, at: i64) -> AppResult<()> {
    let pool = storage.pool();
    sqlx::query("DELETE FROM automation_runs WHERE id IN (SELECT r.id FROM automation_runs r
        LEFT JOIN automation_policy p ON p.workspace_id=r.workspace_id
        WHERE r.status<>'running' AND r.finished_at < ? - 86400 * coalesce(p.history_days,90)
        AND NOT EXISTS(SELECT 1 FROM automation_incidents i WHERE i.latest_run=r.id)
        AND NOT EXISTS(SELECT 1 FROM automation_notifications n WHERE n.run_id=r.id AND n.read_at IS NULL)
        ORDER BY r.finished_at LIMIT 100)")
        .bind(at).execute(pool).await.map_err(repo::db)?;
    sqlx::query("DELETE FROM automation_notifications WHERE id IN (SELECT n.id FROM automation_notifications n
        LEFT JOIN automation_policy p ON p.workspace_id=n.workspace_id
        WHERE n.read_at IS NOT NULL AND n.created_at < ? - 86400 * coalesce(p.history_days,90)
        ORDER BY n.created_at LIMIT 100)")
        .bind(at).execute(pool).await.map_err(repo::db)?;
    sqlx::query("DELETE FROM automation_webhook_deliveries WHERE id IN (SELECT d.id FROM automation_webhook_deliveries d
        LEFT JOIN automation_policy p ON p.workspace_id=d.workspace_id
        WHERE d.notification_id IS NULL AND d.status NOT IN ('queued','sending') AND d.next_at < ? - 86400 * coalesce(p.history_days,90)
        ORDER BY d.next_at LIMIT 100)")
        .bind(at).execute(pool).await.map_err(repo::db)?;
    let captures = sqlx::query_as::<_, (String, String)>("SELECT e.workspace_id,e.id FROM evidence_items e
        JOIN automation_policy p ON p.workspace_id=e.workspace_id AND p.evidence_days IS NOT NULL
        WHERE e.capture_method IN ('automation_verification_summary','automation_database_records') AND e.deleted_at IS NULL
        AND unixepoch(e.captured_at) < ? - 86400 * p.evidence_days
        AND NOT EXISTS(SELECT 1 FROM evidence_references r WHERE r.evidence_id=e.id)
        AND NOT EXISTS(SELECT 1 FROM report_evidence_links r WHERE r.evidence_id=e.id)
        AND NOT EXISTS(SELECT 1 FROM evidence_derivations d WHERE d.source_id=e.id)
        ORDER BY e.captured_at LIMIT 20")
        .bind(at).fetch_all(pool).await.map_err(repo::db)?;
    for (workspace, id) in captures {
        evidence::expire_automation_evidence(pool, storage.data_dir(), &workspace, &id, at).await?;
    }
    Ok(())
}
