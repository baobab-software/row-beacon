use crate::commands::resolve_workspace;
use crate::core::errors::AppResult;
use crate::core::state::AppState;
use crate::database::adapter::TestConnectionResult;
use crate::database::capabilities::EngineDefinition;
use crate::database::session_manager::{SessionInfo, SessionStatus};
use crate::features::connections::models::{
    ConnectionHistoryEntry, ConnectionInput, ConnectionProfile, ParseConnectionUrlInput,
    ParsedConnectionUrl, TestConnectionInput,
};
use crate::features::connections::validation;
use tauri::State;

#[tauri::command]
pub async fn list_connections(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> AppResult<Vec<ConnectionProfile>> {
    let workspace_id = resolve_workspace(state.inner(), workspace_id).await?;
    state.services()?.connections.profiles(&workspace_id).await
}

#[tauri::command]
pub async fn get_connection(
    state: State<'_, AppState>,
    id: String,
    workspace_id: Option<String>,
) -> AppResult<ConnectionProfile> {
    let workspace_id = resolve_workspace(state.inner(), workspace_id).await?;
    state
        .services()?
        .connections
        .profile(&workspace_id, &id)
        .await
}

#[tauri::command]
pub async fn create_connection(
    state: State<'_, AppState>,
    mut input: ConnectionInput,
) -> AppResult<ConnectionProfile> {
    let workspace_id = resolve_workspace(state.inner(), input.workspace_id.clone()).await?;
    input.id = None;
    input.workspace_id = Some(workspace_id.clone());
    state
        .services()?
        .connections
        .save(&workspace_id, input)
        .await
}

#[tauri::command]
pub async fn update_connection(
    state: State<'_, AppState>,
    id: String,
    mut input: ConnectionInput,
) -> AppResult<ConnectionProfile> {
    let workspace_id = resolve_workspace(state.inner(), input.workspace_id.clone()).await?;
    input.id = Some(id);
    input.workspace_id = Some(workspace_id.clone());
    state
        .services()?
        .connections
        .save(&workspace_id, input)
        .await
}

/// v0.1 compatibility entry point: creates when `input.id` is absent and
/// updates otherwise.
#[tauri::command]
pub async fn save_connection(
    state: State<'_, AppState>,
    mut input: ConnectionInput,
) -> AppResult<ConnectionProfile> {
    let workspace_id = resolve_workspace(state.inner(), input.workspace_id.clone()).await?;
    input.workspace_id = Some(workspace_id.clone());
    state
        .services()?
        .connections
        .save(&workspace_id, input)
        .await
}

#[tauri::command]
pub async fn duplicate_connection(
    state: State<'_, AppState>,
    id: String,
    workspace_id: Option<String>,
) -> AppResult<ConnectionProfile> {
    let workspace_id = resolve_workspace(state.inner(), workspace_id).await?;
    state
        .services()?
        .connections
        .duplicate(&workspace_id, &id)
        .await
}

#[tauri::command]
pub async fn delete_connection(
    state: State<'_, AppState>,
    id: String,
    workspace_id: Option<String>,
) -> AppResult<()> {
    let workspace_id = resolve_workspace(state.inner(), workspace_id).await?;
    state
        .services()?
        .connections
        .delete(&workspace_id, &id)
        .await
}

#[tauri::command]
pub async fn remove_connection(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let workspace_id = resolve_workspace(state.inner(), None).await?;
    state
        .services()?
        .connections
        .delete(&workspace_id, &id)
        .await
}

#[tauri::command]
pub async fn test_connection(
    state: State<'_, AppState>,
    input: TestConnectionInput,
) -> AppResult<TestConnectionResult> {
    let workspace_id = resolve_workspace(state.inner(), None).await?;
    state
        .services()?
        .connections
        .test(&workspace_id, input)
        .await
}

#[tauri::command]
pub async fn connect_database(
    state: State<'_, AppState>,
    id: String,
    workspace_id: Option<String>,
) -> AppResult<SessionInfo> {
    let workspace_id = resolve_workspace(state.inner(), workspace_id).await?;
    state
        .services()?
        .connections
        .connect(&workspace_id, &id)
        .await
}

#[tauri::command]
pub async fn open_connection(state: State<'_, AppState>, id: String) -> AppResult<SessionInfo> {
    let workspace_id = resolve_workspace(state.inner(), None).await?;
    state
        .services()?
        .connections
        .connect(&workspace_id, &id)
        .await
}

#[tauri::command]
pub async fn disconnect_database(
    state: State<'_, AppState>,
    id: String,
    workspace_id: Option<String>,
) -> AppResult<SessionInfo> {
    let workspace_id = resolve_workspace(state.inner(), workspace_id).await?;
    state
        .services()?
        .connections
        .disconnect(&workspace_id, &id)
        .await
}

#[tauri::command]
pub async fn get_connection_status(
    state: State<'_, AppState>,
    id: String,
    workspace_id: Option<String>,
) -> AppResult<SessionStatus> {
    let workspace_id = resolve_workspace(state.inner(), workspace_id).await?;
    state
        .services()?
        .connections
        .status(&workspace_id, &id)
        .await
}

#[tauri::command]
pub async fn list_active_sessions(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> AppResult<Vec<SessionInfo>> {
    let workspace_id = resolve_workspace(state.inner(), workspace_id).await?;
    state
        .services()?
        .connections
        .active_sessions(&workspace_id)
        .await
}

#[tauri::command]
pub async fn list_recent_connections(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
    limit: Option<u32>,
) -> AppResult<Vec<ConnectionHistoryEntry>> {
    let workspace_id = resolve_workspace(state.inner(), workspace_id).await?;
    state
        .services()?
        .connections
        .recent(&workspace_id, limit.unwrap_or(10))
        .await
}

#[tauri::command]
pub async fn get_database_capabilities(
    state: State<'_, AppState>,
) -> AppResult<Vec<EngineDefinition>> {
    Ok(state.services()?.connections.engine_definitions())
}

#[tauri::command]
pub async fn parse_connection_url(
    input: ParseConnectionUrlInput,
) -> AppResult<ParsedConnectionUrl> {
    let mut parsed = validation::parse_connection_url(&input.url)?;
    if matches!(
        parsed.config.engine,
        crate::database::model::Engine::Mysql | crate::database::model::Engine::Mariadb
    ) {
        // The wizard already has the original URI and can decode its password.
        parsed.password = None;
    }
    Ok(parsed)
}

#[tauri::command]
pub async fn check_credential_availability(state: State<'_, AppState>) -> AppResult<bool> {
    Ok(state.services()?.connections.credentials_available().await)
}
