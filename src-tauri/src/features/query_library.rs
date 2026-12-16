use crate::core::errors::{AppError, AppResult};
use crate::features::settings::{models::SettingScope, repository};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HistoryPreferences {
    pub enabled: bool,
    pub max_entries: u32,
    pub retention_days: i64,
    pub include_counts: bool,
}

impl Default for HistoryPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            max_entries: 5_000,
            retention_days: 90,
            include_counts: true,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub connection_id: Option<String>,
    pub connection_name: Option<String>,
    pub database: Option<String>,
    pub schema: Option<String>,
    pub sql: String,
    pub executed_at: String,
    pub elapsed_ms: i64,
    pub status: String,
    pub returned_rows: i64,
    pub affected_rows: i64,
    pub error_code: Option<String>,
}

pub async fn preferences(pool: &SqlitePool, workspace: &str) -> AppResult<HistoryPreferences> {
    let data = repository::get(pool, SettingScope::Workspace, workspace, "query_history").await?;
    data.map(|data| serde_json::from_str(&data).map_err(|_| AppError::storage()))
        .transpose()
        .map(|value| value.unwrap_or_default())
}

pub async fn set_preferences(
    pool: &SqlitePool,
    workspace: &str,
    preferences: HistoryPreferences,
) -> AppResult<()> {
    if !(1..=10_000).contains(&preferences.max_entries)
        || !(1..=365).contains(&preferences.retention_days)
    {
        return Err(AppError::validation(
            "The history retention settings are out of range.",
        ));
    }
    let json = serde_json::to_string(&preferences).map_err(|_| AppError::storage())?;
    repository::set(
        pool,
        SettingScope::Workspace,
        workspace,
        "query_history",
        &json,
    )
    .await?;
    prune(pool, workspace, &preferences).await
}

pub fn timestamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

async fn prune(
    pool: &SqlitePool,
    workspace: &str,
    preferences: &HistoryPreferences,
) -> AppResult<()> {
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(preferences.retention_days))
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    sqlx::query(
        "DELETE FROM query_history WHERE workspace_id = ? AND
        (executed_at < ? OR id IN (SELECT id FROM query_history WHERE workspace_id = ?
        ORDER BY executed_at DESC, id DESC LIMIT -1 OFFSET ?))",
    )
    .bind(workspace)
    .bind(cutoff)
    .bind(workspace)
    .bind(preferences.max_entries)
    .execute(pool)
    .await
    .map_err(|_| AppError::storage())?;
    Ok(())
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HistoryFilter {
    search: String,
    connection_id: Option<String>,
    from: Option<String>,
    until: Option<String>,
    offset: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub rows: Vec<HistoryEntry>,
    pub total: u32,
}

pub async fn list(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<HistoryEntry>> {
    page(pool, workspace, HistoryFilter::default())
        .await
        .map(|page| page.rows)
}

pub async fn page(
    pool: &SqlitePool,
    workspace: &str,
    filter: HistoryFilter,
) -> AppResult<HistoryPage> {
    let HistoryFilter {
        search,
        connection_id,
        from,
        until,
        offset,
    } = filter;
    if search.len() > 500
        || offset > 10_000
        || connection_id
            .as_ref()
            .is_some_and(|id| uuid::Uuid::parse_str(id).is_err())
    {
        return Err(AppError::validation(
            "The query history filters are invalid.",
        ));
    }
    let parse_date = |date: Option<String>| -> AppResult<Option<String>> {
        date.map(|text| {
            chrono::DateTime::parse_from_rfc3339(&text)
                .map(|date| {
                    date.to_utc()
                        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
                })
                .map_err(|_| AppError::validation("Select a valid history date."))
        })
        .transpose()
    };
    let from = parse_date(from)?;
    let until = parse_date(until)?;
    let options = preferences(pool, workspace).await?;
    prune(pool, workspace, &options).await?;
    let clauses = "FROM query_history h LEFT JOIN connections c ON c.id = h.connection_id
        WHERE h.workspace_id = ?1 AND (?2 IS NULL OR h.connection_id = ?2)
          AND (?3 IS NULL OR h.executed_at >= ?3) AND (?4 IS NULL OR h.executed_at < ?4)
          AND (?5 = '' OR instr(lower(h.sql), ?5) > 0 OR instr(lower(c.name), ?5) > 0
            OR instr(lower(h.database_name), ?5) > 0 OR instr(h.status, ?5) > 0)";
    let search = search.to_lowercase();
    let total: u32 = sqlx::query_scalar(&format!("SELECT count(*) {clauses}"))
        .bind(workspace)
        .bind(&connection_id)
        .bind(&from)
        .bind(&until)
        .bind(&search)
        .fetch_one(pool)
        .await
        .map_err(|_| AppError::storage())?;
    let rows = sqlx::query(&format!(
        "SELECT h.*, h.database_name AS db, c.name AS connection_name {clauses}
        ORDER BY h.executed_at DESC, h.id DESC LIMIT 50 OFFSET ?6",
    ))
    .bind(workspace)
    .bind(connection_id)
    .bind(from)
    .bind(until)
    .bind(search)
    .bind(offset)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())?;
    let rows = rows
        .iter()
        .map(|r| HistoryEntry {
            id: r.get("id"),
            connection_id: r.get("connection_id"),
            connection_name: r.get("connection_name"),
            database: r.get("db"),
            schema: r.get("schema_name"),
            sql: r.get("sql"),
            executed_at: r.get("executed_at"),
            elapsed_ms: r.get("elapsed_ms"),
            status: r.get("status"),
            returned_rows: r.get("returned_rows"),
            affected_rows: r.get("affected_rows"),
            error_code: r.get("error_code"),
        })
        .collect();
    Ok(HistoryPage { rows, total })
}

