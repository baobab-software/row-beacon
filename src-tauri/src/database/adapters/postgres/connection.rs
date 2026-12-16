use super::adapter::{options, read_info};
use super::errors;
use super::metadata;
use super::values::decode_row;
use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::adapter::DatabaseConnection;
use crate::database::capabilities::{self, EngineCapabilities};
use crate::database::metadata::{
    BrowseResult, ForeignKeyRelationship, ObjectSummary, TableBrowseRequest, TableStructure,
};
use crate::database::model::{ConnectionConfig, Engine, ServerInfo};
use crate::database::query::{
    QueryRequest, QueryResult, QueryStatus, StatementResult, TransactionStatus, classify_sql,
    quote_identifier, validate_identifier,
};
use crate::database::values::{ColumnMeta, DbValue, MAX_RESULT_BYTES};
use async_trait::async_trait;
use futures_util::TryStreamExt;
use sqlx::postgres::PgPoolOptions;
use sqlx::{
    Column, ConnectOptions, Connection, Either, Executor, PgConnection, PgPool, Row, TypeInfo,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use zeroize::Zeroizing;

const MAX_CONNECTIONS_PER_POOL: u32 = 3;
const MAX_DATABASE_POOLS: usize = 8;

struct CancelEntry {
    pid: i32,
    database: String,
    cancelled: AtomicBool,
}

struct ActiveTransaction {
    connection: PgConnection,
    database: String,
    read_only: bool,
    aborted: bool,
    started_at: String,
}

pub struct PostgresConnection {
    pub(super) info: ServerInfo,
    pub(super) config: ConnectionConfig,
    pub(super) password: Zeroizing<String>,
    base_database: String,
    pools: Mutex<HashMap<String, PgPool>>,
    tokens: Mutex<HashMap<String, Arc<CancelEntry>>>,
    transaction: Mutex<Option<ActiveTransaction>>,
    closed: AtomicBool,
}

impl PostgresConnection {
    pub async fn open(config: ConnectionConfig, password: &str) -> AppResult<Self> {
        let initial_pool = Self::build_pool(&config, password, None)?;
        let timeout = Duration::from_millis(u64::from(config.connection_timeout_ms));
        let info = tokio::time::timeout(timeout, async {
            let mut connection = initial_pool.acquire().await.map_err(errors::connect)?;
            read_info(&mut connection).await
        })
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::ConnectionTimeout,
                "The connection timed out. Check the host, port and network access.",
            )
        })??;
        let base_database = info.database_name.clone();
        let mut pools = HashMap::new();
        pools.insert(base_database.clone(), initial_pool);
        Ok(Self {
            info,
            config,
            password: Zeroizing::new(password.to_owned()),
            base_database,
            pools: Mutex::new(pools),
            tokens: Mutex::new(HashMap::new()),
            transaction: Mutex::new(None),
            closed: AtomicBool::new(false),
        })
    }

    fn build_pool(
        config: &ConnectionConfig,
        password: &str,
        database_override: Option<&str>,
    ) -> AppResult<PgPool> {
        let connect_options = options(config, password, database_override);
        Ok(PgPoolOptions::new()
            .max_connections(MAX_CONNECTIONS_PER_POOL)
            .min_connections(0)
            .acquire_timeout(Duration::from_millis(u64::from(
                config.connection_timeout_ms,
            )))
            .connect_lazy_with(connect_options))
    }

    pub(super) async fn pool_for(&self, database: Option<&str>) -> AppResult<PgPool> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(AppError::new(
                ErrorCode::ConnectionLost,
                "This connection is closed. Reconnect to continue.",
            ));
        }
        let requested = database
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(&self.base_database);
        if requested.len() > 128 || requested.contains('\0') {
            return Err(AppError::validation("The database name is invalid."));
        }
        let key = if requested == self.config.database.trim() || requested.is_empty() {
            self.base_database.clone()
        } else {
            requested.to_owned()
        };
        let mut pools = self.pools.lock().await;
        if self.closed.load(Ordering::SeqCst) {
            return Err(AppError::new(
                ErrorCode::ConnectionLost,
                "This connection is closed.",
            ));
        }
        if let Some(pool) = pools.get(&key) {
            return Ok(pool.clone());
        }
        if pools.len() >= MAX_DATABASE_POOLS {
            return Err(AppError::validation(
                "Too many database contexts are open on this connection. Disconnect and reconnect to reset them.",
            ));
        }
        let pool = Self::build_pool(&self.config, &self.password, Some(&key))?;
        // Verify that the database context can actually be opened.
        let timeout = Duration::from_millis(u64::from(self.config.connection_timeout_ms));
        tokio::time::timeout(timeout, async {
            let mut connection = pool.acquire().await.map_err(errors::connect)?;
            sqlx::query("SELECT 1")
                .execute(&mut *connection)
                .await
                .map_err(errors::connect)?;
            Ok::<_, AppError>(())
        })
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::ConnectionTimeout,
                "The connection timed out. Check the host, port and network access.",
            )
        })??;
        pools.insert(key, pool.clone());
        Ok(pool)
    }

    async fn register_execution(
        &self,
        execution_id: &str,
        pid: i32,
        database: String,
    ) -> AppResult<Arc<CancelEntry>> {
        let mut tokens = self.tokens.lock().await;
        if self.closed.load(Ordering::SeqCst) {
            return Err(AppError::new(
                ErrorCode::ConnectionLost,
                "This connection is closing.",
            ));
        }
        if tokens.contains_key(execution_id) {
            return Err(AppError::validation("This query is already running."));
        }
        let entry = Arc::new(CancelEntry {
            pid,
            database,
            cancelled: AtomicBool::new(false),
        });
        tokens.insert(execution_id.to_owned(), Arc::clone(&entry));
        Ok(entry)
    }

    async fn finish_execution(&self, execution_id: &str) {
        self.tokens.lock().await.remove(execution_id);
    }

    async fn configure_session(
        connection: &mut PgConnection,
        timeout_ms: u32,
        schema: Option<&str>,
        local: bool,
    ) -> AppResult<()> {
        let timeout = format!("{timeout_ms}ms");
        sqlx::query("SELECT set_config('statement_timeout', $1, $2)")
            .bind(timeout)
            .bind(local)
            .execute(&mut *connection)
            .await
            .map_err(errors::query)?;
        if let Some(schema) = schema.filter(|value| !value.is_empty()) {
            let quoted = quote_identifier(schema)?;
            sqlx::query("SELECT set_config('search_path', $1, $2)")
                .bind(quoted)
                .bind(local)
                .execute(&mut *connection)
                .await
                .map_err(errors::query)?;
        }
        Ok(())
    }

    fn enforce_read_only(&self, sql: &str) -> AppResult<()> {
        if !self.config.read_only {
            return Ok(());
        }
        if !crate::database::query::is_read_only_statement(sql) {
            return Err(AppError::new(
                ErrorCode::ReadOnlyConnection,
                "This connection accepts one read-only statement per run.",
            ));
        }
        Ok(())
    }

    async fn execute_stream(
        connection: &mut PgConnection,
        sql: &str,
        max_rows: usize,
        commands: &[String],
        prepared: bool,
    ) -> Result<Vec<StatementResult>, sqlx::Error> {
        #[derive(Default)]
        struct Builder {
            columns: Vec<ColumnMeta>,
            rows: Vec<Vec<DbValue>>,
            truncated: bool,
        }
        let mut builder = Builder::default();
        if prepared
            && commands.first().is_some_and(|command| {
                matches!(
                    command.as_str(),
                    "SELECT" | "WITH" | "VALUES" | "TABLE" | "EXPLAIN" | "SHOW"
                )
            })
        {
            let description = connection.describe(sql).await?;
            builder.columns = description
                .columns()
                .iter()
                .map(|column| ColumnMeta {
                    name: column.name().to_owned(),
                    type_name: column.type_info().name().to_owned(),
                })
                .collect();
        }
        let mut statements = Vec::new();
        let mut statement_index = 0usize;
        let mut statement_started = Instant::now();
        let mut total_bytes = 0;
        let mut total_rows = 0;
        #[allow(deprecated)]
        let mut stream = if prepared {
            sqlx::query(sql)
                .persistent(false)
                .fetch_many(&mut *connection)
        } else {
            sqlx::raw_sql(sql).fetch_many(&mut *connection)
        };

        while let Some(item) = stream.try_next().await? {
            if statement_index >= 100 {
                return Err(sqlx::Error::Protocol(
                    "Statement result limit exceeded".into(),
                ));
            }
            match item {
                Either::Left(done) => {
                    let command = commands
                        .get(statement_index)
                        .cloned()
                        .unwrap_or_else(|| "STATEMENT".to_owned());
                    let affected_rows = if builder.columns.is_empty()
                        || matches!(command.as_str(), "INSERT" | "UPDATE" | "DELETE" | "MERGE")
                    {
                        done.rows_affected()
                    } else {
                        0
                    };
                    statements.push(StatementResult {
                        index: statement_index,
                        columns: std::mem::take(&mut builder.columns),
                        rows: std::mem::take(&mut builder.rows),
                        affected_rows,
                        elapsed_ms: statement_started.elapsed().as_millis() as u64,
                        truncated: builder.truncated,
                        command,
                        status: QueryStatus::Succeeded,
                    });
                    builder = Builder::default();
                    statement_index += 1;
                    statement_started = Instant::now();
                }
                Either::Right(row) => {
                    if builder.columns.is_empty() {
                        builder.columns = row
                            .columns()
                            .iter()
                            .map(|column| ColumnMeta {
                                name: column.name().to_owned(),
                                type_name: column.type_info().name().to_owned(),
                            })
                            .collect();
                    }
                    if total_rows >= max_rows || total_bytes >= MAX_RESULT_BYTES {
                        builder.truncated = true;
                        continue;
                    }
                    let values = decode_row(&row);
                    total_bytes += values.iter().map(DbValue::estimated_bytes).sum::<usize>();
                    if total_bytes > MAX_RESULT_BYTES {
                        builder.truncated = true;
                        continue;
                    }
                    builder.rows.push(values);
                    total_rows += 1;
                }
            }
        }
        Ok(statements)
    }

    async fn run_request(
        &self,
        connection: &mut PgConnection,
        request: &QueryRequest,
        sql: &str,
        max_rows: usize,
        timeout_ms: u32,
        local_config: bool,
    ) -> AppResult<QueryResult> {
        let started = Instant::now();
        Self::configure_session(
            connection,
            timeout_ms,
            request.schema.as_deref(),
            local_config,
        )
        .await?;
        let (pid, database) =
            sqlx::query_as("SELECT pg_catalog.pg_backend_pid(), current_database()::text")
                .fetch_one(&mut *connection)
                .await
                .map_err(errors::query)?;
        let entry = self
            .register_execution(&request.execution_id, pid, database)
            .await?;
        let commands: Vec<String> = classify_sql(Engine::Postgresql, sql)
            .statements
            .into_iter()
            .map(|statement| statement.keyword)
            .collect();
        let timeout = Duration::from_millis(u64::from(timeout_ms));
        let prepared =
            self.config.read_only || local_config || request.explain || commands.len() == 1;
        let outcome = tokio::time::timeout(
            timeout,
            Self::execute_stream(connection, sql, max_rows, &commands, prepared),
        )
        .await;
        self.finish_execution(&request.execution_id).await;
        match outcome {
            Err(_) => Err(AppError::new(
                ErrorCode::QueryTimeout,
                "The query exceeded its statement timeout and was cancelled.",
            )),
            Ok(Ok(statements)) => Ok(QueryResult::from_statements(
                request.execution_id.clone(),
                statements,
                started.elapsed().as_millis() as u64,
            )),
            Ok(Err(error)) => {
                if entry.cancelled.load(Ordering::SeqCst) {
                    Err(AppError::new(
                        ErrorCode::QueryCancelled,
                        "The query was cancelled.",
                    ))
                } else if let sqlx::Error::Database(db) = &error
                    && db.code().as_deref() == Some("57014")
                {
                    Err(AppError::new(
                        ErrorCode::QueryTimeout,
                        "The query exceeded its statement timeout.",
                    ))
                } else {
                    Err(errors::query(error))
                }
            }
        }
    }
}

