use super::adapter::{options, read_info};
use super::errors;
use super::metadata;
use super::values::decode_row;
use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::adapter::DatabaseConnection;
use crate::database::capabilities::EngineCapabilities;
use crate::database::metadata::{
    BrowseResult, ForeignKeyRelationship, ObjectSummary, TableBrowseRequest, TableStructure,
};
use crate::database::model::{ConnectionConfig, ServerInfo};
use crate::database::query::{
    QueryRequest, QueryResult, QueryStatus, SqlDialect, StatementResult, TransactionStatus,
    classify_sql, validate_identifier,
};
use crate::database::schema_graph::SchemaGraph;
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
    delivered: AtomicBool,
    retired: AtomicBool,
    delivery: Mutex<()>,
}

async fn classify_cancel(
    entry: &CancelEntry,
    cancel_message: &str,
    timeout_message: &str,
) -> AppError {
    // If a cancel attempt is in flight, wait for its outcome before deciding
    // whether a 57014/socket close came from the user or from timeout.
    let _delivery = tokio::time::timeout(Duration::from_secs(4), entry.delivery.lock()).await;
    if entry.delivered.load(Ordering::SeqCst) {
        AppError::new(ErrorCode::QueryCancelled, cancel_message)
    } else {
        AppError::new(ErrorCode::QueryTimeout, timeout_message)
    }
}

async fn cancelled_error(
    entry: &CancelEntry,
    error: AppError,
    cancel_message: &str,
    timeout_message: &str,
) -> AppError {
    if error.code != ErrorCode::QueryCancelled {
        return error;
    }
    classify_cancel(entry, cancel_message, timeout_message).await
}

async fn timeout_error(
    entry: &CancelEntry,
    cancel_message: &str,
    timeout_message: &str,
) -> AppError {
    classify_cancel(entry, cancel_message, timeout_message).await
}

async fn finish_outcome<T>(
    entry: &CancelEntry,
    outcome: Result<AppResult<T>, tokio::time::error::Elapsed>,
    cancel_message: &str,
    timeout_message: &str,
) -> AppResult<T> {
    match outcome {
        Err(_) => Err(timeout_error(entry, cancel_message, timeout_message).await),
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(cancelled_error(entry, error, cancel_message, timeout_message).await),
    }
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
            delivered: AtomicBool::new(false),
            retired: AtomicBool::new(false),
            delivery: Mutex::new(()),
        });
        tokens.insert(execution_id.to_owned(), Arc::clone(&entry));
        Ok(entry)
    }

    async fn finish_execution(&self, execution_id: &str) {
        let retired = self.tokens.lock().await.remove(execution_id);
        if let Some(entry) = retired {
            entry.retired.store(true, Ordering::SeqCst);
            let _delivery = entry.delivery.lock().await;
        }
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
            let quoted = SqlDialect::Postgresql.quote_identifier(schema)?;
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
        if !crate::database::query::is_read_only_statement(SqlDialect::Postgresql, sql) {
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
        let commands: Vec<String> = classify_sql(SqlDialect::Postgresql, sql)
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
                "The query exceeded its client deadline.",
            )),
            Ok(Ok(statements)) => Ok(QueryResult::from_statements(
                request.execution_id.clone(),
                statements,
                started.elapsed().as_millis() as u64,
            )),
            Ok(Err(error)) => {
                if let sqlx::Error::Database(db) = &error
                    && db.code().as_deref() == Some("57014")
                {
                    Err(cancelled_error(
                        &entry,
                        AppError::new(ErrorCode::QueryCancelled, "The query was cancelled."),
                        "The query was cancelled.",
                        "The query exceeded its statement timeout.",
                    )
                    .await)
                } else {
                    Err(errors::query(error))
                }
            }
        }
    }
}

async fn configure_read_capture(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    timeout_ms: u32,
) -> AppResult<()> {
    sqlx::query("SELECT pg_catalog.set_config('statement_timeout', $1, true), pg_catalog.set_config('lock_timeout', '2s', true), pg_catalog.set_config('search_path', 'pg_catalog', true), pg_catalog.set_config('TimeZone', 'UTC', true), pg_catalog.set_config('DateStyle', 'ISO, YMD', true)")
        .bind(format!("{timeout_ms}ms"))
        .execute(&mut **tx)
        .await
        .map_err(errors::query)?;
    Ok(())
}

