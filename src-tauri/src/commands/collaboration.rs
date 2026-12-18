mod client;

use crate::{
    core::{
        errors::{AppError, AppResult, ErrorCode},
        state::AppState,
    },
    features::{
        evidence::sha256_hex,
        settings::{models::SettingScope, repository},
    },
};
use client::{request, success};
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{Mutex, watch};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

const CLIENT: &str = "row-beacon-desktop";
const ORIGIN: &str = "collaboration.hub.origin";
const PREFERRED_ORIGIN: &str = "collaboration.hub.preferredOrigin";
const GUEST: &str = "collaboration.guest";

#[derive(Default)]
pub struct DesktopHub {
    pending: Mutex<Option<Pending>>,
    revision: AtomicU64,
}
impl DesktopHub {
    async fn cancel(&self) {
        let mut locked = self.pending.lock().await;
        self.revision.fetch_add(1, Ordering::SeqCst);
        *locked = None;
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
pub async fn collaboration_status(state: State<'_, AppState>) -> AppResult<HubStatus> {
    let services = state.services()?;
    let guest = is_guest(&state).await?;
    let saved = saved_origin(&state, ORIGIN).await?;
    let mut unavailable = false;
    let session = match saved.as_ref().filter(|_| !guest) {
        Some(hub) => {
            let key = credential(hub);
            match services.credentials.retrieve(&key).await {
                Ok(token) => match session(hub, &token).await {
                    Ok(Some(session)) => Some(session),
                    Ok(None) => {
                        services.credentials.delete(&key).await?;
                        None
                    }
                    Err(error) if error.code == ErrorCode::ConnectionRefused => {
                        unavailable = true;
                        None
                    }
                    Err(error) => return Err(error),
                },
                Err(error) if error.code == ErrorCode::CredentialNotFound => None,
                Err(error) => return Err(error),
            }
        }
        None => None,
    };
    let preferred = saved_origin(&state, PREFERRED_ORIGIN).await?;
    let configured = (if session.is_some() {
        saved
    } else {
        preferred.or(saved)
    })
    .or_else(|| option_env!("ROWBEACON_HUB_URL").and_then(|url| origin(url).ok()));
    Ok(HubStatus {
        origin: configured.map(|hub| hub.origin().ascii_serialization()),
        session,
        guest,
        unavailable,
    })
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
        let reply = request(
            hub, "/api/auth/device/token", Method::POST, None,
            Some(json!({"client_id": CLIENT, "grant_type": "urn:ietf:params:oauth:grant-type:device_code", "device_code": code})),
        ).await;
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
    let prior = saved_origin(&state, ORIGIN).await?;
    let reference = credential(&hub);
    services.credentials.store(&reference, &token).await?;
    let save_origin = repository::set(
        services.storage.pool(),
        SettingScope::Application,
        "",
        ORIGIN,
        &json!(hub.as_str()).to_string(),
    )
    .await;
    if let Err(error) = save_origin {
        let _ = services.credentials.delete(&reference).await;
        return Err(error);
    }
    guest_preference(&state, false).await?;
    if let Some(prior) = prior.filter(|prior| prior != &hub) {
        let _ = revoke_local(&state, &prior).await;
    }
    Ok(Some(session))
}

#[tauri::command]
pub async fn collaboration_cancel(pending: State<'_, DesktopHub>) -> AppResult<()> {
    pending.cancel().await;
    Ok(())
}

#[tauri::command]
pub async fn collaboration_guest(
    state: State<'_, AppState>,
    pending: State<'_, DesktopHub>,
) -> AppResult<()> {
    pending.cancel().await;
    guest_preference(&state, true).await
}

async fn revoke_local(state: &AppState, hub: &Url) -> AppResult<bool> {
    let services = state.services()?;
    let key = credential(hub);
    let token = match services.credentials.retrieve(&key).await {
        Ok(token) => token,
        Err(error) if error.code == ErrorCode::CredentialNotFound => return Ok(true),
        Err(error) => return Err(error),
    };
    services.credentials.delete(&key).await?;
    Ok(request(
        hub,
        "/api/v1/session/revoke",
        Method::POST,
        Some(&token),
        None,
    )
    .await
    .is_ok_and(|(status, _)| status.is_success() || status == StatusCode::UNAUTHORIZED))
}

#[tauri::command]
pub async fn collaboration_disconnect(
    state: State<'_, AppState>,
    pending: State<'_, DesktopHub>,
) -> AppResult<bool> {
    pending.cancel().await;
    guest_preference(&state, true).await?;
    match saved_origin(&state, ORIGIN).await? {
        Some(hub) => revoke_local(&state, &hub).await,
        None => Ok(true),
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
#[tauri::command]
pub async fn collaboration_workspace(
    state: State<'_, AppState>,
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
    if is_guest(&state).await? {
        return Err(AppError::new(
            ErrorCode::AuthenticationFailed,
            "Connect to a RowBeacon Hub first.",
        ));
    }
    let hub = saved_origin(&state, ORIGIN)
        .await?
        .ok_or_else(|| AppError::validation("Connect to a RowBeacon Hub first."))?;
    let token = state
        .services()?
        .credentials
        .retrieve(&credential(&hub))
        .await?;
    let (path, method, body) = match operation {
        Operation::Items { after } => (
            after.map_or("items".to_owned(), |id| format!("items?after={id}")),
            Method::GET,
            None,
        ),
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
                            step.title.trim().is_empty()
                                || step.title.len() > 160
                                || step.instructions.trim().is_empty()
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
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread::{self, JoinHandle},
    };

    fn fixture_sequence(responses: Vec<(u16, String)>) -> (String, JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let task = thread::spawn(move || {
            for (status, body) in responses {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut request = Vec::new();
                loop {
                    let mut chunk = [0_u8; 2048];
                    let count = socket.read(&mut chunk).unwrap();
                    assert!(count > 0);
                    request.extend_from_slice(&chunk[..count]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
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
}
