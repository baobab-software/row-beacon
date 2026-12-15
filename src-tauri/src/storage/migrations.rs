use crate::core::errors::{AppError, AppResult};
use sqlx::SqlitePool;

/// Ordered, append-only migrations. Never edit an applied migration; add a new
/// one instead.
const MIGRATIONS: &[(i64, &str)] = &[(1, include_str!("../../migrations/0001_initial.sql"))];

pub async fn apply(pool: &SqlitePool) -> AppResult<()> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version    INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL
        )",
    )
    .execute(pool)
    .await
    .map_err(|_| AppError::migration())?;

    let applied: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM schema_migrations ORDER BY version")
            .fetch_all(pool)
            .await
            .map_err(|_| AppError::migration())?;

    for (version, sql) in MIGRATIONS {
        if applied.contains(version) {
            continue;
        }
        // Apply each migration and its bookkeeping row in one multi-statement
        // `raw_sql` call. A single call runs on one pooled connection, so the
        // explicit transaction stays atomic without leaking a transaction
        // lifetime into this async function (which upsets sqlx's HRTB bounds).
        let applied_at = chrono::Utc::now().to_rfc3339();
        let script = format!(
            "BEGIN IMMEDIATE;\n{sql}\n\
             INSERT INTO schema_migrations (version, applied_at) \
             VALUES ({version}, '{applied_at}');\nCOMMIT;"
        );
        sqlx::raw_sql(&script)
            .execute(pool)
            .await
            .map_err(|_| AppError::migration())?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::database::Storage;

    #[tokio::test]
    async fn migrations_are_idempotent_and_create_one_default_workspace() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("rowbeacon.db");

        let storage = Storage::open(&path).await.unwrap();
        apply(storage.pool()).await.unwrap();
        apply(storage.pool()).await.unwrap();

        let defaults: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM workspaces WHERE is_default = 1")
                .fetch_one(storage.pool())
                .await
                .unwrap();
        let versions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM schema_migrations")
            .fetch_one(storage.pool())
            .await
            .unwrap();

        assert_eq!(defaults, 1);
        assert_eq!(versions, MIGRATIONS.len() as i64);
    }
}
