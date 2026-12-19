mod client;

use crate::{
    core::{
        errors::{AppError, AppResult, ErrorCode},
        state::{AppState, Services},
    },
    features::{
        evidence::sha256_hex,
        settings::{models::SettingScope, repository},
    },
    security::credentials::CredentialManager,
};
use client::{request, success};
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{Mutex, watch};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

const CLIENT: &str = "row-beacon-desktop";
const ORIGIN: &str = "collaboration.hub.origin";
const PREFERRED_ORIGIN: &str = "collaboration.hub.preferredOrigin";
const GUEST: &str = "collaboration.guest";
const ACTIVE_CREDENTIAL: &str = "collaboration.hub.activeCredential";
const PENDING_REVOCATIONS: &str = "collaboration.hub.pendingRevocations";

#[derive(Default)]
pub struct DesktopHub {
    pending: Mutex<Option<Pending>>,
    auth: Mutex<()>,
    revocations: Mutex<()>,
    revision: AtomicU64,
}
impl DesktopHub {
    async fn cancel(&self) {
        let mut locked = self.pending.lock().await;
        self.revision.fetch_add(1, Ordering::SeqCst);
        *locked = None;
    }

    async fn cancel_attempt(&self, id: Uuid) -> bool {
        let mut locked = self.pending.lock().await;
        if locked.as_ref().is_none_or(|attempt| attempt.id != id) {
            return false;
        }
        self.revision.fetch_add(1, Ordering::SeqCst);
        *locked = None;
        true
    }
}
struct Pending {
    id: Uuid,
    hub: Url,
    verification: Url,
    code: Zeroizing<String>,
    interval: Duration,
    expires: Instant,
    cancel: watch::Sender<()>,
    waiting: bool,
}
#[derive(Deserialize)]
struct Device {
    user_code: String,
    device_code: String,
    verification_uri: String,
    interval: u64,
    expires_in: u64,
}
fn parse_device(status: StatusCode, body: Value) -> AppResult<Device> {
    let code: Device = serde_json::from_value(success(status, body)?)
        .map_err(|_| AppError::validation("The Hub device response is invalid."))?;
    if !(1..=32).contains(&code.user_code.len())
        || !code
            .user_code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        || !(16..=512).contains(&code.device_code.len())
        || !(1..=60).contains(&code.interval)
        || !(1..=1800).contains(&code.expires_in)
    {
        return Err(AppError::validation(
            "The Hub returned unsupported device settings.",
        ));
    }
    Ok(code)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    id: Uuid,
    user_code: String,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct User {
    id: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    github_username: Option<String>,
    #[serde(
        default,
        deserialize_with = "github_avatar",
        skip_serializing_if = "Option::is_none"
    )]
    avatar_url: Option<String>,
}

