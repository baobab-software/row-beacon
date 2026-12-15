use crate::core::errors::{AppError, AppResult};
use crate::database::capabilities::EngineCapabilities;
use crate::database::model::{ConnectionConfig, Engine, ServerInfo};
use async_trait::async_trait;
use serde::Serialize;

/// Result of a real connectivity test. A failed test still returns this shape
/// so the UI can show a sanitized reason.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestConnectionResult {
    pub success: bool,
    pub engine: Engine,
    pub server_version: Option<String>,
    pub database_name: Option<String>,
    pub connection_latency_ms: u64,
    pub ssl_status: Option<String>,
    pub tested_at: String,
    pub error: Option<AppError>,
}

impl TestConnectionResult {
    pub fn failure(engine: Engine, error: AppError) -> Self {
        Self {
            success: false,
            engine,
            server_version: None,
            database_name: None,
            connection_latency_ms: 0,
            ssl_status: None,
            tested_at: chrono::Utc::now().to_rfc3339(),
            error: Some(error),
        }
    }
}

/// An established, engine-specific connection. Driver objects never cross the
/// Tauri IPC boundary.
#[async_trait]
#[allow(dead_code)]
pub trait DatabaseConnection: Send {
    fn server_info(&self) -> &ServerInfo;
    async fn ping(&mut self) -> AppResult<()>;
    async fn close(&mut self) -> AppResult<()>;
}

#[async_trait]
#[allow(dead_code)]
pub trait DatabaseAdapter: Send + Sync {
    fn engine(&self) -> Engine;
    fn capabilities(&self) -> EngineCapabilities;
    /// Engine-specific configuration checks. Shared checks live in the
    /// connection validation layer.
    fn validate(&self, config: &ConnectionConfig) -> AppResult<()>;
    async fn test(
        &self,
        config: &ConnectionConfig,
        password: &str,
    ) -> AppResult<TestConnectionResult>;
    async fn connect(
        &self,
        config: &ConnectionConfig,
        password: &str,
    ) -> AppResult<Box<dyn DatabaseConnection>>;
}
