use crate::core::errors::{AppError, AppResult};
use crate::database::query::{quote_identifier, validate_identifier};
use crate::features::query_library::timestamp;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

pub const SAMPLE_LIMIT: usize = 50;
pub const SNAPSHOT_ROW_LIMIT: usize = 100;
pub(super) const RESULT_BYTE_LIMIT: usize = 65_536;
pub const TIMEOUT_MS: u32 = 15_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Check {
    Missing,
    Duplicate,
    RowCount {
        minimum: u32,
        maximum: u32,
    },
    Allowed {
        values: Vec<String>,
    },
    Range {
        minimum: String,
        maximum: String,
    },
    Ordered {
        other_column: String,
    },
    Balance {
        source_total: String,
        source_join: String,
        related_schema: String,
        related_table: String,
        related_join: String,
        related_amount: String,
        related_status: String,
        included_status: String,
        tolerance: String,
    },
    Orphan {
        related_schema: String,
        related_table: String,
        related_column: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    pub name: String,
    pub description: String,
    pub severity: String,
    pub connection_id: String,
    pub database: String,
    pub schema: String,
    pub table: String,
    pub column: String,
    pub key_column: String,
    pub check: Check,
    pub permitted_violations: u32,
    #[serde(default)]
    pub tags: Vec<String>,
}

pub struct Plan {
    pub sql: String,
    pub values: Vec<String>,
}

pub fn plan(config: &Config) -> AppResult<Plan> {
    if config.name.trim().is_empty()
        || config.name.len() > 120
        || config.description.len() > 3000
        || !matches!(
            config.severity.as_str(),
            "informational" | "low" | "medium" | "high" | "critical"
        )
        || uuid::Uuid::parse_str(&config.connection_id).is_err()
        || config.tags.len() > 20
        || config
            .tags
            .iter()
            .any(|tag| tag.trim().is_empty() || tag.len() > 50 || tag.chars().any(char::is_control))
    {
        return Err(AppError::validation(
            "Enter valid rule details and choose a connection.",
        ));
    }
    validate_identifier(&config.database, "database")?;
    if let Check::RowCount { minimum, maximum } = config.check {
        if minimum > maximum || config.permitted_violations != 0 {
            return Err(AppError::validation(
                "Use ordered row count bounds and zero permitted violations.",
            ));
        }
        let table = format!(
            "{}.{}",
            quote_identifier(&config.schema)?,
            quote_identifier(&config.table)?
        );
        return Ok(Plan {
            sql: format!(
                "SELECT evaluated, CASE WHEN evaluated BETWEEN $1::pg_catalog.text::pg_catalog.int8 AND $2::pg_catalog.text::pg_catalog.int8 THEN 0::pg_catalog.int8 ELSE 1::pg_catalog.int8 END, '[]'::pg_catalog.text FROM (SELECT pg_catalog.count(*) AS evaluated FROM ONLY {table}) counts"
            ),
            values: vec![minimum.to_string(), maximum.to_string()],
        });
    }
    let source = format!(
        "{}.{}",
        quote_identifier(&config.schema)?,
        quote_identifier(&config.table)?
    );
    let key = quote_identifier(&config.key_column)?;
    let column = quote_identifier(&config.column)?;
    let subject = format!("s.{column}");
    let mut values = Vec::new();
    let predicate = match &config.check {
        Check::RowCount { .. } => unreachable!("handled before row predicates"),
        Check::Missing => {
            format!("{subject} IS NULL OR pg_catalog.btrim({subject}::pg_catalog.text) = ''")
        }
        Check::Duplicate => format!(
            "{subject} IS NOT NULL AND pg_catalog.count(*) OVER (PARTITION BY {subject}) > 1"
        ),
        Check::Allowed { values: allowed } => {
            if allowed.is_empty()
                || allowed.len() > 40
                || allowed
                    .iter()
                    .any(|value| value.len() > 256 || value.contains('\0'))
            {
                return Err(AppError::validation(
                    "Enter between 1 and 40 bounded allowed values.",
                ));
            }
            values = allowed.clone();
            let parameters = (1..=values.len())
                .map(|index| format!("${index}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{subject} IS NOT NULL AND {subject}::pg_catalog.text NOT IN ({parameters})")
        }
        Check::Range { minimum, maximum } => {
            if ![minimum, maximum].into_iter().all(|value| {
                value.len() <= 80
                    && !value.is_empty()
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'.'))
                    && value.parse::<f64>().is_ok()
            }) {
                return Err(AppError::validation("Enter two finite decimal bounds."));
            }
            values.extend([minimum.clone(), maximum.clone()]);
            format!(
                "{subject} IS NOT NULL AND ({subject}::pg_catalog.numeric = 'NaN'::pg_catalog.numeric OR {subject}::pg_catalog.numeric NOT BETWEEN $1::pg_catalog.text::pg_catalog.numeric AND $2::pg_catalog.text::pg_catalog.numeric)"
            )
        }
        Check::Ordered { other_column } => {
            format!("{subject} > s.{}", quote_identifier(other_column)?)
        }
        Check::Balance {
            source_total,
            source_join,
            related_schema,
            related_table,
            related_join,
            related_amount,
            related_status,
            included_status,
            tolerance,
        } => {
            if included_status.is_empty()
                || included_status.len() > 256
                || included_status.contains('\0')
                || tolerance.is_empty()
                || tolerance.len() > 80
                || !tolerance.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                || tolerance.parse::<f64>().is_err()
            {
                return Err(AppError::validation(
                    "Enter an included payment status and a nonnegative decimal tolerance.",
                ));
            }
            let total = quote_identifier(source_total)?;
            let source_key = quote_identifier(source_join)?;
            let related = format!(
                "{}.{}",
                quote_identifier(related_schema)?,
                quote_identifier(related_table)?
            );
            let related_key = quote_identifier(related_join)?;
            let amount = quote_identifier(related_amount)?;
            let status = quote_identifier(related_status)?;
            values.extend([included_status.clone(), tolerance.clone()]);
            format!("{subject} IS NOT NULL AND s.{total} IS NOT NULL AND s.{source_key} IS NOT NULL AND (
              {subject}::pg_catalog.numeric = 'NaN'::pg_catalog.numeric OR
              pg_catalog.abs(({subject}::pg_catalog.numeric - (s.{total}::pg_catalog.numeric - coalesce(
                (SELECT pg_catalog.sum(r.{amount}::pg_catalog.numeric) FROM ONLY {related} r
                WHERE r.{related_key} = s.{source_key} AND r.{status}::pg_catalog.text = $1), 0)))) > $2::pg_catalog.text::pg_catalog.numeric)")
        }
        Check::Orphan {
            related_schema,
            related_table,
            related_column,
        } => {
            let related = format!(
                "{}.{}",
                quote_identifier(related_schema)?,
                quote_identifier(related_table)?
            );
            let related_key = quote_identifier(related_column)?;
            format!(
                "{subject} IS NOT NULL AND NOT EXISTS (SELECT 1 FROM ONLY {related} r WHERE r.{related_key} = {subject})"
            )
        }
    };
    let sql = format!(
        "WITH checks AS MATERIALIZED (SELECT s.{key} AS key, ({predicate}) AS violation FROM ONLY {source} s)
         SELECT pg_catalog.count(*) AS evaluated, pg_catalog.count(*) FILTER (WHERE violation) AS violations,
           (SELECT coalesce(pg_catalog.json_agg(pg_catalog.left(key::pg_catalog.text, 257) ORDER BY key), '[]'::pg_catalog.json)::pg_catalog.text
            FROM (SELECT key FROM checks WHERE violation ORDER BY key LIMIT {SAMPLE_LIMIT}) sample) AS sample
         FROM checks");
    Ok(Plan { sql, values })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub version: i64,
    pub enabled: bool,
    pub archived: bool,
    pub config: Config,
    pub created_at: String,
    pub updated_at: String,
}

fn rule_row(row: sqlx::sqlite::SqliteRow) -> AppResult<Rule> {
    Ok(Rule {
        id: row.get("id"),
        version: row.get("current_version"),
        enabled: row.get("enabled"),
        archived: row.get("archived"),
        config: serde_json::from_str(row.get("config")).map_err(|_| AppError::storage())?,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}
const RULE_SELECT: &str = "SELECT r.*, v.config FROM verification_rules r JOIN verification_rule_versions v ON v.rule_id=r.id AND v.version=r.current_version";

pub async fn rules(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<Rule>> {
    sqlx::query(&format!(
        "{RULE_SELECT} WHERE r.workspace_id=? ORDER BY r.updated_at DESC,r.id LIMIT 500"
    ))
    .bind(workspace)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())?
    .into_iter()
    .map(rule_row)
    .collect()
}

pub async fn rule(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<Rule> {
    rule_row(
        sqlx::query(&format!("{RULE_SELECT} WHERE r.workspace_id=? AND r.id=?"))
            .bind(workspace)
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|_| AppError::storage())?
            .ok_or_else(|| AppError::validation("Verification rule is unavailable."))?,
    )
}

pub async fn save(
    pool: &SqlitePool,
    workspace: &str,
    id: Option<String>,
    config: Config,
    enabled: bool,
    archived: bool,
) -> AppResult<Rule> {
    plan(&config)?;
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let allowed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM connections WHERE workspace_id=? AND id=? AND engine='postgresql' AND read_only=1)")
        .bind(workspace).bind(&config.connection_id).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?;
    if !allowed {
        return Err(AppError::validation(
            "Choose a read-only PostgreSQL profile in this workspace.",
        ));
    }
    let now = timestamp();
    let encoded = serde_json::to_string(&config).map_err(|_| AppError::storage())?;
    let (id, version, insert) = if let Some(id) = id {
        let (previous, old): (i64, String) = sqlx::query_as(
            &format!("{RULE_SELECT} WHERE r.workspace_id=? AND r.id=?")
                .replace("r.*, v.config", "r.current_version, v.config"),
        )
        .bind(workspace)
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("Verification rule is unavailable."))?;
        let changed = old != encoded;
        if changed && previous >= 1000 {
            return Err(AppError::validation(
                "This rule has reached its version limit.",
            ));
        }
        let version = previous + i64::from(changed);
        sqlx::query("UPDATE verification_rules SET enabled=?,archived=?,current_version=?,updated_at=? WHERE id=?")
            .bind(enabled).bind(archived).bind(version).bind(&now).bind(&id).execute(&mut *tx).await.map_err(|_| AppError::storage())?;
        (id, version, changed)
    } else {
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM verification_rules WHERE workspace_id=?")
                .bind(workspace)
                .fetch_one(&mut *tx)
                .await
                .map_err(|_| AppError::storage())?;
        if count >= 500 {
            return Err(AppError::validation(
                "This workspace has reached its rule limit.",
            ));
        }
        let id = uuid::Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO verification_rules VALUES(?,?,?,?,1,?,?)")
            .bind(&id)
            .bind(workspace)
            .bind(enabled)
            .bind(archived)
            .bind(&now)
            .bind(&now)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
        (id, 1, true)
    };
    if insert {
        sqlx::query("INSERT INTO verification_rule_versions VALUES(?,?,?)")
            .bind(&id)
            .bind(version)
            .bind(encoded)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    }
    tx.commit().await.map_err(|_| AppError::storage())?;
    rule(pool, workspace, &id).await
}

pub async fn delete_rule(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<()> {
    let deleted = sqlx::query(
        "DELETE FROM verification_rules WHERE id=? AND workspace_id=? AND NOT EXISTS (
            SELECT 1 FROM verification_suites s, json_each(s.rule_ids) member
            WHERE s.workspace_id=verification_rules.workspace_id AND member.value=verification_rules.id
        ) AND NOT EXISTS (SELECT 1 FROM verification_runs WHERE rule_id=verification_rules.id)",
    )
    .bind(id)
    .bind(workspace)
    .execute(pool)
    .await;
    match deleted {
        Ok(deleted) if deleted.rows_affected() == 1 => Ok(()),
        Ok(_) => Err(AppError::validation(
            "Rule is unavailable, belongs to a suite, or has run history. Archive the rule to retain its references.",
        )),
        Err(sqlx::Error::Database(error)) if error.is_foreign_key_violation() => Err(
            AppError::validation("Archive this rule to retain its verification history."),
        ),
        Err(_) => Err(AppError::storage()),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub evaluated: String,
    pub violations: String,
    pub keys: Vec<String>,
    pub truncated: bool,
    pub outcome: String,
    pub elapsed_ms: u64,
    pub sql: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub rule_id: String,
    pub version: i64,
    pub investigation_id: Option<String>,
    pub suite_id: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub status: String,
    pub result: Option<Outcome>,
    pub error: Option<String>,
    pub config: Config,
}

fn run_row(row: sqlx::sqlite::SqliteRow) -> AppResult<Run> {
    let result: Option<String> = row.get("result");
    Ok(Run {
        id: row.get("id"),
        rule_id: row.get("rule_id"),
        version: row.get("version"),
        investigation_id: row.get("investigation_id"),
        suite_id: row.get("suite_id"),
        started_at: row.get("started_at"),
        finished_at: row.get("finished_at"),
        status: row.get("status"),
        error: row.get("error"),
        result: result
            .map(|data| serde_json::from_str(&data))
            .transpose()
            .map_err(|_| AppError::storage())?,
        config: serde_json::from_str(row.get("config")).map_err(|_| AppError::storage())?,
    })
}
const RUN_SELECT: &str = "SELECT runs.*, versions.config FROM verification_runs runs JOIN verification_rule_versions versions ON versions.rule_id=runs.rule_id AND versions.version=runs.version";

pub async fn runs(
    pool: &SqlitePool,
    workspace: &str,
    investigation: Option<&str>,
    before: Option<(&str, &str)>,
    active: impl FnOnce() -> AppResult<Vec<String>>,
) -> AppResult<Vec<Run>> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let active = serde_json::to_string(&active()?).map_err(|_| AppError::storage())?;
    let cutoff = (chrono::Utc::now() - chrono::Duration::minutes(10))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    sqlx::query("UPDATE verification_runs SET status='failed',finished_at=?,error='Verification ended without a completed result.'
        WHERE workspace_id=? AND status='running' AND started_at < ? AND id NOT IN (SELECT value FROM json_each(?))
        AND NOT EXISTS(SELECT 1 FROM automation_runs a WHERE a.id=verification_runs.automation_run_id AND a.status='running')")
        .bind(timestamp()).bind(workspace).bind(cutoff).bind(active).execute(&mut *tx).await.map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    let before_started_at = before.map(|cursor| cursor.0);
    let before_id = before.map(|cursor| cursor.1);
    sqlx::query(&format!("{RUN_SELECT} WHERE runs.workspace_id=? AND ( ? IS NULL OR runs.investigation_id=? ) AND ( ? IS NULL OR runs.started_at < ? OR ( runs.started_at = ? AND runs.id < ? ) ) ORDER BY runs.started_at DESC,runs.id DESC LIMIT 100"))
        .bind(workspace)
        .bind(investigation)
        .bind(investigation)
        .bind(before_started_at)
        .bind(before_started_at)
        .bind(before_started_at)
        .bind(before_id)
        .fetch_all(pool).await.map_err(|_| AppError::storage())?.into_iter().map(run_row).collect()
}

pub async fn run(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<Run> {
    run_row(
        sqlx::query(&format!(
            "{RUN_SELECT} WHERE runs.workspace_id=? AND runs.id=?"
        ))
        .bind(workspace)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("Verification run is unavailable."))?,
    )
}

pub async fn start(
    pool: &SqlitePool,
    workspace: &str,
    rule: &Rule,
    id: &str,
    investigation: Option<&str>,
    suite: Option<&str>,
) -> AppResult<()> {
    start_with_automation(pool, workspace, rule, id, investigation, suite, None).await
}

pub async fn start_with_automation(
    pool: &SqlitePool,
    workspace: &str,
    rule: &Rule,
    id: &str,
    investigation: Option<&str>,
    suite: Option<&str>,
    automation: Option<&str>,
) -> AppResult<()> {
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
        .bind(&rule.config.connection_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
        if !allowed {
            tx.rollback().await.map_err(|_| AppError::storage())?;
            return Err(AppError::validation(
                "Choose an active investigation using this connection.",
            ));
        }
    }
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM verification_runs WHERE workspace_id=?")
            .bind(workspace)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    if count >= 1000 {
        return Err(AppError::validation(
            "Delete unused runs to free verification storage.",
        ));
    }
    sqlx::query("INSERT INTO verification_runs(id,workspace_id,rule_id,version,investigation_id,suite_id,started_at,status,automation_run_id) VALUES(?,?,?,?,?,?,?,'running',?)")
        .bind(id).bind(workspace).bind(&rule.id).bind(rule.version).bind(investigation).bind(suite).bind(timestamp()).bind(automation).execute(&mut *tx).await.map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn finish(
    pool: &SqlitePool,
    id: &str,
    status: &str,
    result: Option<&Outcome>,
    error: Option<&str>,
) -> AppResult<()> {
    let result = result
        .map(|result| {
            let mut result = result.clone();
            loop {
                let json = serde_json::to_string(&result).map_err(|_| AppError::storage())?;
                if json.len() <= RESULT_BYTE_LIMIT {
                    break Ok(json);
                }
                if result.keys.pop().is_none() {
                    break Err(AppError::storage());
                }
                result.truncated = true;
            }
        })
        .transpose()?;
    let updated = sqlx::query("UPDATE verification_runs SET finished_at=?,status=?,result=?,error=? WHERE id=? AND status='running'")
        .bind(timestamp()).bind(status).bind(result).bind(error).bind(id).execute(pool).await.map_err(|_| AppError::storage())?;
    if updated.rows_affected() != 1 {
        return Err(AppError::storage());
    }
    Ok(())
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suite {
    pub id: String,
    pub name: String,
    pub rule_ids: Vec<String>,
}

pub async fn suites(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<Suite>> {
    sqlx::query("SELECT id,name,rule_ids FROM verification_suites WHERE workspace_id=? ORDER BY updated_at DESC LIMIT 100")
        .bind(workspace).fetch_all(pool).await.map_err(|_| AppError::storage())?.into_iter()
        .map(|row| Ok(Suite { id: row.get("id"), name: row.get("name"),
            rule_ids: serde_json::from_str(row.get("rule_ids")).map_err(|_| AppError::storage())? })).collect()
}

pub async fn save_suite(pool: &SqlitePool, workspace: &str, suite: Suite) -> AppResult<()> {
    if uuid::Uuid::parse_str(&suite.id).is_err()
        || suite.name.trim().is_empty()
        || suite.name.len() > 120
        || suite.rule_ids.is_empty()
        || suite.rule_ids.len() > 20
        || suite
            .rule_ids
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            != suite.rule_ids.len()
    {
        return Err(AppError::validation(
            "Choose a suite name and up to 20 distinct rules.",
        ));
    }
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    for id in &suite.rule_ids {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM verification_rules WHERE workspace_id=? AND id=?)",
        )
        .bind(workspace)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
        if !exists {
            return Err(AppError::validation("A rule in this suite is unavailable."));
        }
    }
    let payload = serde_json::to_string(&suite.rule_ids).map_err(|_| AppError::storage())?;
    let result = sqlx::query("INSERT INTO verification_suites
        SELECT ?,?,?,?,? WHERE (SELECT count(*) FROM verification_suites WHERE workspace_id=?)<100 OR
          EXISTS(SELECT 1 FROM verification_suites WHERE id=? AND workspace_id=?)
        ON CONFLICT(id) DO UPDATE SET name=excluded.name,rule_ids=excluded.rule_ids,updated_at=excluded.updated_at
        WHERE verification_suites.workspace_id=excluded.workspace_id")
        .bind(&suite.id).bind(workspace).bind(suite.name.trim()).bind(payload).bind(timestamp())
        .bind(workspace).bind(&suite.id).bind(workspace).execute(&mut *tx).await.map_err(|_| AppError::storage())?;
    if result.rows_affected() != 1 {
        return Err(AppError::validation(
            "Suite limit reached or suite unavailable.",
        ));
    }
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnapshotSpec {
    pub name: String,
    pub connection_id: String,
    pub database: String,
    pub schema: String,
    pub table: String,
    pub key_column: String,
    pub key_filter: Option<String>,
    pub columns: Vec<String>,
}

impl SnapshotSpec {
    pub fn validate(&self) -> AppResult<()> {
        if self.name.trim().is_empty()
            || self.name.len() > 120
            || self.columns.is_empty()
            || self.columns.len() > 6
            || self
                .columns
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != self.columns.len()
            || self.columns.contains(&self.key_column)
            || uuid::Uuid::parse_str(&self.connection_id).is_err()
        {
            return Err(AppError::validation(
                "Name the snapshot and choose a key and one to six distinct data columns.",
            ));
        }
        if self
            .key_filter
            .as_ref()
            .is_some_and(|value| value.len() > 1024 || value.contains('\0'))
        {
            return Err(AppError::validation("Choose a bounded record key."));
        }
        validate_identifier(&self.database, "database")?;
        validate_identifier(&self.schema, "schema")?;
        validate_identifier(&self.table, "table")?;
        validate_identifier(&self.key_column, "key")?;
        for column in &self.columns {
            validate_identifier(column, "column")?;
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotData {
    pub key_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_key_filter: Option<String>,
    pub column_types: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub truncated: bool,
}

impl SnapshotData {
    pub fn filter_key(&self, spec: &SnapshotSpec) -> Option<String> {
        let filter = spec.key_filter.as_ref()?;
        let value = self
            .effective_key_filter
            .as_ref()
            .or_else(|| {
                self.rows
                    .first()
                    .and_then(|row| row.first())
                    .and_then(Option::as_ref)
            })
            .unwrap_or(filter);
        let canonical = match self.key_type.as_str() {
            "numeric" => numeric_filter_identity(value),
            "int2" | "int4" | "int8" => value
                .trim()
                .parse::<i64>()
                .ok()
                .map(|number| number.to_string()),
            "uuid" => uuid::Uuid::parse_str(value).ok().map(|id| id.to_string()),
            _ => None,
        };
        Some(canonical.unwrap_or_else(|| value.to_owned()))
    }
}

// Compare legacy numeric filter spellings exactly, including equivalent exponents.
fn numeric_filter_identity(value: &str) -> Option<String> {
    let value = value.trim();
    let (mantissa, exponent) = match value.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent.parse::<i64>().ok()?),
        None => (value, 0),
    };
    let (negative, unsigned) = match mantissa.as_bytes().first() {
        Some(b'-' | b'+') => (mantissa.starts_with('-'), &mantissa[1..]),
        _ => (false, mantissa),
    };
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if (whole.is_empty() && fraction.is_empty())
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let digits = format!("{whole}{fraction}");
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some("0".to_owned());
    }
    let significant = digits.trim_end_matches('0');
    let scale = exponent
        .checked_sub(fraction.len() as i64)?
        .checked_add((digits.len() - significant.len()) as i64)?;
    let sign = if negative { "-" } else { "" };
    Some(format!("{sign}{significant}e{scale}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotSummary {
    pub id: String,
    pub source: SnapshotSpec,
    pub captured_at: String,
    pub bytes: i64,
    pub investigation_id: Option<String>,
}

pub async fn snapshots(
    pool: &SqlitePool,
    workspace: &str,
    investigation: Option<&str>,
) -> AppResult<Vec<SnapshotSummary>> {
    sqlx::query("SELECT id,source,captured_at,investigation_id,length(CAST(payload AS BLOB)) AS bytes FROM verification_snapshots
        WHERE workspace_id=? AND (? IS NULL OR investigation_id=?) ORDER BY captured_at DESC LIMIT 50")
        .bind(workspace).bind(investigation).bind(investigation).fetch_all(pool).await.map_err(|_| AppError::storage())?.into_iter()
        .map(|row| Ok(SnapshotSummary { id: row.get("id"), source: serde_json::from_str(row.get("source")).map_err(|_| AppError::storage())?,
            captured_at: row.get("captured_at"), bytes: row.get("bytes"), investigation_id: row.get("investigation_id") })).collect()
}

pub async fn snapshot(
    pool: &SqlitePool,
    workspace: &str,
    id: &str,
) -> AppResult<(SnapshotSpec, SnapshotData)> {
    let (source, payload): (String, String) = sqlx::query_as(
        "SELECT source,payload FROM verification_snapshots WHERE workspace_id=? AND id=?",
    )
    .bind(workspace)
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AppError::storage())?
    .ok_or_else(|| AppError::validation("Snapshot is unavailable."))?;
    Ok((
        serde_json::from_str(&source).map_err(|_| AppError::storage())?,
        serde_json::from_str(&payload).map_err(|_| AppError::storage())?,
    ))
}

pub async fn save_snapshot(
    pool: &SqlitePool,
    workspace: &str,
    investigation: Option<&str>,
    spec: &SnapshotSpec,
    data: &SnapshotData,
) -> AppResult<String> {
    save_snapshot_with_id(
        pool,
        workspace,
        investigation,
        spec,
        data,
        uuid::Uuid::new_v4().to_string(),
    )
    .await
}

pub async fn save_snapshot_with_id(
    pool: &SqlitePool,
    workspace: &str,
    investigation: Option<&str>,
    spec: &SnapshotSpec,
    data: &SnapshotData,
    id: String,
) -> AppResult<String> {
    let source = serde_json::to_string(spec).map_err(|_| AppError::storage())?;
    let payload = serde_json::to_string(data).map_err(|_| AppError::storage())?;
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
            tx.rollback().await.map_err(|_| AppError::storage())?;
            return Err(AppError::validation(
                "Choose an active investigation using this connection.",
            ));
        }
    }
    let stored: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM verification_snapshots WHERE workspace_id=? AND id=?)",
    )
    .bind(workspace)
    .bind(&id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|_| AppError::storage())?;
    if stored {
        return Ok(id);
    }
    let (count, used): (i64, i64) = sqlx::query_as("SELECT count(*),coalesce(sum(length(CAST(payload AS BLOB))),0) FROM verification_snapshots WHERE workspace_id=?")
        .bind(workspace).fetch_one(&mut *tx).await.map_err(|_| AppError::storage())?;
    if count >= 50 || used + payload.len() as i64 > 16 * 1024 * 1024 || payload.len() > 1048576 {
        return Err(AppError::validation(
            "Snapshot storage limit reached. Delete unused snapshots or choose fewer columns.",
        ));
    }
    sqlx::query("INSERT INTO verification_snapshots VALUES(?,?,?,?,?,?)")
        .bind(&id)
        .bind(workspace)
        .bind(investigation)
        .bind(source)
        .bind(timestamp())
        .bind(payload)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(id)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn config() -> Config {
        Config {
            name: "Duplicate payment references".to_owned(),
            description: String::new(),
            severity: "high".to_owned(),
            connection_id: "00000000-0000-0000-0000-000000000002".to_owned(),
            database: "rowbeacon_test".to_owned(),
            schema: "public".to_owned(),
            table: "payments".to_owned(),
            column: "payment_reference".to_owned(),
            key_column: "id".to_owned(),
            check: Check::Duplicate,
            permitted_violations: 0,
            tags: vec!["payments".to_owned(), "integrity".to_owned()],
        }
    }

    #[test]
    fn isolates_parameters_and_quotes_identifiers() {
        let mut config = config();
        config.table = "ledger\"2026".to_owned();
        config.check = Check::Allowed {
            values: vec!["settled".to_owned(), "unusual; value".to_owned()],
        };
        let plan = plan(&config).unwrap();
        assert!(plan.sql.contains("\"ledger\"\"2026\""));
        assert!(plan.sql.contains("$1, $2"));
        assert!(!plan.sql.contains("unusual; value"));
        assert_eq!(plan.values, ["settled", "unusual; value"]);
        assert!(plan.sql.contains("LIMIT 50"));
    }

    #[test]
    fn matches_legacy_numeric_filter_spellings() {
        assert_eq!(
            numeric_filter_identity("01.00"),
            numeric_filter_identity("1e0")
        );
        assert_eq!(
            numeric_filter_identity("-0.00"),
            numeric_filter_identity("0")
        );
        assert_ne!(
            numeric_filter_identity("12.0"),
            numeric_filter_identity("1.20")
        );
        assert_eq!(
            numeric_filter_identity("1.20e-4"),
            numeric_filter_identity("0.000120")
        );
    }

    #[tokio::test]
    async fn historical_rule_configuration_survives_edit_and_restart() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("rowbeacon.db");
        let storage = crate::storage::Storage::open(&path).await.unwrap();
        let pool = storage.pool();
        let workspace = "00000000-0000-0000-0000-000000000001";
        let config = config();
        sqlx::query(
            "INSERT INTO connections(id,workspace_id,name,engine,read_only,created_at,updated_at)
            VALUES(?,?,'Fixture','postgresql',1,'2026-01-01','2026-01-01')",
        )
        .bind(&config.connection_id)
        .bind(workspace)
        .execute(pool)
        .await
        .unwrap();
        let original = save(pool, workspace, None, config.clone(), true, false)
            .await
            .unwrap();
        let unused = save(pool, workspace, None, config.clone(), true, false)
            .await
            .unwrap();
        save_suite(
            pool,
            workspace,
            Suite {
                id: uuid::Uuid::new_v4().to_string(),
                name: "Regression suite".to_owned(),
                rule_ids: vec![unused.id.clone()],
            },
        )
        .await
        .unwrap();
        assert!(delete_rule(pool, workspace, &unused.id).await.is_err());
        let execution = "00000000-0000-0000-0000-000000000003";
        start(pool, workspace, &original, execution, None, None)
            .await
            .unwrap();
        finish(
            pool,
            execution,
            "completed",
            Some(&Outcome {
                evaluated: "10".to_owned(),
                violations: "2".to_owned(),
                keys: (0..50)
                    .map(|n| format!("{n:03}{}", "\u{1}".repeat(253)))
                    .collect(),
                truncated: false,
                outcome: "failed".to_owned(),
                elapsed_ms: 1,
                sql: plan(&config).unwrap().sql,
            }),
            None,
        )
        .await
        .unwrap();
        let mut changed = config.clone();
        changed.permitted_violations = 2;
        let updated = save(
            pool,
            workspace,
            Some(original.id.clone()),
            changed,
            true,
            false,
        )
        .await
        .unwrap();
        assert_eq!(updated.version, 2);
        assert!(
            delete_rule(pool, workspace, &original.id)
                .await
                .unwrap_err()
                .message
                .contains("Archive")
        );
        storage.close().await;
        let reopened = crate::storage::Storage::open(&path).await.unwrap();
        let historical = run(reopened.pool(), workspace, execution).await.unwrap();
        assert_eq!(historical.version, 1);
        assert_eq!(historical.config, config);
        let result = historical.result.unwrap();
        assert_eq!(result.violations, "2");
        assert!(result.truncated);
        assert!(!result.keys.is_empty());
        assert!(
            run(reopened.pool(), "other workspace", execution)
                .await
                .is_err()
        );
    }
}

#[derive(Serialize)]
pub struct DatasetChange {
    key: String,
    columns: Vec<String>,
}

#[derive(Serialize)]
pub struct DatasetDifference {
    pub added: Vec<String>,
    pub missing: Vec<String>,
    pub changed: Vec<DatasetChange>,
    pub unchanged: usize,
}

pub fn compare_snapshot_data(
    old_spec: &SnapshotSpec,
    old: SnapshotData,
    new_spec: &SnapshotSpec,
    new: SnapshotData,
) -> AppResult<DatasetDifference> {
    if old.truncated
        || new.truncated
        || old_spec.connection_id != new_spec.connection_id
        || old_spec.database != new_spec.database
        || old_spec.schema != new_spec.schema
        || old_spec.table != new_spec.table
        || old_spec.key_column != new_spec.key_column
        || old_spec.columns != new_spec.columns
        || old.filter_key(old_spec) != new.filter_key(new_spec)
        || old.key_type != new.key_type
        || old.column_types != new.column_types
    {
        return Err(AppError::validation(
            "Compare complete snapshots from the same source, key, key filter and ordered column mappings.",
        ));
    }
    let old_key_type = old.key_type.clone();
    let mapping =
        |rows: SnapshotData| -> AppResult<std::collections::BTreeMap<String, Vec<Option<String>>>> {
            let mut map = std::collections::BTreeMap::new();
            for mut row in rows.rows {
                if row.len() != old_spec.columns.len() + 1 {
                    return Err(AppError::storage());
                }
                let key = row.remove(0).ok_or_else(AppError::storage)?;
                let key = crate::features::comparison::canonical_key(&old_key_type, key);
                if map.insert(key, row).is_some() {
                    return Err(AppError::validation(
                        "Snapshot keys are not uniquely represented.",
                    ));
                }
            }
            Ok(map)
        };
    let old = mapping(old)?;
    let new = mapping(new)?;
    let mut difference = DatasetDifference {
        added: vec![],
        missing: vec![],
        changed: vec![],
        unchanged: 0,
    };
    for (key, before) in &old {
        if let Some(after) = new.get(key) {
            let columns = old_spec
                .columns
                .iter()
                .zip(before.iter().zip(after))
                .filter_map(|(column, (old, new))| (old != new).then_some(column.clone()))
                .collect::<Vec<_>>();
            if columns.is_empty() {
                difference.unchanged += 1;
            } else {
                difference.changed.push(DatasetChange {
                    key: key.clone(),
                    columns,
                });
            }
        } else {
            difference.missing.push(key.clone());
        }
    }
    difference.added = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .cloned()
        .collect();
    Ok(difference)
}