fn github_avatar<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Ok(
        Option::<String>::deserialize(deserializer)?.filter(|value| {
            Url::parse(value).is_ok_and(|url| {
                url.scheme() == "https"
                    && url.host_str() == Some("avatars.githubusercontent.com")
                    && url.port().is_none()
                    && url.username().is_empty()
                    && url.password().is_none()
            })
        }),
    )
}
#[derive(Deserialize, Serialize)]
struct Team {
    id: String,
    name: String,
    slug: String,
    role: String,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubSession {
    user: User,
    workspaces: Vec<Team>,
    expires_at: String,
}
#[derive(Serialize)]
pub struct HubStatus {
    origin: Option<String>,
    session: Option<HubSession>,
    guest: bool,
    unavailable: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Health {
    service: String,
    api_version: u32,
    auth_provider: String,
}
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct PendingRevocation {
    hub: String,
    credential: String,
    #[serde(default)]
    confirmed: bool,
}

fn origin(raw: &str) -> AppResult<Url> {
    let invalid = || {
        AppError::validation(
            "Enter a Hub HTTPS origin. Loopback HTTP is allowed for local testing.",
        )
    };
    let hub = Url::parse(raw.trim()).map_err(|_| invalid())?;
    let local = matches!(hub.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if (hub.scheme() != "https" && !(hub.scheme() == "http" && local))
        || hub.host_str().is_none()
        || !hub.username().is_empty()
        || hub.password().is_some()
        || hub.path() != "/"
        || hub.query().is_some()
        || hub.fragment().is_some()
    {
        return Err(invalid());
    }
    Ok(hub)
}
fn credential(hub: &Url) -> String {
    format!(
        "rowbeacon/collaboration/{}",
        sha256_hex(hub.as_str().as_bytes())
    )
}
fn generated_credential(hub: &Url) -> String {
    format!("{}/{}", credential(hub), Uuid::new_v4())
}
async fn saved_origin(state: &AppState, key: &str) -> AppResult<Option<Url>> {
    let services = state.services()?;
    repository::get(services.storage.pool(), SettingScope::Application, "", key)
        .await?
        .map(|text| {
            serde_json::from_str::<String>(&text)
                .map_err(|_| AppError::storage())
                .and_then(|url| origin(&url))
        })
        .transpose()
}
async fn session(hub: &Url, token: &str) -> AppResult<Option<HubSession>> {
    let (status, body) = request(hub, "/api/v1/session", Method::GET, Some(token), None).await?;
    if status == StatusCode::UNAUTHORIZED {
        return Ok(None);
    }
    serde_json::from_value(success(status, body)?)
        .map(Some)
        .map_err(|_| AppError::validation("The Hub returned an invalid session."))
}

async fn guest_preference(state: &AppState, guest: bool) -> AppResult<()> {
    repository::set(
        state.services()?.storage.pool(),
        SettingScope::Application,
        "",
        GUEST,
        if guest { "true" } else { "false" },
    )
    .await
}

async fn credential_reference(state: &AppState, hub: &Url) -> AppResult<String> {
    let services = state.services()?;
    let stored = repository::get(
        services.storage.pool(),
        SettingScope::Application,
        "",
        ACTIVE_CREDENTIAL,
    )
    .await?;
    match stored {
        Some(text) => {
            let reference =
                serde_json::from_str::<String>(&text).map_err(|_| AppError::storage())?;
            let prefix = format!("{}/", credential(hub));
            if reference != credential(hub)
                && reference
                    .strip_prefix(&prefix)
                    .is_none_or(|id| Uuid::parse_str(id).is_err())
            {
                return Err(AppError::storage());
            }
            Ok(reference)
        }
        None => Ok(credential(hub)),
    }
}

async fn active_credential_reference(state: &AppState, hub: &Url) -> AppResult<Option<String>> {
    let services = state.services()?;
    if repository::get(
        services.storage.pool(),
        SettingScope::Application,
        "",
        ACTIVE_CREDENTIAL,
    )
    .await?
    .is_some()
    {
        return credential_reference(state, hub).await.map(Some);
    }
    let legacy = credential(hub);
    match services.credentials.retrieve(&legacy).await {
        Ok(_) => Ok(Some(legacy)),
        Err(error) if error.code == ErrorCode::CredentialNotFound => Ok(None),
        Err(error) => Err(error),
    }
}

async fn pending_revocations(pool: &SqlitePool) -> AppResult<Vec<PendingRevocation>> {
    repository::get(pool, SettingScope::Application, "", PENDING_REVOCATIONS)
        .await?
        .map(|text| serde_json::from_str(&text).map_err(|_| AppError::storage()))
        .transpose()
        .map(|pending| pending.unwrap_or_default())
}

fn queue_revocation(pending: &mut Vec<PendingRevocation>, hub: &Url, reference: String) {
    if !pending
        .iter()
        .any(|entry| entry.hub == hub.as_str() && entry.credential == reference)
    {
        pending.push(PendingRevocation {
            hub: hub.as_str().to_owned(),
            credential: reference,
            confirmed: false,
        });
    }
}

async fn save_pending_revocations(
    pool: &SqlitePool,
    pending: &[PendingRevocation],
) -> AppResult<()> {
    let encoded = serde_json::to_string(pending).map_err(|_| AppError::storage())?;
    let values = if pending.is_empty() {
        Vec::new()
    } else {
        vec![(PENDING_REVOCATIONS, encoded.as_str())]
    };
    let deletes = if pending.is_empty() {
        &[PENDING_REVOCATIONS][..]
    } else {
        &[][..]
    };
    repository::update(pool, SettingScope::Application, "", &values, deletes).await
}

async fn process_pending_revocations(
    pool: &SqlitePool,
    credentials: &CredentialManager,
    desktop: &DesktopHub,
) -> AppResult<bool> {
    let _worker = desktop.revocations.lock().await;
    let snapshot = {
        let _guard = desktop.auth.lock().await;
        pending_revocations(pool).await?
    };
    for mut entry in snapshot {
        if !entry.confirmed {
            let hub = origin(&entry.hub)?;
            let token = match credentials.retrieve(&entry.credential).await {
                Ok(token) => token,
                Err(error) if error.code == ErrorCode::CredentialNotFound => continue,
                Err(error) => return Err(error),
            };
            let reply = request(
                &hub,
                "/api/v1/session/revoke",
                Method::POST,
                Some(&token),
                None,
            )
            .await;
            match reply {
                Ok((status, _)) if status.is_success() || status == StatusCode::UNAUTHORIZED => {}
                Ok(_) => continue,
                Err(error) if error.code == ErrorCode::ConnectionRefused => continue,
                Err(error) => return Err(error),
            }

            let _guard = desktop.auth.lock().await;
            let mut current = pending_revocations(pool).await?;
            let Some(queued) = current.iter_mut().find(|queued| **queued == entry) else {
                continue;
            };
            queued.confirmed = true;
            save_pending_revocations(pool, &current).await?;
            entry.confirmed = true;
        }

        if let Err(error) = credentials.delete(&entry.credential).await {
            tracing::warn!(
                code = error.code.as_str(),
                "confirmed Hub session credential cleanup failed"
            );
            continue;
        }
        let _guard = desktop.auth.lock().await;
        let mut current = pending_revocations(pool).await?;
        current.retain(|queued| *queued != entry);
        save_pending_revocations(pool, &current).await?;
    }
    let _guard = desktop.auth.lock().await;
    Ok(pending_revocations(pool)
        .await?
        .iter()
        .all(|entry| entry.confirmed))
}

pub(crate) fn spawn_pending_revocations(app: AppHandle, services: Arc<Services>) {
    tauri::async_runtime::spawn(async move {
        let desktop = app.state::<DesktopHub>();
        if let Err(error) =
            process_pending_revocations(services.storage.pool(), &services.credentials, &desktop)
                .await
        {
            tracing::warn!(
                code = error.code.as_str(),
                "pending Hub session revocation failed"
            );
        }
    });
}

async fn sign_out_locally(state: &AppState, auth: &DesktopHub) -> AppResult<()> {
    let _guard = auth.auth.lock().await;
    let services = state.services()?;
    let hub = saved_origin(state, ORIGIN).await?;
    let mut pending = pending_revocations(services.storage.pool()).await?;
    if let Some(hub) = hub.as_ref()
        && let Some(reference) = active_credential_reference(state, hub).await?
    {
        queue_revocation(&mut pending, hub, reference);
    }
    let encoded = serde_json::to_string(&pending).map_err(|_| AppError::storage())?;
    let mut values = vec![(GUEST, "true")];
    if !pending.is_empty() {
        values.push((PENDING_REVOCATIONS, encoded.as_str()));
    }
    let deletes = if pending.is_empty() {
        &[ACTIVE_CREDENTIAL, PENDING_REVOCATIONS][..]
    } else {
        &[ACTIVE_CREDENTIAL][..]
    };
    repository::update(
        services.storage.pool(),
        SettingScope::Application,
        "",
        &values,
        deletes,
    )
    .await
}

async fn health(hub: &Url) -> AppResult<()> {
    let (status, body) = request(hub, "/api/v1/health", Method::GET, None, None).await?;
    let info: Health = serde_json::from_value(success(status, body)?)
        .map_err(|_| AppError::validation("This address is not a compatible RowBeacon Hub."))?;
    if info.service != "row-beacon-hub" || info.api_version != 1 || info.auth_provider != "github" {
        return Err(AppError::validation(
            "This address is not a compatible RowBeacon Hub.",
        ));
    }
    Ok(())
}

fn verification_url(hub: &Url, uri: &str) -> AppResult<Url> {
    let invalid = || AppError::validation("The Hub returned an invalid verification address.");
    let url = hub.join(uri).map_err(|_| invalid())?;
    if url.origin() != hub.origin()
        || url.path() != "/device"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid());
    }
    Ok(url)
}

fn open_browser(app: &AppHandle, url: &Url) -> AppResult<()> {
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|_| AppError::validation("Could not open the browser."))
}

