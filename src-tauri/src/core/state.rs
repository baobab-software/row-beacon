use crate::core::errors::{AppError, AppResult};
use crate::database::capabilities::EngineDefinition;
use crate::database::registry::EngineRegistry;
use crate::database::session_manager::SessionManager;
use crate::features::connections::ConnectionService;
use crate::features::connections::legacy;
use crate::features::connections::models::{ConnectionHistoryEntry, ConnectionProfile};
use crate::features::connections::repository;
use crate::features::settings::service::SettingsService;
use crate::features::workspaces::models::Workspace;
use crate::features::workspaces::service::WorkspaceService;
use crate::security::credentials::{CredentialManager, KeyringCredentialStore};
use crate::storage::Storage;
use serde::Serialize;
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;

const HISTORY_RETENTION_DAYS: i64 = 90;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceData {
    pub workspace: Workspace,
    pub workspaces: Vec<Workspace>,
    pub connections: Vec<ConnectionProfile>,
    pub recent_connections: Vec<ConnectionHistoryEntry>,
    pub active_sessions: Vec<crate::database::session_manager::SessionInfo>,
    pub query_activity: Vec<String>,
    pub query_history: Vec<crate::features::query_library::HistoryEntry>,
    pub engines: Vec<EngineDefinition>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationStatus {
    pub initialized: bool,
    pub version: String,
    pub active_workspace_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupStage {
    pub id: String,
    pub label: String,
    pub status: String,
}

pub struct Services {
    pub ai: Arc<crate::features::ai::service::AiService>,
    pub automation: Arc<crate::features::automation::engine::Automation>,
    pub credentials: Arc<CredentialManager>,
    pub storage: Arc<Storage>,
    pub workspaces: Arc<WorkspaceService>,
    pub settings: Arc<SettingsService>,
    pub connections: Arc<ConnectionService>,
}

impl Services {
    pub async fn snapshot(&self, workspace_id: &str) -> AppResult<WorkspaceData> {
        let workspace = self.workspaces.get(workspace_id).await?;
        Ok(WorkspaceData {
            workspace,
            workspaces: self.workspaces.list().await?,
            connections: self.connections.profiles(workspace_id).await?,
            recent_connections: self.connections.recent(workspace_id, 10).await?,
            active_sessions: self.connections.active_sessions(workspace_id).await?,
            query_history: crate::features::query_library::list(self.storage.pool(), workspace_id)
                .await?,
            query_activity: crate::features::query_library::month_activity(
                self.storage.pool(),
                workspace_id,
            )
            .await?,
            engines: self.connections.engine_definitions(),
        })
    }

    pub async fn active_workspace_id(&self) -> AppResult<String> {
        self.settings.active_workspace_id().await
    }
}

#[derive(Default)]
pub struct AppState {
    services: OnceLock<Arc<Services>>,
    initialization: Mutex<()>,
}

impl AppState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn services(&self) -> AppResult<Arc<Services>> {
        self.services
            .get()
            .cloned()
            .ok_or_else(AppError::not_initialized)
    }

    pub fn is_initialized(&self) -> bool {
        self.services.get().is_some()
    }

    pub async fn initialize(&self, app: &AppHandle) -> AppResult<Arc<Services>> {
        if self.services.get().is_none() {
            let _guard = self.initialization.lock().await;
            if self.services.get().is_none() {
                let services = Box::pin(Self::build(app)).await?;
                let _ = self.services.set(Arc::new(services));
            }
        }
        self.services()
    }

    async fn build(app: &AppHandle) -> AppResult<Services> {
        emit(
            app,
            "application-directory",
            "Preparing application data",
            "active",
        );
        let data_dir = app.path().app_data_dir().map_err(|_| AppError::storage())?;
        std::fs::create_dir_all(&data_dir).map_err(|_| AppError::storage())?;
        std::fs::create_dir_all(data_dir.join("exports")).map_err(|_| AppError::storage())?;
        std::fs::create_dir_all(data_dir.join("logs")).map_err(|_| AppError::storage())?;
        for directory in ["evidence", "reports", "bundles", "reviews"] {
            std::fs::create_dir_all(data_dir.join(directory)).map_err(|_| AppError::storage())?;
        }
        emit(
            app,
            "application-directory",
            "Application data ready",
            "complete",
        );

        emit(app, "migrations", "Opening local database", "active");
        let storage = Arc::new(Storage::open(&data_dir.join("rowbeacon.db")).await?);
        let automation =
            Arc::new(crate::features::automation::engine::Automation::open(&storage).await?);
        emit(app, "migrations", "Local database ready", "complete");

        emit(app, "workspace", "Loading active workspace", "active");
        let workspaces = Arc::new(WorkspaceService::new(Arc::clone(&storage)));
        workspaces.ensure_default().await?;
        let settings = Arc::new(SettingsService::new(
            Arc::clone(&storage),
            Arc::clone(&workspaces),
        ));
        let active_id = settings.active_workspace_id().await?;

        let legacy_marker = data_dir.join("legacy-import.completed");
        if !legacy_marker.exists() {
            let legacy_path = data_dir.join("workspace").join("workspace.sqlite");
            let imported = legacy::import_legacy(&legacy_path, storage.pool(), &active_id).await;
            if imported.is_ok() {
                let _ = std::fs::write(&legacy_marker, chrono::Utc::now().to_rfc3339());
            }
        }
        let _ = repository::prune_history(storage.pool(), HISTORY_RETENTION_DAYS).await;
        emit(app, "workspace", "Workspace ready", "complete");

        emit(app, "adapters", "Preparing database adapters", "active");
        let registry = Arc::new(EngineRegistry::new());
        let sessions = Arc::new(SessionManager::new(Arc::clone(&registry)));
        emit(app, "adapters", "Database adapters ready", "complete");

        emit(app, "credentials", "Preparing credential storage", "active");
        let credentials = Arc::new(CredentialManager::new(Arc::new(KeyringCredentialStore)));
        emit(app, "credentials", "Credential storage ready", "complete");

        emit(app, "connections", "Loading saved connections", "active");
        let connections = Arc::new(ConnectionService::new(
            Arc::clone(&storage),
            Arc::clone(&credentials),
            Arc::clone(&registry),
            Arc::clone(&sessions),
        ));
        let _ = connections.profiles(&active_id).await?;
        emit(app, "connections", "Saved connections loaded", "complete");

        emit(app, "ready", "Application ready", "complete");
        Ok(Services {
            automation,
            ai: Arc::new(crate::features::ai::service::AiService::new(
                credentials.clone(),
            )?),
            credentials,
            storage,
            workspaces,
            settings,
            connections,
        })
    }
}

fn emit(app: &AppHandle, id: &str, label: &str, status: &str) {
    let _ = app.emit(
        "startup-stage",
        StartupStage {
            id: id.to_owned(),
            label: label.to_owned(),
            status: status.to_owned(),
        },
    );
}
