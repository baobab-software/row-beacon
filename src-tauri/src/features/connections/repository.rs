use crate::core::errors::{AppError, AppResult};
use crate::database::model::{Engine, Environment, SslMode};
use crate::features::connections::models::{ConnectionHistoryEntry, ConnectionRecord};
use sqlx::{Row, SqlitePool};

const COLUMNS: &str = "id, workspace_id, name, engine, host, port, database_name, username, \
     credential_ref, environment, color, description, ssl_mode, read_only, \
     connection_timeout_ms, query_timeout_ms, configuration_json, last_connected_at, \
     created_at, updated_at";

fn from_row(row: &sqlx::sqlite::SqliteRow) -> ConnectionRecord {
    let engine: String = row.get("engine");
    let environment: String = row.get("environment");
    let ssl_mode: String = row.get("ssl_mode");
    ConnectionRecord {
        id: row.get("id"),
        workspace_id: row.get("workspace_id"),
        name: row.get("name"),
        engine: Engine::from_str(&engine).unwrap_or(Engine::Postgresql),
        host: row.get("host"),
        port: row
            .try_get::<Option<i64>, _>("port")
            .ok()
            .flatten()
            .and_then(|port| u16::try_from(port).ok()),
        database_name: row.get("database_name"),
        username: row.get("username"),
        credential_ref: row.get("credential_ref"),
        environment: Environment::from_str(&environment).unwrap_or(Environment::Development),
        color: row.get("color"),
        description: row.get("description"),
        ssl_mode: SslMode::from_str(&ssl_mode).unwrap_or_default(),
        read_only: row.get::<i64, _>("read_only") != 0,
        connection_timeout_ms: row.get::<i64, _>("connection_timeout_ms") as u32,
        query_timeout_ms: row.get::<i64, _>("query_timeout_ms") as u32,
        configuration_json: row.get("configuration_json"),
        last_connected_at: row.get("last_connected_at"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

pub async fn insert(pool: &SqlitePool, record: &ConnectionRecord) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO connections (
            id, workspace_id, name, engine, host, port, database_name, username,
            credential_ref, environment, color, description, ssl_mode, read_only,
            connection_timeout_ms, query_timeout_ms, configuration_json,
            last_connected_at, created_at, updated_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&record.id)
    .bind(&record.workspace_id)
    .bind(&record.name)
    .bind(record.engine.as_str())
    .bind(&record.host)
    .bind(record.port.map(i64::from))
    .bind(&record.database_name)
    .bind(&record.username)
    .bind(&record.credential_ref)
    .bind(record.environment.as_str())
    .bind(&record.color)
    .bind(&record.description)
    .bind(record.ssl_mode.as_str())
    .bind(i64::from(record.read_only))
    .bind(i64::from(record.connection_timeout_ms))
    .bind(i64::from(record.query_timeout_ms))
    .bind(&record.configuration_json)
    .bind(&record.last_connected_at)
    .bind(&record.created_at)
    .bind(&record.updated_at)
    .execute(pool)
    .await
    .map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn update(pool: &SqlitePool, record: &ConnectionRecord) -> AppResult<()> {
    let updated = sqlx::query(
        "UPDATE connections SET
            name = ?, engine = ?, host = ?, port = ?, database_name = ?, username = ?,
            credential_ref = ?, environment = ?, color = ?, description = ?, ssl_mode = ?,
            read_only = ?, connection_timeout_ms = ?, query_timeout_ms = ?,
            configuration_json = ?, last_connected_at = ?, updated_at = ?
         WHERE id = ? AND workspace_id = ?",
    )
    .bind(&record.name)
    .bind(record.engine.as_str())
    .bind(&record.host)
    .bind(record.port.map(i64::from))
    .bind(&record.database_name)
    .bind(&record.username)
    .bind(&record.credential_ref)
    .bind(record.environment.as_str())
    .bind(&record.color)
    .bind(&record.description)
    .bind(record.ssl_mode.as_str())
    .bind(i64::from(record.read_only))
    .bind(i64::from(record.connection_timeout_ms))
    .bind(i64::from(record.query_timeout_ms))
    .bind(&record.configuration_json)
    .bind(&record.last_connected_at)
    .bind(&record.updated_at)
    .bind(&record.id)
    .bind(&record.workspace_id)
    .execute(pool)
    .await
    .map_err(|_| AppError::storage())?;
    if updated.rows_affected() == 0 {
        return Err(AppError::connection_not_found());
    }
    Ok(())
}

pub async fn list(pool: &SqlitePool, workspace_id: &str) -> AppResult<Vec<ConnectionRecord>> {
    let rows = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM connections WHERE workspace_id = ? ORDER BY name COLLATE NOCASE"
    ))
    .bind(workspace_id)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())?;
    Ok(rows.iter().map(from_row).collect())
}