#[tauri::command]
pub async fn collaboration_health(state: State<'_, AppState>, server: String) -> AppResult<String> {
    let hub = origin(&server)?;
    health(&hub).await?;
    repository::set(
        state.services()?.storage.pool(),
        SettingScope::Application,
        "",
        PREFERRED_ORIGIN,
        &json!(hub.as_str()).to_string(),
    )
    .await?;
    Ok(hub.origin().ascii_serialization())
}

async fn is_guest(state: &AppState) -> AppResult<bool> {
    Ok(repository::get(
        state.services()?.storage.pool(),
        SettingScope::Application,
        "",
        GUEST,
    )
    .await?
    .as_deref()
        == Some("true"))
}

#[tauri::command]
pub async fn collaboration_status(
    state: State<'_, AppState>,
    auth: State<'_, DesktopHub>,
) -> AppResult<HubStatus> {
    let services = state.services()?;
    loop {
        let (guest, saved, credential) = {
            let _guard = auth.auth.lock().await;
            let guest = is_guest(&state).await?;
            let saved = saved_origin(&state, ORIGIN).await?;
            let credential = match saved.as_ref().filter(|_| !guest) {
                Some(hub) => {
                    let reference = credential_reference(&state, hub).await?;
                    match services.credentials.retrieve(&reference).await {
                        Ok(token) => Some((reference, token)),
                        Err(error) if error.code == ErrorCode::CredentialNotFound => None,
                        Err(error) => return Err(error),
                    }
                }
                None => None,
            };
            (guest, saved, credential)
        };
        let mut unavailable = false;
        let session = if let (Some(hub), Some((reference, token))) = (&saved, credential) {
            let response = session(hub, &token).await;
            let _guard = auth.auth.lock().await;
            if saved_origin(&state, ORIGIN).await?.as_ref() != Some(hub)
                || is_guest(&state).await?
                || credential_reference(&state, hub).await? != reference
            {
                continue;
            }
            match response {
                Ok(Some(session)) => Some(session),
                Ok(None) => {
                    let still_current = services
                        .credentials
                        .retrieve(&reference)
                        .await
                        .is_ok_and(|current| current.as_str() == token.as_str());
                    if still_current {
                        services.credentials.delete(&reference).await?;
                        repository::update(
                            services.storage.pool(),
                            SettingScope::Application,
                            "",
                            &[],
                            &[ACTIVE_CREDENTIAL],
                        )
                        .await?;
                    }
                    None
                }
                Err(error) if error.code == ErrorCode::ConnectionRefused => {
                    unavailable = true;
                    None
                }
                Err(error) => return Err(error),
            }
        } else {
            None
        };
        let preferred = saved_origin(&state, PREFERRED_ORIGIN).await?;
        let configured = (if session.is_some() {
            saved
        } else {
            preferred.or(saved)
        })
        .or_else(|| option_env!("ROWBEACON_HUB_URL").and_then(|url| origin(url).ok()));
        return Ok(HubStatus {
            origin: configured.map(|hub| hub.origin().ascii_serialization()),
            session,
            guest,
            unavailable,
        });
    }
}

