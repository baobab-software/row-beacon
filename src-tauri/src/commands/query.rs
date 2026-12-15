use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::core::state::AppState;
use crate::database::driver;
use crate::database::model::{Catalog, PreviewInput, QueryInput, QueryOutput, Target};
use std::collections::{HashMap, hash_map::Entry};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

#[derive(Default)]
pub struct RunningQueries(Mutex<HashMap<String, oneshot::Sender<()>>>);

async fn target(state: &AppState, id: &str, database: Option<String>) -> AppResult<Target> {
    let services = state.services()?;
    let workspace_id = services.active_workspace_id().await?;
    services
        .connections
        .target(&workspace_id, id, database)
        .await
}

fn driver_error(message: String) -> AppError {
    // Legacy query commands still receive driver strings. Never forward them
    // verbatim: they can include hostnames, usernames or connection URLs.
    let lowered = message.to_ascii_lowercase();
    let (code, text) = if lowered.contains("password authentication failed")
        || lowered.contains("authentication failed")
        || lowered.contains("role does not exist")
    {
        (
            ErrorCode::AuthenticationFailed,
            "The database rejected the supplied credentials.",
        )
    } else if lowered.contains("does not exist") && lowered.contains("database") {
        (
            ErrorCode::DatabaseNotFound,
            "The selected database does not exist or is not accessible.",
        )
    } else if lowered.contains("timed out") || lowered.contains("timeout") {
        (
            ErrorCode::ConnectionTimeout,
            "The database operation timed out.",
        )
    } else if lowered.contains("connection refused") || lowered.contains("could not connect") {
        (
            ErrorCode::ConnectionRefused,
            "The database refused the connection.",
        )
    } else if lowered.contains("certificate") || lowered.contains("tls") || lowered.contains("ssl")
    {
        (
            ErrorCode::TlsError,
            "The secure connection to the database failed.",
        )
    } else if lowered.contains("syntax error") || lowered.contains("syntax") {
        (
            ErrorCode::InternalError,
            "The SQL statement has a syntax error.",
        )
    } else if lowered.contains("permission denied") {
        (
            ErrorCode::InternalError,
            "The database account does not have permission for this operation.",
        )
    } else {
        (
            ErrorCode::InternalError,
            "The database operation could not be completed.",
        )
    };
    tracing::warn!(code = code.as_str(), "database operation failed");
    AppError::new(code, text)
}

async fn within_timeout<T>(
    target: &Target,
    action: impl Future<Output = Result<T, String>>,
) -> AppResult<T> {
    tokio::time::timeout(
        Duration::from_millis(u64::from(target.config.query_timeout_ms)),
        action,
    )
    .await
    .map_err(|_| {
        AppError::new(
            ErrorCode::ConnectionTimeout,
            "The operation timed out. Check the database before retrying changes.",
        )
    })?
    .map_err(driver_error)
}

#[tauri::command]
pub async fn list_databases(state: State<'_, AppState>, id: String) -> AppResult<Vec<String>> {
    let target = target(state.inner(), &id, None).await?;
    within_timeout(&target, driver::databases(&target)).await
}

#[tauri::command]
pub async fn list_database_objects(
    state: State<'_, AppState>,
    id: String,
    database: Option<String>,
) -> AppResult<Catalog> {
    let target = target(state.inner(), &id, database).await?;
    within_timeout(&target, driver::objects(&target)).await
}

#[tauri::command]
pub async fn preview_table(
    state: State<'_, AppState>,
    input: PreviewInput,
) -> AppResult<QueryOutput> {
    let target = target(state.inner(), &input.id, input.database).await?;
    within_timeout(
        &target,
        driver::preview(&target, &input.schema, &input.table),
    )
    .await
}

#[tauri::command]
pub async fn run_query(
    state: State<'_, AppState>,
    jobs: State<'_, RunningQueries>,
    input: QueryInput,
) -> AppResult<QueryOutput> {
    if input.sql.trim().is_empty() || input.sql.len() > 1_048_576 {
        return Err(AppError::validation(
            "Enter a SQL statement no larger than 1 MB.",
        ));
    }
    let (cancel, cancelled) = oneshot::channel();
    {
        let mut running = jobs.0.lock().map_err(|_| AppError::internal())?;
        match running.entry(input.operation_id.clone()) {
            Entry::Vacant(entry) => {
                entry.insert(cancel);
            }
            Entry::Occupied(_) => {
                return Err(AppError::validation("This query is already running."));
            }
        }
    }

    let query = async {
        let target = target(state.inner(), &input.id, input.database).await?;
        let sql = if input.explain {
            driver::explain(target.config.engine, &input.sql).map_err(driver_error)?
        } else {
            input.sql
        };
        within_timeout(
            &target,
            driver::execute(&target, &sql, input.schema.as_deref(), 500),
        )
        .await
    };
    let result = tokio::select! {
        _ = cancelled => Err(AppError::new(
            ErrorCode::InternalError,
            "Stopped waiting for the query. Check the database before retrying changes.",
        )),
        result = query => result,
    };
    if let Ok(mut running) = jobs.0.lock() {
        running.remove(&input.operation_id);
    }
    result
}

#[tauri::command]
pub fn stop_query(jobs: State<'_, RunningQueries>, operation_id: String) -> AppResult<()> {
    if let Some(cancel) = jobs
        .0
        .lock()
        .map_err(|_| AppError::internal())?
        .remove(&operation_id)
    {
        let _ = cancel.send(());
    }
    Ok(())
}

#[tauri::command]
pub async fn export_csv(app: AppHandle, csv: String) -> AppResult<bool> {
    if csv.len() > 12 * 1024 * 1024 {
        return Err(AppError::validation("The CSV export is too large."));
    }
    let (send, receive) = oneshot::channel();
    app.dialog()
        .file()
        .set_file_name("rowbeacon-preview.csv")
        .add_filter("CSV", &["csv"])
        .save_file(move |path| {
            let _ = send.send(path);
        });
    let Some(path) = receive.await.map_err(|_| AppError::internal())? else {
        return Ok(false);
    };
    let path = path
        .into_path()
        .map_err(|_| AppError::validation("Choose a local destination for the CSV file."))?;
    tauri::async_runtime::spawn_blocking(move || std::fs::write(path, csv))
        .await
        .map_err(|_| AppError::internal())?
        .map_err(|_| {
            AppError::new(
                ErrorCode::StorageError,
                "Could not write the CSV file. Check the destination permissions.",
            )
        })?;
    Ok(true)
}