pub async fn month_activity(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<String>> {
    let first = chrono::Utc::now() - chrono::Duration::days(32);
    sqlx::query_scalar(
        "SELECT executed_at FROM query_history WHERE workspace_id = ? AND executed_at >= ?",
    )
    .bind(workspace)
    .bind(first.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())
}

pub async fn record(pool: &SqlitePool, workspace: &str, entry: HistoryEntry) -> AppResult<()> {
    let options = preferences(pool, workspace).await?;
    if !options.enabled {
        return Ok(());
    }
    sqlx::query("INSERT INTO query_history
        (id, workspace_id, connection_id, database_name, schema_name, sql, executed_at, elapsed_ms, status, returned_rows, affected_rows, error_code)
        VALUES (?, ?, (SELECT id FROM connections WHERE id = ? AND workspace_id = ?), ?, ?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(&entry.id).bind(workspace).bind(&entry.connection_id).bind(workspace).bind(&entry.database)
        .bind(&entry.schema).bind(&entry.sql).bind(&entry.executed_at).bind(entry.elapsed_ms).bind(entry.status)
        .bind(if options.include_counts { entry.returned_rows } else { 0 })
        .bind(if options.include_counts { entry.affected_rows } else { 0 }).bind(entry.error_code)
        .execute(pool).await.map_err(|_| AppError::storage())?;
    prune(pool, workspace, &options).await
}

pub async fn remove(pool: &SqlitePool, workspace: &str, id: Option<&str>) -> AppResult<()> {
    sqlx::query("DELETE FROM query_history WHERE workspace_id = ? AND (? IS NULL OR id = ?)")
        .bind(workspace)
        .bind(id)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(())
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedQuery {
    id: String,
    name: String,
    description: String,
    sql: String,
    tags: Vec<String>,
    favorite: bool,
    #[serde(default)]
    connection_id: Option<String>,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    updated_at: String,
}

pub async fn saved(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<SavedQuery>> {
    let rows = sqlx::query("SELECT payload, connection_id, created_at, updated_at FROM saved_queries WHERE workspace_id = ? ORDER BY updated_at DESC")
        .bind(workspace).fetch_all(pool).await.map_err(|_| AppError::storage())?;
    rows.iter()
        .map(|row| {
            let mut query: SavedQuery =
                serde_json::from_str(row.get("payload")).map_err(|_| AppError::storage())?;
            query.connection_id = row.get("connection_id");
            query.created_at = row.get("created_at");
            query.updated_at = row.get("updated_at");
            Ok(query)
        })
        .collect()
}

pub async fn replace_saved(
    pool: &SqlitePool,
    workspace: &str,
    queries: Vec<SavedQuery>,
) -> AppResult<()> {
    if queries.len() > 1000
        || queries.iter().map(|query| query.sql.len()).sum::<usize>() > 8 * 1024 * 1024
    {
        return Err(AppError::validation(
            "The saved query library exceeds its storage limit.",
        ));
    }
    let mut transaction = pool.begin().await.map_err(|_| AppError::storage())?;
    let current: Vec<(String, String)> =
        sqlx::query_as("SELECT id, created_at FROM saved_queries WHERE workspace_id = ?")
            .bind(workspace)
            .fetch_all(&mut *transaction)
            .await
            .map_err(|_| AppError::storage())?;
    let creation_dates: std::collections::HashMap<_, _> = current.into_iter().collect();
    sqlx::query("DELETE FROM saved_queries WHERE workspace_id = ?")
        .bind(workspace)
        .execute(&mut *transaction)
        .await
        .map_err(|_| AppError::storage())?;
    for query in queries {
        let valid = uuid::Uuid::parse_str(&query.id).is_ok()
            && !query.name.trim().is_empty()
            && query.name.len() <= 250
            && query.description.len() <= 4096
            && query.sql.len() <= crate::database::query::MAX_SQL_BYTES
            && query.tags.len() <= 30
            && query.tags.iter().all(|tag| tag.len() <= 100);
        if !valid {
            return Err(AppError::validation("A saved query has invalid fields."));
        }
        let payload = serde_json::to_string(&query).map_err(|_| AppError::storage())?;
        let now = timestamp();
        let created_at = creation_dates.get(&query.id).unwrap_or(&now);
        let updated_at = chrono::DateTime::parse_from_rfc3339(&query.updated_at)
            .ok()
            .map(|time| {
                time.to_utc()
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
            })
            .unwrap_or(now.clone());
        sqlx::query("INSERT INTO saved_queries VALUES (?, ?, (SELECT id FROM connections WHERE id = ? AND workspace_id = ?), ?, ?, ?)")
            .bind(query.id).bind(workspace).bind(query.connection_id).bind(workspace).bind(payload)
            .bind(created_at).bind(updated_at).execute(&mut *transaction).await.map_err(|_| AppError::storage())?;
    }
    transaction.commit().await.map_err(|_| AppError::storage())
}

pub async fn record_catalog_refresh(
    pool: &SqlitePool,
    connection: &str,
    workspace: &str,
    database: &str,
    kind: &str,
    count: usize,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO schema_cache_metadata
        SELECT id, ?, ?, ?, ? FROM connections WHERE id = ? AND workspace_id = ?
        ON CONFLICT (connection_id, database_name, kind) DO UPDATE SET
            refreshed_at = excluded.refreshed_at, entry_count = excluded.entry_count",
    )
    .bind(database)
    .bind(kind)
    .bind(timestamp())
    .bind(count as i64)
    .bind(connection)
    .bind(workspace)
    .execute(pool)
    .await
    .map_err(|_| AppError::storage())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Storage;

    #[tokio::test]
    async fn query_library_survives_restart_and_honors_history_settings() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("rowbeacon.db");
        let workspace = "00000000-0000-0000-0000-000000000001";
        let storage = Storage::open(&path).await.unwrap();
        let query = SavedQuery {
            id: uuid::Uuid::new_v4().to_string(),
            name: "Verification".to_owned(),
            description: "Check the synthetic fixture".to_owned(),
            sql: "SELECT NULL".to_owned(),
            tags: vec!["verification".to_owned()],
            favorite: false,
            connection_id: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        replace_saved(storage.pool(), workspace, vec![query])
            .await
            .unwrap();
        set_preferences(
            storage.pool(),
            workspace,
            HistoryPreferences {
                max_entries: 2,
                include_counts: false,
                ..HistoryPreferences::default()
            },
        )
        .await
        .unwrap();
        for (index, time) in [0, 1, 2, 95 * 24 * 60].into_iter().enumerate() {
            record(
                storage.pool(),
                workspace,
                HistoryEntry {
                    id: format!("execution-{index}"),
                    connection_id: None,
                    connection_name: None,
                    database: Some("rowbeacon_test".to_owned()),
                    schema: None,
                    sql: "SELECT NULL".to_owned(),
                    executed_at: (chrono::Utc::now() - chrono::Duration::minutes(time))
                        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                    elapsed_ms: 10,
                    status: "succeeded".to_owned(),
                    returned_rows: 1,
                    affected_rows: 0,
                    error_code: None,
                },
            )
            .await
            .unwrap();
        }
        storage.close().await;
        let storage = Storage::open(&path).await.unwrap();
        let queries = saved(storage.pool(), workspace).await.unwrap();
        assert_eq!(queries[0].sql, "SELECT NULL");
        assert!(!queries[0].created_at.is_empty());
        let history = list(storage.pool(), workspace).await.unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].id, "execution-0");
        assert_eq!(history[0].returned_rows, 0);
        set_preferences(
            storage.pool(),
            workspace,
            HistoryPreferences {
                enabled: false,
                ..HistoryPreferences::default()
            },
        )
        .await
        .unwrap();
        record(
            storage.pool(),
            workspace,
            HistoryEntry {
                id: "disabled".to_owned(),
                executed_at: timestamp(),
                status: "failed".to_owned(),
                sql: "SELECT 1 / 0".to_owned(),
                connection_id: None,
                connection_name: None,
                database: None,
                schema: None,
                elapsed_ms: 1,
                returned_rows: 0,
                affected_rows: 0,
                error_code: Some("QUERY_FAILED".to_owned()),
            },
        )
        .await
        .unwrap();
        remove(storage.pool(), workspace, Some("execution-0"))
            .await
            .unwrap();
        assert_eq!(list(storage.pool(), workspace).await.unwrap().len(), 1);
    }
}