#[tauri::command]
pub async fn collaboration_start(
    app: AppHandle,
    pending: State<'_, DesktopHub>,
    server: String,
) -> AppResult<Approval> {
    let hub = origin(&server)?;
    let revision = pending.revision.fetch_add(1, Ordering::SeqCst) + 1;
    if pending.pending.lock().await.is_some() {
        return Err(AppError::validation(
            "A Hub sign-in is already in progress.",
        ));
    }
    health(&hub).await?;
    let (status, body) = request(
        &hub,
        "/api/auth/device/code",
        Method::POST,
        None,
        Some(json!({"client_id": CLIENT})),
    )
    .await?;
    let code = parse_device(status, body)?;
    let verification = verification_url(&hub, &code.verification_uri)?;
    let mut locked = pending.pending.lock().await;
    if revision != pending.revision.load(Ordering::SeqCst) {
        return Err(AppError::validation("Hub sign-in was cancelled."));
    }
    open_browser(&app, &verification)?;
    let id = Uuid::new_v4();
    let (cancel, _) = watch::channel(());
    *locked = Some(Pending {
        id,
        hub,
        verification,
        code: Zeroizing::new(code.device_code),
        interval: Duration::from_secs(code.interval),
        expires: Instant::now() + Duration::from_secs(code.expires_in),
        cancel,
        waiting: false,
    });
    Ok(Approval {
        id,
        user_code: code.user_code,
    })
}

#[tauri::command]
pub async fn collaboration_browser(
    app: AppHandle,
    state: State<'_, AppState>,
    pending: State<'_, DesktopHub>,
    attempt_id: Option<Uuid>,
) -> AppResult<()> {
    if let Some(id) = attempt_id {
        let locked = pending.pending.lock().await;
        let attempt = locked
            .as_ref()
            .filter(|attempt| attempt.id == id && Instant::now() < attempt.expires)
            .ok_or_else(|| AppError::validation("Start a new Hub sign-in."))?;
        return open_browser(&app, &attempt.verification);
    }
    let hub = saved_origin(&state, ORIGIN)
        .await?
        .ok_or_else(|| AppError::validation("Connect to a RowBeacon Hub first."))?;
    open_browser(
        &app,
        &hub.join("/account").map_err(|_| AppError::internal())?,
    )
}

async fn poll_device(
    hub: &Url,
    code: &str,
    mut interval: Duration,
    expires: Instant,
) -> AppResult<Zeroizing<String>> {
    let mut failures = 0;
    loop {
        let remaining = expires.saturating_duration_since(Instant::now());
        if remaining.is_zero() || interval >= remaining {
            tokio::time::sleep(remaining).await;
            return Err(AppError::new(
                ErrorCode::AuthenticationTimeout,
                "The GitHub sign-in code expired. Start again.",
            ));
        }
        tokio::time::sleep(interval).await;
        let reply = tokio::time::timeout_at(
            tokio::time::Instant::from_std(expires),
            request(
                hub,
                "/api/auth/device/token",
                Method::POST,
                None,
                Some(json!({"client_id": CLIENT, "grant_type": "urn:ietf:params:oauth:grant-type:device_code", "device_code": code})),
            ),
        )
        .await
        .map_err(|_| {
            AppError::new(
                ErrorCode::AuthenticationTimeout,
                "The GitHub sign-in code expired. Start again.",
            )
        })?;
        let (status, mut result) = match reply {
            Ok(reply) => {
                failures = 0;
                reply
            }
            Err(error) if error.code == ErrorCode::ConnectionRefused && failures < 2 => {
                failures += 1;
                interval += Duration::from_secs(5);
                continue;
            }
            Err(error) => return Err(error),
        };
        if status.is_success() {
            return match result.get_mut("access_token").map(Value::take) {
                Some(Value::String(token)) if (16..=512).contains(&token.len()) => {
                    Ok(Zeroizing::new(token))
                }
                _ => Err(AppError::validation("The Hub did not return a session.")),
            };
        }
        match result.get("error").and_then(Value::as_str) {
            Some("authorization_pending") => {}
            Some("slow_down") => interval += Duration::from_secs(5),
            Some("expired_token") => {
                return Err(AppError::new(
                    ErrorCode::AuthenticationTimeout,
                    "The GitHub sign-in code expired. Start again.",
                ));
            }
            _ if status == StatusCode::TOO_MANY_REQUESTS => interval += Duration::from_secs(5),
            _ => {
                return Err(AppError::new(
                    ErrorCode::AuthenticationFailed,
                    "The Hub did not authorize this device.",
                ));
            }
        }
    }
}

#[tauri::command]
pub async fn collaboration_poll(
    app: AppHandle,
    state: State<'_, AppState>,
    pending: State<'_, DesktopHub>,
    attempt_id: Uuid,
) -> AppResult<Option<HubSession>> {
    let (hub, code, interval, expires, mut cancel) = {
        let mut locked = pending.pending.lock().await;
        let Some(attempt) = locked
            .as_mut()
            .filter(|attempt| attempt.id == attempt_id && !attempt.waiting)
        else {
            return Ok(None);
        };
        attempt.waiting = true;
        (
            attempt.hub.clone(),
            attempt.code.clone(),
            attempt.interval,
            attempt.expires,
            attempt.cancel.subscribe(),
        )
    };
    let result = tokio::select! {
        biased;
        _ = cancel.changed() => return Ok(None),
        result = async {
            let token = poll_device(&hub, &code, interval, expires).await?;
            let session = session(&hub, &token).await?
                .ok_or_else(|| AppError::new(ErrorCode::AuthenticationFailed, "The Hub did not authorize this device."))?;
            Ok::<_, AppError>((token, session))
        } => result,
    };
    let mut locked = pending.pending.lock().await;
    if locked
        .as_ref()
        .is_none_or(|attempt| attempt.id != attempt_id)
    {
        return Ok(None);
    }
    *locked = None;
    let (token, session) = result?;
    let services = state.services()?;
    {
        let _guard = pending.auth.lock().await;
        let prior = saved_origin(&state, ORIGIN).await?;
        let prior_reference = match prior.as_ref() {
            Some(prior) => active_credential_reference(&state, prior).await?,
            None => None,
        };
        let mut revocations = pending_revocations(services.storage.pool()).await?;
        if let (Some(prior), Some(reference)) = (prior.as_ref(), prior_reference) {
            queue_revocation(&mut revocations, prior, reference);
        }
        let revocations_json =
            serde_json::to_string(&revocations).map_err(|_| AppError::storage())?;
        let reference = generated_credential(&hub);
        services.credentials.store(&reference, &token).await?;
        let origin_json = json!(hub.as_str()).to_string();
        let reference_json = json!(reference.as_str()).to_string();
        let update = repository::update(
            services.storage.pool(),
            SettingScope::Application,
            "",
            &[
                (ORIGIN, &origin_json),
                (ACTIVE_CREDENTIAL, &reference_json),
                (GUEST, "false"),
                (PENDING_REVOCATIONS, &revocations_json),
            ],
            &[],
        )
        .await;
        if let Err(error) = update {
            let _ = services.credentials.delete(&reference).await;
            return Err(error);
        }
    }
    drop(locked);
    spawn_pending_revocations(app, services);
    Ok(Some(session))
}

