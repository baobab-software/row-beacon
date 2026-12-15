use crate::core::errors::AppResult;
use crate::core::state::{AppState, ApplicationStatus, WorkspaceData};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn initialize_application(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<WorkspaceData> {
    let services = state.initialize(&app).await?;
    let workspace_id = services.active_workspace_id().await?;
    services.snapshot(&workspace_id).await
}

#[tauri::command]
pub async fn get_application_status(state: State<'_, AppState>) -> AppResult<ApplicationStatus> {
    let initialized = state.is_initialized();
    let active_workspace_id = match state.services() {
        Ok(services) => services.active_workspace_id().await.ok(),
        Err(_) => None,
    };
    Ok(ApplicationStatus {
        initialized,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        active_workspace_id,
    })
}

#[tauri::command]
pub async fn load_workspace(state: State<'_, AppState>) -> AppResult<WorkspaceData> {
    let services = state.services()?;
    let workspace_id = services.active_workspace_id().await?;
    services.snapshot(&workspace_id).await
}

/// Kept for the v0.1 startup service and for retries before the full snapshot
/// command is available.
#[tauri::command]
pub async fn prepare_local_storage(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    state.initialize(&app).await.map(|_| ())
}
