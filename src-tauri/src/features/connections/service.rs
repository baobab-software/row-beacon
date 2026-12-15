use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::adapter::TestConnectionResult;
use crate::database::capabilities::EngineDefinition;
use crate::database::model::{Engine, Target};
use crate::database::registry::EngineRegistry;
use crate::database::session_manager::{SessionInfo, SessionManager, SessionStatus};
use crate::features::connections::models::{
    ConnectionHistoryEntry, ConnectionInput, ConnectionProfile, ConnectionRecord,
    TestConnectionInput,
};
use crate::features::connections::{repository, validation};
use crate::security::credentials::{CredentialManager, credential_reference};
use crate::storage::Storage;
use std::sync::Arc;
use zeroize::Zeroizing;

pub struct ConnectionService {
    storage: Arc<Storage>,
    credentials: Arc<CredentialManager>,
    registry: Arc<EngineRegistry>,
    sessions: Arc<SessionManager>,
}

impl ConnectionService {
    pub fn new(
        storage: Arc<Storage>,
        credentials: Arc<CredentialManager>,
        registry: Arc<EngineRegistry>,
        sessions: Arc<SessionManager>,
    ) -> Self {
        Self {
            storage,
            credentials,
            registry,
            sessions,
        }
    }

    pub fn engine_definitions(&self) -> Vec<EngineDefinition> {
        self.registry.definitions()
    }

    pub async fn profiles(&self, workspace_id: &str) -> AppResult<Vec<ConnectionProfile>> {
        let records = repository::list(self.storage.pool(), workspace_id).await?;
        let ids: Vec<String> = records.iter().map(|record| record.id.clone()).collect();
        let statuses = self.sessions.statuses(&ids).await;
        Ok(records
            .iter()
            .map(|record| {
                record.profile(
                    statuses
                        .get(&record.id)
                        .copied()
                        .unwrap_or(SessionStatus::Disconnected),
                )
            })
            .collect())
    }

    pub async fn profile(&self, workspace_id: &str, id: &str) -> AppResult<ConnectionProfile> {
        let record = repository::get(self.storage.pool(), workspace_id, id).await?;
        let status = self.sessions.status(id).await;
        Ok(record.profile(status))
    }

    pub async fn save(
        &self,
        workspace_id: &str,
        mut input: ConnectionInput,
    ) -> AppResult<ConnectionProfile> {
        if !self.registry.is_available(input.config.engine) {
            return Err(AppError::unsupported_engine());
        }

        let validated = validation::validate_profile(
            &input.name,
            input.environment,
            &input.config,
            input.color.as_deref(),
            input.description.as_deref(),
        )?;

        let existing = match input.id.clone() {
            Some(id) => Some(
                repository::get(self.storage.pool(), workspace_id, &id)
                    .await
                    .map_err(|error| {
                        if error.code == ErrorCode::ConnectionNotFound {
                            AppError::connection_not_found()
                        } else {
                            error
                        }
                    })?,
            ),
            None => None,
        };

        let id = input
            .id
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let reference = credential_reference(workspace_id, &id);
        let existing_ref = existing
            .as_ref()
            .and_then(|record| record.credential_ref.clone());
        let supplied = input.password.take().map(Zeroizing::new);
        let mut stored_new_secret = false;

        let credential_ref = if input.config.engine == Engine::Sqlite {
            None
        } else if let Some(password) = supplied {
            if password.is_empty() {
                if existing_ref.is_some() {
                    self.credentials.delete(&reference).await?;
                }
                self.credentials.forget_session(&id).await;
                None
            } else if input.remember_password {
                if !self.credentials.available().await {
                    return Err(AppError::credential_unavailable());
                }
                self.credentials.store(&reference, &password).await?;
                self.credentials.forget_session(&id).await;
                stored_new_secret = true;
                Some(reference.clone())
            } else {
                if existing_ref.is_some() {
                    self.credentials.delete(&reference).await?;
                }
                self.credentials.remember_for_session(&id, password).await;
                None
            }
        } else if input.remember_password {
            if existing_ref.is_some() {
                existing_ref.clone()
            } else if let Some(password) = self.credentials.session_password(&id).await {
                if !self.credentials.available().await {
                    return Err(AppError::credential_unavailable());
                }
                self.credentials.store(&reference, &password).await?;
                self.credentials.forget_session(&id).await;
                stored_new_secret = true;
                Some(reference.clone())
            } else {
                None
            }
        } else {
            if existing_ref.is_some() {
                self.credentials.delete(&reference).await?;
            }
            None
        };

        let now = chrono::Utc::now().to_rfc3339();
        let configuration_json = if input.config.engine == Engine::Sqlite {
            serde_json::json!({ "filePath": input.config.file_path.trim() }).to_string()
        } else {
            "{}".to_owned()
        };

        let record = ConnectionRecord {
            id: id.clone(),
            workspace_id: workspace_id.to_owned(),
            name: validated.name,
            engine: input.config.engine,
            host: input.config.host.trim().to_owned(),
            port: input.config.effective_port(),
            database_name: input.config.database.trim().to_owned(),
            username: input.config.username.trim().to_owned(),
            credential_ref: credential_ref.clone(),
            environment: input.environment,
            color: validated.color,
            description: validated.description,
            ssl_mode: input.config.ssl_mode,
            read_only: input.config.read_only,
            connection_timeout_ms: input.config.connection_timeout_ms,
            query_timeout_ms: input.config.query_timeout_ms,
            configuration_json,
            last_connected_at: existing
                .as_ref()
                .and_then(|record| record.last_connected_at.clone()),
            created_at: existing
                .as_ref()
                .map(|record| record.created_at.clone())
                .unwrap_or_else(|| now.clone()),
            updated_at: now,
        };

        let write = if existing.is_some() {
            repository::update(self.storage.pool(), &record).await
        } else {
            repository::insert(self.storage.pool(), &record).await
        };

        if write.is_err() && stored_new_secret {
            let _ = self.credentials.delete(&reference).await;
        }
        write?;

        let status = self.sessions.status(&id).await;
        Ok(record.profile(status))
    }

