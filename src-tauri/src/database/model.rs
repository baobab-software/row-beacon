use serde::{Deserialize, Serialize};

pub const DEFAULT_CONNECTION_TIMEOUT_MS: u32 = 10_000;
pub const DEFAULT_QUERY_TIMEOUT_MS: u32 = 30_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Postgresql,
    Mysql,
    Mariadb,
    Sqlite,
    Sqlserver,
}

impl Engine {
    pub const ALL: [Engine; 5] = [
        Engine::Postgresql,
        Engine::Mysql,
        Engine::Mariadb,
        Engine::Sqlite,
        Engine::Sqlserver,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Engine::Postgresql => "postgresql",
            Engine::Mysql => "mysql",
            Engine::Mariadb => "mariadb",
            Engine::Sqlite => "sqlite",
            Engine::Sqlserver => "sqlserver",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|engine| engine.as_str() == value)
    }

    pub fn label(self) -> &'static str {
        match self {
            Engine::Postgresql => "PostgreSQL",
            Engine::Mysql => "MySQL",
            Engine::Mariadb => "MariaDB",
            Engine::Sqlite => "SQLite",
            Engine::Sqlserver => "Microsoft SQL Server",
        }
    }

    pub fn default_port(self) -> Option<u16> {
        match self {
            Engine::Postgresql => Some(5432),
            Engine::Mysql | Engine::Mariadb => Some(3306),
            Engine::Sqlite => None,
            Engine::Sqlserver => Some(1433),
        }
    }

    pub fn supports_ssl(self) -> bool {
        !matches!(self, Engine::Sqlite)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SslMode {
    Disable,
    Prefer,
    Require,
    VerifyCa,
    #[default]
    VerifyFull,
}

impl SslMode {
    pub const ALL: [SslMode; 5] = [
        SslMode::Disable,
        SslMode::Prefer,
        SslMode::Require,
        SslMode::VerifyCa,
        SslMode::VerifyFull,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            SslMode::Disable => "disable",
            SslMode::Prefer => "prefer",
            SslMode::Require => "require",
            SslMode::VerifyCa => "verify-ca",
            SslMode::VerifyFull => "verify-full",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.as_str() == value)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Environment {
    Development,
    Testing,
    Staging,
    Production,
    Other,
}

impl Environment {
    pub fn as_str(self) -> &'static str {
        match self {
            Environment::Development => "development",
            Environment::Testing => "testing",
            Environment::Staging => "staging",
            Environment::Production => "production",
            Environment::Other => "other",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "development" => Some(Environment::Development),
            "testing" => Some(Environment::Testing),
            "staging" => Some(Environment::Staging),
            "production" => Some(Environment::Production),
            "other" => Some(Environment::Other),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionConfig {
    pub engine: Engine,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub username: String,
    /// Only meaningful for the (not yet available) external SQLite adapter.
    #[serde(default)]
    pub file_path: String,
    #[serde(default)]
    pub ssl_mode: SslMode,
    #[serde(default = "default_connection_timeout")]
    pub connection_timeout_ms: u32,
    #[serde(default = "default_query_timeout")]
    pub query_timeout_ms: u32,
    #[serde(default)]
    pub read_only: bool,
}

fn default_connection_timeout() -> u32 {
    DEFAULT_CONNECTION_TIMEOUT_MS
}

fn default_query_timeout() -> u32 {
    DEFAULT_QUERY_TIMEOUT_MS
}

impl ConnectionConfig {
    pub fn effective_port(&self) -> Option<u16> {
        self.port.or_else(|| self.engine.default_port())
    }

    /// Connectivity-relevant fields. Used to invalidate connection tests.
    pub fn same_endpoint(&self, previous: &Self) -> bool {
        self.engine == previous.engine
            && self.host.trim() == previous.host.trim()
            && self.effective_port() == previous.effective_port()
            && self.database.trim() == previous.database.trim()
            && self.username.trim() == previous.username.trim()
            && self.ssl_mode == previous.ssl_mode
            && self.read_only == previous.read_only
            && self.connection_timeout_ms == previous.connection_timeout_ms
            && self.query_timeout_ms == previous.query_timeout_ms
            && self.file_path == previous.file_path
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub server_version: String,
    pub database_name: String,
    pub ssl_status: String,
}
