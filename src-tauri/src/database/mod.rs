mod driver;
mod model;
mod store;

use model::{
    Catalog, DbResult, PreviewInput, Profile, ProfileInput, QueryInput, QueryOutput, TestInput,
};
use std::{
    collections::{HashMap, hash_map::Entry},
    sync::Mutex,
};
use store::WorkspaceData;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

pub use store::Store;

#[derive(Default)]
pub struct RunningQueries(Mutex<HashMap<String, oneshot::Sender<()>>>);

#[tauri::command]
pub async fn load_workspace(store: State<'_, Store>) -> DbResult<WorkspaceData> {
    store.workspace().await
}

#[tauri::command]
pub async fn save_connection(store: State<'_, Store>, input: ProfileInput) -> DbResult<Profile> {
    store.save(input).await
}

#[tauri::command]
pub async fn remove_connection(store: State<'_, Store>, id: String) -> DbResult<()> {
    store.remove(&id).await
}

#[tauri::command]
pub async fn test_connection(store: State<'_, Store>, input: TestInput) -> DbResult<u64> {
    let target = store.test_target(input).await?;
    within_query_timeout(driver::test(&target)).await
}

#[tauri::command]
pub async fn open_connection(store: State<'_, Store>, id: String) -> DbResult<u64> {
    let target = store.target(&id, None).await?;
    let elapsed = within_query_timeout(driver::test(&target)).await?;
    store.mark_used(&id, false).await?;
    Ok(elapsed)
}

#[tauri::command]
pub async fn list_databases(store: State<'_, Store>, id: String) -> DbResult<Vec<String>> {
    let target = store.target(&id, None).await?;
    within_query_timeout(driver::databases(&target)).await
}

#[tauri::command]
pub async fn list_database_objects(
    store: State<'_, Store>,
    id: String,
    database: Option<String>,
) -> DbResult<Catalog> {
    let target = store.target(&id, database).await?;
    within_query_timeout(driver::objects(&target)).await
}

#[tauri::command]
pub async fn preview_table(store: State<'_, Store>, input: PreviewInput) -> DbResult<QueryOutput> {
    let target = store.target(&input.id, input.database).await?;
    let output =
        within_query_timeout(driver::preview(&target, &input.schema, &input.table)).await?;
    let _ = store.mark_used(&input.id, false).await;
    Ok(output)
}

#[tauri::command]
pub async fn run_query(
    store: State<'_, Store>,
    jobs: State<'_, RunningQueries>,
    input: QueryInput,
) -> DbResult<QueryOutput> {
    if input.sql.trim().is_empty() || input.sql.len() > 1_048_576 {
        return Err("Enter a SQL statement no larger than 1 MB.".into());
    }
    let (cancel, cancelled) = oneshot::channel();
    {
        let mut running = jobs.0.lock().map_err(|_| "Could not start the query.")?;
        match running.entry(input.operation_id.clone()) {
            Entry::Vacant(entry) => {
                entry.insert(cancel);
            }
            Entry::Occupied(_) => return Err("This query is already running.".into()),
        }
    }
    let query = async {
        let target = store.target(&input.id, input.database).await?;
        let sql = if input.explain {
            driver::explain(target.config.engine, &input.sql)?
        } else {
            input.sql
        };
        driver::execute(&target, &sql, input.schema.as_deref(), 500).await
    };
    let result = tokio::select! {
        _ = cancelled => Err("Stopped waiting for the query. Check the database before retrying changes.".into()),
        result = within_query_timeout(query) => result,
    };
    if let Ok(mut running) = jobs.0.lock() {
        running.remove(&input.operation_id);
    }
    if result.is_ok() {
        let _ = store.mark_used(&input.id, true).await;
    }
    result
}

#[tauri::command]
pub fn stop_query(jobs: State<'_, RunningQueries>, operation_id: String) -> DbResult<()> {
    if let Some(cancel) = jobs
        .0
        .lock()
        .map_err(|_| "Could not stop the query.")?
        .remove(&operation_id)
    {
        let _ = cancel.send(());
    }
    Ok(())
}

#[tauri::command]
pub async fn export_csv(app: AppHandle, csv: String) -> DbResult<bool> {
    if csv.len() > 12 * 1024 * 1024 {
        return Err("The CSV export is too large.".into());
    }
    let (send, receive) = oneshot::channel();
    app.dialog()
        .file()
        .set_file_name("rowbeacon-preview.csv")
        .add_filter("CSV", &["csv"])
        .save_file(move |path| {
            let _ = send.send(path);
        });
    let Some(path) = receive
        .await
        .map_err(|_| "Could not open the save dialog.")?
    else {
        return Ok(false);
    };
    let path = path
        .into_path()
        .map_err(|_| "Choose a local destination for the CSV file.")?;
    tauri::async_runtime::spawn_blocking(move || std::fs::write(path, csv))
        .await
        .map_err(|_| "Could not export the CSV file.")?
        .map_err(|_| "Could not write the CSV file. Check the destination permissions.")?;
    Ok(true)
}

async fn within_query_timeout<T>(action: impl Future<Output = DbResult<T>>) -> DbResult<T> {
    tokio::time::timeout(driver::QUERY_TIMEOUT, action)
        .await
        .map_err(|_| {
            "The operation timed out. Check the database before retrying changes.".to_string()
        })?
}

#[cfg(test)]
mod tests;
