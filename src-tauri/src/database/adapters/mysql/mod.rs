mod connection;
mod metadata;
mod query;
mod values;

use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::{
    adapter::{DatabaseAdapter, DatabaseConnection, TestConnectionResult},
    capabilities::EngineCapabilities,
    model::{ConnectionConfig, Engine, ServerInfo, SslMode},
    query::{SqlDialect, validate_identifier},
};
use async_trait::async_trait;
use sqlx::{
    ConnectOptions, MySqlConnection,
    mysql::{MySqlConnectOptions, MySqlPoolOptions, MySqlSslMode},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub struct MysqlProtocolAdapter {
    engine: Engine,
    dialect: SqlDialect,
}

impl MysqlProtocolAdapter {
    pub const MYSQL: Self = Self {
        engine: Engine::Mysql,
        dialect: SqlDialect::Mysql,
    };
    pub const MARIADB: Self = Self {
        engine: Engine::Mariadb,
        dialect: SqlDialect::Mariadb,
    };
}

const CAPABILITIES: EngineCapabilities = EngineCapabilities {
    supports_ssl: true,
    supports_schemas: false,
    supports_multiple_databases: true,
    supports_connection_url: true,
    supports_query_cancellation: false,
    supports_read_only_sessions: true,
    supports_transactions: true,
    supports_query_explain: true,
    supports_investigations: false,
    supports_verification: false,
    supports_automation: false,
    supports_schema_graph: true,
};

fn unsupported() -> AppError {
    AppError::new(
        ErrorCode::UnsupportedEngine,
        "This operation is unavailable for this database engine.",
    )
}

fn driver_error(error: sqlx::Error) -> AppError {
    use std::io::ErrorKind;
    let server_code = error
        .as_database_error()
        .and_then(|error| error.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>())
        .map(|error| error.number());
    let (code, message) = match error {
        sqlx::Error::Tls(_) => (
            ErrorCode::TlsError,
            "Database TLS negotiation or certificate verification failed.",
        ),
        sqlx::Error::PoolTimedOut => (
            ErrorCode::ConnectionTimeout,
            "Timed out waiting for a database connection.",
        ),
        sqlx::Error::PoolClosed => (
            ErrorCode::ConnectionLost,
            "The database connection is closed.",
        ),
        sqlx::Error::Io(error) => match error.kind() {
            ErrorKind::ConnectionRefused => (
                ErrorCode::ConnectionRefused,
                "The database server refused the connection.",
            ),
            ErrorKind::TimedOut => (
                ErrorCode::ConnectionTimeout,
                "The database connection timed out.",
            ),
            ErrorKind::NotFound | ErrorKind::InvalidInput => (
                ErrorCode::HostResolutionFailed,
                "Could not resolve the database host.",
            ),
            _ => (
                ErrorCode::ConnectionLost,
                "The database connection was interrupted.",
            ),
        },
        sqlx::Error::Database(_) => match server_code {
            Some(1045 | 1698) => (
                ErrorCode::AuthenticationFailed,
                "The database server rejected the database credentials.",
            ),
            Some(1044 | 1049) => (
                ErrorCode::DatabaseNotFound,
                "The database does not exist or the account cannot access it.",
            ),
            Some(1146 | 1054) => (
                ErrorCode::DatabaseObjectNotFound,
                "A table or column is unavailable.",
            ),
            Some(1142 | 1143 | 1227) => (
                ErrorCode::QueryFailed,
                "The database account does not have permission for this operation.",
            ),
            Some(1792) => (
                ErrorCode::ReadOnlyConnection,
                "The database server rejected a write in a read-only transaction.",
            ),
            Some(3024 | 1205 | 1969) => (
                ErrorCode::QueryTimeout,
                "The database server reported that the statement timed out.",
            ),
            Some(1317) => (
                ErrorCode::QueryCancelled,
                "The database server interrupted the statement.",
            ),
            _ => (
                ErrorCode::QueryFailed,
                "The database server rejected the statement. Check the SQL and the account's permissions.",
            ),
        },
        _ => (
            ErrorCode::QueryFailed,
            "The database operation could not be completed.",
        ),
    };
    let message = if let Some(number) = server_code {
        format!("{message} (server error {number})")
    } else {
        message.to_owned()
    };
    AppError::new(code, message)
}

fn deadline(ms: u32) -> Duration {
    Duration::from_millis(u64::from(ms))
}

async fn limited<T>(ms: u32, operation: impl Future<Output = AppResult<T>>) -> AppResult<T> {
    tokio::time::timeout(deadline(ms), operation)
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::QueryTimeout,
                "The database request timed out. Verify the outcome of any writes before retrying.",
            )
        })?
}

fn validate_server_version(engine: Engine, version: &str) -> AppResult<()> {
    let version = version.strip_prefix("5.5.5-").unwrap_or(version);
    let is_mariadb = version
        .split('-')
        .any(|part| part.eq_ignore_ascii_case("mariadb"));
    let supported = match engine {
        Engine::Mysql => {
            !is_mariadb && (version.starts_with("8.0.") || version.starts_with("8.4."))
        }
        Engine::Mariadb => {
            is_mariadb && (version.starts_with("10.11.") || version.starts_with("11.4."))
        }
        _ => false,
    };
    if supported {
        Ok(())
    } else {
        Err(AppError::validation(match engine {
            Engine::Mariadb => "Use a MariaDB 10.11 or 11.4 server for this profile.",
            _ => "Use a MySQL 8.0 or 8.4 server for this profile.",
        }))
    }
}

