use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::adapter::DatabaseConnection;
use crate::database::model::Engine;
use crate::database::registry::EngineRegistry;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
    Error,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub session_id: String,
    pub connection_id: String,
    pub workspace_id: String,
    pub engine: Engine,
    pub connected_at: String,
    pub last_activity_at: String,
    pub status: SessionStatus,
    pub server_version: Option<String>,
    pub database_name: Option<String>,
    pub capabilities: Option<crate::database::capabilities::EngineCapabilities>,
}

struct Session {
    info: RwLock<SessionInfo>,
    connection: Mutex<Option<Arc<dyn DatabaseConnection>>>,
}

impl Session {
    async fn info(&self) -> SessionInfo {
        self.info.read().await.clone()
    }

    async fn set_status(&self, status: SessionStatus) {
        self.info.write().await.status = status;
    }

    async fn close(&self) -> AppResult<()> {
        let mut connection = self.connection.lock().await;
        if let Some(connection) = connection.as_mut() {
            connection.close().await?;
        }
        connection.take();
        Ok(())
    }
}

/// The single source of truth for live connection state.
///
/// Sessions are keyed by connection profile id, so one profile can have at most
/// one live session at a time while different profiles connect independently.
pub struct SessionManager {
    registry: Arc<EngineRegistry>,
    sessions: RwLock<HashMap<String, Arc<Session>>>,
    starting: Mutex<HashSet<String>>,
}

impl SessionManager {
    pub fn new(registry: Arc<EngineRegistry>) -> Self {
        Self {
            registry,
            sessions: RwLock::new(HashMap::new()),
            starting: Mutex::new(HashSet::new()),
        }
    }

    pub async fn connect(
        &self,
        workspace_id: &str,
        connection_id: &str,
        engine: Engine,
        password: &str,
        config: &crate::database::model::ConnectionConfig,
    ) -> AppResult<SessionInfo> {
        {
            let mut starting = self.starting.lock().await;
            if self.sessions.read().await.contains_key(connection_id)
                || !starting.insert(connection_id.to_owned())
            {
                return Err(AppError::new(
                    ErrorCode::SessionAlreadyExists,
                    "This connection is already being opened.",
                ));
            }
        }

        let result = async {
            let adapter = self.registry.adapter(engine)?;
            let connection = adapter.connect(config, password).await?;
            let server = connection.server_info().clone();
            let timestamp = chrono::Utc::now().to_rfc3339();
            Ok::<_, AppError>(Arc::new(Session {
                info: RwLock::new(SessionInfo {
                    session_id: uuid::Uuid::new_v4().to_string(),
                    connection_id: connection_id.to_owned(),
                    workspace_id: workspace_id.to_owned(),
                    engine,
                    connected_at: timestamp.clone(),
                    last_activity_at: timestamp,
                    status: SessionStatus::Connected,
                    server_version: Some(server.server_version),
                    database_name: Some(server.database_name),
                    capabilities: Some(connection.capabilities()),
                }),
                connection: Mutex::new(Some(connection)),
            }))
        }
        .await;

        let result = match result {
            Ok(session) => {
                let info = session.info().await;
                self.sessions
                    .write()
                    .await
                    .insert(connection_id.to_owned(), session);
                Ok(info)
            }
            Err(error) => Err(error),
        };
        self.starting.lock().await.remove(connection_id);
        result
    }

    pub async fn connection(
        &self,
        workspace_id: &str,
        id: &str,
    ) -> AppResult<Arc<dyn DatabaseConnection>> {
        let session = self.sessions.read().await.get(id).cloned().ok_or_else(|| {
            AppError::new(
                ErrorCode::SessionNotFound,
                "Connect to this database to continue.",
            )
        })?;
        let info = session.info().await;
        if info.workspace_id != workspace_id {
            return Err(AppError::connection_not_found());
        }
        if info.status != SessionStatus::Connected {
            return Err(AppError::new(
                ErrorCode::ConnectionLost,
                "The connection is closing.",
            ));
        }
        let connection = session.connection.lock().await.clone().ok_or_else(|| {
            AppError::new(
                ErrorCode::ConnectionLost,
                "This connection is no longer open.",
            )
        })?;
        self.touch(id).await;
        Ok(connection)
    }

