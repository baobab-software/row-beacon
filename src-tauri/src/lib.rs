mod database;

use tauri::{AppHandle, Manager, State};

#[tauri::command]
async fn prepare_local_storage(
    app: AppHandle,
    store: State<'_, database::Store>,
) -> Result<(), String> {
    const STORAGE_ERROR: &str = "Could not prepare local storage";

    let directory = app
        .path()
        .app_data_dir()
        .map_err(|_| STORAGE_ERROR)?
        .join("workspace");
    let path = directory.clone();
    tauri::async_runtime::spawn_blocking(move || std::fs::create_dir_all(path))
        .await
        .map_err(|_| STORAGE_ERROR)?
        .map_err(|_| STORAGE_ERROR)?;
    store.initialize(&directory).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(database::Store::default())
        .manage(database::RunningQueries::default())
        .invoke_handler(tauri::generate_handler![
            prepare_local_storage,
            database::load_workspace,
            database::save_connection,
            database::remove_connection,
            database::test_connection,
            database::open_connection,
            database::list_databases,
            database::list_database_objects,
            database::preview_table,
            database::run_query,
            database::stop_query,
            database::export_csv
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
