use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::core::state::AppState;
use crate::database::adapter::DatabaseConnection;
use crate::database::metadata::{
    BrowseResult, ForeignKeyRelationship, ObjectSummary, TableBrowseRequest, TableStructure,
};
use crate::database::query::{
    QueryProvenance, QueryRequest, QueryResult, SqlDialect, TransactionStatus, validate_identifier,
};
use crate::database::schema_graph::SchemaGraphCapture;
use crate::features::query_library::{self, HistoryEntry, HistoryPreferences, SavedQuery};
use serde::Deserialize;
use std::collections::{HashMap, hash_map::Entry};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::State;

struct Job {
    workspace: String,
    connection: Option<Arc<dyn DatabaseConnection>>,
    cancel_requested: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct RunningQueries(Mutex<HashMap<String, Job>>);

pub(super) struct JobGuard<'a> {
    jobs: &'a RunningQueries,
    id: &'a str,
    cancel_requested: Arc<AtomicBool>,
}
impl Drop for JobGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut jobs) = self.jobs.0.lock() {
            jobs.remove(self.id);
        }
    }
}

impl JobGuard<'_> {
    pub(super) fn cancellation_flag(&self) -> &AtomicBool {
        &self.cancel_requested
    }

    /// True when Stop was requested before the operation launched its query.
    pub(super) fn cancellation_requested(&self) -> bool {
        self.cancellation_flag().load(Ordering::SeqCst)
    }
}

impl RunningQueries {
    pub(super) fn active_ids(&self, workspace: &str) -> AppResult<Vec<String>> {
        let jobs = self.0.lock().map_err(|_| AppError::internal())?;
        Ok(jobs
            .iter()
            .filter(|(_, job)| job.workspace == workspace)
            .map(|(id, _)| id.clone())
            .collect())
    }

    fn insert<'a>(
        &'a self,
        id: &'a str,
        workspace: String,
        connection: Option<Arc<dyn DatabaseConnection>>,
    ) -> AppResult<JobGuard<'a>> {
        let mut running = self.0.lock().map_err(|_| AppError::internal())?;
        match running.entry(id.to_owned()) {
            Entry::Vacant(entry) => {
                let cancel_requested = Arc::new(AtomicBool::new(false));
                entry.insert(Job {
                    workspace,
                    connection,
                    cancel_requested: Arc::clone(&cancel_requested),
                });
                Ok(JobGuard {
                    jobs: self,
                    id,
                    cancel_requested,
                })
            }
            Entry::Occupied(_) => Err(AppError::validation("This operation is already running.")),
        }
    }

    /// Register an operation before its database connection is available so
    /// Stop can prevent it from launching once the connection is acquired.
    pub(super) fn register_pending<'a>(
        &'a self,
        id: &'a str,
        workspace: String,
    ) -> AppResult<JobGuard<'a>> {
        self.insert(id, workspace, None)
    }

    pub(super) fn attach_connection(
        &self,
        id: &str,
        connection: Arc<dyn DatabaseConnection>,
    ) -> AppResult<()> {
        let mut running = self.0.lock().map_err(|_| AppError::internal())?;
        let job = running
            .get_mut(id)
            .ok_or_else(|| AppError::validation("This operation is no longer running."))?;
        job.connection = Some(connection);
        Ok(())
    }
}

async fn connection(state: &AppState, id: &str) -> AppResult<Arc<dyn DatabaseConnection>> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    services.connections.live_connection(&workspace, id).await
}

#[tauri::command]
pub async fn list_databases(state: State<'_, AppState>, id: String) -> AppResult<Vec<String>> {
    connection(&state, &id).await?.list_databases().await
}

#[tauri::command]
pub async fn list_schemas(
    state: State<'_, AppState>,
    id: String,
    database: String,
) -> AppResult<Vec<String>> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    let connection = services
        .connections
        .live_connection(&workspace, &id)
        .await?;
    let schemas = connection.list_schemas(&database).await?;
    if query_library::record_catalog_refresh(
        services.storage.pool(),
        &id,
        &workspace,
        &database,
        "schemas",
        schemas.len(),
    )
    .await
    .is_err()
    {
        tracing::warn!("could not record schema refresh metadata");
    }
    Ok(schemas)
}

