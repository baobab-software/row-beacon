use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::capabilities::EngineCapabilities;
use crate::database::metadata::{
    BrowseResult, ForeignKeyRelationship, ObjectSummary, TableBrowseRequest, TableStructure,
};
use crate::database::model::{ConnectionConfig, Engine, ServerInfo};
use crate::database::query::{QueryRequest, QueryResult, SqlDialect, TransactionStatus};
use crate::database::schema_graph::SchemaGraph;
use async_trait::async_trait;
use serde::Serialize;
use std::sync::Arc;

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
/// Tauri IPC boundary. Implementations are shared across concurrent executions;
/// transaction state is isolated per session and database context.
#[async_trait]
pub trait DatabaseConnection: Send + Sync {
    fn server_info(&self) -> &ServerInfo;
    fn capabilities(&self) -> EngineCapabilities;
    fn dialect(&self) -> SqlDialect;

    async fn ping(&self) -> AppResult<()>;
    async fn close(&self) -> AppResult<()>;

    async fn execute(&self, request: QueryRequest) -> AppResult<QueryResult>;
    async fn verification_snapshot(
        &self,
        spec: &crate::features::verification::SnapshotSpec,
    ) -> AppResult<crate::features::verification::SnapshotData>;
    async fn verify_rule(
        &self,
        id: &str,
        config: &crate::features::verification::Config,
        _cancel_requested: &std::sync::atomic::AtomicBool,
    ) -> AppResult<crate::features::verification::Outcome>;
    async fn comparison_rows(
        &self,
        spec: &crate::features::comparison::DatasetSpec,
    ) -> AppResult<crate::features::comparison::DatasetRows> {
        self.comparison_rows_limited(spec, crate::features::comparison::MAX_ROWS)
            .await
    }
    async fn comparison_rows_limited(
        &self,
        spec: &crate::features::comparison::DatasetSpec,
        limit: usize,
    ) -> AppResult<crate::features::comparison::DatasetRows>;
    async fn detect_anomalies(
        &self,
        id: &str,
        spec: &crate::features::anomalies::AnomalySpec,
        _cancel_requested: &std::sync::atomic::AtomicBool,
    ) -> AppResult<crate::features::anomalies::AnomalyOutcome>;
    async fn check_investigation_role(&self) -> AppResult<()>;
    async fn execute_investigation(&self, request: QueryRequest) -> AppResult<QueryResult>;
    /// Cancel one specific execution on this connection. Returns false when
    /// the execution is no longer running.
    async fn cancel(&self, execution_id: &str) -> AppResult<bool>;

    async fn begin_transaction(&self, database: Option<&str>) -> AppResult<TransactionStatus>;
    async fn commit_transaction(&self) -> AppResult<TransactionStatus>;
    async fn rollback_transaction(&self) -> AppResult<TransactionStatus>;
    async fn transaction_status(&self) -> AppResult<TransactionStatus>;

    async fn list_databases(&self) -> AppResult<Vec<String>>;
    async fn list_schemas(&self, database: &str) -> AppResult<Vec<String>>;
    async fn list_objects(
        &self,
        database: &str,
        schema: Option<&str>,
        relations_only: bool,
    ) -> AppResult<Vec<ObjectSummary>>;
    async fn describe_table(
        &self,
        database: &str,
        schema: &str,
        table: &str,
    ) -> AppResult<TableStructure>;
    async fn list_relationships(
        &self,
        database: &str,
        schema: Option<&str>,
    ) -> AppResult<Vec<ForeignKeyRelationship>>;
    async fn schema_graph(&self, _database: &str, _schema: Option<&str>) -> AppResult<SchemaGraph> {
        Err(AppError::new(
            ErrorCode::UnsupportedEngine,
            "This database engine does not support schema graphs.",
        ))
    }
    async fn browse_table(&self, request: &TableBrowseRequest) -> AppResult<BrowseResult>;
}

#[async_trait]
pub trait DatabaseAdapter: Send + Sync {
    fn engine(&self) -> Engine;
    fn capabilities(&self) -> EngineCapabilities;
    fn dialect(&self) -> SqlDialect;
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
    ) -> AppResult<Arc<dyn DatabaseConnection>>;
}
