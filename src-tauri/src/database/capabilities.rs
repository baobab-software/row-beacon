use crate::database::model::Engine;
use serde::Serialize;

/// Capabilities describe implemented, verified behaviour — not intent.
#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EngineCapabilities {
    pub supports_ssl: bool,
    pub supports_schemas: bool,
    pub supports_multiple_databases: bool,
    pub supports_connection_url: bool,
    pub supports_query_cancellation: bool,
    pub supports_read_only_sessions: bool,
    pub supports_transactions: bool,
    pub supports_query_explain: bool,
    pub supports_investigations: bool,
    pub supports_verification: bool,
    pub supports_automation: bool,
    pub supports_schema_graph: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineDefinition {
    pub id: Engine,
    pub label: String,
    pub default_port: Option<u16>,
    /// True only when an adapter is registered and has been exercised.
    pub available: bool,
    pub coming_soon: bool,
    pub capabilities: EngineCapabilities,
    pub dialect: Option<crate::database::query::SqlDialect>,
}