pub async fn find(
    pool: &SqlitePool,
    workspace_id: &str,
    id: &str,
) -> AppResult<Option<ConnectionRecord>> {
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM connections WHERE workspace_id = ? AND id = ?"
    ))
    .bind(workspace_id)
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AppError::storage())?;
    Ok(row.as_ref().map(from_row))
}

pub async fn get(pool: &SqlitePool, workspace_id: &str, id: &str) -> AppResult<ConnectionRecord> {
    find(pool, workspace_id, id)
        .await?
        .ok_or_else(AppError::connection_not_found)
}

pub async fn delete(pool: &SqlitePool, workspace_id: &str, id: &str) -> AppResult<()> {
    let deleted = sqlx::query("DELETE FROM connections WHERE workspace_id = ? AND id = ?")
        .bind(workspace_id)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::connection_not_found());
    }
    Ok(())
}

pub async fn set_last_connected(pool: &SqlitePool, id: &str, timestamp: &str) -> AppResult<()> {
    sqlx::query("UPDATE connections SET last_connected_at = ?, updated_at = ? WHERE id = ?")
        .bind(timestamp)
        .bind(timestamp)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn open_history(
    pool: &SqlitePool,
    workspace_id: &str,
    connection_id: &str,
) -> AppResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO connection_history
            (id, workspace_id, connection_id, connected_at, status)
         VALUES (?, ?, ?, ?, 'connected')",
    )
    .bind(&id)
    .bind(workspace_id)
    .bind(connection_id)
    .bind(chrono::Utc::now().to_rfc3339())
    .execute(pool)
    .await
    .map_err(|_| AppError::storage())?;
    Ok(id)
}

pub async fn close_open_history(pool: &SqlitePool, connection_id: &str) -> AppResult<()> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, connected_at FROM connection_history
         WHERE connection_id = ? AND status = 'connected' AND disconnected_at IS NULL",
    )
    .bind(connection_id)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())?;

    let now = chrono::Utc::now();
    for (id, connected_at) in rows {
        let duration = chrono::DateTime::parse_from_rfc3339(&connected_at)
            .ok()
            .map(|timestamp| {
                now.signed_duration_since(timestamp)
                    .num_milliseconds()
                    .max(0)
            });
        sqlx::query(
            "UPDATE connection_history
             SET disconnected_at = ?, status = 'disconnected', duration_ms = ?
             WHERE id = ?",
        )
        .bind(now.to_rfc3339())
        .bind(duration)
        .bind(&id)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    }
    Ok(())
}