async fn lock_verification_table(
    db: &mut PgConnection,
    schema: &str,
    table: &str,
) -> AppResult<sqlx::postgres::types::Oid> {
    let qualified = format!(
        "{}.{}",
        SqlDialect::Postgresql.quote_identifier(schema)?,
        SqlDialect::Postgresql.quote_identifier(table)?
    );
    sqlx::query(&format!("LOCK TABLE ONLY {qualified} IN ACCESS SHARE MODE"))
        .execute(&mut *db)
        .await
        .map_err(errors::query)?;
    sqlx::query_scalar("SELECT c.oid FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace
        WHERE n.nspname=$1 AND c.relname=$2 AND c.relkind='r' AND c.relpersistence='p'
          AND n.nspname NOT IN ('information_schema','pg_catalog') AND n.nspname NOT LIKE 'pg_temp%'")
        .bind(schema).bind(table).fetch_optional(&mut *db).await.map_err(errors::query)?
        .ok_or_else(|| AppError::validation("Verification supports permanent PostgreSQL base tables."))
}

async fn verification_column(
    db: &mut PgConnection,
    table: sqlx::postgres::types::Oid,
    name: &str,
    key: bool,
) -> AppResult<String> {
    sqlx::query_scalar("SELECT t.typname::text FROM pg_catalog.pg_attribute a
        JOIN pg_catalog.pg_type t ON t.oid=a.atttypid JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace
        WHERE a.attrelid=$1 AND a.attname=$2 AND a.attnum>0 AND NOT a.attisdropped AND n.nspname='pg_catalog'
          AND t.typname IN ('text','varchar','uuid','int2','int4','int8','numeric','bool','date','timestamp','timestamptz')
          AND (NOT $3 OR (a.attnotnull AND EXISTS (SELECT 1 FROM pg_catalog.pg_constraint c WHERE
              c.conrelid=a.attrelid AND c.contype IN ('p','u') AND NOT c.condeferrable AND c.conkey=ARRAY[a.attnum])))")
        .bind(table).bind(name).bind(key).fetch_optional(&mut *db).await.map_err(errors::query)?
        .ok_or_else(|| AppError::validation(if key { "Choose a supported single-column primary or non-null unique key." }
            else { "Choose an existing column with a supported built-in type." }))
}

fn numeric_anomaly_column(name: &str) -> bool {
    matches!(name, "int2" | "int4" | "int8" | "numeric")
}

struct AnomalySampleRow {
    evaluated: i64,
    spread: String,
    has_spread: bool,
    low: String,
    high: String,
    violations: i64,
    sample: String,
}

fn sample_pairs(sample: &str) -> AppResult<Vec<(String, String)>> {
    serde_json::from_str(sample).map_err(|_| AppError::storage())
}

fn observation_expected_range(low: &str, high: &str) -> String {
    format!("between {low} and {high} (inclusive)")
}

async fn anomaly_threshold(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    spec: &crate::features::anomalies::AnomalySpec,
    table: sqlx::postgres::types::Oid,
    started: Instant,
) -> AppResult<crate::features::anomalies::AnomalyOutcome> {
    use crate::features::anomalies::{
        AnomalyMethod, AnomalyObservation, AnomalyOutcome, OBSERVATION_LIMIT, ThresholdOperator,
    };
    let AnomalyMethod::Threshold {
        operator,
        threshold,
    } = &spec.method
    else {
        return Err(AppError::internal());
    };
    let column = spec
        .column
        .as_deref()
        .ok_or_else(|| AppError::validation("Choose a numeric column."))?;
    let key = spec
        .key_column
        .as_deref()
        .ok_or_else(|| AppError::validation("Choose a key column."))?;
    let column_type = verification_column(tx, table, column, false).await?;
    verification_column(tx, table, key, true).await?;
    if !numeric_anomaly_column(&column_type) {
        return Err(AppError::validation(
            "Numeric thresholds require an exact numeric column.",
        ));
    }
    let source = format!(
        "{}.{}",
        SqlDialect::Postgresql.quote_identifier(&spec.schema)?,
        SqlDialect::Postgresql.quote_identifier(&spec.table)?
    );
    let key = SqlDialect::Postgresql.quote_identifier(key)?;
    let column = SqlDialect::Postgresql.quote_identifier(column)?;
    let operator_sql = match operator {
        ThresholdOperator::GreaterThan => ">",
        ThresholdOperator::LessThan => "<",
    };
    let method = "threshold";
    let sql = format!(
        "WITH rows AS MATERIALIZED (
            SELECT s.{key} AS key, s.{column}::pg_catalog.numeric AS value
            FROM ONLY {source} s WHERE s.{column} IS NOT NULL
        ), stats AS (
            SELECT pg_catalog.count(*) AS evaluated,
                   pg_catalog.count(*) FILTER (WHERE value {operator_sql} $1::pg_catalog.text::pg_catalog.numeric) AS violations
            FROM rows
        )
        SELECT stats.evaluated, stats.violations,
               coalesce((SELECT pg_catalog.json_agg(pg_catalog.json_build_array(pg_catalog.left(key::pg_catalog.text, 257), value::pg_catalog.text) ORDER BY key)
                 FROM (SELECT key, value FROM rows WHERE value {operator_sql} $1::pg_catalog.text::pg_catalog.numeric ORDER BY key LIMIT {}) sample), '[]'::pg_catalog.json)::pg_catalog.text AS sample
        FROM stats",
        OBSERVATION_LIMIT + 1
    );
    let row = sqlx::query(&sql)
        .bind(threshold)
        .fetch_one(&mut **tx)
        .await
        .map_err(errors::query)?;
    let evaluated: i64 = row.try_get("evaluated").map_err(|_| AppError::storage())?;
    let violations: i64 = row.try_get("violations").map_err(|_| AppError::storage())?;
    let sample: String = row.try_get("sample").map_err(|_| AppError::storage())?;
    let elapsed = started.elapsed().as_millis() as u64;
    if evaluated < i64::from(spec.minimum_sample) {
        return Ok(AnomalyOutcome::inconclusive(
            evaluated,
            format!(
                "Insufficient non-null values: observed {evaluated}, required {}.",
                spec.minimum_sample
            ),
            elapsed,
        ));
    }
    if violations == 0 {
        return Ok(AnomalyOutcome {
            outcome: "no_observations".to_owned(),
            evaluated,
            total_anomalies: 0,
            observations: Vec::new(),
            truncated: false,
            note: Some(format!(
                "No values were {} {threshold}.",
                if matches!(operator, ThresholdOperator::GreaterThan) {
                    "greater than"
                } else {
                    "less than"
                }
            )),
            elapsed_ms: elapsed,
            limits: AnomalyOutcome::limits(),
        });
    }
    let expected = match operator {
        ThresholdOperator::GreaterThan => format!("<= {threshold}"),
        ThresholdOperator::LessThan => format!(">= {threshold}"),
    };
    let reason = match operator {
        ThresholdOperator::GreaterThan => {
            format!("Value exceeds the configured threshold {threshold}.")
        }
        ThresholdOperator::LessThan => {
            format!("Value is below the configured threshold {threshold}.")
        }
    };
    let mut observations = Vec::new();
    for (record_key, value) in sample_pairs(&sample)? {
        if record_key.chars().count() > 256 {
            continue;
        }
        observations.push(AnomalyObservation {
            method: method.to_owned(),
            reason: reason.clone(),
            observed: value,
            expected: expected.clone(),
            record_reference: Some(record_key),
            column: Some(column.trim_matches('"').replace("\"\"", "\"")),
        });
    }
    observations.truncate(OBSERVATION_LIMIT);
    let truncated = violations > observations.len() as i64;
    Ok(AnomalyOutcome {
        outcome: "observations".to_owned(),
        evaluated,
        total_anomalies: violations,
        observations,
        truncated,
        note: truncated.then(|| {
            format!("Showing at most {OBSERVATION_LIMIT} record observations of {violations}.")
        }),
        elapsed_ms: elapsed,
        limits: AnomalyOutcome::limits(),
    })
}

async fn anomaly_row_count(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    spec: &crate::features::anomalies::AnomalySpec,
    table: sqlx::postgres::types::Oid,
    started: Instant,
) -> AppResult<crate::features::anomalies::AnomalyOutcome> {
    use crate::features::anomalies::{AnomalyMethod, AnomalyObservation, AnomalyOutcome};
    let _ = table;
    let AnomalyMethod::RowCount { minimum, maximum } = &spec.method else {
        return Err(AppError::internal());
    };
    let source = format!(
        "{}.{}",
        SqlDialect::Postgresql.quote_identifier(&spec.schema)?,
        SqlDialect::Postgresql.quote_identifier(&spec.table)?
    );
    let count: i64 = sqlx::query_scalar(&format!("SELECT pg_catalog.count(*) FROM ONLY {source}"))
        .fetch_one(&mut **tx)
        .await
        .map_err(errors::query)?;
    let elapsed = started.elapsed().as_millis() as u64;
    let outside = minimum.is_some_and(|value| count < i64::from(value))
        || maximum.is_some_and(|value| count > i64::from(value));
    let expected = match (minimum, maximum) {
        (Some(min), Some(max)) => format!("between {min} and {max} rows"),
        (Some(min), None) => format!("at least {min} rows"),
        (None, Some(max)) => format!("at most {max} rows"),
        (None, None) => return Err(AppError::validation("Enter an expected row count range.")),
    };
    if outside {
        return Ok(AnomalyOutcome {
            outcome: "observations".to_owned(),
            evaluated: count,
            total_anomalies: 1,
            observations: vec![AnomalyObservation {
                method: "row_count".to_owned(),
                reason: format!("Observed row count {count} is outside the expected range."),
                observed: format!("{count} rows"),
                expected: expected.clone(),
                record_reference: None,
                column: None,
            }],
            truncated: false,
            note: Some(
                "Row counts cover rows visible to the configured role in the selected table."
                    .to_owned(),
            ),
            elapsed_ms: elapsed,
            limits: AnomalyOutcome::limits(),
        });
    }
    if count < i64::from(spec.minimum_sample) {
        return Ok(AnomalyOutcome::inconclusive(
            count,
            format!(
                "Insufficient records for a representative observation: observed {count}, required {}.",
                spec.minimum_sample
            ),
            elapsed,
        ));
    }
    Ok(AnomalyOutcome {
        outcome: "no_observations".to_owned(),
        evaluated: count,
        total_anomalies: 0,
        observations: Vec::new(),
        truncated: false,
        note: Some(format!(
            "Observed {count} rows within the expected range {expected}."
        )),
        elapsed_ms: elapsed,
        limits: AnomalyOutcome::limits(),
    })
}

// Interpolate between adjacent ranks in numeric arithmetic; percentile_cont
// casts numeric inputs to float8, collapsing distinct large integers.
fn numeric_quartile(numerator: u8) -> String {
    let rank = format!("(last * {numerator})");
    let lower = format!("pg_catalog.max(value) FILTER (WHERE position = {rank} / 4)");
    let upper = format!("pg_catalog.max(value) FILTER (WHERE position = ({rank} + 3) / 4)");
    format!(
        "{lower} * (1 - pg_catalog.max({rank} % 4) * 0.25) + {upper} * pg_catalog.max({rank} % 4) * 0.25"
    )
}

async fn anomaly_outlier(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    spec: &crate::features::anomalies::AnomalySpec,
    table: sqlx::postgres::types::Oid,
    started: Instant,
) -> AppResult<crate::features::anomalies::AnomalyOutcome> {
    use crate::features::anomalies::{
        AnomalyMethod, AnomalyObservation, AnomalyOutcome, OBSERVATION_LIMIT, OutlierStatistic,
    };
    let AnomalyMethod::NumericOutlier {
        statistic,
        threshold,
    } = &spec.method
    else {
        return Err(AppError::internal());
    };
    let column = spec
        .column
        .as_deref()
        .ok_or_else(|| AppError::validation("Choose a numeric column."))?;
    let key = spec
        .key_column
        .as_deref()
        .ok_or_else(|| AppError::validation("Choose a key column."))?;
    let column_type = verification_column(tx, table, column, false).await?;
    verification_column(tx, table, key, true).await?;
    if !numeric_anomaly_column(&column_type) {
        return Err(AppError::validation(
            "Statistical outlier detection requires an exact numeric column.",
        ));
    }
    let source = format!(
        "{}.{}",
        SqlDialect::Postgresql.quote_identifier(&spec.schema)?,
        SqlDialect::Postgresql.quote_identifier(&spec.table)?
    );
    let key = SqlDialect::Postgresql.quote_identifier(key)?;
    let column = SqlDialect::Postgresql.quote_identifier(column)?;
    let valid_bounds = "b.spread > 0 AND b.spread < 'Infinity'::pg_catalog.numeric
        AND b.low > '-Infinity'::pg_catalog.numeric AND b.low < 'Infinity'::pg_catalog.numeric
        AND b.high > '-Infinity'::pg_catalog.numeric AND b.high < 'Infinity'::pg_catalog.numeric";
    let (label, spread_label, sql) = match statistic {
        OutlierStatistic::Iqr => (
            "Interquartile range",
            "Interquartile range",
            format!(
                "WITH ranked AS (
                    SELECT s.{column}::pg_catalog.numeric AS value,
                           pg_catalog.row_number() OVER (ORDER BY s.{column}) - 1 AS position,
                           pg_catalog.count(*) OVER () - 1 AS last
                    FROM ONLY {source} s WHERE s.{column} IS NOT NULL
                ), stats AS MATERIALIZED (
                    SELECT pg_catalog.count(*) AS n,
                           {q1} AS q1, {q3} AS q3
                    FROM ranked
                ), bounds AS (
                    SELECT n, (q3 - q1) AS spread,
                           q1 - $1::pg_catalog.text::pg_catalog.numeric * (q3 - q1) AS low,
                           q3 + $1::pg_catalog.text::pg_catalog.numeric * (q3 - q1) AS high
                    FROM stats
                ), violations AS (
                    SELECT s.{key} AS key, s.{column}::pg_catalog.numeric AS value
                    FROM ONLY {source} s, bounds b
                    WHERE s.{column} IS NOT NULL AND ({valid_bounds})
                      AND (s.{column}::pg_catalog.numeric < b.low OR s.{column}::pg_catalog.numeric > b.high)
                )
                SELECT b.n, coalesce(b.spread::pg_catalog.text, '') AS spread,
                       coalesce(({valid_bounds}), false) AS has_spread,
                       coalesce(b.low::pg_catalog.text, '') AS low,
                       coalesce(b.high::pg_catalog.text, '') AS high,
                       (SELECT pg_catalog.count(*) FROM violations) AS violations,
                       coalesce((SELECT pg_catalog.json_agg(pg_catalog.json_build_array(pg_catalog.left(key::pg_catalog.text, 257), value::pg_catalog.text) ORDER BY key)
                         FROM (SELECT key, value FROM violations ORDER BY key LIMIT {}) sample), '[]'::pg_catalog.json)::pg_catalog.text AS sample
                FROM bounds b",
                OBSERVATION_LIMIT + 1,
                q1 = numeric_quartile(1),
                q3 = numeric_quartile(3),
            ),
        ),
        OutlierStatistic::ZScore => (
            "Z-score",
            "Standard deviation",
            format!(
                "WITH stats AS MATERIALIZED (
                    SELECT pg_catalog.count(s.{column}::pg_catalog.numeric) AS n,
                           pg_catalog.avg(s.{column}::pg_catalog.numeric) AS mean,
                           pg_catalog.stddev_samp(s.{column}::pg_catalog.numeric) AS spread
                    FROM ONLY {source} s
                ), bounds AS (
                    SELECT n, spread, mean - $1::pg_catalog.text::pg_catalog.numeric * spread AS low,
                           mean + $1::pg_catalog.text::pg_catalog.numeric * spread AS high
                    FROM stats
                ), violations AS (
                    SELECT s.{key} AS key, s.{column}::pg_catalog.numeric AS value
                    FROM ONLY {source} s, bounds b
                    WHERE s.{column} IS NOT NULL AND ({valid_bounds})
                      AND (s.{column}::pg_catalog.numeric < b.low OR s.{column}::pg_catalog.numeric > b.high)
                )
                SELECT b.n, coalesce(b.spread::pg_catalog.text, '') AS spread,
                       coalesce(({valid_bounds}), false) AS has_spread,
                       coalesce(b.low::pg_catalog.text, '') AS low,
                       coalesce(b.high::pg_catalog.text, '') AS high,
                       (SELECT pg_catalog.count(*) FROM violations) AS violations,
                       coalesce((SELECT pg_catalog.json_agg(pg_catalog.json_build_array(pg_catalog.left(key::pg_catalog.text, 257), value::pg_catalog.text) ORDER BY key)
                         FROM (SELECT key, value FROM violations ORDER BY key LIMIT {}) sample), '[]'::pg_catalog.json)::pg_catalog.text AS sample
                FROM bounds b",
                OBSERVATION_LIMIT + 1
            ),
        ),
        OutlierStatistic::Mad => (
            "Median absolute deviation",
            "Median absolute deviation",
            format!(
                "WITH ranked AS (
                    SELECT s.{column}::pg_catalog.numeric AS value,
                           pg_catalog.row_number() OVER (ORDER BY s.{column}) AS position,
                           pg_catalog.count(*) OVER () AS n
                    FROM ONLY {source} s WHERE s.{column} IS NOT NULL
                ), stats AS MATERIALIZED (
                    SELECT pg_catalog.count(*) AS n,
                           CASE WHEN pg_catalog.max(n) % 2 = 1
                            THEN pg_catalog.max(value) FILTER (WHERE position = (n+1)/2)
                            ELSE pg_catalog.sum(value * 0.5) FILTER (WHERE position IN (n/2, n/2+1))
                           END AS median
                    FROM ranked
                ), deviations AS (
                    SELECT pg_catalog.abs(s.{column}::pg_catalog.numeric - stats.median) AS value, stats.n
                    FROM ONLY {source} s, stats WHERE s.{column} IS NOT NULL
                ), ranked_deviations AS (
                    SELECT value, n, pg_catalog.row_number() OVER (ORDER BY value) AS position
                    FROM deviations
                ), mad AS MATERIALIZED (
                    SELECT CASE WHEN pg_catalog.max(n) % 2 = 1
                        THEN pg_catalog.max(value) FILTER (WHERE position = (n+1)/2)
                        ELSE pg_catalog.sum(value * 0.5) FILTER (WHERE position IN (n/2, n/2+1))
                    END AS spread
                    FROM ranked_deviations
                ), bounds AS (
                    SELECT s.n, s.median, m.spread,
                           s.median - $1::pg_catalog.text::pg_catalog.numeric * m.spread AS low,
                           s.median + $1::pg_catalog.text::pg_catalog.numeric * m.spread AS high
                    FROM stats s, mad m
                ), violations AS (
                    SELECT s.{key} AS key, s.{column}::pg_catalog.numeric AS value
                    FROM ONLY {source} s, bounds b
                    WHERE s.{column} IS NOT NULL AND ({valid_bounds})
                      AND (s.{column}::pg_catalog.numeric < b.low OR s.{column}::pg_catalog.numeric > b.high)
                )
                SELECT b.n, coalesce(b.spread::pg_catalog.text, '') AS spread,
                       coalesce(({valid_bounds}), false) AS has_spread,
                       coalesce(b.low::pg_catalog.text, '') AS low,
                       coalesce(b.high::pg_catalog.text, '') AS high,
                       (SELECT pg_catalog.count(*) FROM violations) AS violations,
                       coalesce((SELECT pg_catalog.json_agg(pg_catalog.json_build_array(pg_catalog.left(key::pg_catalog.text, 257), value::pg_catalog.text) ORDER BY key)
                         FROM (SELECT key, value FROM violations ORDER BY key LIMIT {}) sample), '[]'::pg_catalog.json)::pg_catalog.text AS sample
                FROM bounds b",
                OBSERVATION_LIMIT + 1
            ),
        ),
    };
    let row = sqlx::query(&sql)
        .bind(threshold)
        .fetch_one(&mut **tx)
        .await
        .map_err(errors::query)?;
    let data = AnomalySampleRow {
        evaluated: row.try_get("n").map_err(|_| AppError::storage())?,
        spread: row.try_get("spread").map_err(|_| AppError::storage())?,
        has_spread: row.try_get("has_spread").map_err(|_| AppError::storage())?,
        low: row.try_get("low").map_err(|_| AppError::storage())?,
        high: row.try_get("high").map_err(|_| AppError::storage())?,
        violations: row.try_get("violations").map_err(|_| AppError::storage())?,
        sample: row.try_get("sample").map_err(|_| AppError::storage())?,
    };
    let elapsed = started.elapsed().as_millis() as u64;
    if data.evaluated < i64::from(spec.minimum_sample) {
        return Ok(AnomalyOutcome::inconclusive(
            data.evaluated,
            format!(
                "Insufficient non-null values: observed {}, required {}.",
                data.evaluated, spec.minimum_sample
            ),
            elapsed,
        ));
    }
    if !data.has_spread {
        return Ok(AnomalyOutcome::inconclusive(
            data.evaluated,
            format!(
                "{spread_label} is zero, non-finite or unavailable; the {label} method cannot classify outliers for this column."
            ),
            elapsed,
        ));
    }
    if data.violations == 0 {
        return Ok(AnomalyOutcome {
            outcome: "no_observations".to_owned(),
            evaluated: data.evaluated,
            total_anomalies: 0,
            observations: Vec::new(),
            truncated: false,
            note: Some(format!(
                "No values fell outside the {label} bounds ({}) {} threshold {threshold}.",
                observation_expected_range(&data.low, &data.high),
                statistic_name(*statistic)
            )),
            elapsed_ms: elapsed,
            limits: AnomalyOutcome::limits(),
        });
    }
    let expected = observation_expected_range(&data.low, &data.high);
    let reason = format!(
        "Value lies outside the {label} bounds ({expected}) using multiplier {threshold}; {spread_label} = {}.",
        data.spread
    );
    let column_name = column.trim_matches('"').replace("\"\"", "\"");
    let mut observations = Vec::new();
    for (record_key, value) in sample_pairs(&data.sample)? {
        if record_key.chars().count() > 256 {
            continue;
        }
        observations.push(AnomalyObservation {
            method: "numeric_outlier".to_owned(),
            reason: reason.clone(),
            observed: value,
            expected: expected.clone(),
            record_reference: Some(record_key),
            column: Some(column_name.clone()),
        });
    }
    observations.truncate(OBSERVATION_LIMIT);
    let truncated = data.violations > observations.len() as i64;
    Ok(AnomalyOutcome {
        outcome: "observations".to_owned(),
        evaluated: data.evaluated,
        total_anomalies: data.violations,
        observations,
        truncated,
        note: truncated.then(|| {
            format!(
                "Showing at most {OBSERVATION_LIMIT} record observations of {}.",
                data.violations
            )
        }),
        elapsed_ms: elapsed,
        limits: AnomalyOutcome::limits(),
    })
}

