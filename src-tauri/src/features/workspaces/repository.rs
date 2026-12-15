use crate::core::errors::{AppError, AppResult};
use crate::features::workspaces::models::Workspace;
use sqlx::{Row, SqlitePool};

const COLUMNS: &str = "id, name, description, is_default, created_at, updated_at";

fn from_row(row: &sqlx::sqlite::SqliteRow) -> Workspace {
    Workspace {
        id: row.get("id"),
        name: row.get("name"),
        description: row.get("description"),
        is_default: row.get::<i64, _>("is_default") != 0,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

pub async fn list(pool: &SqlitePool) -> AppResult<Vec<Workspace>> {
    let rows = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM workspaces ORDER BY is_default DESC, name COLLATE NOCASE"
    ))
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())?;
    Ok(rows.iter().map(from_row).collect())
}

pub async fn find(pool: &SqlitePool, id: &str) -> AppResult<Option<Workspace>> {
    let row = sqlx::query(&format!("SELECT {COLUMNS} FROM workspaces WHERE id = ?"))
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|_| AppError::storage())?;
    Ok(row.as_ref().map(from_row))
}

pub async fn get(pool: &SqlitePool, id: &str) -> AppResult<Workspace> {
    find(pool, id)
        .await?
        .ok_or_else(AppError::workspace_not_found)
}

pub async fn default(pool: &SqlitePool) -> AppResult<Workspace> {
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM workspaces WHERE is_default = 1 ORDER BY created_at LIMIT 1"
    ))
    .fetch_optional(pool)
    .await
    .map_err(|_| AppError::storage())?;
    row.as_ref()
        .map(from_row)
        .ok_or_else(AppError::workspace_not_found)
}

pub async fn create(
    pool: &SqlitePool,
    name: &str,
    description: Option<&str>,
) -> AppResult<Workspace> {
    let id = uuid::Uuid::new_v4().to_string();
    let timestamp = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO workspaces (id, name, description, is_default, created_at, updated_at)
         VALUES (?, ?, ?, 0, ?, ?)",
    )
    .bind(&id)
    .bind(name)
    .bind(description)
    .bind(&timestamp)
    .bind(&timestamp)
    .execute(pool)
    .await
    .map_err(|_| AppError::storage())?;
    get(pool, &id).await
}

pub async fn update(
    pool: &SqlitePool,
    id: &str,
    name: &str,
    description: Option<&str>,
) -> AppResult<Workspace> {
    let updated =
        sqlx::query("UPDATE workspaces SET name = ?, description = ?, updated_at = ? WHERE id = ?")
            .bind(name)
            .bind(description)
            .bind(chrono::Utc::now().to_rfc3339())
            .bind(id)
            .execute(pool)
            .await
            .map_err(|_| AppError::storage())?;
    if updated.rows_affected() == 0 {
        return Err(AppError::workspace_not_found());
    }
    get(pool, id).await
}

/// Guarantee a default workspace exists even if the local database predates
/// the workspace migration or was edited manually.
pub async fn ensure_default(pool: &SqlitePool) -> AppResult<Workspace> {
    match default(pool).await {
        Ok(workspace) => Ok(workspace),
        Err(error) if error.code == crate::core::errors::ErrorCode::WorkspaceNotFound => {
            let id = uuid::Uuid::new_v4().to_string();
            let timestamp = chrono::Utc::now().to_rfc3339();
            sqlx::query(
                "INSERT INTO workspaces (id, name, description, is_default, created_at, updated_at)
                 VALUES (?, 'Default Workspace', 'Your local RowBeacon workspace.', 1, ?, ?)",
            )
            .bind(&id)
            .bind(&timestamp)
            .bind(&timestamp)
            .execute(pool)
            .await
            .map_err(|_| AppError::storage())?;
            get(pool, &id).await
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Storage;
    use tempfile::TempDir;

    async fn storage() -> (TempDir, Storage) {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("rowbeacon.db"))
            .await
            .unwrap();
        (directory, storage)
    }

    #[tokio::test]
    async fn ensure_default_is_idempotent() {
        let (_directory, storage) = storage().await;
        let first = ensure_default(storage.pool()).await.unwrap();
        let second = ensure_default(storage.pool()).await.unwrap();
        assert_eq!(first.id, second.id);
        assert!(first.is_default);
        assert_eq!(list(storage.pool()).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn workspaces_are_created_updated_and_read() {
        let (_directory, storage) = storage().await;
        ensure_default(storage.pool()).await.unwrap();
        let created = create(
            storage.pool(),
            "Analytics",
            Some("Read-only analytics databases"),
        )
        .await
        .unwrap();
        assert!(!created.is_default);

        let updated = update(storage.pool(), &created.id, "Analytics v2", None)
            .await
            .unwrap();
        assert_eq!(updated.name, "Analytics v2");
        assert!(updated.description.is_none());

        assert!(get(storage.pool(), &created.id).await.is_ok());
        assert!(get(storage.pool(), "missing").await.is_err());
        assert_eq!(list(storage.pool()).await.unwrap().len(), 2);
    }
}
