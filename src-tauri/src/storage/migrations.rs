use crate::core::errors::{AppError, AppResult};
use sqlx::{Executor, SqlitePool};

/// Ordered, append-only migrations. Never edit an applied migration; add a new
/// one instead.
const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("../../migrations/0001_initial.sql")),
    (2, include_str!("../../migrations/0002_query_workspace.sql")),
    (3, include_str!("../../migrations/0003_investigations.sql")),
    (4, include_str!("../../migrations/0004_verification.sql")),
    (
        5,
        include_str!("../../migrations/0005_verification_analysis.sql"),
    ),
    (
        6,
        include_str!("../../migrations/0006_verification_review.sql"),
    ),
    (
        7,
        include_str!("../../migrations/0007_observation_claims.sql"),
    ),
    (
        8,
        include_str!("../../migrations/0008_evidence_reporting.sql"),
    ),
    (9, include_str!("../../migrations/0009_ai_providers.sql")),
    (
        10,
        include_str!("../../migrations/0010_ai_usage_status.sql"),
    ),
    (11, include_str!("../../migrations/0011_automation.sql")),
    (
        12,
        include_str!("../../migrations/0012_automation_policy.sql"),
    ),
];

pub async fn apply(pool: &SqlitePool) -> AppResult<()> {
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::migration())?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL
        )",
    )
    .execute(&mut *transaction)
    .await
    .map_err(|_| AppError::migration())?;

    let applied: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM schema_migrations ORDER BY version")
            .fetch_all(&mut *transaction)
            .await
            .map_err(|_| AppError::migration())?;
    let latest = MIGRATIONS.last().map_or(0, |(version, _)| *version);
    if applied.iter().any(|version| *version > latest) {
        return Err(AppError::migration());
    }
    for (version, sql) in MIGRATIONS {
        if applied.contains(version) {
            continue;
        }
        transaction
            .execute(*sql)
            .await
            .map_err(|_| AppError::migration())?;
        sqlx::query("INSERT INTO schema_migrations (version, applied_at) VALUES (?, ?)")
            .bind(version)
            .bind(chrono::Utc::now().to_rfc3339())
            .execute(&mut *transaction)
            .await
            .map_err(|_| AppError::migration())?;
    }
    transaction
        .commit()
        .await
        .map_err(|_| AppError::migration())?;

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

        let templates: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM report_templates")
            .fetch_one(storage.pool())
            .await
            .unwrap();
        assert_eq!(templates, 5);
    }
}