fn statistic_name(statistic: crate::features::anomalies::OutlierStatistic) -> &'static str {
    match statistic {
        crate::features::anomalies::OutlierStatistic::Iqr => "IQR",
        crate::features::anomalies::OutlierStatistic::ZScore => "Z-score",
        crate::features::anomalies::OutlierStatistic::Mad => "MAD",
    }
}

async fn anomaly_status_distribution(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    spec: &crate::features::anomalies::AnomalySpec,
    table: sqlx::postgres::types::Oid,
    started: Instant,
) -> AppResult<crate::features::anomalies::AnomalyOutcome> {
    use crate::features::anomalies::{
        AnomalyMethod, AnomalyObservation, AnomalyOutcome, OBSERVATION_LIMIT,
    };
    let AnomalyMethod::StatusDistribution {
        expected,
        minimum_share_percent,
    } = &spec.method
    else {
        return Err(AppError::internal());
    };
    let column = spec
        .column
        .as_deref()
        .ok_or_else(|| AppError::validation("Choose a status column."))?;
    let key = spec
        .key_column
        .as_deref()
        .ok_or_else(|| AppError::validation("Choose a key column."))?;
    let column_type = verification_column(tx, table, column, false).await?;
    verification_column(tx, table, key, true).await?;
    if !matches!(column_type.as_str(), "text" | "varchar") {
        return Err(AppError::validation(
            "Status distributions require a text or varchar status column.",
        ));
    }
    let source = format!(
        "{}.{}",
        SqlDialect::Postgresql.quote_identifier(&spec.schema)?,
        SqlDialect::Postgresql.quote_identifier(&spec.table)?
    );
    let key = SqlDialect::Postgresql.quote_identifier(key)?;
    let column = SqlDialect::Postgresql.quote_identifier(column)?;
    let sql = format!(
        "WITH grouped AS MATERIALIZED (
            SELECT s.{column}::pg_catalog.text COLLATE pg_catalog.\"C\" AS value,
                   pg_catalog.count(*) AS n,
                   pg_catalog.min(pg_catalog.left(s.{key}::pg_catalog.text, 257)) AS sample_key
            FROM ONLY {source} s
            WHERE s.{column} IS NOT NULL
            GROUP BY 1
        ), unexpected AS (
            SELECT g.value, g.n, g.sample_key
            FROM grouped g
            WHERE NOT (g.value = ANY($1::pg_catalog.text[]))
            ORDER BY g.n DESC, g.value
            LIMIT 100
        ), expected_counts AS (
            SELECT e.value, coalesce(g.n, 0) AS n, g.sample_key, e.position
            FROM pg_catalog.unnest($1::pg_catalog.text[]) WITH ORDINALITY AS e(value, position)
            LEFT JOIN grouped g ON g.value = e.value
        ), stats AS (
            SELECT coalesce(pg_catalog.sum(g.n), 0)::pg_catalog.int8 AS evaluated,
                   pg_catalog.count(*) FILTER (WHERE NOT (g.value = ANY($1::pg_catalog.text[]))) AS unexpected_values
            FROM grouped g
        )
        SELECT (SELECT evaluated FROM stats) AS evaluated,
               (SELECT unexpected_values FROM stats) AS unexpected_values,
               coalesce((SELECT pg_catalog.json_agg(pg_catalog.json_build_array(
                    pg_catalog.left(value, 256), n, pg_catalog.left(sample_key, 257),
                    pg_catalog.length(value) > 256) ORDER BY n DESC, value) FROM unexpected), '[]'::pg_catalog.json)::pg_catalog.text AS sample,
               coalesce((SELECT pg_catalog.json_agg(pg_catalog.json_build_array(value, n, sample_key) ORDER BY position) FROM expected_counts), '[]'::pg_catalog.json)::pg_catalog.text AS expected_counts"
    );
    let row = sqlx::query(&sql)
        .bind(expected.clone())
        .fetch_one(&mut **tx)
        .await
        .map_err(errors::query)?;
    let evaluated: i64 = row.try_get("evaluated").map_err(|_| AppError::storage())?;
    let unexpected_values: i64 = row
        .try_get("unexpected_values")
        .map_err(|_| AppError::storage())?;
    let sample: String = row.try_get("sample").map_err(|_| AppError::storage())?;
    let expected_sample: String = row
        .try_get("expected_counts")
        .map_err(|_| AppError::storage())?;
    let elapsed = started.elapsed().as_millis() as u64;
    if evaluated < i64::from(spec.minimum_sample) {
        return Ok(AnomalyOutcome::inconclusive(
            evaluated,
            format!(
                "Insufficient non-null values: observed {evaluated}, required {}.",
                spec.minimum_sample
            ),
            elapsed,
        ));
    }
    let unexpected: Vec<(String, i64, Option<String>, bool)> =
        serde_json::from_str(&sample).map_err(|_| AppError::storage())?;
    let expected_counts: Vec<(String, i64, Option<String>)> =
        serde_json::from_str(&expected_sample).map_err(|_| AppError::storage())?;
    let column_name = column.trim_matches('"').replace("\"\"", "\"");
    let mut observations = Vec::new();
    let share = |count: i64| {
        if evaluated > 0 {
            count as f64 * 100.0 / evaluated as f64
        } else {
            0.0
        }
    };
    for (value, count, sample_key, clipped) in &unexpected {
        let display = if *clipped {
            format!("{value}… (truncated)")
        } else {
            value.clone()
        };
        observations.push(AnomalyObservation {
            method: "status_distribution".to_owned(),
            reason: "Status value is not in the configured expected statuses.".to_owned(),
            observed: format!("{display}: {count} records ({:.2}%)", share(*count)),
            expected: "One of the configured statuses".to_owned(),
            record_reference: sample_key
                .as_ref()
                .filter(|key| key.chars().count() <= 256)
                .cloned(),
            column: Some(column_name.clone()),
        });
    }
    let mut expected_anomalies = 0i64;
    match minimum_share_percent {
        Some(limit) => {
            let limit = limit.parse::<f64>().unwrap_or(0.0);
            for (value, count, sample_key) in &expected_counts {
                let observed_share = share(*count);
                if observed_share + f64::EPSILON < limit {
                    expected_anomalies += 1;
                    observations.push(AnomalyObservation {
                        method: "status_distribution".to_owned(),
                        reason: "Expected status share is below the configured minimum.".to_owned(),
                        observed: format!("{value}: {count} records ({observed_share:.2}%)"),
                        expected: format!("{value} at least {limit}% of non-null statuses"),
                        record_reference: sample_key
                            .as_ref()
                            .filter(|key| key.chars().count() <= 256)
                            .cloned(),
                        column: Some(column_name.clone()),
                    });
                }
            }
        }
        None => {
            for (value, count, _) in &expected_counts {
                if *count == 0 {
                    expected_anomalies += 1;
                    observations.push(AnomalyObservation {
                        method: "status_distribution".to_owned(),
                        reason: "Configured expected status was not observed.".to_owned(),
                        observed: format!("{value}: 0 records (0.00%)"),
                        expected: format!("{value} present in the dataset"),
                        record_reference: None,
                        column: Some(column_name.clone()),
                    });
                }
            }
        }
    }
    let total_anomalies = unexpected_values + expected_anomalies;
    if observations.is_empty() {
        return Ok(AnomalyOutcome {
            outcome: "no_observations".to_owned(),
            evaluated,
            total_anomalies: 0,
            observations: Vec::new(),
            truncated: false,
            note: Some(
                "Observed status distribution matches the configured expectation.".to_owned(),
            ),
            elapsed_ms: elapsed,
            limits: AnomalyOutcome::limits(),
        });
    }
    let observations_truncated = observations.len() > OBSERVATION_LIMIT;
    observations.truncate(OBSERVATION_LIMIT);
    let truncated = unexpected_values > 100 || observations_truncated;
    let note = if truncated {
        let mut parts = Vec::new();
        if unexpected_values > 100 {
            parts.push(format!(
                "Sampled 100 of {unexpected_values} unexpected status values."
            ));
        }
        if observations_truncated {
            parts.push(format!(
                "Showing at most {OBSERVATION_LIMIT} status observations."
            ));
        }
        Some(parts.join(" "))
    } else {
        None
    };
    Ok(AnomalyOutcome {
        outcome: "observations".to_owned(),
        evaluated,
        total_anomalies,
        observations,
        truncated,
        note,
        elapsed_ms: elapsed,
        limits: AnomalyOutcome::limits(),
    })
}

