use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::adapter::{DatabaseAdapter, DatabaseConnection, TestConnectionResult};
use crate::database::capabilities::EngineCapabilities;
use crate::database::model::{ConnectionConfig, Engine, ServerInfo, SslMode};
use crate::database::query::SqlDialect;
use async_trait::async_trait;
use sqlx::{
    ConnectOptions, Connection, PgConnection,
    postgres::{PgConnectOptions, PgSslMode},
};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{config, connection::PostgresConnection, errors};

#[derive(Default)]
pub struct PostgresAdapter;

pub(super) const CAPABILITIES: EngineCapabilities = EngineCapabilities {
    supports_ssl: true,
    supports_schemas: true,
    supports_multiple_databases: true,
    supports_connection_url: true,
    supports_query_cancellation: true,
    supports_read_only_sessions: true,
    supports_transactions: true,
    supports_query_explain: true,
    supports_investigations: true,
    supports_verification: true,
    supports_automation: true,
    supports_schema_graph: true,
};

impl PostgresAdapter {
    pub fn new() -> Self {
        Self
    }
}

pub(super) fn options(
    config: &ConnectionConfig,
    password: &str,
    database_override: Option<&str>,
) -> PgConnectOptions {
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

    let database = database_override
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(config.database.trim());
    if !database.is_empty() {
        options = options.database(database);
    }
    options
}