#[tauri::command]
pub async fn collaboration_cancel(
    pending: State<'_, DesktopHub>,
    attempt_id: Uuid,
) -> AppResult<bool> {
    Ok(pending.cancel_attempt(attempt_id).await)
}

#[tauri::command]
pub async fn collaboration_guest(
    state: State<'_, AppState>,
    pending: State<'_, DesktopHub>,
) -> AppResult<()> {
    pending.cancel().await;
    guest_preference(&state, true).await
}

#[tauri::command]
pub async fn collaboration_disconnect(
    state: State<'_, AppState>,
    pending: State<'_, DesktopHub>,
) -> AppResult<bool> {
    pending.cancel().await;
    sign_out_locally(&state, &pending).await?;
    let services = state.services()?;
    match process_pending_revocations(services.storage.pool(), &services.credentials, &pending)
        .await
    {
        Ok(confirmed) => Ok(confirmed),
        Err(error) => {
            tracing::warn!(code = error.code.as_str(), "Hub session revocation failed");
            Ok(false)
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    Investigation,
    Finding,
    Review,
    Comment,
    Evidence,
    Report,
    Playbook,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Github,
    Jira,
    Slack,
    Teams,
}

impl Provider {
    fn route(&self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::Jira => "jira",
            Self::Slack => "slack",
            Self::Teams => "teams",
        }
    }
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlaybookStep {
    title: String,
    instructions: String,
}
#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Operation {
    Items {
        after: Option<uuid::Uuid>,
    },
    Item {
        id: uuid::Uuid,
    },
    Changes {
        after: String,
    },
    Integrations,
    NotifyProvider {
        provider: Provider,
        investigation_id: uuid::Uuid,
        approved: bool,
    },
    Members,
    MarkRead {
        through: String,
    },
    Save {
        id: uuid::Uuid,
        mutation_id: uuid::Uuid,
        parent_id: Option<uuid::Uuid>,
        base_version: u32,
        kind: RecordKind,
        title: String,
        body: String,
        option: Option<String>,
        assignee_id: Option<String>,
        explicit_share: bool,
        #[serde(default)]
        steps: Vec<PlaybookStep>,
    },
    Delete {
        id: uuid::Uuid,
        mutation_id: uuid::Uuid,
        parent_id: Option<uuid::Uuid>,
        base_version: u32,
    },
}
fn cursor(text: &str) -> AppResult<u64> {
    text.parse::<u64>()
        .ok()
        .filter(|value| *value <= i64::MAX as u64)
        .ok_or_else(|| AppError::validation("Invalid workspace cursor."))
}
fn is_blank_playbook_step(value: &str) -> bool {
    // Follow ECMAScript whitespace so the editor and the Hub classify input the same way.
    value.chars().all(|character| {
        character == '\u{feff}' || (character != '\u{0085}' && character.is_whitespace())
    })
}

#[tauri::command]
pub async fn collaboration_workspace(
    state: State<'_, AppState>,
    auth: State<'_, DesktopHub>,
    workspace: String,
    operation: Operation,
) -> AppResult<Value> {
    if !(1..=128).contains(&workspace.len())
        || !workspace
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(AppError::validation("Invalid workspace identifier."));
    }
    let (hub, token) = {
        let _guard = auth.auth.lock().await;
        if is_guest(&state).await? {
            return Err(AppError::new(
                ErrorCode::AuthenticationFailed,
                "Connect to a RowBeacon Hub first.",
            ));
        }
        let hub = saved_origin(&state, ORIGIN)
            .await?
            .ok_or_else(|| AppError::validation("Connect to a RowBeacon Hub first."))?;
        let reference = credential_reference(&state, &hub).await?;
        let token = state.services()?.credentials.retrieve(&reference).await?;
        (hub, token)
    };
    let (path, method, body) = match operation {
        Operation::Items { after } => (
            after.map_or("items".to_owned(), |id| format!("items?after={id}")),
            Method::GET,
            None,
        ),
        Operation::Item { id } => (format!("items/{id}"), Method::GET, None),
        Operation::Changes { after } => (
            format!("changes?after={}", cursor(&after)?),
            Method::GET,
            None,
        ),
        Operation::Integrations => ("integrations".into(), Method::GET, None),
        Operation::NotifyProvider {
            provider,
            investigation_id,
            approved,
        } => {
            if !approved {
                return Err(AppError::validation("Confirm the external delivery."));
            }
            (
                format!("integrations/{}", provider.route()),
                Method::POST,
                Some(json!({"investigationId":investigation_id,"approved":true})),
            )
        }
        Operation::Members => ("members".into(), Method::GET, None),
        Operation::MarkRead { through } => (
            "notifications/read".into(),
            Method::POST,
            Some(json!({"through":cursor(&through)?.to_string()})),
        ),
        Operation::Delete {
            id,
            mutation_id,
            parent_id,
            base_version,
        } => (
            "mutations".into(),
            Method::POST,
            Some(
                json!({"id":id,"mutationId":mutation_id,"parentId":parent_id,"baseVersion":base_version,"item":null}),
            ),
        ),
        Operation::Save {
            id,
            mutation_id,
            parent_id,
            base_version,
            kind,
            title,
            body,
            option,
            assignee_id,
            explicit_share,
            steps,
        } => {
            if !explicit_share || title.len() > 160 || body.len() > 8000 {
                return Err(AppError::validation(
                    "Review the bounded content and confirm sharing.",
                ));
            }
            let data = match kind {
                RecordKind::Investigation => {
                    json!({"title":title,"description":body,"status":option.as_deref().unwrap_or("open"),"assigneeId":assignee_id})
                }
                RecordKind::Finding => {
                    json!({"title":title,"body":body,"severity":option.as_deref().unwrap_or("medium")})
                }
                RecordKind::Review => {
                    json!({"body":body,"decision":option.as_deref().unwrap_or("changes_requested")})
                }
                RecordKind::Comment => json!({"body":body}),
                RecordKind::Evidence => {
                    json!({"title":title,"body":body,"sha256":sha256_hex(body.as_bytes()),"explicitlyShared":true})
                }
                RecordKind::Report => json!({"title":title,"body":body}),
                RecordKind::Playbook => {
                    if !(1..=12).contains(&steps.len())
                        || steps.iter().any(|step| {
                            is_blank_playbook_step(&step.title)
                                || step.title.len() > 160
                                || is_blank_playbook_step(&step.instructions)
                                || step.instructions.len() > 1000
                        })
                    {
                        return Err(AppError::validation(
                            "Enter one to twelve named playbook steps with bounded instructions.",
                        ));
                    }
                    json!({"title":title,"description":body,"steps":steps})
                }
            };
            (
                "mutations".into(),
                Method::POST,
                Some(
                    json!({"id":id,"mutationId":mutation_id,"parentId":parent_id,"baseVersion":base_version,"item":{"kind":kind,"data":data}}),
                ),
            )
        }
    };
    let (status, value) = request(
        &hub,
        &format!("/api/v1/workspaces/{workspace}/{path}"),
        method,
        Some(&token),
        body,
    )
    .await?;
    success(status, value)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        security::credentials::{CredentialStore, MemoryCredentialStore},
        storage::Storage,
    };
    use std::{
        io::{self, Read, Write},
        net::{TcpListener, TcpStream},
        sync::{Arc, atomic::AtomicBool, mpsc},
        thread::{self, JoinHandle},
    };

    fn read_fixture_request(listener: &TcpListener) -> (TcpStream, Vec<u8>) {
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    assert!(
                        Instant::now() < deadline,
                        "test server did not receive a connection"
                    );
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("test server could not accept a connection: {error}"),
            }
        };
        socket.set_nonblocking(false).unwrap();
        socket
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request = Vec::new();
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "test server did not receive request headers"
            );
            socket.set_read_timeout(Some(remaining)).unwrap();
            let mut chunk = [0_u8; 2048];
            let count = socket
                .read(&mut chunk)
                .expect("test server did not receive request headers");
            assert!(count > 0 && request.len() < 16_384);
            request.extend_from_slice(&chunk[..count]);
        }
        (socket, request)
    }

    fn fixture_sequence(responses: Vec<(u16, String)>) -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let task = thread::spawn(move || {
            for (status, body) in responses {
                let (mut socket, _) = read_fixture_request(&listener);
                let reason = if status == 200 { "OK" } else { "Bad Request" };
                write!(
                    socket,
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
                socket.flush().unwrap();
            }
        });
        (endpoint, task)
    }

    #[derive(Default)]
    struct FailFirstDelete {
        store: MemoryCredentialStore,
        attempted: AtomicBool,
    }

    impl CredentialStore for FailFirstDelete {
        fn store(&self, reference: &str, secret: &str) -> AppResult<()> {
            self.store.store(reference, secret)
        }

        fn retrieve(&self, reference: &str) -> AppResult<String> {
            self.store.retrieve(reference)
        }

        fn delete(&self, reference: &str) -> AppResult<()> {
            if !self.attempted.swap(true, Ordering::SeqCst) {
                return Err(AppError::credential_unavailable());
            }
            self.store.delete(reference)
        }

        fn probe(&self) -> bool {
            true
        }
    }

    #[tokio::test]
    async fn a_failed_credential_cleanup_does_not_block_later_revocations() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("rowbeacon.db"))
            .await
            .unwrap();
        let pool = storage.pool();
        let desktop = DesktopHub::default();
        let credentials = CredentialManager::new(Arc::new(FailFirstDelete::default()));
        let (endpoint, server) = fixture_sequence(vec![(200, "{}".to_owned()); 2]);
        let hub = origin(&endpoint).unwrap();
        let reference = generated_credential(&hub);
        credentials
            .store(&reference, "fixture-session-token")
            .await
            .unwrap();
        // Entries saved by older versions have no confirmation marker.
        let mut queue: Vec<PendingRevocation> = serde_json::from_value(json!([{
            "hub": hub.as_str(),
            "credential": reference,
        }]))
        .unwrap();
        let current = generated_credential(&hub);
        credentials
            .store(&current, "fixture-current-session-token")
            .await
            .unwrap();
        queue_revocation(&mut queue, &hub, current.clone());
        save_pending_revocations(pool, &queue).await.unwrap();

        assert!(
            process_pending_revocations(pool, &credentials, &desktop)
                .await
                .unwrap()
        );
        server.join().unwrap();
        let mut pending = pending_revocations(pool).await.unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].credential, reference);
        assert!(pending[0].confirmed);
        assert!(credentials.retrieve(&reference).await.is_ok());
        assert!(credentials.retrieve(&current).await.is_err());

        let missing = generated_credential(&hub);
        queue_revocation(&mut pending, &hub, missing.clone());
        save_pending_revocations(pool, &pending).await.unwrap();

        assert!(
            !process_pending_revocations(pool, &credentials, &desktop)
                .await
                .unwrap()
        );
        assert!(credentials.retrieve(&reference).await.is_err());
        let pending = pending_revocations(pool).await.unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].credential, missing);
        assert!(!pending[0].confirmed);
    }

    #[tokio::test]
    async fn historical_revocation_releases_auth_lock_and_preserves_new_queue_entries() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("rowbeacon.db"))
            .await
            .unwrap();
        let pool = storage.pool();
        let desktop = DesktopHub::default();
        let credentials = CredentialManager::new(Arc::new(MemoryCredentialStore::default()));
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let hub = origin(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let reference = generated_credential(&hub);
        credentials
            .store(&reference, "fixture-session-token")
            .await
            .unwrap();
        let mut queue = Vec::new();
        queue_revocation(&mut queue, &hub, reference.clone());
        save_pending_revocations(pool, &queue).await.unwrap();

        let (received, in_flight) = tokio::sync::oneshot::channel();
        let (done, release) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut socket, request) = read_fixture_request(&listener);
            assert!(request.starts_with(b"POST /api/v1/session/revoke "));
            received.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(3)).unwrap();
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
                .unwrap();
        });
        let additional = generated_credential(&hub);
        let (result, ()) = tokio::join!(
            process_pending_revocations(pool, &credentials, &desktop),
            async {
                tokio::time::timeout(Duration::from_secs(3), in_flight)
                    .await
                    .unwrap()
                    .unwrap();
                let _guard = tokio::time::timeout(Duration::from_secs(1), desktop.auth.lock())
                    .await
                    .expect("revocation should release the authentication mutex during HTTP");
                let mut current = pending_revocations(pool).await.unwrap();
                queue_revocation(&mut current, &hub, additional.clone());
                save_pending_revocations(pool, &current).await.unwrap();
                done.send(()).unwrap();
            }
        );
        server.join().unwrap();
        assert!(!result.unwrap());
        let remaining = pending_revocations(pool).await.unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].credential, additional);
        assert!(credentials.retrieve(&reference).await.is_err());
    }

    #[test]
    fn playbook_steps_use_the_editors_whitespace_rule() {
        for (value, blank) in [
            ("", true),
            (" ", true),
            ("x", false),
            ("\u{0085}", false),
            ("\u{feff}", true),
        ] {
            assert_eq!(is_blank_playbook_step(value), blank, "{value:?}");
        }
    }

    #[test]
    fn validates_device_authorization_responses() {
        let valid = parse_device(
            StatusCode::OK,
            json!({
                "user_code": "ABCD-EFGH",
                "device_code": "device-code-fixture",
                "verification_uri": "/device",
                "interval": 5,
                "expires_in": 600
            }),
        )
        .unwrap();
        assert_eq!(valid.user_code, "ABCD-EFGH");
        for response in [
            json!({
                "user_code": "ABCD-EFGH",
                "device_code": "short",
                "verification_uri": "/device",
                "interval": 5,
                "expires_in": 600
            }),
            json!({
                "user_code": "not allowed!",
                "device_code": "device-code-fixture",
                "verification_uri": "/device",
                "interval": 5,
                "expires_in": 600
            }),
            json!({
                "user_code": "ABCD-EFGH",
                "device_code": "device-code-fixture",
                "verification_uri": "/device",
                "interval": 0,
                "expires_in": 600
            }),
            json!({
                "user_code": "ABCD-EFGH",
                "device_code": "device-code-fixture",
                "verification_uri": "/device",
                "interval": 5,
                "expires_in": 0
            }),
            json!({ "unexpected": true }),
        ] {
            assert!(parse_device(StatusCode::OK, response).is_err());
        }
    }

    #[tokio::test]
    async fn polls_device_authorization_until_session_is_issued() {
        let (endpoint, server) = fixture_sequence(vec![
            (400, json!({"error": "authorization_pending"}).to_string()),
            (
                200,
                json!({"access_token": "session-token-fixture-1234567890"}).to_string(),
            ),
        ]);
        let hub = origin(&endpoint).unwrap();
        let token = poll_device(
            &hub,
            "device-code-fixture",
            Duration::from_millis(1),
            Instant::now() + Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert_eq!(&*token, "session-token-fixture-1234567890");
        server.join().unwrap();
    }

    #[tokio::test]
    async fn rejects_denied_and_expired_device_authorization() {
        let (endpoint, server) =
            fixture_sequence(vec![(400, json!({"error": "access_denied"}).to_string())]);
        let hub = origin(&endpoint).unwrap();
        let denied = poll_device(
            &hub,
            "device-code-fixture",
            Duration::from_millis(1),
            Instant::now() + Duration::from_secs(5),
        )
        .await
        .unwrap_err();
        assert_eq!(denied.code, ErrorCode::AuthenticationFailed);
        server.join().unwrap();

        let (endpoint, server) =
            fixture_sequence(vec![(400, json!({"error": "expired_token"}).to_string())]);
        let hub = origin(&endpoint).unwrap();
        let expired = poll_device(
            &hub,
            "device-code-fixture",
            Duration::from_millis(1),
            Instant::now() + Duration::from_secs(5),
        )
        .await
        .unwrap_err();
        assert_eq!(expired.code, ErrorCode::AuthenticationTimeout);
        server.join().unwrap();
    }

    #[test]
    fn scopes_credentials_to_https_origins() {
        assert!(origin("http://127.0.0.1:3000").is_ok());
        for value in [
            "http://example.com",
            "https://joe:secret@example.com",
            "https://example.com/path",
            "https://example.com/?test=yes",
        ] {
            assert!(origin(value).is_err(), "{value}");
        }
        assert_ne!(
            credential(&origin("https://hub.example").unwrap()),
            credential(&origin("https://other.example").unwrap())
        );
    }

    #[test]
    fn allows_only_the_configured_hub_device_page() {
        let hub = origin("https://hub.example").unwrap();
        assert_eq!(
            verification_url(&hub, "/device").unwrap().as_str(),
            "https://hub.example/device"
        );
        for value in [
            "//other.example/device",
            "http://hub.example/device",
            "https://hub.example:8443/device",
            "/account",
            "/device?access_token=example",
        ] {
            assert!(verification_url(&hub, value).is_err(), "{value}");
        }
    }

    #[test]
    fn strips_unexpected_authentication_fields_from_ipc_results() {
        let session: HubSession = serde_json::from_value(json!({
            "user": {"id": "fixture", "name": "Fixture", "email": "fixture@example.test"},
            "workspaces": [],
            "expiresAt": "2026-12-18T14:00:00Z",
            "access_token": "not-for-the-ui"
        }))
        .unwrap();
        let serialized = serde_json::to_value(session).unwrap();
        assert_eq!(
            serialized["user"],
            json!({"id": "fixture", "name": "Fixture"})
        );
        assert!(serialized.get("access_token").is_none());
    }

    #[test]
    fn passes_github_profile_metadata_without_accepting_other_avatar_origins() {
        let avatar = "https://avatars.githubusercontent.com/u/42?v=4";
        let parse_user = |avatar_url| {
            serde_json::from_value::<User>(json!({
                "id": "fixture",
                "name": "Fixture User",
                "githubUsername": "fixture",
                "avatarUrl": avatar_url,
            }))
            .unwrap()
        };
        let profile = serde_json::to_value(parse_user(avatar)).unwrap();
        assert_eq!(profile["githubUsername"], "fixture");
        assert_eq!(profile["avatarUrl"], avatar);
        for url in [
            "http://avatars.githubusercontent.com/u/42",
            "https://avatars.githubusercontent.com:8443/u/42",
            "https://example.test/avatar",
        ] {
            assert!(parse_user(url).avatar_url.is_none());
        }
    }

    #[tokio::test]
    async fn expired_device_authorization_stops_without_polling() {
        let hub = origin("http://localhost:3000").unwrap();
        let error = poll_device(&hub, "fixture", Duration::from_secs(5), Instant::now())
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::AuthenticationTimeout);
    }

    #[tokio::test]
    async fn cancellation_only_wins_for_the_matching_pending_attempt() {
        let desktop = DesktopHub::default();
        let hub = origin("http://localhost:3000").unwrap();
        let verification = verification_url(&hub, "/device").unwrap();
        let id = Uuid::new_v4();
        let (cancel, _) = watch::channel(());
        *desktop.pending.lock().await = Some(Pending {
            id,
            hub,
            verification,
            code: Zeroizing::new("device-code-fixture".into()),
            interval: Duration::from_secs(1),
            expires: Instant::now() + Duration::from_secs(60),
            cancel,
            waiting: true,
        });

        assert!(!desktop.cancel_attempt(Uuid::new_v4()).await);
        assert!(desktop.pending.lock().await.is_some());
        assert!(desktop.cancel_attempt(id).await);
        assert!(!desktop.cancel_attempt(id).await);
    }

    #[tokio::test]
    async fn in_flight_device_request_is_bounded_by_the_code_deadline() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let (finished, shutdown) = mpsc::channel();
        let server = thread::spawn(move || {
            let (_socket, request) = read_fixture_request(&listener);
            assert!(request.starts_with(b"POST /api/auth/device/token HTTP/1.1"));
            shutdown
                .recv_timeout(Duration::from_secs(3))
                .expect("client did not stop polling an in-flight request");
        });

        let error = poll_device(
            &origin(&endpoint).unwrap(),
            "device-code-fixture",
            Duration::from_millis(1),
            Instant::now() + Duration::from_millis(500),
        )
        .await
        .unwrap_err();
        let _ = finished.send(());
        server.join().unwrap();
        assert_eq!(error.code, ErrorCode::AuthenticationTimeout);
    }
}