#[async_trait]
impl DatabaseConnection for PostgresConnection {
    fn server_info(&self) -> &ServerInfo {
        &self.info
    }

    fn capabilities(&self) -> EngineCapabilities {
        super::adapter::CAPABILITIES
    }

    fn dialect(&self) -> SqlDialect {
        SqlDialect::Postgresql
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
            crate::database::query::explain_sql(SqlDialect::Postgresql, &request.sql)?
        } else {
            request.sql.clone()
        };
        self.enforce_read_only(&sql)?;
        let classification = classify_sql(SqlDialect::Postgresql, &sql);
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

    async fn verification_snapshot(
        &self,
        spec: &crate::features::verification::SnapshotSpec,
    ) -> AppResult<crate::features::verification::SnapshotData> {
        use crate::features::verification::SnapshotData;
        spec.validate()?;
        self.check_investigation_role().await?;
        let pool = self.pool_for(Some(&spec.database)).await?;
        let mut tx = pool
            .begin_with("BEGIN READ ONLY ISOLATION LEVEL REPEATABLE READ")
            .await
            .map_err(errors::query)?;
        sqlx::query("SET LOCAL statement_timeout='15s'")
            .execute(&mut *tx)
            .await
            .map_err(errors::query)?;
        sqlx::query("SET LOCAL lock_timeout='2s'")
            .execute(&mut *tx)
            .await
            .map_err(errors::query)?;
        sqlx::query("SET LOCAL search_path=pg_catalog")
            .execute(&mut *tx)
            .await
            .map_err(errors::query)?;
        sqlx::query("SET LOCAL TimeZone='UTC'")
            .execute(&mut *tx)
            .await
            .map_err(errors::query)?;
        sqlx::query("SET LOCAL DateStyle='ISO, YMD'")
            .execute(&mut *tx)
            .await
            .map_err(errors::query)?;
        let table = lock_verification_table(&mut tx, &spec.schema, &spec.table).await?;
        let key_type = verification_column(&mut tx, table, &spec.key_column, true).await?;
        let mut column_types = Vec::new();
        for column in &spec.columns {
            column_types.push(verification_column(&mut tx, table, column, false).await?);
        }
        let key = SqlDialect::Postgresql.quote_identifier(&spec.key_column)?;
        // Numeric keys match by value, so 1.0 and 1.00 are the same record.
        let key_value = if key_type == "numeric" {
            format!("left(pg_catalog.trim_scale({key})::pg_catalog.text,1025)")
        } else {
            format!("left({key}::pg_catalog.text,1025)")
        };
        let mut values = vec![key_value];
        values.extend(
            spec.columns
                .iter()
                .map(|column| {
                    SqlDialect::Postgresql
                        .quote_identifier(column)
                        .map(|column| format!("left({column}::text,1025)"))
                })
                .collect::<AppResult<Vec<_>>>()?,
        );
        let values = values.join(",");
        let source = format!(
            "{}.{}",
            SqlDialect::Postgresql.quote_identifier(&spec.schema)?,
            SqlDialect::Postgresql.quote_identifier(&spec.table)?
        );
        let key_filter = if spec.key_filter.is_some() {
            format!(" WHERE {key} = $1::pg_catalog.text::pg_catalog.{key_type}")
        } else {
            String::new()
        };
        let sql = format!(
            "SELECT ARRAY[{values}] FROM ONLY {source}{key_filter} ORDER BY {key} LIMIT {}",
            crate::features::verification::SNAPSHOT_ROW_LIMIT + 1
        );
        let mut query = sqlx::query_scalar(&sql);
        let effective_key_filter = if let Some(value) = &spec.key_filter {
            query = query.bind(value);
            let typed =
                format!("SELECT ($1::pg_catalog.text::pg_catalog.{key_type})::pg_catalog.text");
            Some(
                sqlx::query_scalar(&typed)
                    .bind(value)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(errors::query)?,
            )
        } else {
            None
        };
        let mut rows: Vec<Vec<Option<String>>> =
            query.fetch_all(&mut *tx).await.map_err(errors::query)?;
        tx.rollback().await.map_err(errors::query)?;
        let mut truncated = rows.len() > crate::features::verification::SNAPSHOT_ROW_LIMIT;
        rows.truncate(crate::features::verification::SNAPSHOT_ROW_LIMIT);
        // Drop oversized rows rather than persisting values that resemble complete cells.
        rows.retain(|row| {
            let keep = row.first().is_some_and(Option::is_some)
                && row
                    .iter()
                    .flatten()
                    .all(|cell| cell.chars().count() <= 1024);
            truncated |= !keep;
            keep
        });
        Ok(SnapshotData {
            key_type,
            effective_key_filter,
            column_types,
            rows,
            truncated,
        })
    }

