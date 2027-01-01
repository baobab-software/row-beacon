use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::adapter::TestConnectionResult;
use crate::database::capabilities::EngineDefinition;
use crate::database::model::Engine;
use crate::database::registry::EngineRegistry;
use crate::database::session_manager::{SessionInfo, SessionManager, SessionStatus};
use crate::features::connections::models::{
    ConnectionHistoryEntry, ConnectionInput, ConnectionProfile, ConnectionRecord,
    TestConnectionInput,
};
use crate::features::connections::{repository, validation};
use crate::security::credentials::{CredentialManager, credential_reference};
use crate::storage::Storage;
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use tokio::sync::{Mutex, OwnedMutexGuard};
use zeroize::Zeroizing;

pub struct ConnectionService {
    storage: Arc<Storage>,
    credentials: Arc<CredentialManager>,
    registry: Arc<EngineRegistry>,
    sessions: Arc<SessionManager>,
    profile_locks: Mutex<HashMap<String, Weak<Mutex<()>>>>,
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
            profile_locks: Mutex::default(),
        }
    }

    async fn lock_profile(&self, id: &str) -> OwnedMutexGuard<()> {
        let lock = {
            let mut locks = self.profile_locks.lock().await;
            locks.retain(|_, lock| lock.strong_count() > 0);
            let slot = locks.entry(id.to_owned()).or_default();
            slot.upgrade().unwrap_or_else(|| {
                let lock = Arc::new(Mutex::new(()));
                *slot = Arc::downgrade(&lock);
                lock
            })
        };
        lock.lock_owned().await
    }

    pub fn engine_definition(&self, engine: Engine) -> EngineDefinition {
        self.registry.definition(engine)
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
        let adapter = self.registry.adapter(input.config.engine)?;

        if input.environment == crate::database::model::Environment::Production {
            input.config.read_only = true;
        }
        if input.config.read_only && !adapter.capabilities().supports_read_only_sessions {
            return Err(AppError::validation(
                "This database engine cannot enforce read-only sessions.",
            ));
        }
        let validated = validation::validate_profile(
            &input.name,
            input.environment,
            &input.config,
            input.color.as_deref(),
            input.description.as_deref(),
        )?;

        adapter.validate(&input.config)?;

        let id = input
            .id
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let _guard = self.lock_profile(&id).await;
        let existing = if input.id.is_some() {
            Some(repository::get(self.storage.pool(), workspace_id, &id).await?)
        } else {
            None
        };
        if let Some(record) = &existing
            && (!record.config().same_endpoint(&input.config)
                || input.password.is_some()
                || record.credential_ref.is_some() != input.remember_password)
            && self.sessions.status(&id).await == SessionStatus::Connected
        {
            self.disconnect_inner(workspace_id, &id).await?;
        }
        let reference = credential_reference(workspace_id, &id);
        let existing_ref = existing
            .as_ref()
            .and_then(|record| record.credential_ref.clone());
        let supplied = input.password.take().map(Zeroizing::new);
        let session_before = self.credentials.session_password(&id).await;
        let mut credential_ref = existing_ref.clone();
        let mut new_session = None;
        let mut replace_session = false;
        let mut previous_secret = None;
        let mut stored = false;
        if input.remember_password {
            let candidate = supplied.as_ref().or_else(|| {
                if existing_ref.is_none() {
                    session_before.as_ref()
                } else {
                    None
                }
            });
            if let Some(password) = candidate {
                replace_session = true;
                if password.is_empty() {
                    credential_ref = None;
                } else {
                    if let Some(reference) = &existing_ref {
                        match self.credentials.resolve(&id, Some(reference)).await {
                            Ok(secret) => previous_secret = Some(secret),
                            Err(error) if error.code == ErrorCode::CredentialNotFound => {}
                            Err(error) => return Err(error),
                        }
                    }
                    if !self.credentials.available().await {
                        return Err(AppError::credential_unavailable());
                    }
                    self.credentials.store(&reference, password).await?;
                    credential_ref = Some(reference.clone());
                    stored = true;
                }
            }
        } else {
            credential_ref = None;
            if let Some(password) = supplied {
                replace_session = true;
                new_session = (!password.is_empty()).then_some(password);
            }
        }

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

        if let Err(error) = write {
            if stored {
                let restored = if let Some(secret) = previous_secret {
                    self.credentials.store(&reference, &secret).await
                } else {
                    self.credentials.delete(&reference).await
                };
                if restored.is_err() {
                    tracing::warn!("could not restore the credential after a failed profile write");
                }
            }
            return Err(error);
        }
        if let Some(previous) = existing_ref
            && credential_ref.is_none()
            && self.credentials.delete(&previous).await.is_err()
        {
            tracing::warn!(
                "could not remove the unused credential from the operating-system store"
            );
        }
        if replace_session {
            self.credentials.forget_session(&id).await;
            if let Some(password) = new_session {
                self.credentials.remember_for_session(&id, password).await;
            }
        }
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
        let _guard = self.lock_profile(id).await;
        let record = repository::get(self.storage.pool(), workspace_id, id).await?;
        if self.sessions.status(id).await == SessionStatus::Connected {
            self.disconnect_inner(workspace_id, id).await?;
        }
        repository::delete(self.storage.pool(), workspace_id, id).await?;
        if let Some(reference) = record.credential_ref {
            let _ = self.credentials.delete(&reference).await;
        }
        self.credentials.forget_session(id).await;
        Ok(())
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
        let _guard = self.lock_profile(id).await;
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
        let _guard = self.lock_profile(id).await;
        self.disconnect_inner(workspace_id, id).await
    }

    async fn disconnect_inner(&self, workspace_id: &str, id: &str) -> AppResult<SessionInfo> {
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

    pub async fn live_connection(
        &self,
        workspace_id: &str,
        id: &str,
    ) -> AppResult<Arc<dyn crate::database::adapter::DatabaseConnection>> {
        self.sessions.connection(workspace_id, id).await
    }

    pub async fn history_sql(&self, workspace_id: &str, id: &str, sql: &str) -> String {
        if sql.len() > 4096 {
            return "[SQL withheld because it exceeds the history text limit]".to_owned();
        }
        let lower = sql.to_ascii_lowercase();
        if lower.contains("password")
            || lower.contains("://")
            || lower.contains("conninfo")
            || lower.contains("dblink")
            || lower.contains("user mapping")
            || lower.contains("create subscription")
        {
            return "[SQL withheld because it may contain credentials]".to_owned();
        }
        let secret = async {
            let record = repository::get(self.storage.pool(), workspace_id, id).await?;
            self.password_for(&record).await
        }
        .await;
        if let Ok(secret) = secret {
            let safe = crate::security::redaction::redact_secret(sql, &secret.replace("'", "''"));
            crate::security::redaction::redact_secret(&safe, secret.as_str())
        } else {
            "[SQL withheld because credentials could not be checked]".to_owned()
        }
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
    async fn making_an_active_profile_production_requires_a_read_only_reconnect() {
        let Some((config, password)) = target() else {
            return;
        };
        let (_directory, service, workspace) = service().await;
        let mut edited = input(config, password);
        let saved = service.save(&workspace, edited.clone()).await.unwrap();
        service.connect(&workspace, &saved.id).await.unwrap();

        edited.id = Some(saved.id.clone());
        edited.environment = Environment::Production;
        edited.password = None;
        let production = service.save(&workspace, edited).await.unwrap();
        assert!(production.config.read_only);
        assert_eq!(production.session_status, SessionStatus::Disconnected);
        service.connect(&workspace, &saved.id).await.unwrap();
        let connection = service
            .live_connection(&workspace, &saved.id)
            .await
            .unwrap();
        let output = connection
            .execute(crate::database::query::QueryRequest {
                execution_id: uuid::Uuid::new_v4().to_string(),
                database: None,
                schema: None,
                sql: "SHOW transaction_read_only".to_owned(),
                explain: false,
                max_rows: None,
                timeout_ms: None,
            })
            .await
            .unwrap();
        assert_eq!(output.rows[0][0].to_plain_text().as_deref(), Some("on"));
        service.disconnect(&workspace, &saved.id).await.unwrap();
    }

    #[tokio::test]
    async fn mariadb_profile_can_be_edited_and_reconnected_with_saved_credentials() {
        let Ok(url) = std::env::var("ROWBEACON_MARIADB_URL") else {
            return;
        };
        let parsed = validation::parse_connection_url(&url).unwrap();
        let (_directory, service, workspace) = service().await;
        let mut edited = input(parsed.config, parsed.password.unwrap());
        let saved = service.save(&workspace, edited.clone()).await.unwrap();
        assert_eq!(saved.config.engine, crate::database::model::Engine::Mariadb);
        assert!(saved.has_saved_password);
        let tested = service
            .test(
                &workspace,
                TestConnectionInput {
                    id: Some(saved.id.clone()),
                    config: saved.config,
                    password: None,
                },
            )
            .await
            .unwrap();
        assert!(tested.success);
        let first = service.connect(&workspace, &saved.id).await.unwrap();

        edited.id = Some(saved.id.clone());
        edited.name = "MariaDB edited".into();
        edited.password = None;
        let updated = service.save(&workspace, edited).await.unwrap();
        assert_eq!(updated.name, "MariaDB edited");
        service.disconnect(&workspace, &saved.id).await.unwrap();
        let second = service.connect(&workspace, &saved.id).await.unwrap();
        assert_ne!(first.session_id, second.session_id);
        let connection = service
            .live_connection(&workspace, &saved.id)
            .await
            .unwrap();
        assert_eq!(
            connection.dialect(),
            crate::database::query::SqlDialect::Mariadb
        );
        service.disconnect(&workspace, &saved.id).await.unwrap();
        assert!(
            service
                .active_sessions(&workspace)
                .await
                .unwrap()
                .is_empty()
        );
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
