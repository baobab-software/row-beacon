use super::model::{DbResult, Engine, Profile, ProfileInput, Target, TestInput};
use sqlx::{SqlitePool, sqlite::SqliteConnectOptions};
use std::{collections::HashMap, path::Path};
use tokio::sync::{Mutex, OnceCell};
use uuid::Uuid;
use zeroize::Zeroizing;

const STORAGE_ERROR: &str = "RowBeacon could not read or save workspace data.";
const CREDENTIAL_ERROR: &str = "The system credential store is unavailable. Unlock it or clear Save password to use the password for this session.";
const MISSING_PROFILE: &str = "This connection no longer exists.";

#[derive(Default)]
pub struct Store {
    pool: OnceCell<SqlitePool>,
    // Serialize profile updates and matching password changes.
    changes: Mutex<HashMap<String, Zeroizing<String>>>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceData {
    pub connections: Vec<Profile>,
    pub query_history: Vec<Activity>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    executed_at: String,
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn profile_from_json(json: &str) -> DbResult<Profile> {
    serde_json::from_str(json).map_err(|_| STORAGE_ERROR.into())
}

async fn password_read(key: String) -> DbResult<Zeroizing<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            let entry = keyring::Entry::new("com.baobab-software.row-beacon", &key)
                .map_err(|_| CREDENTIAL_ERROR)?;
            entry.get_password().map(Zeroizing::new).map_err(|error| {
                if matches!(error, keyring::Error::NoEntry) {
                    "The saved password is missing. Edit the connection to enter it again."
                } else {
                    CREDENTIAL_ERROR
                }
            })
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = key;
            Err(CREDENTIAL_ERROR)
        }
    })
    .await
    .map_err(|_| CREDENTIAL_ERROR)?
    .map_err(Into::into)
}

async fn password_write(key: String, password: Option<Zeroizing<String>>) -> DbResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        {
            let entry = keyring::Entry::new("com.baobab-software.row-beacon", &key)
                .map_err(|_| CREDENTIAL_ERROR)?;
            match password {
                Some(password) => entry.set_password(&password).map_err(|_| CREDENTIAL_ERROR),
                None => match entry.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                    Err(_) => Err(CREDENTIAL_ERROR),
                },
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = (key, password);
            Err(CREDENTIAL_ERROR)
        }
    })
    .await
    .map_err(|_| CREDENTIAL_ERROR)?
    .map_err(Into::into)
}

