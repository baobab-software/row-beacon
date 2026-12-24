use crate::database::model::Engine;
use serde::Serialize;

/// Capabilities describe implemented, verified behaviour — not intent.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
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
}

pub fn capabilities(engine: Engine) -> EngineCapabilities {
    match engine {
        Engine::Postgresql => EngineCapabilities {
            supports_ssl: true,
            supports_schemas: true,
            supports_multiple_databases: true,
            supports_connection_url: true,
            supports_query_cancellation: true,
            supports_read_only_sessions: true,
            supports_transactions: true,
            supports_query_explain: true,
            supports_schema_graph: true,
        },
        Engine::Mysql | Engine::Mariadb => EngineCapabilities {
            supports_ssl: true,
            supports_schemas: false,
            supports_multiple_databases: true,
            supports_connection_url: true,
            supports_query_cancellation: true,
            supports_read_only_sessions: true,
            supports_transactions: true,
            supports_query_explain: true,
            supports_schema_graph: false,
        },
        Engine::Sqlite => EngineCapabilities {
            supports_ssl: false,
            supports_schemas: false,
            supports_multiple_databases: false,
            supports_connection_url: true,
            supports_query_cancellation: false,
            supports_read_only_sessions: false,
            supports_transactions: true,
            supports_query_explain: true,
            supports_schema_graph: false,
        },
        Engine::Sqlserver => EngineCapabilities {
            supports_ssl: true,
            supports_schemas: true,
            supports_multiple_databases: true,
            supports_connection_url: true,
            supports_query_cancellation: false,
            supports_read_only_sessions: false,
            supports_transactions: true,
            supports_query_explain: false,
            supports_schema_graph: false,
        },
    }
}
