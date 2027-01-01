use super::{CAPABILITIES, driver_error, limited, metadata, query, unsupported};
use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::{
    adapter::DatabaseConnection,
    capabilities::EngineCapabilities,
    metadata::*,
    model::{ConnectionConfig, Engine, ServerInfo},
    query::{QueryRequest, QueryResult, SqlDialect, TransactionStatus, validate_identifier},
    schema_graph::SchemaGraph,
};
use async_trait::async_trait;
use sqlx::{Executor, MySql, MySqlConnection, MySqlPool, pool::PoolConnection};
use std::time::Instant;
use tokio::sync::Mutex;

struct Transaction {
    connection: PoolConnection<MySql>,
    database: String,
    started_at: String,
}

pub(super) struct MysqlSession {
    pool: MySqlPool,
    info: ServerInfo,
    engine: Engine,
    dialect: SqlDialect,
    read_only: bool,
    timeout: u32,
    transaction: Mutex<Option<Transaction>>,
}

pub(super) async fn verify_read_only_grants(
    connection: &mut MySqlConnection,
    engine: Engine,
) -> AppResult<()> {
    let grants: Vec<String> = sqlx::query_scalar("SHOW GRANTS")
        .fetch_all(&mut *connection)
        .await
        .map_err(driver_error)?;
    // MariaDB can include authentication details in SHOW GRANTS output.
    let select_only = |grant: &str| {
        (grant.starts_with("GRANT USAGE ON ") || grant.starts_with("GRANT SELECT ON "))
            && !grant.contains("WITH GRANT OPTION")
    };
    let public_is_read_only = if engine == Engine::Mariadb {
        let public: Vec<String> = sqlx::query_scalar("SHOW GRANTS FOR PUBLIC")
            .fetch_all(connection)
            .await
            .map_err(driver_error)?;
        public.iter().all(|grant| select_only(grant))
    } else {
        true
    };
    if public_is_read_only
        && grants.iter().all(|grant| select_only(grant))
        && grants
            .iter()
            .any(|grant| grant.starts_with("GRANT SELECT ON "))
    {
        Ok(())
    } else {
        Err(AppError::new(
            ErrorCode::ReadOnlyConnection,
            "Protected profiles require a dedicated account with direct SELECT grants only. Roles and grant options are unsupported.",
        ))
    }
}

impl MysqlSession {
    pub(super) fn new(
        pool: MySqlPool,
        info: ServerInfo,
        config: &ConnectionConfig,
        dialect: SqlDialect,
    ) -> Self {
        Self {
            pool,
            info,
            engine: config.engine,
            dialect,
            timeout: config.query_timeout_ms,
            read_only: config.read_only,
            transaction: Mutex::new(None),
        }
    }

    fn database<'a>(
        &'a self,
        database: Option<&'a str>,
        schema: Option<&str>,
    ) -> AppResult<&'a str> {
        let name = database
            .filter(|value| !value.is_empty())
            .unwrap_or(&self.info.database_name);
        validate_identifier(name, "database")?;
        if schema.is_some_and(|schema| !schema.is_empty() && schema != name) {
            return Err(AppError::validation(
                "Select a single database for this catalog context.",
            ));
        }
        Ok(name)
    }

    async fn acquire(&self) -> AppResult<PoolConnection<MySql>> {
        let mut connection = self.pool.acquire().await.map_err(driver_error)?;
        // Arbitrary editor queries and abandoned statements must never leave
        // unread packets, variables or temporary session state for another job.
        connection.close_on_drop();
        Ok(connection)
    }

    async fn select_database(
        &self,
        connection: &mut MySqlConnection,
        database: &str,
    ) -> AppResult<()> {
        let quoted = self.dialect.quote_identifier(database)?;
        let statement = format!("USE {quoted}");
        connection
            .execute(statement.as_str())
            .await
            .map_err(driver_error)?;
        Ok(())
    }

    fn status(&self, transaction: &Transaction) -> TransactionStatus {
        TransactionStatus {
            active: true,
            database: Some(transaction.database.clone()),
            read_only: self.read_only,
            aborted: false,
            started_at: Some(transaction.started_at.clone()),
        }
    }

    async fn finish(&self, statement: &'static str) -> AppResult<TransactionStatus> {
        let mut guard = self.transaction.lock().await;
        let Some(mut tx) = guard.take() else {
            return Ok(TransactionStatus::inactive());
        };
        limited(self.timeout, async {
            tx.connection
                .execute(statement)
                .await
                .map_err(driver_error)?;
            Ok(TransactionStatus::inactive())
        })
        .await
    }
}

#[async_trait]
impl DatabaseConnection for MysqlSession {
    fn server_info(&self) -> &ServerInfo {
        &self.info
    }
    fn dialect(&self) -> SqlDialect {
        self.dialect
    }
    fn capabilities(&self) -> EngineCapabilities {
        CAPABILITIES
    }

    async fn ping(&self) -> AppResult<()> {
        limited(self.timeout, async {
            sqlx::query("SELECT 1")
                .execute(&self.pool)
                .await
                .map_err(driver_error)?;
            Ok(())
        })
        .await
    }

    async fn close(&self) -> AppResult<()> {
        self.transaction.lock().await.take();
        self.pool.close().await;
        Ok(())
    }