    pub async fn duplicate(&self, workspace_id: &str, id: &str) -> AppResult<ConnectionProfile> {
        let source = repository::get(self.storage.pool(), workspace_id, id).await?;
        let id = uuid::Uuid::new_v4().to_string();
        let name: String = format!("{} copy", source.name).chars().take(100).collect();
        let now = chrono::Utc::now().to_rfc3339();
        let record = ConnectionRecord {
            id: id.clone(),
            name,
            credential_ref: None,
            last_connected_at: None,
            created_at: now.clone(),
            updated_at: now,
            ..source
        };
        repository::insert(self.storage.pool(), &record).await?;
        Ok(record.profile(SessionStatus::Disconnected))
    }

    pub async fn delete(&self, workspace_id: &str, id: &str) -> AppResult<()> {
        let record = repository::get(self.storage.pool(), workspace_id, id).await?;
        if self.sessions.status(id).await == SessionStatus::Connected {
            let _ = self.sessions.disconnect(workspace_id, id).await;
        }
        let _ = repository::close_open_history(self.storage.pool(), id).await;
        if let Some(reference) = record.credential_ref {
            let _ = self.credentials.delete(&reference).await;
        }
        self.credentials.forget_session(id).await;
        repository::delete(self.storage.pool(), workspace_id, id).await
    }

    pub async fn test(
        &self,
        workspace_id: &str,
        mut input: TestConnectionInput,
    ) -> AppResult<TestConnectionResult> {
        validation::validate_config(&input.config)?;
        let adapter = self.registry.adapter(input.config.engine)?;

        let password = match input.password.take() {
            Some(password) if !password.is_empty() => Zeroizing::new(password),
            Some(_) => Zeroizing::new(String::new()),
            None => match input.id.as_deref() {
                Some(id) => {
                    let record = repository::get(self.storage.pool(), workspace_id, id).await?;
                    self.password_for(&record).await?
                }
                None => Zeroizing::new(String::new()),
            },
        };

        match adapter.test(&input.config, &password).await {
            Ok(result) => Ok(result),
            Err(error) => Ok(TestConnectionResult::failure(input.config.engine, error)),
        }
    }

    pub async fn connect(&self, workspace_id: &str, id: &str) -> AppResult<SessionInfo> {
        let record = repository::get(self.storage.pool(), workspace_id, id).await?;
        let password = self.password_for(&record).await?;
        match self
            .sessions
            .connect(
                workspace_id,
                &record.id,
                record.engine,
                &password,
                &record.config(),
            )
            .await
        {
            Ok(info) => {
                let _ = repository::open_history(self.storage.pool(), workspace_id, id).await;
                let _ = repository::set_last_connected(
                    self.storage.pool(),
                    id,
                    &chrono::Utc::now().to_rfc3339(),
                )
                .await;
                Ok(info)
            }
            Err(error) => {
                let _ = repository::failed_history(
                    self.storage.pool(),
                    workspace_id,
                    id,
                    error.code.as_str(),
                )
                .await;
                Err(error)
            }
        }
    }

    pub async fn disconnect(&self, workspace_id: &str, id: &str) -> AppResult<SessionInfo> {
        let info = self.sessions.disconnect(workspace_id, id).await?;
        let _ = repository::close_open_history(self.storage.pool(), id).await;
        Ok(info)
    }

    pub async fn status(&self, workspace_id: &str, id: &str) -> AppResult<SessionStatus> {
        repository::get(self.storage.pool(), workspace_id, id).await?;
        Ok(self.sessions.status(id).await)
    }

