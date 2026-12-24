use crate::database::model::{ConnectionConfig, Engine, Environment, SslMode};
use crate::database::session_manager::SessionStatus;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionProfile {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub environment: Environment,
    pub config: ConnectionConfig,
    pub color: Option<String>,
    pub description: Option<String>,
    pub has_saved_password: bool,
    pub session_status: SessionStatus,
    pub last_connected_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInput {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub workspace_id: Option<String>,
    pub name: String,
    pub environment: Environment,
    pub config: ConnectionConfig,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub remember_password: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestConnectionInput {
    #[serde(default)]
    pub id: Option<String>,
    pub config: ConnectionConfig,
    #[serde(default)]
    pub password: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParseConnectionUrlInput {
    pub url: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedConnectionUrl {
    pub config: ConnectionConfig,
    pub password: Option<String>,
    pub suggested_name: Option<String>,
}

/// Internal row representation. Never returned directly across IPC.
#[derive(Clone, Debug)]
pub struct ConnectionRecord {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub engine: Engine,
    pub host: String,
    pub port: Option<u16>,
    pub database_name: String,
    pub username: String,
    pub credential_ref: Option<String>,
    pub environment: Environment,
    pub color: Option<String>,
    pub description: Option<String>,
    pub ssl_mode: SslMode,
    pub read_only: bool,
    pub connection_timeout_ms: u32,
    pub query_timeout_ms: u32,
    pub configuration_json: String,
    pub last_connected_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl ConnectionRecord {
    pub fn config(&self) -> ConnectionConfig {
        let file_path = serde_json::from_str::<serde_json::Value>(&self.configuration_json)
            .ok()
            .and_then(|value| {
                value
                    .get("filePath")
                    .and_then(|value| value.as_str())
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        ConnectionConfig {
            engine: self.engine,
            host: self.host.clone(),
            port: self.port,
            database: self.database_name.clone(),
            username: self.username.clone(),
            file_path,
            ssl_mode: self.ssl_mode,
            connection_timeout_ms: self.connection_timeout_ms,
            query_timeout_ms: self.query_timeout_ms,
            read_only: self.read_only || self.environment == Environment::Production,
        }
    }

    pub fn profile(&self, session_status: SessionStatus) -> ConnectionProfile {
        ConnectionProfile {
            id: self.id.clone(),
            workspace_id: self.workspace_id.clone(),
            name: self.name.clone(),
            environment: self.environment,
            config: self.config(),
            color: self.color.clone(),
            description: self.description.clone(),
            has_saved_password: self.credential_ref.is_some(),
            session_status,
            last_connected_at: self.last_connected_at.clone(),
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionHistoryEntry {
    pub id: String,
    pub workspace_id: String,
    pub connection_id: String,
    pub connection_name: String,
    pub connected_at: String,
    pub disconnected_at: Option<String>,
    pub status: String,
    pub duration_ms: Option<u64>,
    pub error_code: Option<String>,
}