#[tauri::command]
pub async fn list_database_objects(
    state: State<'_, AppState>,
    id: String,
    database: String,
    schema: Option<String>,
    relations_only: Option<bool>,
) -> AppResult<Vec<ObjectSummary>> {
    if let Some(schema) = &schema {
        validate_identifier(schema, "schema")?;
    }
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    let connection = services
        .connections
        .live_connection(&workspace, &id)
        .await?;
    let objects = connection
        .list_objects(
            &database,
            schema.as_deref(),
            relations_only.unwrap_or(false),
        )
        .await?;
    let kind = schema
        .as_ref()
        .map(|schema| format!("objects/{schema}"))
        .unwrap_or_else(|| "objects".to_owned());
    if query_library::record_catalog_refresh(
        services.storage.pool(),
        &id,
        &workspace,
        &database,
        &kind,
        objects.len(),
    )
    .await
    .is_err()
    {
        tracing::warn!("could not record object refresh metadata");
    }
    Ok(objects)
}

#[tauri::command]
pub async fn list_relationships(
    state: State<'_, AppState>,
    id: String,
    database: String,
    schema: Option<String>,
) -> AppResult<Vec<ForeignKeyRelationship>> {
    if let Some(schema) = &schema {
        validate_identifier(schema, "schema")?;
    }
    connection(&state, &id)
        .await?
        .list_relationships(&database, schema.as_deref())
        .await
}

