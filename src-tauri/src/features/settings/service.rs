use crate::core::errors::{AppError, AppResult};
use crate::features::settings::models::{ACTIVE_WORKSPACE_KEY, SettingScope};
use crate::features::settings::repository;
use crate::features::workspaces::service::WorkspaceService;
use crate::storage::Storage;
use serde_json::Value;
use std::sync::Arc;

pub struct SettingsService {
    storage: Arc<Storage>,
    workspaces: Arc<WorkspaceService>,
}

impl SettingsService {
    pub fn new(storage: Arc<Storage>, workspaces: Arc<WorkspaceService>) -> Self {
        Self {
            storage,
            workspaces,
        }
    }

    pub async fn active_workspace_id(&self) -> AppResult<String> {
        let stored = repository::get(
            self.storage.pool(),
            SettingScope::Application,
            "",
            ACTIVE_WORKSPACE_KEY,
        )
        .await?;

        if let Some(id) = stored.and_then(|value| serde_json::from_str::<String>(&value).ok())
            && self.workspaces.exists(&id).await
        {
            return Ok(id);
        }

        let workspace = self.workspaces.ensure_default().await?;
        self.set_active_workspace(&workspace.id).await?;
        Ok(workspace.id)
    }

    pub async fn set_active_workspace(&self, id: &str) -> AppResult<()> {
        self.workspaces.get(id).await?;
        repository::set(
            self.storage.pool(),
            SettingScope::Application,
            "",
            ACTIVE_WORKSPACE_KEY,
            &serde_json::to_string(id).map_err(|_| AppError::storage())?,
        )
        .await
    }

    #[allow(dead_code)]
    pub async fn get_value(
        &self,
        scope: SettingScope,
        scope_id: &str,
        key: &str,
    ) -> AppResult<Option<Value>> {
        match repository::get(self.storage.pool(), scope, scope_id, key).await? {
            Some(value) => serde_json::from_str(&value)
                .map(Some)
                .map_err(|_| AppError::storage()),
            None => Ok(None),
        }
    }

    #[allow(dead_code)]
    pub async fn set_value(
        &self,
        scope: SettingScope,
        scope_id: &str,
        key: &str,
        value: &Value,
    ) -> AppResult<()> {
        if key.trim().is_empty() {
            return Err(AppError::validation("A setting key is required."));
        }
        repository::set(
            self.storage.pool(),
            scope,
            scope_id,
            key,
            &serde_json::to_string(value).map_err(|_| AppError::storage())?,
        )
        .await
    }
}