impl Store {
    pub async fn initialize(&self, directory: &Path) -> DbResult<()> {
        self.pool
            .get_or_try_init(|| async {
                let pool = SqlitePool::connect_with(
                    SqliteConnectOptions::new()
                        .filename(directory.join("workspace.sqlite"))
                        .create_if_missing(true),
                )
                .await
                .map_err(|_| STORAGE_ERROR)?;
                sqlx::raw_sql(
                    "CREATE TABLE IF NOT EXISTS profiles (
                        id TEXT PRIMARY KEY, data TEXT NOT NULL, secret_key TEXT
                     );
                     CREATE TABLE IF NOT EXISTS query_activity (executed_at TEXT NOT NULL);",
                )
                .execute(&pool)
                .await
                .map_err(|_| STORAGE_ERROR)?;
                Ok::<_, String>(pool)
            })
            .await?;
        Ok(())
    }

    fn pool(&self) -> DbResult<&SqlitePool> {
        self.pool.get().ok_or_else(|| STORAGE_ERROR.into())
    }

    async fn profile(&self, id: &str) -> DbResult<(Profile, Option<String>)> {
        let (json, key) = sqlx::query_as::<_, (String, Option<String>)>(
            "SELECT data, secret_key FROM profiles WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(self.pool()?)
        .await
        .map_err(|_| STORAGE_ERROR)?
        .ok_or(MISSING_PROFILE)?;
        Ok((profile_from_json(&json)?, key))
    }

    pub async fn workspace(&self) -> DbResult<WorkspaceData> {
        let pool = self.pool()?;
        let data: Vec<String> = sqlx::query_scalar("SELECT data FROM profiles")
            .fetch_all(pool)
            .await
            .map_err(|_| STORAGE_ERROR)?;
        let connections = data
            .iter()
            .map(|json| profile_from_json(json))
            .collect::<DbResult<_>>()?;
        let timestamps: Vec<String> = sqlx::query_scalar(
            "SELECT executed_at FROM query_activity WHERE executed_at >= ? ORDER BY executed_at DESC",
        )
        .bind((chrono::Utc::now() - chrono::Duration::days(35)).to_rfc3339())
        .fetch_all(pool)
        .await
        .map_err(|_| STORAGE_ERROR)?;
        let query_history = timestamps
            .into_iter()
            .map(|executed_at| Activity { executed_at })
            .collect();
        Ok(WorkspaceData {
            connections,
            query_history,
        })
    }

    pub async fn save(&self, mut input: ProfileInput) -> DbResult<Profile> {
        let supplied = input.password.take().map(Zeroizing::new);
        input.config.validate()?;
        if input.name.trim().is_empty() || input.name.chars().count() > 100 {
            return Err("Enter a connection name between 1 and 100 characters.".into());
        }
        let mut passwords = self.changes.lock().await;
        let prior = match &input.id {
            Some(id) => Some(self.profile(id).await?),
            None => None,
        };
        let id = input.id.unwrap_or_else(|| Uuid::new_v4().to_string());
        let old_key = prior.as_ref().and_then(|(_, key)| key.clone());
        if input.config.engine != Engine::Sqlite
            && supplied.is_none()
            && prior
                .as_ref()
                .is_some_and(|(profile, _)| !input.config.same_endpoint(&profile.config))
        {
            return Err(
                "Enter the password again when changing the host, username, port or TLS settings."
                    .into(),
            );
        }
        let (key, session_password) = if input.config.engine == Engine::Sqlite {
            (None, None)
        } else if let Some(password) = supplied {
            if password.is_empty() {
                (None, None)
            } else if input.remember_password {
                let key = Uuid::new_v4().to_string();
                password_write(key.clone(), Some(password)).await?;
                (Some(key), None)
            } else {
                (None, Some(password))
            }
        } else if input.remember_password {
            if let Some(password) = passwords.get(&id) {
                let key = Uuid::new_v4().to_string();
                password_write(key.clone(), Some(password.clone())).await?;
                (Some(key), None)
            } else {
                (old_key.clone(), None)
            }
        } else if let Some(key) = &old_key {
            (None, Some(password_read(key.clone()).await?))
        } else {
            (None, passwords.get(&id).cloned())
        };

        let profile = Profile {
            id: id.clone(),
            name: input.name.trim().into(),
            environment: input.environment,
            config: input.config,
            created_at: prior
                .as_ref()
                .map(|(profile, _)| profile.created_at.clone())
                .unwrap_or_else(now),
            last_used_at: prior.and_then(|(profile, _)| profile.last_used_at),
            has_saved_password: key.is_some(),
        };
        let json = serde_json::to_string(&profile).map_err(|_| STORAGE_ERROR)?;
        let result = sqlx::query(
            "INSERT INTO profiles (id, data, secret_key) VALUES (?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET data = excluded.data, secret_key = excluded.secret_key",
        )
        .bind(&id)
        .bind(json)
        .bind(&key)
        .execute(self.pool()?)
        .await;
        if result.is_err() {
            if let Some(key) = key.filter(|key| Some(key) != old_key.as_ref()) {
                let _ = password_write(key, None).await;
            }
            return Err(STORAGE_ERROR.into());
        }
        passwords.remove(&id);
        if let Some(password) = session_password {
            passwords.insert(id, password);
        }
        if let Some(old_key) = old_key.filter(|old_key| Some(old_key) != key.as_ref()) {
            let _ = password_write(old_key, None).await;
        }
        Ok(profile)
    }

    pub async fn remove(&self, id: &str) -> DbResult<()> {
        let mut passwords = self.changes.lock().await;
        let (_, key) = self.profile(id).await?;
        let pool = self.pool()?;
        // Keep the original profile usable if clearing its credential fails.
        let mut transaction = pool.begin().await.map_err(|_| STORAGE_ERROR)?;
        sqlx::query("DELETE FROM profiles WHERE id = ?")
            .bind(id)
            .execute(&mut *transaction)
            .await
            .map_err(|_| STORAGE_ERROR)?;
        if let Some(key) = key {
            password_write(key, None).await?;
        }
        transaction.commit().await.map_err(|_| STORAGE_ERROR)?;
        passwords.remove(id);
        Ok(())
    }

    pub async fn target(&self, id: &str, database: Option<String>) -> DbResult<Target> {
        let passwords = self.changes.lock().await;
        let (profile, key) = self.profile(id).await?;
        let mut config = profile.config;
        if let Some(database) = database {
            config.database = database;
        }
        let password = match (passwords.get(id), key) {
            (Some(password), _) => password.clone(),
            (_, Some(key)) => password_read(key).await?,
            _ => Zeroizing::new(String::new()),
        };
        Ok(Target { config, password })
    }

    pub async fn test_target(&self, mut input: TestInput) -> DbResult<Target> {
        let supplied = input.password.take().map(Zeroizing::new);
        input.config.validate()?;
        let password = match (supplied, input.id) {
            (Some(password), _) => password,
            (_, Some(id)) if input.config.engine != Engine::Sqlite => {
                let saved = self.target(&id, None).await?;
                if !input.config.same_endpoint(&saved.config) {
                    return Err(
                        "Enter the password again for the updated connection settings.".into(),
                    );
                }
                saved.password
            }
            _ => Zeroizing::new(String::new()),
        };
        Ok(Target {
            config: input.config,
            password,
        })
    }

    pub async fn mark_used(&self, id: &str, query: bool) -> DbResult<()> {
        let _passwords = self.changes.lock().await;
        let (mut profile, _) = self.profile(id).await?;
        let timestamp = now();
        profile.last_used_at = Some(timestamp.clone());
        let data = serde_json::to_string(&profile).map_err(|_| STORAGE_ERROR)?;
        let mut transaction = self.pool()?.begin().await.map_err(|_| STORAGE_ERROR)?;
        sqlx::query("UPDATE profiles SET data = ? WHERE id = ?")
            .bind(data)
            .bind(id)
            .execute(&mut *transaction)
            .await
            .map_err(|_| STORAGE_ERROR)?;
        if query {
            sqlx::query("INSERT INTO query_activity (executed_at) VALUES (?)")
                .bind(timestamp)
                .execute(&mut *transaction)
                .await
                .map_err(|_| STORAGE_ERROR)?;
        }
        transaction.commit().await.map_err(|_| STORAGE_ERROR)?;
        Ok(())
    }
}
