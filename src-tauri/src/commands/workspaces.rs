use crate::core::errors::AppResult;
use crate::core::state::AppState;
use crate::features::workspaces::models::Workspace;
use crate::features::workspaces::models::{CreateWorkspaceInput, UpdateWorkspaceInput};
use tauri::State;

#[tauri::command]
pub async fn list_workspaces(state: State<'_, AppState>) -> AppResult<Vec<Workspace>> {
    state.services()?.workspaces.list().await
}

#[tauri::command]
pub async fn get_active_workspace(state: State<'_, AppState>) -> AppResult<Workspace> {
    let services = state.services()?;
    let id = services.active_workspace_id().await?;
    services.workspaces.get(&id).await
}

#[tauri::command]
pub async fn create_workspace(
    state: State<'_, AppState>,
    input: CreateWorkspaceInput,
) -> AppResult<Workspace> {
    state.services()?.workspaces.create(input).await
}

#[tauri::command]
pub async fn update_workspace(
    state: State<'_, AppState>,
    id: String,
    input: UpdateWorkspaceInput,
) -> AppResult<Workspace> {
    state.services()?.workspaces.update(&id, input).await
}

#[tauri::command]
pub async fn set_active_workspace(state: State<'_, AppState>, id: String) -> AppResult<Workspace> {
    let services = state.services()?;
    services.settings.set_active_workspace(&id).await?;
    services.workspaces.get(&id).await
}