#[tauri::command]
pub async fn get_schema_graph(
    state: State<'_, AppState>,
    jobs: State<'_, RunningQueries>,
    operation_id: Option<String>,
    id: String,
    database: String,
    schema: Option<String>,
) -> AppResult<SchemaGraphCapture> {
    validate_identifier(&database, "database")?;
    if let Some(schema) = &schema {
        validate_identifier(schema, "schema")?;
    }
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    let capture = async {
        services
            .connections
            .live_connection(&workspace, &id)
            .await?
            .schema_graph(&database, schema.as_deref())
            .await
    };
    let graph = if let Some(operation_id) = operation_id {
        if uuid::Uuid::parse_str(&operation_id).is_err() {
            return Err(AppError::validation("Invalid schema capture operation."));
        }
        let job = jobs.register_pending(&operation_id, workspace.clone())?;
        tokio::select! {
            result = capture => result?,
            () = async {
                while !job.cancellation_requested() {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            } => return Err(AppError::new(ErrorCode::QueryCancelled, "Schema capture cancelled.")),
        }
    } else {
        capture.await?
    };
    Ok(SchemaGraphCapture {
        connection_id: id,
        graph,
    })
}

#[tauri::command]
pub async fn describe_table(
    state: State<'_, AppState>,
    id: String,
    database: String,
    schema: String,
    table: String,
) -> AppResult<TableStructure> {
    validate_identifier(&schema, "schema")?;
    validate_identifier(&table, "table")?;
    connection(&state, &id)
        .await?
        .describe_table(&database, &schema, &table)
        .await
}

#[tauri::command]
pub async fn preview_table(
    state: State<'_, AppState>,
    id: String,
    request: TableBrowseRequest,
) -> AppResult<BrowseResult> {
    connection(&state, &id).await?.browse_table(&request).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunInput {
    pub(super) id: String,
    pub(super) investigation_id: Option<String>,
    pub(super) investigation_query_name: Option<String>,
    #[serde(default)]
    pub(super) confirmed: bool,
    #[serde(flatten)]
    pub(super) query: QueryRequest,
}

fn requires_confirmation(dialect: SqlDialect, sql: &str, explain: bool) -> bool {
    if explain {
        return false;
    }
    !crate::database::query::is_unconfirmed_read(dialect, sql)
}

#[tauri::command]
pub async fn query_needs_confirmation(
    state: State<'_, AppState>,
    id: String,
    sql: String,
    explain: bool,
) -> AppResult<bool> {
    if sql.len() > crate::database::query::MAX_SQL_BYTES {
        return Err(AppError::validation(
            "Enter a SQL statement no larger than 1 MB.",
        ));
    }
    let connection = connection(&state, &id).await?;
    if explain && !connection.capabilities().supports_query_explain {
        return Err(AppError::validation(
            "Explain is unavailable for this database engine.",
        ));
    }
    Ok(requires_confirmation(connection.dialect(), &sql, explain))
}

#[tauri::command]
pub async fn run_query(
    state: State<'_, AppState>,
    jobs: State<'_, RunningQueries>,
    input: RunInput,
) -> AppResult<QueryResult> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    run_in_workspace(&services, &jobs, workspace, input, None).await
}

pub(super) async fn run_in_workspace(
    services: &crate::core::state::Services,
    jobs: &RunningQueries,
    workspace: String,
    input: RunInput,
    ai_approval: Option<&str>,
) -> AppResult<QueryResult> {
    input.query.validate()?;
    let id = input.query.execution_id.clone();
    let guard = jobs.register_pending(&id, workspace.clone())?;
    let investigation = input.investigation_id.as_deref();
    let connection = if let Some(case) = investigation {
        let (connection, id) =
            super::investigations::connection(services, &workspace, case).await?;
        if id != input.id {
            return Err(AppError::validation(
                "Select the associated investigation connection.",
            ));
        }
        connection
    } else {
        services
            .connections
            .live_connection(&workspace, &input.id)
            .await?
    };
    if input.query.explain && !connection.capabilities().supports_query_explain {
        return Err(AppError::validation(
            "Explain is unavailable for this database engine.",
        ));
    }
    if investigation.is_none()
        && !input.confirmed
        && requires_confirmation(connection.dialect(), &input.query.sql, input.query.explain)
    {
        return Err(AppError::validation(
            "Confirm execution of this statement or script before running it.",
        ));
    }
    if ai_approval.is_some() && investigation.is_none() {
        connection.check_investigation_role().await?;
    }
    jobs.attach_connection(&id, Arc::clone(&connection))?;
    let executed_at = query_library::timestamp();
    let start = Instant::now();
    let database = input
        .query
        .database
        .clone()
        .or_else(|| Some(connection.server_info().database_name.clone()));
    let schema = input.query.schema.clone();
    let history_sql = input.query.sql.clone();
    let explain = input.query.explain;
    let profile = services.connections.profile(&workspace, &input.id).await?;
    let mut result = if guard.cancellation_requested() {
        Err(AppError::new(
            ErrorCode::QueryCancelled,
            "The query was cancelled.",
        ))
    } else if let Some(approval_id) = ai_approval {
        let approval = services.ai.pending_approval(&workspace, approval_id)?;
        if approval.dialect != connection.dialect() {
            return Err(AppError::validation(
                "The connection dialect changed. Generate a new proposal.",
            ));
        }
        services.ai.approve(&workspace, approval_id)?;
        let mut query = input.query;
        query.schema = Some(connection.dialect().restricted_search_schema().to_owned());
        connection.execute_investigation(query).await
    } else if investigation.is_some() {
        connection.execute_investigation(input.query).await
    } else {
        connection.execute(input.query).await
    };
    if let Ok(output) = &mut result {
        output.provenance = Some(QueryProvenance {
            connection_id: input.id.clone(),
            database: database.clone().unwrap_or_default(),
            schema: schema.clone(),
            environment: profile.environment,
            executed_at: executed_at.clone(),
            explained: explain,
        });
    }
    drop(guard);
    if let Err(error) = &result
        && error.code == ErrorCode::ConnectionLost
        && connection.ping().await.is_err()
    {
        let _ = services.connections.disconnect(&workspace, &input.id).await;
    }
    let (status, error_code) = match &result {
        Ok(_) => ("succeeded", None),
        Err(error) => (
            match error.code {
                ErrorCode::QueryCancelled => "cancelled",
                ErrorCode::QueryTimeout => "timeout",
                _ => "failed",
            },
            Some(error.code.as_str().to_owned()),
        ),
    };
    if let Some(case) = investigation {
        let safe_sql = services
            .connections
            .history_sql(&workspace, &input.id, &history_sql)
            .await;
        let name: String = input
            .investigation_query_name
            .unwrap_or_else(|| "Query".to_owned())
            .chars()
            .take(120)
            .collect();
        let entry = crate::features::investigations::EntryBody::Query {
            name,
            execution_id: id,
            connection_id: input.id,
            database: database.unwrap_or_default(),
            schema,
            sql: safe_sql,
            elapsed_ms: start.elapsed().as_millis() as u64,
            status: status.to_owned(),
            rows: result
                .as_ref()
                .map(|output| output.rows.len())
                .unwrap_or_default(),
            columns: result
                .as_ref()
                .map(|output| output.columns.clone())
                .unwrap_or_default(),
        };
        crate::features::investigations::save_entry(
            services.storage.pool(),
            &workspace,
            case,
            None,
            entry,
            false,
        )
        .await?;
        return result;
    }
    if query_library::preferences(services.storage.pool(), &workspace)
        .await
        .is_ok_and(|options| options.enabled)
    {
        let safe_sql = services
            .connections
            .history_sql(&workspace, &input.id, &history_sql)
            .await;
        let entry = HistoryEntry {
            id,
            connection_id: Some(input.id),
            connection_name: None,
            database,
            schema,
            sql: safe_sql,
            executed_at,
            elapsed_ms: start.elapsed().as_millis() as i64,
            status: status.to_owned(),
            error_code,
            returned_rows: result
                .as_ref()
                .map(|output| output.rows.len() as i64)
                .unwrap_or_default(),
            affected_rows: result
                .as_ref()
                .map(|output| output.affected_rows.min(i64::MAX as u64) as i64)
                .unwrap_or_default(),
        };
        if query_library::record(services.storage.pool(), &workspace, entry)
            .await
            .is_err()
        {
            tracing::warn!("could not record query history");
        }
    }
    result
}

#[tauri::command]
pub async fn stop_query(
    state: State<'_, AppState>,
    jobs: State<'_, RunningQueries>,
    operation_id: String,
) -> AppResult<bool> {
    let workspace = state.services()?.active_workspace_id().await?;
    // A job may still be registering, acquiring or configuring its physical
    // connection when Stop is pressed. Retry briefly without locking it.
    for attempt in 0..40 {
        let connection = {
            let mut running = jobs.0.lock().map_err(|_| AppError::internal())?;
            running
                .get_mut(&operation_id)
                .filter(|job| job.workspace == workspace)
                .map(|job| {
                    if let Some(connection) = &job.connection
                        && !connection.capabilities().supports_query_cancellation
                    {
                        return Err(AppError::validation(
                            "Cancellation is unavailable for this database engine.",
                        ));
                    }
                    job.cancel_requested.store(true, Ordering::SeqCst);
                    Ok(job.connection.as_ref().map(Arc::clone))
                })
                .transpose()?
        };
        match connection {
            None => {
                if attempt >= 20 {
                    return Ok(false);
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            // The command has registered the operation but has not acquired a
            // database connection yet. It will see the cancellation request
            // and skip launching its query.
            Some(None) => return Ok(true),
            Some(Some(connection)) => {
                if connection.cancel(&operation_id).await? {
                    return Ok(true);
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
    Err(AppError::new(
        ErrorCode::QueryFailed,
        "The query is still waiting for a database connection. Try Stop again.",
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransactionAction {
    Begin,
    Commit,
    Rollback,
    Status,
}

#[tauri::command]
pub async fn query_transaction(
    state: State<'_, AppState>,
    id: String,
    database: Option<String>,
    action: TransactionAction,
) -> AppResult<TransactionStatus> {
    let connection = connection(&state, &id).await?;
    if !connection.capabilities().supports_transactions {
        return Err(AppError::validation(
            "Transactions are unavailable for this database engine.",
        ));
    }
    match action {
        TransactionAction::Begin => connection.begin_transaction(database.as_deref()).await,
        TransactionAction::Commit => connection.commit_transaction().await,
        TransactionAction::Rollback => connection.rollback_transaction().await,
        TransactionAction::Status => connection.transaction_status().await,
    }
}

#[tauri::command]
pub async fn list_query_history(
    state: State<'_, AppState>,
    filter: query_library::HistoryFilter,
) -> AppResult<query_library::HistoryPage> {
    let services = state.services()?;
    query_library::page(
        services.storage.pool(),
        &services.active_workspace_id().await?,
        filter,
    )
    .await
}

#[tauri::command]
pub async fn delete_query_history(state: State<'_, AppState>, id: Option<String>) -> AppResult<()> {
    let services = state.services()?;
    query_library::remove(
        services.storage.pool(),
        &services.active_workspace_id().await?,
        id.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn query_history_preferences(
    state: State<'_, AppState>,
    preferences: Option<HistoryPreferences>,
) -> AppResult<HistoryPreferences> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    if let Some(preferences) = preferences {
        query_library::set_preferences(services.storage.pool(), &workspace, preferences).await?;
    }
    query_library::preferences(services.storage.pool(), &workspace).await
}

#[tauri::command]
pub async fn saved_queries(
    state: State<'_, AppState>,
    queries: Option<Vec<SavedQuery>>,
) -> AppResult<Vec<SavedQuery>> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    if let Some(queries) = queries {
        query_library::replace_saved(services.storage.pool(), &workspace, queries).await?;
    }
    query_library::saved(services.storage.pool(), &workspace).await
}

#[cfg(test)]
mod tests {
    use super::{SqlDialect, requires_confirmation};

    #[test]
    fn protects_writes_and_ambiguous_statements() {
        assert!(!requires_confirmation(
            SqlDialect::Postgresql,
            "SELECT 1",
            false
        ));
        assert!(requires_confirmation(
            SqlDialect::Postgresql,
            "DELETE FROM customers",
            false
        ));
        assert!(requires_confirmation(
            SqlDialect::Postgresql,
            "SELECT * INTO snapshot FROM customers",
            false
        ));
        assert!(requires_confirmation(
            SqlDialect::Postgresql,
            "SELECT 1; DROP TABLE customers",
            false
        ));
        assert!(requires_confirmation(
            SqlDialect::Postgresql,
            "WITH changed AS (DELETE FROM customers RETURNING *) SELECT * FROM changed",
            false
        ));
        assert!(requires_confirmation(
            SqlDialect::Postgresql,
            "EXPLAIN ANALYZE DELETE FROM customers",
            false
        ));
    }
}
