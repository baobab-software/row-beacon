use crate::core::errors::{AppError, AppResult};
use crate::features::settings::models::SettingScope;
use sqlx::{Row, SqlitePool};

pub async fn get(
    pool: &SqlitePool,
    scope: SettingScope,
    scope_id: &str,
    key: &str,
) -> AppResult<Option<String>> {
    let row =
        sqlx::query("SELECT value_json FROM settings WHERE scope = ? AND scope_id = ? AND key = ?")
            .bind(scope.as_str())
            .bind(scope_id)
            .bind(key)
            .fetch_optional(pool)
            .await
            .map_err(|_| AppError::storage())?;
    Ok(row.map(|row| row.get("value_json")))
}

pub async fn set(
    pool: &SqlitePool,
    scope: SettingScope,
    scope_id: &str,
    key: &str,
    value_json: &str,
) -> AppResult<()> {
    let timestamp = chrono::Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO settings (id, scope, scope_id, key, value_json, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (scope, scope_id, key) DO UPDATE SET
            value_json = excluded.value_json,
            updated_at = excluded.updated_at",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(scope.as_str())
    .bind(scope_id)
    .bind(key)
    .bind(value_json)
    .bind(&timestamp)
    .bind(&timestamp)
    .execute(pool)
    .await
    .map_err(|_| AppError::storage())?;
    Ok(())
}

pub async fn update(
    pool: &SqlitePool,
    scope: SettingScope,
    scope_id: &str,
    values: &[(&str, &str)],
    deletes: &[&str],
) -> AppResult<()> {
    let mut transaction = pool.begin().await.map_err(|_| AppError::storage())?;
    let timestamp = chrono::Utc::now().to_rfc3339();
    for (key, value_json) in values {
        sqlx::query(
            "INSERT INTO settings (id, scope, scope_id, key, value_json, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (scope, scope_id, key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = excluded.updated_at",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(scope.as_str())
        .bind(scope_id)
        .bind(key)
        .bind(value_json)
        .bind(&timestamp)
        .bind(&timestamp)
        .execute(&mut *transaction)
        .await
        .map_err(|_| AppError::storage())?;
    }
    for key in deletes {
        sqlx::query("DELETE FROM settings WHERE scope = ? AND scope_id = ? AND key = ?")
            .bind(scope.as_str())
            .bind(scope_id)
            .bind(key)
            .execute(&mut *transaction)
            .await
            .map_err(|_| AppError::storage())?;
    }
    transaction
        .commit()
        .await
        .map_err(|_| AppError::storage())?;
    Ok(())
}

#[allow(dead_code)]
pub async fn delete(
    pool: &SqlitePool,
    scope: SettingScope,
    scope_id: &str,
    key: &str,
) -> AppResult<()> {
    sqlx::query("DELETE FROM settings WHERE scope = ? AND scope_id = ? AND key = ?")
        .bind(scope.as_str())
        .bind(scope_id)
        .bind(key)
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
    async fn values_are_upserted_and_deleted() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("rowbeacon.db"))
            .await
            .unwrap();

        assert_eq!(
            get(storage.pool(), SettingScope::Application, "", "key")
                .await
                .unwrap(),
            None
        );
        set(
            storage.pool(),
            SettingScope::Application,
            "",
            "key",
            "\"first\"",
        )
        .await
        .unwrap();
        set(
            storage.pool(),
            SettingScope::Application,
            "",
            "key",
            "\"second\"",
        )
        .await
        .unwrap();
        assert_eq!(
            get(storage.pool(), SettingScope::Application, "", "key")
                .await
                .unwrap()
                .as_deref(),
            Some("\"second\"")
        );

        delete(storage.pool(), SettingScope::Application, "", "key")
            .await
            .unwrap();
        assert_eq!(
            get(storage.pool(), SettingScope::Application, "", "key")
                .await
                .unwrap(),
            None
        );

        update(
            storage.pool(),
            SettingScope::Application,
            "",
            &[("first", "\"one\""), ("second", "\"two\"")],
            &["key"],
        )
        .await
        .unwrap();
        assert_eq!(
            get(storage.pool(), SettingScope::Application, "", "first")
                .await
                .unwrap()
                .as_deref(),
            Some("\"one\"")
        );
        assert_eq!(
            get(storage.pool(), SettingScope::Application, "", "second")
                .await
                .unwrap()
                .as_deref(),
            Some("\"two\"")
        );
    }
}