    pub async fn disconnect(
        &self,
        workspace_id: &str,
        connection_id: &str,
    ) -> AppResult<SessionInfo> {
        let (session, mut info) = {
            let sessions = self.sessions.write().await;
            let session = sessions.get(connection_id).cloned().ok_or_else(|| {
                AppError::new(
                    ErrorCode::SessionNotFound,
                    "This connection is not currently open.",
                )
            })?;
            let info = session.info().await;
            if info.workspace_id != workspace_id {
                return Err(AppError::connection_not_found());
            }
            if info.status == SessionStatus::Disconnecting {
                return Err(AppError::validation("The connection is already closing."));
            }
            session.set_status(SessionStatus::Disconnecting).await;
            (session, info)
        };
        let closed = session.close().await;
        self.sessions.write().await.remove(connection_id);
        info.status = if closed.is_ok() {
            SessionStatus::Disconnected
        } else {
            SessionStatus::Error
        };
        info.last_activity_at = chrono::Utc::now().to_rfc3339();
        closed?;
        Ok(info)
    }

    #[allow(dead_code)]
    pub async fn disconnect_session(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> AppResult<SessionInfo> {
        let connection_id = {
            let sessions = self.sessions.read().await;
            let mut found = None;
            for (id, session) in sessions.iter() {
                if session.info.read().await.session_id == session_id {
                    found = Some(id.clone());
                    break;
                }
            }
            found
        };
        match connection_id {
            Some(connection_id) => self.disconnect(workspace_id, &connection_id).await,
            None => Err(AppError::new(
                ErrorCode::SessionNotFound,
                "That session is not currently open.",
            )),
        }
    }

    pub async fn status(&self, connection_id: &str) -> SessionStatus {
        if self.starting.lock().await.contains(connection_id) {
            return SessionStatus::Connecting;
        }
        match self.sessions.read().await.get(connection_id) {
            Some(session) => session.info().await.status,
            None => SessionStatus::Disconnected,
        }
    }

    pub async fn statuses(&self, connection_ids: &[String]) -> HashMap<String, SessionStatus> {
        let starting = self.starting.lock().await;
        let sessions = self.sessions.read().await;
        let mut statuses = HashMap::with_capacity(connection_ids.len());
        for id in connection_ids {
            let status = if starting.contains(id) {
                SessionStatus::Connecting
            } else if let Some(session) = sessions.get(id) {
                session.info.read().await.status
            } else {
                SessionStatus::Disconnected
            };
            statuses.insert(id.clone(), status);
        }
        statuses
    }

    pub async fn list(&self, workspace_id: &str) -> Vec<SessionInfo> {
        let sessions = self.sessions.read().await;
        let mut infos = Vec::with_capacity(sessions.len());
        for session in sessions.values() {
            let info = session.info().await;
            if info.workspace_id == workspace_id {
                infos.push(info);
            }
        }
        infos.sort_by(|a, b| b.connected_at.cmp(&a.connected_at));
        infos
    }

    #[allow(dead_code)]
    pub async fn touch(&self, connection_id: &str) {
        if let Some(session) = self.sessions.read().await.get(connection_id) {
            session.info.write().await.last_activity_at = chrono::Utc::now().to_rfc3339();
        }
    }

    pub async fn shutdown(&self) {
        let sessions = {
            let mut sessions = self.sessions.write().await;
            std::mem::take(&mut *sessions)
        };
        for session in sessions.values() {
            session.set_status(SessionStatus::Disconnecting).await;
            let _ = session.close().await;
        }
    }
}