pub async fn failed_history(
    pool: &SqlitePool,
    workspace_id: &str,
    connection_id: &str,
    error_code: &str,
) -> AppResult<()> {
    let timestamp = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO connection_history
            (id, workspace_id, connection_id, connected_at, disconnected_at, status, duration_ms, error_code)
         VALUES (?, ?, ?, ?, ?, 'error', 0, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(workspace_id)
    .bind(connection_id)
    .bind(&timestamp)
    .bind(&timestamp)
    .bind(error_code)
    .execute(pool)
    .await
    .map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn recent_history(
    pool: &SqlitePool,
    workspace_id: &str,
    limit: u32,
) -> AppResult<Vec<ConnectionHistoryEntry>> {
    let rows = sqlx::query(
        "SELECT h.id, h.workspace_id, h.connection_id, c.name AS connection_name,
                h.connected_at, h.disconnected_at, h.status, h.duration_ms, h.error_code
         FROM connection_history h
         JOIN connections c ON c.id = h.connection_id
         WHERE h.workspace_id = ?
         ORDER BY h.connected_at DESC
         LIMIT ?",
    )
    .bind(workspace_id)
    .bind(i64::from(limit.clamp(1, 200)))
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())?;

    Ok(rows
        .iter()
        .map(|row| ConnectionHistoryEntry {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            connection_id: row.get("connection_id"),
            connection_name: row.get("connection_name"),
            connected_at: row.get("connected_at"),
            disconnected_at: row.get("disconnected_at"),
            status: row.get("status"),
            duration_ms: row
                .try_get::<Option<i64>, _>("duration_ms")
                .ok()
                .flatten()
                .map(|value| value.max(0) as u64),
            error_code: row.get("error_code"),
        })
        .collect())
}

/// Connection history is diagnostic, not an audit log. Keep ninety days.
pub async fn prune_history(pool: &SqlitePool, days: i64) -> AppResult<u64> {
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339();
    let deleted = sqlx::query("DELETE FROM connection_history WHERE connected_at < ?")
        .bind(cutoff)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(deleted.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::model::{DEFAULT_CONNECTION_TIMEOUT_MS, DEFAULT_QUERY_TIMEOUT_MS};
    use crate::features::workspaces::repository as workspaces;
    use crate::storage::Storage;
    use tempfile::TempDir;

    async fn storage() -> (TempDir, Storage, String) {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("rowbeacon.db"))
            .await
            .unwrap();
        let workspace = workspaces::ensure_default(storage.pool()).await.unwrap();
        (directory, storage, workspace.id)
    }

    fn record(workspace_id: &str, id: &str, name: &str) -> ConnectionRecord {
        let now = chrono::Utc::now().to_rfc3339();
        ConnectionRecord {
            id: id.to_owned(),
            workspace_id: workspace_id.to_owned(),
            name: name.to_owned(),
            engine: crate::database::model::Engine::Postgresql,
            host: "localhost".into(),
            port: Some(5432),
            database_name: "rowbeacon_test".into(),
            username: "rowbeacon_test".into(),
            credential_ref: None,
            environment: crate::database::model::Environment::Development,
            color: Some("#10B981".into()),
            description: Some("Test database".into()),
            ssl_mode: crate::database::model::SslMode::Disable,
            read_only: false,
            connection_timeout_ms: DEFAULT_CONNECTION_TIMEOUT_MS,
            query_timeout_ms: DEFAULT_QUERY_TIMEOUT_MS,
            configuration_json: "{}".into(),
            last_connected_at: None,
            created_at: now.clone(),
            updated_at: now,
        }
    }

    #[tokio::test]
    async fn connections_are_scoped_to_their_workspace() {
        let (_directory, storage, workspace_id) = storage().await;
        insert(storage.pool(), &record(&workspace_id, "c1", "Primary"))
            .await
            .unwrap();

        assert!(get(storage.pool(), &workspace_id, "c1").await.is_ok());
        assert!(get(storage.pool(), "other", "c1").await.is_err());
        assert_eq!(list(storage.pool(), &workspace_id).await.unwrap().len(), 1);
        assert!(list(storage.pool(), "other").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn update_requires_the_owning_workspace() {
        let (_directory, storage, workspace_id) = storage().await;
        insert(storage.pool(), &record(&workspace_id, "c1", "Primary"))
            .await
            .unwrap();

        let mut updated = record(&workspace_id, "c1", "Renamed");
        updated.name = "Renamed".into();
        update(storage.pool(), &updated).await.unwrap();
        assert_eq!(
            get(storage.pool(), &workspace_id, "c1").await.unwrap().name,
            "Renamed"
        );

        updated.workspace_id = "other".into();
        assert!(update(storage.pool(), &updated).await.is_err());
    }

    #[tokio::test]
    async fn delete_removes_the_profile() {
        let (_directory, storage, workspace_id) = storage().await;
        insert(storage.pool(), &record(&workspace_id, "c1", "Primary"))
            .await
            .unwrap();
        delete(storage.pool(), &workspace_id, "c1").await.unwrap();
        assert!(get(storage.pool(), &workspace_id, "c1").await.is_err());
        assert!(delete(storage.pool(), &workspace_id, "c1").await.is_err());
    }

    #[tokio::test]
    async fn history_records_duration_and_is_newest_first() {
        let (_directory, storage, workspace_id) = storage().await;
        insert(storage.pool(), &record(&workspace_id, "c1", "Primary"))
            .await
            .unwrap();

        let history = open_history(storage.pool(), &workspace_id, "c1")
            .await
            .unwrap();
        assert!(!history.is_empty());
        close_open_history(storage.pool(), "c1").await.unwrap();
        failed_history(storage.pool(), &workspace_id, "c1", "AUTHENTICATION_FAILED")
            .await
            .unwrap();

        let recent = recent_history(storage.pool(), &workspace_id, 10)
            .await
            .unwrap();
        assert_eq!(recent.len(), 2);
        assert!(recent.iter().any(|entry| entry.status == "error"));
        assert!(
            recent
                .iter()
                .any(|entry| entry.status == "disconnected" && entry.duration_ms.is_some())
        );
        assert!(
            recent
                .iter()
                .all(|entry| entry.connection_name == "Primary")
        );
    }

    #[tokio::test]
    async fn history_is_pruned_after_the_retention_window() {
        let (_directory, storage, workspace_id) = storage().await;
        insert(storage.pool(), &record(&workspace_id, "c1", "Primary"))
            .await
            .unwrap();
        open_history(storage.pool(), &workspace_id, "c1")
            .await
            .unwrap();

        let deleted = prune_history(storage.pool(), 90).await.unwrap();
        assert_eq!(deleted, 0);

        sqlx::query("UPDATE connection_history SET connected_at = '2000-01-01T00:00:00Z'")
            .execute(storage.pool())
            .await
            .unwrap();
        assert_eq!(prune_history(storage.pool(), 90).await.unwrap(), 1);
    }
}
