use super::{
    engine::{Dispatch, Trigger},
    model::Parameters,
    repository as repo,
};
use crate::core::{
    errors::{AppError, AppResult, ErrorCode},
    state::Services,
};
use chrono::{DateTime, Datelike, Days, LocalResult, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool, sqlite::SqliteRow};
use std::{sync::Arc, time::Duration};

const MISSED_GRACE: i64 = 90;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Cadence {
    Once,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Interval,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Missed {
    Skip,
    Latest,
    Manual,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Specification {
    pub cadence: Cadence,
    pub timezone: String,
    pub starts_local: String,
    pub interval_minutes: Option<u32>,
    pub missed: Missed,
}

impl Specification {
    fn validate(&self) -> AppResult<(Tz, NaiveDateTime)> {
        let invalid = || {
            AppError::validation(
                "Choose an IANA time zone, a local start date and a valid interval.",
            )
        };
        let timezone: Tz = self.timezone.parse().map_err(|_| invalid())?;
        let anchor = NaiveDateTime::parse_from_str(&self.starts_local, "%Y-%m-%dT%H:%M")
            .map_err(|_| invalid())?;
        if !(2000..=2099).contains(&anchor.year())
            || (self.cadence == Cadence::Interval
                && !self
                    .interval_minutes
                    .is_some_and(|minutes| (1..=10080).contains(&minutes)))
        {
            return Err(invalid());
        }
        if local_timestamp(timezone, anchor).is_none() {
            return Err(AppError::validation(
                "The start time falls in a daylight-saving gap. Choose another time.",
            ));
        }
        Ok((timezone, anchor))
    }

    fn next_after(&self, after: i64) -> AppResult<Option<i64>> {
        let (zone, anchor) = self.validate()?;
        let start = local_timestamp(zone, anchor).ok_or_else(AppError::internal)?;
        if start > after {
            return Ok(Some(start));
        }
        let period = match self.cadence {
            Cadence::Once => return Ok(None),
            Cadence::Hourly => Some(3600),
            Cadence::Interval => self.interval_minutes.map(|minutes| i64::from(minutes) * 60),
            _ => None,
        };
        if let Some(period) = period {
            return Ok(Some(start + ((after - start) / period + 1) * period));
        }
        let after_date = DateTime::<Utc>::from_timestamp(after, 0)
            .ok_or_else(AppError::internal)?
            .with_timezone(&zone)
            .date_naive();
        let mut date = after_date.max(anchor.date());
        for _ in 0..370 {
            let matching = match self.cadence {
                Cadence::Daily => true,
                Cadence::Weekly => date.weekday() == anchor.weekday(),
                Cadence::Monthly => date.day() == anchor.day(),
                _ => false,
            };
            if matching
                && let Some(candidate) = local_timestamp(zone, date.and_time(anchor.time()))
                && candidate > after
            {
                return Ok(Some(candidate));
            }
            date = date
                .checked_add_days(Days::new(1))
                .ok_or_else(AppError::internal)?;
        }
        Err(AppError::internal())
    }

    fn latest_between(&self, due: i64, now: i64) -> AppResult<i64> {
        let window = match self.cadence {
            Cadence::Once => return Ok(due),
            Cadence::Hourly => 3600,
            Cadence::Interval => 60 * i64::from(self.interval_minutes.unwrap_or(1)),
            _ => 64 * 86400,
        };
        let mut next = due;
        let mut cursor = due.saturating_sub(1).max(now - window - 1);
        while let Some(candidate) = self.next_after(cursor)? {
            if candidate > now {
                break;
            }
            next = candidate;
            cursor = candidate;
        }
        Ok(next)
    }
}

fn local_timestamp(timezone: Tz, local: NaiveDateTime) -> Option<i64> {
    match timezone.from_local_datetime(&local) {
        LocalResult::Single(value) => Some(value.timestamp()),
        LocalResult::Ambiguous(a, b) => Some(a.timestamp().min(b.timestamp())),
        LocalResult::None => None,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    pub workspace_id: String,
    #[serde(skip)]
    revision: String,
    pub playbook_id: String,
    pub version: i64,
    pub specification: Specification,
    pub parameters: Parameters,
    pub next_at: Option<i64>,
    pub last_at: Option<i64>,
    pub state: String,
}

fn row(row: SqliteRow) -> AppResult<Schedule> {
    Ok(Schedule {
        id: row.get("id"),
        workspace_id: row.get("workspace_id"),
        revision: row.get("revision"),
        playbook_id: row.get("playbook_id"),
        version: row.get("version"),
        specification: serde_json::from_str(row.get("specification"))
            .map_err(|_| AppError::storage())?,
        parameters: serde_json::from_str(row.get("parameters")).map_err(|_| AppError::storage())?,
        next_at: row.get("next_at"),
        last_at: row.get("last_at"),
        state: row.get("state"),
    })
}

pub async fn list(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<Schedule>> {
    sqlx::query("SELECT * FROM automation_schedules WHERE workspace_id=? ORDER BY next_at IS NULL,next_at,id")
        .bind(workspace).fetch_all(pool).await.map_err(repo::db)?.into_iter().map(row).collect()
}

pub async fn save(pool: &SqlitePool, workspace: &str, input: SaveSchedule) -> AppResult<String> {
    let book = repo::get(pool, workspace, &input.playbook_id, Some(input.version)).await?;
    book.definition.validate_parameters(&input.parameters)?;
    let next = input
        .specification
        .next_after(repo::now() - 1)?
        .ok_or_else(|| AppError::validation("Choose a future execution time."))?;
    let id = input.id.clone().unwrap_or_else(repo::id);
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(repo::db)?;
    let approved: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM automation_playbooks p JOIN automation_approvals a ON a.playbook_id=p.id AND a.version=p.current_version WHERE p.id=? AND p.workspace_id=? AND p.current_version=? AND p.state='enabled')")
        .bind(&input.playbook_id).bind(workspace).bind(input.version).fetch_one(&mut *tx).await.map_err(repo::db)?;
    if !approved {
        return Err(AppError::validation(
            "Enable and approve the current playbook version before scheduling.",
        ));
    }
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM automation_schedules WHERE workspace_id=?")
            .bind(workspace)
            .fetch_one(&mut *tx)
            .await
            .map_err(repo::db)?;
    let spec = repo::encode(&input.specification)?;
    let params = repo::encode(&input.parameters)?;
    if params.len() > 8_192 {
        return Err(AppError::validation("Scheduled parameters exceed 8 KiB."));
    }
    let revision = repo::id();
    let changed = if input.id.is_some() {
        sqlx::query("UPDATE automation_schedules SET playbook_id=?,version=?,specification=?,parameters=?,next_at=?,state='enabled',revision=? WHERE id=? AND workspace_id=?")
            .bind(&input.playbook_id).bind(input.version).bind(spec).bind(params).bind(next).bind(&revision).bind(&id).bind(workspace).execute(&mut *tx).await.map_err(repo::db)?
    } else {
        if count >= 200 {
            return Err(AppError::validation(
                "The workspace has reached its schedule limit.",
            ));
        }
        sqlx::query("INSERT INTO automation_schedules(id,workspace_id,playbook_id,version,specification,parameters,next_at,state,revision) VALUES(?,?,?,?,?,?,?,'enabled',?)")
            .bind(&id)
            .bind(workspace)
            .bind(&input.playbook_id)
            .bind(input.version)
            .bind(spec)
            .bind(params)
            .bind(next)
            .bind(&revision)
            .execute(&mut *tx)
            .await
            .map_err(repo::db)?
    };
    if changed.rows_affected() != 1 {
        return Err(AppError::validation("The schedule is unavailable."));
    }
    tx.commit().await.map_err(repo::db)?;
    Ok(id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveSchedule {
    pub id: Option<String>,
    pub playbook_id: String,
    pub version: i64,
    pub specification: Specification,
    pub parameters: Parameters,
}

pub async fn set_state(pool: &SqlitePool, workspace: &str, id: &str, state: &str) -> AppResult<()> {
    let changed = match state {
        "paused" | "disabled" => sqlx::query("UPDATE automation_schedules SET state=? WHERE workspace_id=? AND id=? AND state IN ('enabled','paused','needs_review','disabled')")
            .bind(state).bind(workspace).bind(id).execute(pool).await.map_err(repo::db)?,
        "enabled" => sqlx::query("UPDATE automation_schedules SET state='enabled' WHERE workspace_id=? AND id=? AND state='paused' AND next_at IS NOT NULL
            AND EXISTS(SELECT 1 FROM automation_playbooks p JOIN automation_approvals a ON a.playbook_id=p.id AND a.version=p.current_version
                WHERE p.id=automation_schedules.playbook_id AND p.current_version=automation_schedules.version AND p.state='enabled')")
            .bind(workspace).bind(id).execute(pool).await.map_err(repo::db)?,
        "delete" => sqlx::query("DELETE FROM automation_schedules WHERE workspace_id=? AND id=?")
            .bind(workspace).bind(id).execute(pool).await.map_err(repo::db)?,
        _ => return Err(AppError::validation("Invalid schedule action.")),
    };
    if changed.rows_affected() != 1 {
        return Err(AppError::validation(
            "Edit this schedule and confirm its approved version before resuming.",
        ));
    }
    Ok(())
}

async fn due(pool: &SqlitePool, at: i64) -> AppResult<Vec<Schedule>> {
    sqlx::query("SELECT * FROM automation_schedules s WHERE state='enabled' AND next_at<=?
        AND NOT EXISTS(SELECT 1 FROM automation_controls c WHERE c.workspace_id=s.workspace_id AND paused=1)
        ORDER BY next_at,id LIMIT 16")
        .bind(at).fetch_all(pool).await.map_err(repo::db)?.into_iter().map(row).collect()
}

async fn advance_without_run(
    pool: &SqlitePool,
    schedule: &Schedule,
    next: Option<i64>,
    event: &str,
    needs_review: bool,
) -> AppResult<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(repo::db)?;
    let state = if needs_review {
        "needs_review"
    } else if next.is_some() {
        "enabled"
    } else {
        "completed"
    };
    let changed = sqlx::query("UPDATE automation_schedules SET next_at=?,state=? WHERE id=? AND workspace_id=? AND state='enabled' AND next_at=? AND revision=?")
        .bind(next).bind(state).bind(&schedule.id).bind(&schedule.workspace_id).bind(schedule.next_at).bind(&schedule.revision).execute(&mut *tx).await.map_err(repo::db)?;
    if changed.rows_affected() == 1 {
        sqlx::query("INSERT INTO automation_notifications(id,workspace_id,event,severity,created_at) VALUES(?,?,?,'medium',?)")
            .bind(repo::id()).bind(&schedule.workspace_id).bind(event).bind(repo::now()).execute(&mut *tx).await.map_err(repo::db)?;
    }
    tx.commit().await.map_err(repo::db)
}

pub async fn tick(services: &Services, at: i64) -> AppResult<()> {
    let pool = services.storage.pool();
    for schedule in due(pool, at).await? {
        let Some(due) = schedule.next_at else {
            continue;
        };
        let next = schedule.specification.next_after(at)?;
        let missed = at - due > MISSED_GRACE;
        let occurrence = match (missed, schedule.specification.missed) {
            (false, _) => due,
            (true, Missed::Latest) => schedule.specification.latest_between(due, at)?,
            (true, Missed::Skip | Missed::Manual) => {
                let needs_review = matches!(schedule.specification.missed, Missed::Manual);
                advance_without_run(pool, &schedule, next, "schedule.missed", needs_review).await?;
                continue;
            }
        };
        let book = repo::get(
            pool,
            &schedule.workspace_id,
            &schedule.playbook_id,
            Some(schedule.version),
        )
        .await?;
        let dispatch = Dispatch {
            id: schedule.id.clone(),
            due: occurrence,
            expected: due,
            revision: schedule.revision.clone(),
            next,
        };
        match services
            .automation
            .start(
                services.storage.clone(),
                services.connections.clone(),
                schedule.workspace_id.clone(),
                book,
                schedule.parameters.clone(),
                Trigger {
                    schedule: Some(dispatch),
                    selected_step: None,
                    ai: Some(services.ai.clone()),
                },
            )
            .await
        {
            Ok(_) => {}
            Err(error) if error.code == ErrorCode::SessionAlreadyExists => continue,
            Err(error) if error.code == ErrorCode::ValidationError => {
                advance_without_run(pool, &schedule, next, "schedule.needs_review", true).await?
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub async fn run(services: Arc<Services>) {
    let mut timer = tokio::time::interval(Duration::from_secs(5));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_cleanup = 0;
    loop {
        timer.tick().await;
        if services.automation.is_stopping() {
            break;
        }
        let at = repo::now();
        if at - last_cleanup >= 3_600 {
            last_cleanup = at;
            if let Err(error) = super::policy::prune(&services.storage, at).await {
                tracing::warn!(
                    code = error.code.as_str(),
                    "automation retention could not be applied"
                );
            }
        }
        if let Err(error) = tick(&services, at).await {
            tracing::warn!(code = error.code.as_str(), "local scheduler tick failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn instant(value: &str) -> i64 {
        DateTime::parse_from_rfc3339(value).unwrap().timestamp()
    }

    #[test]
    fn daily_runs_skip_dst_gap_and_choose_first_duplicate_hour() {
        let s = Specification {
            cadence: Cadence::Daily,
            timezone: "America/New_York".into(),
            starts_local: "2026-03-07T02:30".into(),
            interval_minutes: None,
            missed: Missed::Latest,
        };
        assert_eq!(
            s.next_after(instant("2026-03-07T07:30:00Z")).unwrap(),
            Some(instant("2026-03-09T06:30:00Z"))
        );
        let s = Specification {
            starts_local: "2026-10-31T01:30".into(),
            ..s
        };
        assert_eq!(
            s.next_after(instant("2026-10-31T05:30:00Z")).unwrap(),
            Some(instant("2026-11-01T05:30:00Z"))
        );
        assert_eq!(
            s.next_after(instant("2026-11-01T05:30:00Z")).unwrap(),
            Some(instant("2026-11-02T06:30:00Z"))
        );
    }

    #[test]
    fn monthly_dates_skip_short_months_and_long_sleep_selects_one_occurrence() {
        let s = Specification {
            cadence: Cadence::Monthly,
            timezone: "UTC".into(),
            starts_local: "2026-01-31T09:00".into(),
            interval_minutes: None,
            missed: Missed::Latest,
        };
        let anchor = instant("2026-01-31T09:00:00Z");
        assert_eq!(
            s.next_after(anchor).unwrap(),
            Some(instant("2026-03-31T09:00:00Z"))
        );
        assert_eq!(
            s.latest_between(anchor, instant("2026-12-28T23:00:00Z"))
                .unwrap(),
            instant("2026-10-31T09:00:00Z")
        );
    }
}
