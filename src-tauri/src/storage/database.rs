use crate::core::errors::{AppError, AppResult};
use crate::storage::migrations;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Owns the internal SQLite pool used for RowBeacon's own state.
pub struct Storage {
    pool: SqlitePool,
    #[allow(dead_code)]
    path: PathBuf,
}

impl Storage {
    pub async fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|_| AppError::storage())?;
        }

        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5))
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .min_connections(1)
            .connect_with(options)
            .await
            .map_err(|_| AppError::storage())?;

        Box::pin(migrations::apply(&pool)).await?;

        Ok(Self {
            pool,
            path: path.to_path_buf(),
        })
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    #[allow(dead_code)]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Directory that contains the local database and managed evidence storage.
    pub fn data_dir(&self) -> &Path {
        self.path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn enables_foreign_keys_and_wal() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("rowbeacon.db"))
            .await
            .unwrap();

        let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(storage.pool())
            .await
            .unwrap();
        let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(storage.pool())
            .await
            .unwrap();

        assert_eq!(foreign_keys, 1);
        assert_eq!(journal_mode.to_lowercase(), "wal");
    }

    #[tokio::test]
    async fn rejects_foreign_keys_to_missing_workspaces() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("rowbeacon.db"))
            .await
            .unwrap();

        let result = sqlx::query(
            "INSERT INTO connections (id, workspace_id, name, engine, created_at, updated_at)
             VALUES ('c1', 'missing', 'Bad', 'postgresql', 'now', 'now')",
        )
        .execute(storage.pool())
        .await;

        assert!(result.is_err());
    }
}