async fn read_info(engine: Engine, connection: &mut MySqlConnection) -> AppResult<ServerInfo> {
    let (server_version, database_name): (String, Option<String>) =
        sqlx::query_as("SELECT VERSION(), DATABASE()")
            .fetch_one(&mut *connection)
            .await
            .map_err(driver_error)?;
    validate_server_version(engine, &server_version)?;
    let (_, cipher): (String, String) = sqlx::query_as("SHOW SESSION STATUS LIKE 'Ssl_cipher'")
        .fetch_one(connection)
        .await
        .map_err(driver_error)?;
    Ok(ServerInfo {
        server_version,
        database_name: database_name.unwrap_or_default(),
        ssl_status: if cipher.is_empty() {
            "not encrypted"
        } else {
            "encrypted"
        }
        .to_owned(),
    })
}

impl MysqlProtocolAdapter {
    async fn open(
        &self,
        config: &ConnectionConfig,
        password: &str,
    ) -> AppResult<(sqlx::MySqlPool, ServerInfo, u64)> {
        self.validate(config)?;
        let host = config
            .host
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']');
        let options = MySqlConnectOptions::new()
            .host(host)
            .port(config.effective_port().unwrap_or(3306))
            .database(&config.database)
            .username(config.username.trim())
            .password(password)
            .timezone(Some("+00:00".into()))
            .pipes_as_concat(false)
            .ssl_mode(match config.ssl_mode {
                SslMode::Disable => MySqlSslMode::Disabled,
                SslMode::Prefer => MySqlSslMode::Preferred,
                SslMode::Require => MySqlSslMode::Required,
                SslMode::VerifyCa => MySqlSslMode::VerifyCa,
                SslMode::VerifyFull => MySqlSslMode::VerifyIdentity,
            })
            .disable_statement_logging();
        // SQLx's native TLS backend trusts the OS trust store.
        let start = Instant::now();
        let max = deadline(config.connection_timeout_ms);
        tokio::time::timeout(max, async {
            let read_only = config.read_only;
            let pool = MySqlPoolOptions::new()
                .max_connections(4)
                .acquire_timeout(max)
                .after_connect(move |connection, _| {
                    Box::pin(async move {
                        // Keep the server's quoting mode aligned with the editor parser.
                        sqlx::query(concat!(
                            "SET SESSION sql_mode = 'ONLY_FULL_GROUP_BY,STRICT_TRANS_TABLES,",
                            "NO_ZERO_IN_DATE,NO_ZERO_DATE,ERROR_FOR_DIVISION_BY_ZERO,NO_ENGINE_SUBSTITUTION'",
                        ))
                        .execute(&mut *connection)
                        .await?;
                        if read_only {
                            sqlx::query("SET SESSION TRANSACTION READ ONLY")
                                .execute(connection)
                                .await?;
                        }
                        Ok(())
                    })
                })
                .connect_with(options)
                .await
                .map_err(driver_error)?;
            let mut client = pool.acquire().await.map_err(driver_error)?;
            let info = read_info(self.engine, &mut client).await?;
            if read_only {
                connection::verify_read_only_grants(&mut client, self.engine).await?;
            }
            drop(client);
            Ok((pool, info, start.elapsed().as_millis() as u64))
        })
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::ConnectionTimeout,
                "The database connection timed out.",
            )
        })?
    }
}

#[async_trait]
impl DatabaseAdapter for MysqlProtocolAdapter {
    fn engine(&self) -> Engine {
        self.engine
    }
    fn dialect(&self) -> SqlDialect {
        self.dialect
    }
    fn capabilities(&self) -> EngineCapabilities {
        CAPABILITIES
    }
    fn validate(&self, config: &ConnectionConfig) -> AppResult<()> {
        crate::features::connections::validation::validate_config(config)?;
        if config.engine != self.engine
            || !config.file_path.is_empty()
            || config.username.contains('\0')
        {
            return Err(AppError::validation(
                "Enter a valid host and database configuration.",
            ));
        }
        validate_identifier(&config.database, "database")
    }
    async fn test(
        &self,
        config: &ConnectionConfig,
        password: &str,
    ) -> AppResult<TestConnectionResult> {
        let (pool, info, latency) = self.open(config, password).await?;
        pool.close().await;
        Ok(TestConnectionResult {
            success: true,
            engine: self.engine,
            server_version: Some(info.server_version),
            database_name: Some(info.database_name),
            connection_latency_ms: latency,
            ssl_status: Some(info.ssl_status),
            tested_at: chrono::Utc::now().to_rfc3339(),
            error: None,
        })
    }
    async fn connect(
        &self,
        config: &ConnectionConfig,
        password: &str,
    ) -> AppResult<Arc<dyn DatabaseConnection>> {
        let (pool, info, _) = self.open(config, password).await?;
        Ok(Arc::new(connection::MysqlSession::new(
            pool,
            info,
            config,
            self.dialect,
        )))
    }
}

#[cfg(test)]
mod mariadb_tests;
#[cfg(test)]
mod tests;
