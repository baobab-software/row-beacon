use crate::core::errors::AppResult;
use crate::database::model::{Engine, Environment, SslMode};
use crate::features::connections::models::ConnectionRecord;
use crate::features::connections::repository;
use serde::Deserialize;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Row, SqlitePool};
use std::path::Path;

/// Import profiles created by the v0.1 backend. Passwords are not migrated:
/// the old storage used an opaque keyring key that is not recoverable without
/// the user re-entering the password.
pub async fn import_legacy(
    legacy_path: &Path,
    pool: &SqlitePool,
    workspace_id: &str,
) -> AppResult<usize> {
    if !legacy_path.is_file() {
        return Ok(0);
    }

    let options = SqliteConnectOptions::new()
        .filename(legacy_path)
        .read_only(true);
    let Ok(legacy) = SqlitePool::connect_with(options).await else {
        return Ok(0);
    };

    let rows = sqlx::query("SELECT data FROM profiles")
        .fetch_all(&legacy)
        .await;
    let _ = legacy.close().await;
    let Ok(rows) = rows else {
        return Ok(0);
    };

    let mut imported = 0;
    for row in rows {
        let Ok(data) = row.try_get::<String, _>("data") else {
            continue;
        };
        let Ok(profile) = serde_json::from_str::<LegacyProfile>(&data) else {
            continue;
        };
        if repository::find(pool, workspace_id, &profile.id)
            .await
            .ok()
            .flatten()
            .is_some()
        {
            continue;
        }

        let config = profile.config;
        let ssl_mode = match config.tls.as_str() {
            "disable" => SslMode::Disable,
            "require" => SslMode::Require,
            _ => SslMode::VerifyFull,
        };
        let record = ConnectionRecord {
            id: profile.id,
            workspace_id: workspace_id.to_owned(),
            name: profile.name.chars().take(100).collect(),
            engine: config.engine,
            host: config.host.trim().to_owned(),
            port: config.port.or_else(|| config.engine.default_port()),
            database_name: config.database.trim().to_owned(),
            username: config.username.trim().to_owned(),
            credential_ref: None,
            environment: profile.environment,
            color: None,
            description: None,
            ssl_mode,
            read_only: false,
            connection_timeout_ms: crate::database::model::DEFAULT_CONNECTION_TIMEOUT_MS,
            query_timeout_ms: crate::database::model::DEFAULT_QUERY_TIMEOUT_MS,
            configuration_json: if config.engine == Engine::Sqlite {
                serde_json::json!({ "filePath": config.file_path }).to_string()
            } else {
                "{}".to_owned()
            },
            last_connected_at: profile.last_used_at,
            created_at: profile.created_at,
            updated_at: chrono::Utc::now().to_rfc3339(),
        };
        if repository::insert(pool, &record).await.is_ok() {
            imported += 1;
        }
    }
    Ok(imported)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyProfile {
    id: String,
    name: String,
    environment: Environment,
    config: LegacyConfig,
    created_at: String,
    last_used_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyConfig {
    engine: Engine,
    #[serde(default)]
    host: String,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    database: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    file_path: String,
    #[serde(default)]
    tls: String,
}