#[async_trait]
impl DatabaseConnection for PostgresConnection {
    fn server_info(&self) -> &ServerInfo {
        &self.info
    }

    fn capabilities(&self) -> EngineCapabilities {
        capabilities::capabilities(Engine::Postgresql)
    }

    async fn ping(&self) -> AppResult<()> {
        let pool = self.pool_for(None).await?;
        let timeout = Duration::from_millis(u64::from(self.config.connection_timeout_ms));
        tokio::time::timeout(timeout, async {
            let mut connection = pool.acquire().await.map_err(errors::connect)?;
            sqlx::query("SELECT 1")
                .execute(&mut *connection)
                .await
                .map_err(errors::query)?;
            Ok::<_, AppError>(())
        })
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::ConnectionTimeout,
                "The database did not respond in time.",
            )
        })?
    }

    async fn close(&self) -> AppResult<()> {
        self.closed.store(true, Ordering::SeqCst);
        let executions: Vec<String> = self.tokens.lock().await.keys().cloned().collect();
        for id in executions {
            let _ = self.cancel(&id).await;
        }
        if let Some(active) = self.transaction.lock().await.take() {
            let _ = active.connection.close().await;
        }
        let pools = {
            let mut pools = self.pools.lock().await;
            std::mem::take(&mut *pools)
        };
        for pool in pools.values() {
            pool.close().await;
        }
        Ok(())
    }

    async fn execute(&self, request: QueryRequest) -> AppResult<QueryResult> {
        request.validate()?;
        if self.closed.load(Ordering::SeqCst) {
            return Err(AppError::new(
                ErrorCode::ConnectionLost,
                "This connection is closed. Reconnect to continue.",
            ));
        }
        let sql = if request.explain {
            crate::database::query::explain_sql(Engine::Postgresql, &request.sql)?
        } else {
            request.sql.clone()
        };
        self.enforce_read_only(&sql)?;
        let classification = classify_sql(Engine::Postgresql, &sql);
        if classification.statements.len() > 100 {
            return Err(AppError::validation(
                "Run up to 100 SQL statements at a time.",
            ));
        }
        if classification.statements.iter().any(|statement| {
            statement.category == crate::database::query::StatementCategory::Transaction
        }) {
            return Err(AppError::validation(
                "Use the transaction controls to begin, commit or roll back.",
            ));
        }
        let max_rows = request.effective_max_rows();
        let timeout_ms = request.timeout_ms.unwrap_or(self.config.query_timeout_ms);

        // Route to the dedicated transaction connection while a transaction
        // is active on this session.
        {
            let mut transaction = self.transaction.lock().await;
            if let Some(active) = transaction.as_mut() {
                let requested_database = request
                    .database
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .unwrap_or(&self.base_database);
                if requested_database != active.database {
                    return Err(AppError::new(
                        ErrorCode::TransactionError,
                        format!(
                            "A transaction is active on database \"{}\". Commit or roll back before switching databases.",
                            active.database
                        ),
                    ));
                }
                let result = self
                    .run_request(
                        &mut active.connection,
                        &request,
                        &sql,
                        max_rows,
                        timeout_ms,
                        true,
                    )
                    .await;
                match result {
                    Ok(result) => return Ok(result),
                    Err(error) => {
                        if error.code == ErrorCode::QueryTimeout
                            || error.code == ErrorCode::ConnectionLost
                        {
                            *transaction = None;
                        } else {
                            active.aborted = true;
                        }
                        return Err(error);
                    }
                }
            }
        }

        let pool = self.pool_for(request.database.as_deref()).await?;
        let mut connection = pool.acquire().await.map_err(|error| match error {
            sqlx::Error::PoolTimedOut => AppError::new(
                ErrorCode::ConnectionTimeout,
                "Timed out waiting for an available database connection.",
            ),
            _ => errors::connect(error),
        })?;
        // User SQL can change connection-local state. Never share the backend
        // with another operation after it has executed arbitrary SQL.
        connection.close_on_drop();
        if self.config.read_only {
            sqlx::query("BEGIN READ ONLY")
                .execute(&mut *connection)
                .await
                .map_err(errors::query)?;
        }
        self.run_request(
            &mut connection,
            &request,
            &sql,
            max_rows,
            timeout_ms,
            self.config.read_only,
        )
        .await
    }

    async fn check_investigation_role(&self) -> AppResult<()> {
        let pool = self.pool_for(None).await?;
        let allowed: bool = sqlx::query_scalar(
            "SELECT NOT EXISTS (SELECT 1 FROM pg_catalog.pg_roles r WHERE
               (rolsuper OR rolcreaterole OR rolcreatedb OR rolreplication OR rolbypassrls OR left(rolname, 3) = 'pg_')
               AND pg_catalog.pg_has_role(current_user, r.oid, 'MEMBER'))",
        )
        .fetch_one(&pool)
        .await
        .map_err(errors::query)?;
        if !self.config.read_only || !allowed {
            return Err(AppError::validation(
                "Use a read-only profile with a least-privilege PostgreSQL role.",
            ));
        }
        Ok(())
    }

    async fn execute_investigation(&self, request: QueryRequest) -> AppResult<QueryResult> {
        request.validate()?;
        if !self.config.read_only
            || request.explain
            || !crate::database::query::is_investigation_query(&request.sql)
        {
            return Err(AppError::new(
                ErrorCode::ReadOnlyConnection,
                "Run one SELECT statement in an investigation. Use the allowed pg_catalog aggregates for summaries.",
            ));
        }
        let pool = self.pool_for(request.database.as_deref()).await?;
        let mut connection = pool.acquire().await.map_err(errors::connect)?;
        connection.close_on_drop();
        sqlx::query("BEGIN READ ONLY")
            .execute(&mut *connection)
            .await
            .map_err(errors::query)?;
        let max_rows = request.effective_max_rows().min(500);
        let timeout = request
            .timeout_ms
            .unwrap_or(self.config.query_timeout_ms)
            .min(30_000);
        self.run_request(
            &mut connection,
            &request,
            &request.sql,
            max_rows,
            timeout,
            true,
        )
        .await
    }

    async fn cancel(&self, execution_id: &str) -> AppResult<bool> {
        let tokens = self.tokens.lock().await;
        let Some(entry) = tokens.get(execution_id) else {
            return Ok(false);
        };
        entry.cancelled.store(true, Ordering::SeqCst);
        let mut options = options(&self.config, &self.password, Some(&entry.database));
        // A separate login can cancel a backend owned by this same role.
        options = options.application_name("RowBeacon cancellation");
        let timeout =
            Duration::from_millis(u64::from(self.config.connection_timeout_ms).min(3_000));
        tokio::time::timeout(timeout, async {
            let mut connection = options.connect().await.map_err(errors::connect)?;
            sqlx::query_scalar("SELECT pg_catalog.pg_cancel_backend($1)")
                .bind(entry.pid)
                .fetch_one(&mut connection)
                .await
                .map_err(errors::query)
        })
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::ConnectionTimeout,
                "The database did not acknowledge cancellation in time.",
            )
        })?
    }

    async fn begin_transaction(&self, database: Option<&str>) -> AppResult<TransactionStatus> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(AppError::new(
                ErrorCode::ConnectionLost,
                "This connection is closed. Reconnect to continue.",
            ));
        }
        let requested = database
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(&self.base_database)
            .to_owned();
        if requested.len() > 128 || requested.contains('\0') {
            return Err(AppError::validation("The database name is invalid."));
        }
        validate_identifier(&requested, "database")?;
        let mut transaction = self.transaction.lock().await;
        if self.closed.load(Ordering::SeqCst) {
            return Err(AppError::new(
                ErrorCode::ConnectionLost,
                "This connection is closing.",
            ));
        }
        if transaction.is_some() {
            return Err(AppError::new(
                ErrorCode::TransactionError,
                "A transaction is already active. Commit or roll it back first.",
            ));
        }
        let timeout = Duration::from_millis(u64::from(self.config.connection_timeout_ms));
        let mut connection = tokio::time::timeout(
            timeout,
            options(&self.config, &self.password, Some(&requested)).connect(),
        )
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::ConnectionTimeout,
                "The connection timed out while starting the transaction.",
            )
        })?
        .map_err(errors::connect)?;
        let begin = if self.config.read_only {
            "BEGIN TRANSACTION READ ONLY"
        } else {
            "BEGIN"
        };
        sqlx::query(begin)
            .execute(&mut connection)
            .await
            .map_err(errors::query)?;
        let started_at = chrono::Utc::now().to_rfc3339();
        let status = TransactionStatus {
            active: true,
            database: Some(requested.clone()),
            read_only: self.config.read_only,
            aborted: false,
            started_at: Some(started_at.clone()),
        };
        *transaction = Some(ActiveTransaction {
            connection,
            database: requested,
            read_only: self.config.read_only,
            aborted: false,
            started_at,
        });
        Ok(status)
    }

    async fn commit_transaction(&self) -> AppResult<TransactionStatus> {
        let mut transaction = self.transaction.lock().await;
        let Some(mut active) = transaction.take() else {
            return Err(AppError::new(
                ErrorCode::TransactionError,
                "There is no active transaction to commit.",
            ));
        };
        let was_aborted = active.aborted;
        let statement = if was_aborted { "ROLLBACK" } else { "COMMIT" };
        let result = sqlx::query(statement)
            .execute(&mut active.connection)
            .await
            .map_err(errors::query);
        let _ = active.connection.close().await;
        result?;
        Ok(TransactionStatus {
            active: false,
            database: Some(active.database),
            read_only: active.read_only,
            aborted: was_aborted,
            started_at: Some(active.started_at),
        })
    }

    async fn rollback_transaction(&self) -> AppResult<TransactionStatus> {
        let mut transaction = self.transaction.lock().await;
        let Some(mut active) = transaction.take() else {
            return Err(AppError::new(
                ErrorCode::TransactionError,
                "There is no active transaction to roll back.",
            ));
        };
        let result = sqlx::query("ROLLBACK")
            .execute(&mut active.connection)
            .await
            .map_err(errors::query);
        let _ = active.connection.close().await;
        result?;
        Ok(TransactionStatus {
            active: false,
            database: Some(active.database),
            read_only: active.read_only,
            aborted: true,
            started_at: Some(active.started_at),
        })
    }

    async fn transaction_status(&self) -> AppResult<TransactionStatus> {
        let transaction = self.transaction.lock().await;
        match transaction.as_ref() {
            Some(active) => Ok(TransactionStatus {
                active: true,
                database: Some(active.database.clone()),
                read_only: active.read_only,
                aborted: active.aborted,
                started_at: Some(active.started_at.clone()),
            }),
            None => Ok(TransactionStatus::inactive()),
        }
    }

    async fn list_databases(&self) -> AppResult<Vec<String>> {
        metadata::list_databases(self).await
    }

    async fn list_schemas(&self, database: &str) -> AppResult<Vec<String>> {
        metadata::list_schemas(self, database).await
    }

    async fn list_objects(
        &self,
        database: &str,
        schema: Option<&str>,
    ) -> AppResult<Vec<ObjectSummary>> {
        metadata::list_objects(self, database, schema).await
    }

    async fn describe_table(
        &self,
        database: &str,
        schema: &str,
        table: &str,
    ) -> AppResult<TableStructure> {
        metadata::describe_table(self, database, schema, table).await
    }

    async fn list_relationships(
        &self,
        database: &str,
        schema: Option<&str>,
    ) -> AppResult<Vec<ForeignKeyRelationship>> {
        metadata::list_relationships(self, database, schema).await
    }

    async fn browse_table(&self, request: &TableBrowseRequest) -> AppResult<BrowseResult> {
        metadata::browse_table(self, request).await
    }
}
