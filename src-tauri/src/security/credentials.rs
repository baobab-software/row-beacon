use crate::core::errors::{AppError, AppResult, ErrorCode};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use zeroize::Zeroizing;

/// Operating-system credential storage abstraction.
///
/// Implementations are synchronous because the underlying platform APIs are
/// blocking; async callers run them on a blocking task.
pub trait CredentialStore: Send + Sync + 'static {
    fn store(&self, reference: &str, secret: &str) -> AppResult<()>;
    fn retrieve(&self, reference: &str) -> AppResult<String>;
    fn delete(&self, reference: &str) -> AppResult<()>;
    /// Whether the backing store can be written to right now.
    fn probe(&self) -> bool;
}

/// Build the reference stored in SQLite. The secret itself never leaves the
/// operating-system credential store.
pub fn credential_reference(workspace_id: &str, connection_id: &str) -> String {
    format!("rowbeacon/{workspace_id}/{connection_id}")
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub struct KeyringCredentialStore;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
impl KeyringCredentialStore {
    const SERVICE: &'static str = "RowBeacon";

    fn entry(reference: &str) -> AppResult<keyring::Entry> {
        keyring::Entry::new(Self::SERVICE, reference)
            .map_err(|_| AppError::credential_unavailable())
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
impl CredentialStore for KeyringCredentialStore {
    fn store(&self, reference: &str, secret: &str) -> AppResult<()> {
        Self::entry(reference)?
            .set_password(secret)
            .map_err(|_| AppError::credential_unavailable())
    }

    fn retrieve(&self, reference: &str) -> AppResult<String> {
        Self::entry(reference)?
            .get_password()
            .map_err(|error| match error {
                keyring::Error::NoEntry => AppError::credential_not_found(),
                _ => AppError::credential_unavailable(),
            })
    }

    fn delete(&self, reference: &str) -> AppResult<()> {
        match Self::entry(reference)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(AppError::credential_unavailable()),
        }
    }

    fn probe(&self) -> bool {
        const PROBE: &str = "rowbeacon/__availability_probe__";
        match Self::entry(PROBE).and_then(|entry| {
            entry
                .set_password("probe")
                .map_err(|_| AppError::credential_unavailable())
        }) {
            Ok(()) => {
                let _ = Self::entry(PROBE).and_then(|entry| {
                    entry
                        .delete_credential()
                        .map_err(|_| AppError::credential_unavailable())
                });
                true
            }
            Err(_) => false,
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub struct KeyringCredentialStore;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
impl CredentialStore for KeyringCredentialStore {
    fn store(&self, _reference: &str, _secret: &str) -> AppResult<()> {
        Err(AppError::credential_unavailable())
    }

    fn retrieve(&self, _reference: &str) -> AppResult<String> {
        Err(AppError::credential_unavailable())
    }

    fn delete(&self, _reference: &str) -> AppResult<()> {
        Ok(())
    }

    fn probe(&self) -> bool {
        false
    }
}

/// Test-only provider. Compiled only for unit tests or when the
/// `test-credentials` feature is explicitly enabled; never in release builds.
#[cfg(any(test, feature = "test-credentials"))]
#[allow(dead_code)]
#[derive(Default)]
pub struct MemoryCredentialStore {
    secrets: std::sync::Mutex<HashMap<String, String>>,
}

#[cfg(any(test, feature = "test-credentials"))]
impl CredentialStore for MemoryCredentialStore {
    fn store(&self, reference: &str, secret: &str) -> AppResult<()> {
        self.secrets
            .lock()
            .map_err(|_| AppError::credential_unavailable())?
            .insert(reference.to_owned(), secret.to_owned());
        Ok(())
    }

    fn retrieve(&self, reference: &str) -> AppResult<String> {
        self.secrets
            .lock()
            .map_err(|_| AppError::credential_unavailable())?
            .get(reference)
            .cloned()
            .ok_or_else(AppError::credential_not_found)
    }

    fn delete(&self, reference: &str) -> AppResult<()> {
        self.secrets
            .lock()
            .map_err(|_| AppError::credential_unavailable())?
            .remove(reference);
        Ok(())
    }

    fn probe(&self) -> bool {
        true
    }
}

/// Coordinates the OS store with the in-memory session-only passwords.
pub struct CredentialManager {
    store: Arc<dyn CredentialStore>,
    session: Mutex<HashMap<String, Zeroizing<String>>>,
}

impl CredentialManager {
    pub fn new(store: Arc<dyn CredentialStore>) -> Self {
        Self {
            store,
            session: Mutex::new(HashMap::new()),
        }
    }

    pub async fn available(&self) -> bool {
        let store = Arc::clone(&self.store);
        tauri::async_runtime::spawn_blocking(move || store.probe())
            .await
            .unwrap_or(false)
    }

    pub async fn store(&self, reference: &str, secret: &str) -> AppResult<()> {
        let store = Arc::clone(&self.store);
        let reference = reference.to_owned();
        let secret = Zeroizing::new(secret.to_owned());
        tauri::async_runtime::spawn_blocking(move || store.store(&reference, &secret))
            .await
            .map_err(|_| AppError::credential_unavailable())?
    }

    pub async fn retrieve(&self, reference: &str) -> AppResult<Zeroizing<String>> {
        let store = Arc::clone(&self.store);
        let reference = reference.to_owned();
        tauri::async_runtime::spawn_blocking(move || store.retrieve(&reference))
            .await
            .map_err(|_| AppError::credential_unavailable())?
            .map(Zeroizing::new)
    }

    pub async fn delete(&self, reference: &str) -> AppResult<()> {
        let store = Arc::clone(&self.store);
        let reference = reference.to_owned();
        tauri::async_runtime::spawn_blocking(move || store.delete(&reference))
            .await
            .map_err(|_| AppError::credential_unavailable())?
    }

    /// Keep a password for the lifetime of the process only.
    pub async fn remember_for_session(&self, connection_id: &str, password: Zeroizing<String>) {
        self.session
            .lock()
            .await
            .insert(connection_id.to_owned(), password);
    }

    pub async fn forget_session(&self, connection_id: &str) {
        self.session.lock().await.remove(connection_id);
    }

    pub async fn session_password(&self, connection_id: &str) -> Option<Zeroizing<String>> {
        self.session.lock().await.get(connection_id).cloned()
    }

    /// Resolve the password for an operation without ever persisting it.
    pub async fn resolve(
        &self,
        connection_id: &str,
        credential_ref: Option<&str>,
    ) -> AppResult<Zeroizing<String>> {
        if let Some(password) = self.session_password(connection_id).await {
            return Ok(password);
        }
        match credential_ref {
            Some(reference) => self.retrieve(reference).await,
            None => Err(AppError::new(
                ErrorCode::CredentialNotFound,
                "Enter the database password to connect.",
            )),
        }
    }
}