    pub async fn active_sessions(&self, workspace_id: &str) -> AppResult<Vec<SessionInfo>> {
        Ok(self.sessions.list(workspace_id).await)
    }

    pub async fn recent(
        &self,
        workspace_id: &str,
        limit: u32,
    ) -> AppResult<Vec<ConnectionHistoryEntry>> {
        repository::recent_history(self.storage.pool(), workspace_id, limit).await
    }

    pub async fn target(
        &self,
        workspace_id: &str,
        id: &str,
        database: Option<String>,
    ) -> AppResult<Target> {
        let record = repository::get(self.storage.pool(), workspace_id, id).await?;
        let mut config = record.config();
        if let Some(database) = database.filter(|database| !database.is_empty()) {
            config.database = database;
        }
        let password = self.password_for(&record).await?;
        Ok(Target { config, password })
    }

    pub async fn credentials_available(&self) -> bool {
        self.credentials.available().await
    }

    pub async fn shutdown(&self) {
        self.sessions.shutdown().await;
    }

    async fn password_for(&self, record: &ConnectionRecord) -> AppResult<Zeroizing<String>> {
        match self
            .credentials
            .resolve(&record.id, record.credential_ref.as_deref())
            .await
        {
            Ok(password) => Ok(password),
            Err(error) if error.code == ErrorCode::CredentialNotFound => {
                Ok(Zeroizing::new(String::new()))
            }
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::model::{ConnectionConfig, Environment, SslMode};
    use crate::security::credentials::MemoryCredentialStore;

    fn target() -> Option<(ConnectionConfig, String)> {
        let url = std::env::var("ROWBEACON_POSTGRES_URL").ok()?;
        let parsed = validation::parse_connection_url(&url).ok()?;
        let mut config = parsed.config;
        if matches!(config.ssl_mode, SslMode::VerifyCa | SslMode::VerifyFull) {
            config.ssl_mode = SslMode::Prefer;
        }
        Some((config, parsed.password.unwrap_or_default()))
    }

    async fn service() -> (tempfile::TempDir, ConnectionService, String) {
        let directory = tempfile::tempdir().unwrap();
        let storage = Arc::new(
            Storage::open(&directory.path().join("rowbeacon.db"))
                .await
                .unwrap(),
        );
        let workspace = crate::features::workspaces::repository::ensure_default(storage.pool())
            .await
            .unwrap();
        let credentials = Arc::new(CredentialManager::new(Arc::new(
            MemoryCredentialStore::default(),
        )));
        let registry = Arc::new(EngineRegistry::new());
        let sessions = Arc::new(SessionManager::new(Arc::clone(&registry)));
        let service = ConnectionService::new(storage, credentials, registry, sessions);
        (directory, service, workspace.id)
    }

    fn input(config: ConnectionConfig, password: String) -> ConnectionInput {
        ConnectionInput {
            id: None,
            workspace_id: None,
            name: "Primary".into(),
            environment: Environment::Development,
            config,
            color: Some("#10B981".into()),
            description: Some("Integration test".into()),
            password: Some(password),
            remember_password: true,
        }
    }

    #[tokio::test]
    async fn saves_tests_connects_and_disconnects_a_real_database() {
        let Some((config, password)) = target() else {
            eprintln!("skipping: set ROWBEACON_POSTGRES_URL to run PostgreSQL tests");
            return;
        };
        let (_directory, service, workspace_id) = service().await;

        let saved = service
            .save(&workspace_id, input(config, password))
            .await
            .expect("save should succeed");
        assert!(saved.has_saved_password);
        assert_eq!(saved.session_status, SessionStatus::Disconnected);

        let tested = service
            .test(
                &workspace_id,
                TestConnectionInput {
                    id: Some(saved.id.clone()),
                    config: saved.config.clone(),
                    password: None,
                },
            )
            .await
            .unwrap();
        assert!(tested.success, "{:?}", tested.error);

        let session = service.connect(&workspace_id, &saved.id).await.unwrap();
        assert_eq!(session.status, SessionStatus::Connected);
        assert_eq!(
            service.active_sessions(&workspace_id).await.unwrap().len(),
            1
        );

        let disconnected = service.disconnect(&workspace_id, &saved.id).await.unwrap();
        assert_eq!(disconnected.status, SessionStatus::Disconnected);
        assert!(
            service
                .active_sessions(&workspace_id)
                .await
                .unwrap()
                .is_empty()
        );

        let profiles = service.profiles(&workspace_id).await.unwrap();
        assert_eq!(profiles.len(), 1);
        assert!(profiles[0].last_connected_at.is_some());
        let history = service.recent(&workspace_id, 10).await.unwrap();
        assert!(history.iter().any(|entry| entry.status == "disconnected"));
    }
}
