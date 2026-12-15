use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::adapter::{DatabaseAdapter, DatabaseConnection, TestConnectionResult};
use crate::database::capabilities::{self, EngineCapabilities};
use crate::database::model::{ConnectionConfig, Engine, ServerInfo, SslMode};
use async_trait::async_trait;
use sqlx::{
    ConnectOptions, Connection, PgConnection,
    postgres::{PgConnectOptions, PgSslMode},
};
use std::time::{Duration, Instant};

use super::{config, errors};

#[derive(Default)]
pub struct PostgresAdapter;

impl PostgresAdapter {
    pub fn new() -> Self {
        Self
    }

    fn options(config: &ConnectionConfig, password: &str) -> PgConnectOptions {
        let host = config
            .host
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']');
        let mut options = PgConnectOptions::new()
            .host(host)
            .port(config.effective_port().unwrap_or(5432))
            .username(config.username.trim())
            .password(password)
            .ssl_mode(match config.ssl_mode {
                SslMode::Disable => PgSslMode::Disable,
                SslMode::Prefer => PgSslMode::Prefer,
                SslMode::Require => PgSslMode::Require,
                SslMode::VerifyCa => PgSslMode::VerifyCa,
                SslMode::VerifyFull => PgSslMode::VerifyFull,
            })
            .application_name("RowBeacon")
            .options([
                ("statement_timeout", config.query_timeout_ms.to_string()),
                (
                    "default_transaction_read_only",
                    if config.read_only { "on" } else { "off" }.to_owned(),
                ),
            ])
            .disable_statement_logging();

        if !config.database.trim().is_empty() {
            options = options.database(config.database.trim());
        }
        options
    }

    async fn open(config: &ConnectionConfig, password: &str) -> AppResult<PgConnection> {
        config::validate(config)?;
        let timeout = Duration::from_millis(u64::from(config.connection_timeout_ms));
        let mut connection =
            tokio::time::timeout(timeout, Self::options(config, password).connect())
                .await
                .map_err(|_| {
                    AppError::new(
                        ErrorCode::ConnectionTimeout,
                        "The connection timed out. Check the host, port and network access.",
                    )
                })?
                .map_err(errors::connect)?;

        if config.read_only {
            sqlx::query("SET default_transaction_read_only = on")
                .execute(&mut connection)
                .await
                .map_err(errors::connect)?;
        }

        Ok(connection)
    }

    async fn read_info(connection: &mut PgConnection) -> AppResult<ServerInfo> {
        let server_version: String = sqlx::query_scalar("SHOW server_version")
            .fetch_one(&mut *connection)
            .await
            .map_err(errors::query)?;
        let database_name: String = sqlx::query_scalar("SELECT current_database()")
            .fetch_one(&mut *connection)
            .await
            .map_err(errors::query)?;
        let ssl: Option<bool> =
            sqlx::query_scalar("SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()")
                .fetch_optional(&mut *connection)
                .await
                .ok()
                .flatten();

        Ok(ServerInfo {
            server_version,
            database_name,
            ssl_status: match ssl {
                Some(true) => "encrypted".to_owned(),
                Some(false) => "not encrypted".to_owned(),
                None => "unknown".to_owned(),
            },
        })
    }
}

#[async_trait]
impl DatabaseAdapter for PostgresAdapter {
    fn engine(&self) -> Engine {
        Engine::Postgresql
    }

    fn capabilities(&self) -> EngineCapabilities {
        capabilities::capabilities(Engine::Postgresql)
    }

    fn validate(&self, config: &ConnectionConfig) -> AppResult<()> {
        config::validate(config)
    }

    async fn test(
        &self,
        config: &ConnectionConfig,
        password: &str,
    ) -> AppResult<TestConnectionResult> {
        let started = Instant::now();
        let mut connection = Self::open(config, password).await?;
        let latency = started.elapsed().as_millis() as u64;
        let info = Self::read_info(&mut connection).await;
        let _ = connection.close().await;
        let info = info?;

        Ok(TestConnectionResult {
            success: true,
            engine: Engine::Postgresql,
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
    ) -> AppResult<Box<dyn DatabaseConnection>> {
        let mut connection = Self::open(config, password).await?;
        let info = Self::read_info(&mut connection).await?;
        Ok(Box::new(PostgresSession {
            info,
            connection: Some(connection),
        }))
    }
}

struct PostgresSession {
    info: ServerInfo,
    connection: Option<PgConnection>,
}

#[async_trait]
impl DatabaseConnection for PostgresSession {
    fn server_info(&self) -> &ServerInfo {
        &self.info
    }

    async fn ping(&mut self) -> AppResult<()> {
        let connection = self.connection.as_mut().ok_or_else(AppError::internal)?;
        sqlx::query("SELECT 1")
            .execute(&mut *connection)
            .await
            .map_err(errors::query)?;
        Ok(())
    }

    async fn close(&mut self) -> AppResult<()> {
        if let Some(connection) = self.connection.take() {
            connection.close().await.map_err(errors::connect)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::database::adapter::DatabaseAdapter;
    use crate::database::model::{ConnectionConfig, Engine, SslMode};

    fn target() -> Option<(ConnectionConfig, String)> {
        let url = std::env::var("ROWBEACON_POSTGRES_URL").ok()?;
        let parsed = crate::features::connections::validation::parse_connection_url(&url)
            .expect("ROWBEACON_POSTGRES_URL must be a valid PostgreSQL URL");
        Some((parsed.config, parsed.password.unwrap_or_default()))
    }

    fn local_config(mut config: ConnectionConfig) -> ConnectionConfig {
        // The Docker test database does not terminate TLS.
        if config.ssl_mode == SslMode::VerifyFull || config.ssl_mode == SslMode::VerifyCa {
            config.ssl_mode = SslMode::Prefer;
        }
        config
    }

    #[tokio::test]
    async fn tests_and_opens_a_real_postgresql_connection() {
        let Some((config, password)) = target() else {
            eprintln!("skipping: set ROWBEACON_POSTGRES_URL to run PostgreSQL tests");
            return;
        };
        let config = local_config(config);
        let adapter = PostgresAdapter;
        let result = adapter
            .test(&config, &password)
            .await
            .expect("test should reach the server");
        assert!(result.success);
        assert!(result.server_version.is_some());

        let mut connection = adapter
            .connect(&config, &password)
            .await
            .expect("connection should open");
        assert_eq!(connection.server_info().database_name, config.database);
        connection.ping().await.unwrap();
        connection.close().await.unwrap();
    }

    #[tokio::test]
    async fn rejects_the_wrong_password() {
        let Some((config, _password)) = target() else {
            eprintln!("skipping: set ROWBEACON_POSTGRES_URL to run PostgreSQL tests");
            return;
        };
        let config = local_config(config);
        let error = PostgresAdapter
            .test(&config, "definitely-not-the-password")
            .await
            .expect_err("the test should fail");
        assert_eq!(error.code, ErrorCode::AuthenticationFailed);
        assert!(!error.message.contains("definitely-not-the-password"));
    }

    #[tokio::test]
    async fn rejects_an_unsupported_engine_config() {
        let config = ConnectionConfig {
            engine: Engine::Sqlite,
            host: String::new(),
            port: None,
            database: String::new(),
            username: String::new(),
            file_path: String::new(),
            ssl_mode: SslMode::Disable,
            connection_timeout_ms: 10_000,
            query_timeout_ms: 30_000,
            read_only: false,
        };
        assert!(PostgresAdapter.validate(&config).is_err());
    }
}