    async fn verify_rule(
        &self,
        id: &str,
        config: &crate::features::verification::Config,
        cancel_requested: &AtomicBool,
    ) -> AppResult<crate::features::verification::Outcome> {
        use crate::features::verification::{self, Check, Outcome};
        if cancel_requested.load(Ordering::SeqCst) {
            return Err(AppError::new(
                ErrorCode::QueryCancelled,
                "Verification cancelled.",
            ));
        }
        let plan = verification::plan(self.dialect(), config)?;
        let deadline = tokio::time::Instant::now()
            + Duration::from_millis(u64::from(verification::TIMEOUT_MS) + 1000);
        let setup_timeout = |_| AppError::new(ErrorCode::QueryTimeout, "Verification timed out.");
        let mut db = tokio::time::timeout_at(deadline, async {
            self.check_investigation_role().await?;
            let pool = self.pool_for(Some(&config.database)).await?;
            let mut db = pool.acquire().await.map_err(errors::connect)?;
            db.close_on_drop();
            Ok::<_, AppError>(db)
        })
        .await
        .map_err(setup_timeout)??;
        let mut tx = tokio::time::timeout_at(
            deadline,
            db.begin_with("BEGIN READ ONLY ISOLATION LEVEL REPEATABLE READ"),
        )
        .await
        .map_err(setup_timeout)?
        .map_err(errors::query)?;
        let (pid, database) = tokio::time::timeout_at(deadline, async {
            configure_read_capture(&mut tx, verification::TIMEOUT_MS).await?;
            sqlx::query_as(
                "SELECT pg_catalog.pg_backend_pid(), pg_catalog.current_database()::text",
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(errors::query)
        })
        .await
        .map_err(setup_timeout)??;
        let entry = self.register_execution(id, pid, database).await?;
        if cancel_requested.load(Ordering::SeqCst) {
            self.finish_execution(id).await;
            return Err(AppError::new(
                ErrorCode::QueryCancelled,
                "Verification cancelled.",
            ));
        }
        let started = Instant::now();
        let execution = tokio::time::timeout_at(deadline, async {
            let table = lock_verification_table(&mut tx, &config.schema, &config.table).await?;
            let count_only = matches!(config.check, Check::RowCount { .. });
            let subject = if count_only {
                String::new()
            } else {
                verification_column(&mut tx, table, &config.key_column, true).await?;
                verification_column(&mut tx, table, &config.column, false).await?
            };
            match &config.check {
                Check::Range { minimum, maximum } => {
                    if !matches!(subject.as_str(), "int2"|"int4"|"int8"|"numeric") {
                        return Err(AppError::validation("Decimal ranges require an exact numeric column."));
                    }
                    let ordered: bool = sqlx::query_scalar("SELECT $1::text::numeric <= $2::text::numeric")
                        .bind(minimum).bind(maximum).fetch_one(&mut *tx).await.map_err(errors::query)?;
                    if !ordered { return Err(AppError::validation("The minimum must be less than or equal to the maximum.")); }
                }
                Check::Ordered { other_column } => {
                    let other = verification_column(&mut tx, table, other_column, false).await?;
                    if other != subject || !matches!(subject.as_str(), "int2"|"int4"|"int8"|"numeric"|"date"|"timestamp"|"timestamptz") {
                        return Err(AppError::validation("Choose two date, timestamp or exact numeric columns of the same type."));
                    }
                }
                Check::Balance { source_total, source_join, related_schema, related_table, related_join,
                    related_amount, related_status, .. } => {
                    let exact = |name: &str| matches!(name,"int2"|"int4"|"int8"|"numeric");
                    let total = verification_column(&mut tx, table, source_total, false).await?;
                    let source_key = verification_column(&mut tx, table, source_join, true).await?;
                    let related = lock_verification_table(&mut tx, related_schema, related_table).await?;
                    let related_key = verification_column(&mut tx, related, related_join, false).await?;
                    let amount = verification_column(&mut tx, related, related_amount, false).await?;
                    let status = verification_column(&mut tx, related, related_status, false).await?;
                    if !exact(&subject) || !exact(&total) || !exact(&amount) || source_key != related_key
                        || !matches!(status.as_str(),"text"|"varchar") {
                        return Err(AppError::validation("Use exact numeric amounts, matching key types and a text payment status."));
                    }
                }
                Check::Orphan { related_schema, related_table, related_column } => {
                    let related = lock_verification_table(&mut tx, related_schema, related_table).await?;
                    let other = verification_column(&mut tx, related, related_column, true).await?;
                    if other != subject { return Err(AppError::validation("Match columns of the same PostgreSQL type.")); }
                }
                _ => {}
            }
            let mut query = sqlx::query_as::<_, (i64, i64, String)>(&plan.sql);
            for value in &plan.values { query = query.bind(value); }
            let (evaluated, violations, sample) = query.fetch_one(&mut *tx).await.map_err(errors::query)?;
            let mut keys: Vec<String> = serde_json::from_str(&sample).map_err(|_| AppError::internal())?;
            keys.retain(|key| key.chars().count() <= 256);
            tx.rollback().await.map_err(errors::query)?;
            let outcome = if evaluated == 0 && !count_only { "inconclusive" }
                else if violations > i64::from(config.permitted_violations) { "failed" } else { "passed" };
            Ok(Outcome { evaluated: evaluated.to_string(), violations: violations.to_string(),
                truncated: !count_only && violations > keys.len() as i64, keys, outcome: outcome.to_owned(),
                elapsed_ms: started.elapsed().as_millis() as u64, sql: plan.sql })
        }).await;
        self.finish_execution(id).await;
        finish_outcome(
            &entry,
            execution,
            "Verification cancelled.",
            "Verification timed out.",
        )
        .await
    }

    async fn comparison_rows_limited(
        &self,
        spec: &crate::features::comparison::DatasetSpec,
        limit: usize,
    ) -> AppResult<crate::features::comparison::DatasetRows> {
        use crate::features::comparison::{DatasetRows, MAX_COLUMNS, MAX_ROWS};
        spec.validate(MAX_COLUMNS)?;
        let limit = limit.clamp(1, MAX_ROWS);
        let outcome = tokio::time::timeout(Duration::from_secs(21), async {
            self.check_investigation_role().await?;
            let pool = self.pool_for(Some(&spec.database)).await?;
            let mut db = pool.acquire().await.map_err(errors::connect)?;
            db.close_on_drop();
            let mut tx = db
                .begin_with("BEGIN READ ONLY ISOLATION LEVEL REPEATABLE READ")
                .await
                .map_err(errors::query)?;
            configure_read_capture(&mut tx, 20_000).await?;
            let table = lock_verification_table(&mut tx, &spec.schema, &spec.table).await?;
            let key_type = verification_column(&mut tx, table, &spec.key_column, true).await?;
            let mut column_types = Vec::new();
            for column in &spec.columns {
                column_types.push(verification_column(&mut tx, table, column, false).await?);
            }
            let key = SqlDialect::Postgresql.quote_identifier(&spec.key_column)?;
            // Numeric keys match by value, so 1.0 and 1.00 are the same record.
            let key_value = if key_type == "numeric" {
                format!("left(pg_catalog.trim_scale({key})::pg_catalog.text,1025)")
            } else {
                format!("left({key}::pg_catalog.text,1025)")
            };
            let mut values = vec![key_value];
            values.extend(
                spec.columns
                    .iter()
                    .map(|column| {
                        SqlDialect::Postgresql
                            .quote_identifier(column)
                            .map(|column| format!("left({column}::text,1025)"))
                    })
                    .collect::<AppResult<Vec<_>>>()?,
            );
            let values = values.join(",");
            let source = format!(
                "{}.{}",
                SqlDialect::Postgresql.quote_identifier(&spec.schema)?,
                SqlDialect::Postgresql.quote_identifier(&spec.table)?
            );
            let key_filter = if spec.key_filter.is_some() {
                format!(" WHERE {key} = $1::pg_catalog.text::pg_catalog.{key_type}")
            } else {
                String::new()
            };
            let sql = format!(
                "SELECT ARRAY[{values}] FROM ONLY {source}{key_filter} ORDER BY {key} LIMIT {}",
                limit + 1
            );
            let mut query = sqlx::query_scalar(&sql);
            if let Some(value) = &spec.key_filter {
                query = query.bind(value);
            }
            let mut rows: Vec<Vec<Option<String>>> =
                query.fetch_all(&mut *tx).await.map_err(errors::query)?;
            let _ = tx.rollback().await;
            let mut truncated = rows.len() > limit;
            rows.truncate(limit);
            rows.retain(|row| {
                let keep = row.first().is_some_and(Option::is_some)
                    && row
                        .iter()
                        .flatten()
                        .all(|cell| cell.chars().count() <= 1024);
                if !keep {
                    truncated = true;
                }
                keep
            });
            Ok::<_, AppError>(DatasetRows {
                key_type,
                column_types,
                rows,
                truncated,
            })
        })
        .await;
        match outcome {
            Ok(result) => result,
            Err(_) => Err(AppError::new(
                ErrorCode::QueryTimeout,
                "Dataset capture timed out.",
            )),
        }
    }

    async fn detect_anomalies(
        &self,
        id: &str,
        spec: &crate::features::anomalies::AnomalySpec,
        cancel_requested: &AtomicBool,
    ) -> AppResult<crate::features::anomalies::AnomalyOutcome> {
        use crate::features::anomalies::{AnomalyMethod, RUN_TIMEOUT_MS};
        crate::features::anomalies::validate(spec)?;
        if matches!(spec.method, AnomalyMethod::SnapshotChange { .. }) {
            return Err(AppError::validation(
                "Snapshot change detection runs locally against stored snapshots.",
            ));
        }
        if cancel_requested.load(Ordering::SeqCst) {
            return Err(AppError::new(
                ErrorCode::QueryCancelled,
                "Anomaly detection cancelled.",
            ));
        }
        let deadline =
            tokio::time::Instant::now() + Duration::from_millis(u64::from(RUN_TIMEOUT_MS) + 1000);
        let setup_timeout =
            |_| AppError::new(ErrorCode::QueryTimeout, "Anomaly detection timed out.");
        let mut db = tokio::time::timeout_at(deadline, async {
            self.check_investigation_role().await?;
            let pool = self.pool_for(Some(&spec.database)).await?;
            let mut db = pool.acquire().await.map_err(errors::connect)?;
            db.close_on_drop();
            Ok::<_, AppError>(db)
        })
        .await
        .map_err(setup_timeout)??;
        let mut tx = tokio::time::timeout_at(
            deadline,
            db.begin_with("BEGIN READ ONLY ISOLATION LEVEL REPEATABLE READ"),
        )
        .await
        .map_err(setup_timeout)?
        .map_err(errors::query)?;
        let (pid, database) = tokio::time::timeout_at(deadline, async {
            configure_read_capture(&mut tx, RUN_TIMEOUT_MS).await?;
            sqlx::query_as(
                "SELECT pg_catalog.pg_backend_pid(), pg_catalog.current_database()::text",
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(errors::query)
        })
        .await
        .map_err(setup_timeout)??;
        let entry = self.register_execution(id, pid, database).await?;
        if cancel_requested.load(Ordering::SeqCst) {
            self.finish_execution(id).await;
            return Err(AppError::new(
                ErrorCode::QueryCancelled,
                "Anomaly detection cancelled.",
            ));
        }
        let started = Instant::now();
        let execution = tokio::time::timeout_at(deadline, async {
            let table = lock_verification_table(&mut tx, &spec.schema, &spec.table).await?;
            match &spec.method {
                AnomalyMethod::Threshold { .. } => {
                    anomaly_threshold(&mut tx, spec, table, started).await
                }
                AnomalyMethod::RowCount { .. } => {
                    anomaly_row_count(&mut tx, spec, table, started).await
                }
                AnomalyMethod::NumericOutlier { .. } => {
                    anomaly_outlier(&mut tx, spec, table, started).await
                }
                AnomalyMethod::StatusDistribution { .. } => {
                    anomaly_status_distribution(&mut tx, spec, table, started).await
                }
                AnomalyMethod::SnapshotChange { .. } => Err(AppError::internal()),
            }
        })
        .await;
        self.finish_execution(id).await;
        // Rollback is network I/O on the same backend. Bound cleanup so a
        // stalled socket cannot hold the command open after its deadline.
        let cleanup = tokio::time::timeout(Duration::from_secs(2), tx.rollback()).await;
        if cleanup.is_err() {
            // close_on_drop discards this backend instead of returning it to
            // the pool with an unknown transaction state.
            drop(db);
        }
        finish_outcome(
            &entry,
            execution,
            "Anomaly detection cancelled.",
            "Anomaly detection timed out.",
        )
        .await
    }

    async fn check_investigation_role(&self) -> AppResult<()> {
        if !self.config.read_only {
            return Err(AppError::new(
                ErrorCode::ReadOnlyConnection,
                "Enable read-only mode on the saved connection, then reconnect.",
            ));
        }
        let pool = self.pool_for(None).await?;
        let mut db = pool.acquire().await.map_err(errors::connect)?;
        db.close_on_drop();
        let allowed: bool = sqlx::query_scalar(
            "SELECT NOT EXISTS (SELECT 1 FROM pg_catalog.pg_roles r WHERE
               (rolsuper OR rolcreaterole OR rolcreatedb OR rolreplication OR rolbypassrls OR left(rolname, 3) = 'pg_')
               AND pg_catalog.pg_has_role(current_user, r.oid, 'MEMBER'))",
        )
        .fetch_one(&mut *db)
        .await
        .map_err(errors::query)?;
        if !allowed {
            return Err(AppError::new(
                ErrorCode::ReadOnlyConnection,
                "This PostgreSQL login has elevated privileges. Use a login granted SELECT on the required tables or views, then reconnect.",
            ));
        }
        Ok(())
    }

    async fn execute_investigation(&self, request: QueryRequest) -> AppResult<QueryResult> {
        request.validate()?;
        if !self.config.read_only
            || request.explain
            || !crate::database::query::is_investigation_query(self.dialect(), &request.sql)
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
        let entry = {
            let tokens = self.tokens.lock().await;
            let Some(entry) = tokens.get(execution_id) else {
                return Ok(false);
            };
            Arc::clone(entry)
        };
        let _delivery = entry.delivery.lock().await;
        if entry.retired.load(Ordering::SeqCst) {
            return Ok(false);
        }
        let mut options = options(&self.config, &self.password, Some(&entry.database));
        // A separate login can cancel a backend owned by this same role.
        options = options.application_name("RowBeacon cancellation");
        let timeout =
            Duration::from_millis(u64::from(self.config.connection_timeout_ms).min(3_000));
        let delivered = tokio::time::timeout(timeout, async {
            let mut connection = options.connect().await.map_err(errors::connect)?;
            if entry.retired.load(Ordering::SeqCst) {
                return Ok(false);
            }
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
        })??;
        if delivered {
            entry.delivered.store(true, Ordering::SeqCst);
        }
        Ok(delivered)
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
        relations_only: bool,
    ) -> AppResult<Vec<ObjectSummary>> {
        metadata::list_objects(self, database, schema, relations_only).await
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

    async fn schema_graph(&self, database: &str, schema: Option<&str>) -> AppResult<SchemaGraph> {
        metadata::schema_graph(self, database, schema).await
    }

    async fn browse_table(&self, request: &TableBrowseRequest) -> AppResult<BrowseResult> {
        metadata::browse_table(self, request).await
    }
}
