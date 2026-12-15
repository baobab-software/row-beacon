use crate::core::errors::{AppError, AppResult};
use crate::features::workspaces::models::{CreateWorkspaceInput, UpdateWorkspaceInput, Workspace};
use crate::features::workspaces::repository;
use crate::storage::Storage;
use std::sync::Arc;

pub struct WorkspaceService {
    storage: Arc<Storage>,
}

impl WorkspaceService {
    pub fn new(storage: Arc<Storage>) -> Self {
        Self { storage }
    }

    pub async fn ensure_default(&self) -> AppResult<Workspace> {
        repository::ensure_default(self.storage.pool()).await
    }

    pub async fn list(&self) -> AppResult<Vec<Workspace>> {
        repository::list(self.storage.pool()).await
    }

    pub async fn get(&self, id: &str) -> AppResult<Workspace> {
        repository::get(self.storage.pool(), id).await
    }

    pub async fn create(&self, input: CreateWorkspaceInput) -> AppResult<Workspace> {
        let name = validate_name(&input.name)?;
        let description = validate_description(input.description.as_deref())?;
        repository::create(self.storage.pool(), &name, description).await
    }

    pub async fn update(&self, id: &str, input: UpdateWorkspaceInput) -> AppResult<Workspace> {
        let name = validate_name(&input.name)?;
        let description = validate_description(input.description.as_deref())?;
        repository::update(self.storage.pool(), id, &name, description).await
    }

    pub async fn exists(&self, id: &str) -> bool {
        repository::find(self.storage.pool(), id)
            .await
            .ok()
            .flatten()
            .is_some()
    }
}

fn validate_name(value: &str) -> AppResult<String> {
    let name = value.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(AppError::validation(
            "Enter a workspace name between 1 and 100 characters.",
        ));
    }
    Ok(name.to_owned())
}

fn validate_description(value: Option<&str>) -> AppResult<Option<&str>> {
    let description = value.map(str::trim).filter(|value| !value.is_empty());
    if description.is_some_and(|value| value.chars().count() > 500) {
        return Err(AppError::validation(
            "The workspace description must be 500 characters or fewer.",
        ));
    }
    Ok(description)
}