    async fn execute(&self, request: QueryRequest) -> AppResult<QueryResult> {
        request.validate()?;
        if self.read_only {
            return Err(AppError::new(
                ErrorCode::ReadOnlyConnection,
                "Protected profiles permit catalog inspection and table browsing. Ad hoc SQL is unavailable.",
            ));
        }
        let database = self.database(request.database.as_deref(), request.schema.as_deref())?;
        let statements = query::statements(self.dialect, &request.sql, request.explain)?;
        let timeout = request.timeout_ms.unwrap_or(self.timeout).min(self.timeout);
        let rows = request.effective_max_rows();
        let start = Instant::now();
        let mut transaction = self.transaction.lock().await;
        let result = if let Some(tx) = transaction.as_mut() {
            if tx.database != database || statements.len() != 1 {
                return Err(AppError::validation(
                    "An active transaction requires one statement on its original database.",
                ));
            }
            let result = limited(timeout, query::run(&mut tx.connection, &statements, rows)).await;
            if result.is_err() {
                // Deadlocks and disconnects can roll back server transactions.
                // Discard the session rather than reporting uncertain state.
                transaction.take();
            }
            result
        } else {
            let mut connection = self.acquire().await?;
            drop(transaction);
            limited(timeout, async {
                self.select_database(&mut connection, database).await?;
                query::run(&mut connection, &statements, rows).await
            })
            .await
        }?;
        Ok(QueryResult::from_statements(
            request.execution_id,
            result,
            start.elapsed().as_millis() as u64,
        ))
    }

    async fn cancel(&self, _: &str) -> AppResult<bool> {
        Err(unsupported())
    }

    async fn begin_transaction(&self, database: Option<&str>) -> AppResult<TransactionStatus> {
        let database = self.database(database, None)?;
        let mut guard = self.transaction.lock().await;
        if guard.is_some() {
            return Err(AppError::validation("A transaction is already active."));
        }
        let tx = limited(self.timeout, async {
            let mut connection = self.acquire().await?;
            self.select_database(&mut connection, database).await?;
            let statement = if self.read_only {
                "START TRANSACTION READ ONLY"
            } else {
                "START TRANSACTION"
            };
            connection.execute(statement).await.map_err(driver_error)?;
            Ok(Transaction {
                connection,
                database: database.to_owned(),
                started_at: chrono::Utc::now().to_rfc3339(),
            })
        })
        .await?;
        let status = self.status(&tx);
        *guard = Some(tx);
        Ok(status)
    }
    async fn commit_transaction(&self) -> AppResult<TransactionStatus> {
        self.finish("COMMIT").await
    }
    async fn rollback_transaction(&self) -> AppResult<TransactionStatus> {
        self.finish("ROLLBACK").await
    }
    async fn transaction_status(&self) -> AppResult<TransactionStatus> {
        Ok(self
            .transaction
            .lock()
            .await
            .as_ref()
            .map(|tx| self.status(tx))
            .unwrap_or_else(TransactionStatus::inactive))
    }

    async fn list_databases(&self) -> AppResult<Vec<String>> {
        limited(self.timeout, metadata::databases(&self.pool)).await
    }
    async fn list_schemas(&self, database: &str) -> AppResult<Vec<String>> {
        let database = self.database(Some(database), None)?;
        Ok(vec![database.to_owned()])
    }
    async fn list_objects(
        &self,
        database: &str,
        schema: Option<&str>,
        relations_only: bool,
    ) -> AppResult<Vec<ObjectSummary>> {
        let database = self.database(Some(database), schema)?;
        limited(
            self.timeout,
            metadata::objects(self.engine, &self.pool, database, relations_only),
        )
        .await
    }
    async fn describe_table(
        &self,
        database: &str,
        schema: &str,
        table: &str,
    ) -> AppResult<TableStructure> {
        let database = self.database(Some(database), Some(schema))?;
        limited(
            self.timeout,
            metadata::describe(self.engine, &self.pool, database, table),
        )
        .await
    }
    async fn list_relationships(
        &self,
        database: &str,
        schema: Option<&str>,
    ) -> AppResult<Vec<ForeignKeyRelationship>> {
        let database = self.database(Some(database), schema)?;
        limited(
            self.timeout,
            metadata::relationships(self.engine, &self.pool, database),
        )
        .await
    }
    async fn schema_graph(&self, database: &str, schema: Option<&str>) -> AppResult<SchemaGraph> {
        let database = self.database(Some(database), schema)?;
        limited(
            self.timeout,
            metadata::graph(self.engine, &self.pool, database),
        )
        .await
    }
    async fn browse_table(&self, request: &TableBrowseRequest) -> AppResult<BrowseResult> {
        let database = self.database(request.database.as_deref(), Some(&request.schema))?;
        limited(
            self.timeout,
            metadata::browse(self.dialect, &self.pool, database, request, self.read_only),
        )
        .await
    }

    async fn check_investigation_role(&self) -> AppResult<()> {
        Err(unsupported())
    }
    async fn execute_investigation(&self, _: QueryRequest) -> AppResult<QueryResult> {
        Err(unsupported())
    }
    async fn verification_snapshot(
        &self,
        _: &crate::features::verification::SnapshotSpec,
    ) -> AppResult<crate::features::verification::SnapshotData> {
        Err(unsupported())
    }
    async fn verify_rule(
        &self,
        _: &str,
        _: &crate::features::verification::Config,
        _: &std::sync::atomic::AtomicBool,
    ) -> AppResult<crate::features::verification::Outcome> {
        Err(unsupported())
    }
    async fn comparison_rows_limited(
        &self,
        _: &crate::features::comparison::DatasetSpec,
        _: usize,
    ) -> AppResult<crate::features::comparison::DatasetRows> {
        Err(unsupported())
    }
    async fn detect_anomalies(
        &self,
        _: &str,
        _: &crate::features::anomalies::AnomalySpec,
        _: &std::sync::atomic::AtomicBool,
    ) -> AppResult<crate::features::anomalies::AnomalyOutcome> {
        Err(unsupported())
    }
}