pub(super) async fn read_info(connection: &mut PgConnection) -> AppResult<ServerInfo> {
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

#[async_trait]
impl DatabaseAdapter for PostgresAdapter {
    fn engine(&self) -> Engine {
        Engine::Postgresql
    }

    fn capabilities(&self) -> EngineCapabilities {
        CAPABILITIES
    }

    fn dialect(&self) -> SqlDialect {
        SqlDialect::Postgresql
    }

    fn validate(&self, config: &ConnectionConfig) -> AppResult<()> {
        config::validate(config)
    }

    async fn test(
        &self,
        config: &ConnectionConfig,
        password: &str,
    ) -> AppResult<TestConnectionResult> {
        config::validate(config)?;
        let started = Instant::now();
        let timeout = Duration::from_millis(u64::from(config.connection_timeout_ms));
        let mut connection =
            tokio::time::timeout(timeout, options(config, password, None).connect())
                .await
                .map_err(|_| {
                    AppError::new(
                        ErrorCode::ConnectionTimeout,
                        "The connection timed out. Check the host, port and network access.",
                    )
                })?
                .map_err(errors::connect)?;
        let latency = started.elapsed().as_millis() as u64;
        let info = read_info(&mut connection).await;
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
    ) -> AppResult<Arc<dyn DatabaseConnection>> {
        config::validate(config)?;
        let connection = PostgresConnection::open(config.clone(), password).await?;
        Ok(Arc::new(connection) as Arc<dyn DatabaseConnection>)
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

        let connection = adapter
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
    async fn verifies_tls_hostname_and_certificate() {
        let Ok(url) = std::env::var("ROWBEACON_POSTGRES_TLS_URL") else {
            return;
        };
        let parsed = crate::features::connections::validation::parse_connection_url(&url)
            .expect("ROWBEACON_POSTGRES_TLS_URL must be a valid PostgreSQL URL");
        let password = parsed.password.unwrap_or_default();
        let mut config = parsed.config;
        assert_eq!(config.ssl_mode, SslMode::VerifyFull);
        let adapter = PostgresAdapter;
        let result = adapter.test(&config, &password).await.unwrap();
        assert_eq!(result.ssl_status.as_deref(), Some("encrypted"));

        // The fixture certificate has a DNS SAN for localhost and no IP SAN.
        config.host = "127.0.0.1".to_owned();
        let error = adapter.test(&config, &password).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::TlsError);
    }

    #[tokio::test]
    async fn reads_citext_and_preserves_nulls_and_numeric_precision() {
        let Some((config, password)) = target() else {
            return;
        };
        let connection = PostgresAdapter
            .connect(&local_config(config), &password)
            .await
            .unwrap();
        let output = connection
            .execute(request(
                "SELECT 'Mixed Case'::public.citext, NULL::public.citext, 12345678901234567890.1234567890::numeric",
            ))
            .await
            .unwrap();
        let row = &output.rows[0];
        assert_eq!(row[0].to_plain_text().as_deref(), Some("Mixed Case"));
        assert!(matches!(row[1], crate::database::values::DbValue::Null));
        assert_eq!(
            row[2].to_plain_text().as_deref(),
            Some("12345678901234567890.1234567890")
        );
    }

    fn request(sql: &str) -> crate::database::query::QueryRequest {
        crate::database::query::QueryRequest {
            execution_id: uuid::Uuid::new_v4().to_string(),
            database: None,
            schema: None,
            sql: sql.to_owned(),
            explain: false,
            max_rows: None,
            timeout_ms: None,
        }
    }

    #[tokio::test]
    async fn captures_a_schema_only_graph_from_postgresql() {
        use crate::database::schema_graph::{
            RelationshipCardinality, RelationshipEnforcement, RelationshipOrigin,
            SchemaGraphCapture, SchemaKeyKind,
        };

        let Some((config, password)) = target() else {
            eprintln!("skipping: set ROWBEACON_POSTGRES_URL to run PostgreSQL tests");
            return;
        };
        let mut config = local_config(config);
        config.read_only = true;
        let connection = PostgresAdapter.connect(&config, &password).await.unwrap();
        assert!(connection.capabilities().supports_schema_graph);

        let graph = connection
            .schema_graph(&config.database, Some("investigation_demo"))
            .await
            .unwrap();
        assert_eq!(graph.database, config.database);
        assert_eq!(graph.schema.as_deref(), Some("investigation_demo"));
        assert!(
            graph
                .tables
                .iter()
                .all(|table| table.object.schema == "investigation_demo")
        );
        let registrations = graph
            .tables
            .iter()
            .find(|table| table.object.name == "registrations")
            .unwrap();
        assert!(
            registrations
                .keys
                .iter()
                .any(|key| key.kind == SchemaKeyKind::Unique && key.columns == ["email"])
        );
        assert!(
            registrations
                .columns
                .iter()
                .any(|column| column.name == "onboarding_completed_at"
                    && column.data_type == "timestamp with time zone"
                    && column.nullable)
        );
        let order_items = graph
            .tables
            .iter()
            .find(|table| table.object.name == "order_items")
            .unwrap();
        assert!(
            order_items
                .keys
                .iter()
                .any(|key| key.kind == SchemaKeyKind::PrimaryKey
                    && key.columns == ["order_id", "line_no"])
        );
        let composite = graph
            .relationships
            .iter()
            .find(|edge| edge.source.name == "item_reviews" && edge.target == order_items.object)
            .unwrap();
        assert_eq!(composite.origin, RelationshipOrigin::Declared);
        assert_eq!(composite.enforcement, RelationshipEnforcement::Configured);
        assert_eq!(composite.cardinality, RelationshipCardinality::ExactlyOne);
        assert!(
            graph
                .relationships
                .iter()
                .any(|edge| edge.source.name == "handoffs"
                    && edge.cardinality == RelationshipCardinality::ZeroOrOne)
        );
        assert_eq!(
            composite
                .columns
                .iter()
                .map(|pair| (pair.source.as_str(), pair.target.as_str()))
                .collect::<Vec<_>>(),
            [("order_id", "order_id"), ("line_no", "line_no")]
        );
        assert_eq!(
            graph
                .relationships
                .iter()
                .filter(|edge| edge.source.name == "handoffs" && edge.source == edge.target)
                .count(),
            2
        );
        assert!(
            graph
                .relationships
                .iter()
                .any(|edge| edge.source == order_items.object
                    && edge.target.schema == "public"
                    && edge.target.name == "orders")
        );

        let public = connection
            .schema_graph(&config.database, Some("public"))
            .await
            .unwrap();
        assert!(
            public
                .relationships
                .iter()
                .any(|edge| edge.source == order_items.object && edge.target.name == "orders")
        );
        let full = connection
            .schema_graph(&config.database, None)
            .await
            .unwrap();
        assert!(
            full.tables
                .iter()
                .any(|table| table.object.schema == "analytics")
        );
        assert!(
            !full
                .tables
                .iter()
                .any(|table| table.object.name == "customer_order_summary")
        );

        let capture = SchemaGraphCapture {
            connection_id: "test-profile".to_owned(),
            graph,
        };
        let payload = serde_json::to_value(capture).unwrap();
        assert_eq!(payload["connectionId"], "test-profile");
        assert!(payload["relationships"][0]["cardinality"].is_string());
        let json = payload.to_string();
        assert!(!json.contains("Synthetic order item"));
        assert!(!json.contains("defaultValue"));
        assert!(!json.contains("definition"));

        let empty = connection
            .schema_graph(&config.database, Some("erd_missing_schema"))
            .await
            .unwrap();
        assert!(empty.tables.is_empty() && empty.relationships.is_empty());
        connection.close().await.unwrap();
    }

    #[tokio::test]
    async fn inspects_catalog_and_pages_with_server_filters() {
        use crate::database::metadata::{FilterOperator, FilterSpec, SortSpec, TableBrowseRequest};
        let Some((config, password)) = target() else {
            return;
        };
        let connection = PostgresAdapter
            .connect(&local_config(config.clone()), &password)
            .await
            .unwrap();
        let databases = connection.list_databases().await.unwrap();
        assert!(databases.contains(&config.database));
        let schemas = connection.list_schemas(&config.database).await.unwrap();
        assert!(schemas.iter().any(|name| name == "analytics"));
        let objects = connection
            .list_objects(&config.database, Some("public"), false)
            .await
            .unwrap();
        assert!(objects.iter().any(
            |object| object.name == "customer_order_summary" && object.kind.as_str() == "view"
        ));
        assert!(
            objects
                .iter()
                .any(|object| object.name == "record_audit" && object.kind.as_str() == "procedure")
        );
        let public_relations = connection
            .list_objects(&config.database, Some("public"), true)
            .await
            .unwrap();
        assert!(
            public_relations
                .iter()
                .any(|object| object.name == "orders")
        );
        assert!(
            public_relations
                .iter()
                .any(|object| object.name == "customer_order_summary")
        );
        assert!(
            public_relations
                .iter()
                .all(|object| object.schema == "public"
                    && matches!(
                        object.kind.as_str(),
                        "table" | "foreign_table" | "view" | "materialized_view"
                    ))
        );
        let analytics_objects = connection
            .list_objects(&config.database, Some("analytics"), false)
            .await
            .unwrap();
        assert!(
            analytics_objects
                .iter()
                .any(|object| object.kind.as_str() == "sequence")
        );
        let analytics_relations = connection
            .list_objects(&config.database, Some("analytics"), true)
            .await
            .unwrap();
        assert!(
            analytics_relations
                .iter()
                .any(|object| object.kind.as_str() == "materialized_view")
        );
        assert!(
            analytics_relations
                .iter()
                .all(|object| object.kind.as_str() != "sequence")
        );
        let table = connection
            .describe_table(&config.database, "public", "orders")
            .await
            .unwrap();
        assert!(table.columns.iter().any(|column| column.is_primary_key));
        assert!(
            table
                .indexes
                .iter()
                .any(|index| index.name == "orders_customer_id_idx")
        );
        assert!(
            table
                .relationships
                .iter()
                .any(|key| key.target_table == "customers")
        );
        assert!(
            connection
                .list_relationships(&config.database, Some("public"))
                .await
                .unwrap()
                .len()
                > 3
        );
        let request = TableBrowseRequest {
            database: Some(config.database.clone()),
            schema: "analytics".to_owned(),
            table: "paging_fixture".to_owned(),
            offset: Some(0),
            limit: Some(25),
            sort: vec![SortSpec {
                column: "id".to_owned(),
                descending: true,
                nulls_first: None,
            }],
            filters: vec![FilterSpec {
                column: "category".to_owned(),
                operator: FilterOperator::Eq,
                value: Some("0".to_owned()),
            }],
        };
        let mut seen = Vec::new();
        let mut samples = Vec::new();
        for page in 0..10 {
            let started = Instant::now();
            let result = connection
                .browse_table(&TableBrowseRequest {
                    offset: Some(page * 25),
                    ..request.clone()
                })
                .await
                .unwrap();
            samples.push(started.elapsed().as_micros());
            assert!(result.has_more);
            assert_eq!(result.rows.len(), 25);
            for row in result.rows {
                seen.push(row[0].to_plain_text().unwrap().parse::<i32>().unwrap());
                assert_eq!(row[1].to_plain_text().as_deref(), Some("0"));
            }
        }
        assert!(seen.windows(2).all(|pair| pair[0] - pair[1] == 50));
        samples.sort();
        eprintln!(
            "paging fixture: 100000 rows, 25 rows per page, ten filtered pages, median {} µs, max {} µs",
            samples[5], samples[9]
        );
        connection.close().await.unwrap();
    }

    #[tokio::test]
    async fn preserves_exact_values_and_runs_bounded_scripts() {
        let Some((config, password)) = target() else {
            return;
        };
        let connection = PostgresAdapter
            .connect(&local_config(config), &password)
            .await
            .unwrap();
        let output = connection.execute(request(r#"SELECT 9007199254740993::bigint, 123456789012345678901234567890.012345678901234567890123::numeric, '{"integer":9007199254740993}'::jsonb, NULL::text, decode('0102','hex'), '2026-01-01 14:00:00+02'::timestamptz"#)).await.unwrap();
        let values = &output.rows[0];
        assert_eq!(
            values[0].to_plain_text().as_deref(),
            Some("9007199254740993")
        );
        assert_eq!(
            values[1].to_plain_text().as_deref(),
            Some("123456789012345678901234567890.012345678901234567890123")
        );
        assert!(
            values[2]
                .to_plain_text()
                .unwrap()
                .contains("9007199254740993")
        );
        assert!(matches!(values[3], crate::database::values::DbValue::Null));
        assert!(matches!(
            values[4],
            crate::database::values::DbValue::Binary { byte_length: 2, .. }
        ));
        assert_eq!(
            values[5].to_plain_text().as_deref(),
            Some("2026-01-01T12:00:00Z")
        );
        let mut input = request("SELECT generate_series(1, 1000); SELECT 2;");
        input.max_rows = Some(3);
        let output = connection.execute(input).await.unwrap();
        assert_eq!(output.statements.len(), 2);
        assert_eq!(output.statements[0].rows.len(), 3);
        assert!(output.truncated);
        connection.close().await.unwrap();
    }

    #[tokio::test]
    async fn cancels_the_target_only_and_recovers_after_timeout() {
        let Some((config, password)) = target() else {
            return;
        };
        let connection = PostgresAdapter
            .connect(&local_config(config), &password)
            .await
            .unwrap();
        let input = request("SELECT pg_sleep(10)");
        let id = input.execution_id.clone();
        let job_connection = Arc::clone(&connection);
        let job = tokio::spawn(async move { job_connection.execute(input).await });
        let other_connection = Arc::clone(&connection);
        let other = tokio::spawn(async move {
            other_connection
                .execute(request("SELECT pg_sleep(0.3), 2"))
                .await
        });
        let mut cancelled = false;
        for _ in 0..50 {
            if connection.cancel(&id).await.unwrap() {
                cancelled = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(cancelled);
        assert_eq!(
            job.await.unwrap().unwrap_err().code,
            ErrorCode::QueryCancelled
        );
        assert_eq!(other.await.unwrap().unwrap().rows.len(), 1);
        let mut input = request("SELECT pg_sleep(3)");
        input.timeout_ms = Some(1000);
        assert_eq!(
            connection.execute(input).await.unwrap_err().code,
            ErrorCode::QueryTimeout
        );
        assert_eq!(
            connection
                .execute(request("SELECT 1"))
                .await
                .unwrap()
                .rows
                .len(),
            1
        );
        connection.close().await.unwrap();
        assert_eq!(
            connection
                .execute(request("SELECT 1"))
                .await
                .unwrap_err()
                .code,
            ErrorCode::ConnectionLost
        );
    }

    #[tokio::test]
    async fn manages_transactions_and_enforces_server_read_only() {
        let Some((config, password)) = target() else {
            return;
        };
        let mut config = local_config(config);
        let connection = PostgresAdapter.connect(&config, &password).await.unwrap();
        assert!(connection.begin_transaction(None).await.unwrap().active);
        connection
            .execute(request("CREATE TEMP TABLE rowbeacon_tx_check (id int)"))
            .await
            .unwrap();
        connection
            .execute(request("INSERT INTO rowbeacon_tx_check VALUES (1)"))
            .await
            .unwrap();
        assert_eq!(
            connection
                .execute(request("SELECT id FROM rowbeacon_tx_check"))
                .await
                .unwrap()
                .rows
                .len(),
            1
        );
        assert!(!connection.rollback_transaction().await.unwrap().active);
        assert_eq!(
            connection
                .execute(request("SELECT id FROM rowbeacon_tx_check"))
                .await
                .unwrap_err()
                .code,
            ErrorCode::DatabaseObjectNotFound
        );
        assert!(connection.begin_transaction(None).await.unwrap().active);
        assert!(connection.execute(request("SELECT 1 / 0")).await.is_err());
        assert!(connection.transaction_status().await.unwrap().aborted);
        assert!(connection.commit_transaction().await.unwrap().aborted);
        connection.close().await.unwrap();

        config.read_only = true;
        let connection = PostgresAdapter.connect(&config, &password).await.unwrap();
        let state = connection
            .execute(request("SHOW transaction_read_only"))
            .await
            .unwrap();
        assert_eq!(state.rows[0][0].to_plain_text().as_deref(), Some("on"));
        let error = connection.execute(request("WITH changes AS (DELETE FROM public.customers WHERE false RETURNING id) SELECT * FROM changes")).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::ReadOnlyConnection);
        assert!(
            error.message.contains("25006"),
            "expected a server SQLSTATE, got {error:?}"
        );
        assert!(
            connection
                .execute(request(
                    "SELECT set_config('transaction_read_only', 'off', false)"
                ))
                .await
                .is_err()
        );
        assert!(
            connection
                .execute(request("SELECT 1; COMMIT; DELETE FROM public.customers"))
                .await
                .is_err()
        );
        connection.close().await.unwrap();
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
