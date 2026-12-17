use super::repository as repo;
use crate::{
    core::{
        errors::{AppError, AppResult},
        state::Services,
    },
    security::credentials::CredentialManager,
};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::Sha256;
use sqlx::{Row, SqlitePool};
use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};
use url::{Host, Url};

const EVENTS: &[&str] = &[
    "incident.detected",
    "incident.created",
    "incident.updated",
    "database.unavailable",
    "evidence.limit_reached",
    "ai.failed",
    "automation.failed",
    "schedule.missed",
    "schedule.needs_review",
    "automation.paused",
];

pub fn event_allowed(value: &str) -> bool {
    EVENTS.contains(&value)
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    pub desktop_enabled: bool,
    pub events: Vec<String>,
    pub severities: Vec<String>,
    pub playbook_id: Option<String>,
    pub connection_id: Option<String>,
    pub rule_id: Option<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            desktop_enabled: false,
            events: EVENTS.iter().map(|s| (*s).into()).collect(),
            severities: ["low", "medium", "high", "critical"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            playbook_id: None,
            connection_id: None,
            rule_id: None,
        }
    }
}

pub async fn preferences(pool: &SqlitePool, workspace: &str) -> AppResult<Preferences> {
    let row = sqlx::query("SELECT * FROM automation_notification_settings WHERE workspace_id=?")
        .bind(workspace)
        .fetch_optional(pool)
        .await
        .map_err(repo::db)?;
    match row {
        Some(row) => Ok(Preferences {
            desktop_enabled: row.get("desktop_enabled"),
            events: serde_json::from_str(row.get("events")).map_err(|_| AppError::storage())?,
            severities: serde_json::from_str(row.get("severities"))
                .map_err(|_| AppError::storage())?,
            playbook_id: row.get("playbook_id"),
            connection_id: row.get("connection_id"),
            rule_id: row.get("rule_id"),
        }),
        None => Ok(Preferences::default()),
    }
}

pub async fn save_preferences(
    pool: &SqlitePool,
    workspace: &str,
    value: &Preferences,
) -> AppResult<()> {
    if value.events.len() > EVENTS.len()
        || value.events.iter().any(|event| !event_allowed(event))
        || value.severities.len() > 4
        || value
            .severities
            .iter()
            .any(|s| !matches!(s.as_str(), "low" | "medium" | "high" | "critical"))
    {
        return Err(AppError::validation(
            "Choose supported events and severities.",
        ));
    }
    if let Some(id) = &value.playbook_id {
        repo::get(pool, workspace, id, None).await?;
    }
    if let Some(id) = &value.connection_id {
        let valid: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM connections WHERE workspace_id=? AND id=?)",
        )
        .bind(workspace)
        .bind(id)
        .fetch_one(pool)
        .await
        .map_err(repo::db)?;
        if !valid {
            return Err(AppError::validation(
                "Choose a connection in this workspace.",
            ));
        }
    }
    if let Some(id) = &value.rule_id {
        crate::features::verification::rule(pool, workspace, id).await?;
    }
    sqlx::query("INSERT INTO automation_notification_settings(workspace_id,desktop_enabled,desktop_since,events,severities,playbook_id,connection_id,rule_id) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(workspace_id) DO UPDATE SET
        desktop_enabled=excluded.desktop_enabled,desktop_since=CASE WHEN desktop_enabled=0 AND excluded.desktop_enabled=1 THEN excluded.desktop_since ELSE desktop_since END,
        events=excluded.events,severities=excluded.severities,playbook_id=excluded.playbook_id,connection_id=excluded.connection_id,rule_id=excluded.rule_id")
        .bind(workspace).bind(value.desktop_enabled).bind(repo::now()).bind(repo::encode(&value.events)?).bind(repo::encode(&value.severities)?)
        .bind(&value.playbook_id).bind(&value.connection_id).bind(&value.rule_id).execute(pool).await.map_err(repo::db)?;
    Ok(())
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum AuthMode {
    #[default]
    Bearer,
    HmacSha256,
}

impl AuthMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Bearer => "bearer",
            Self::HmacSha256 => "hmac_sha256",
        }
    }
    fn from_db(value: &str) -> Self {
        if value == "hmac_sha256" {
            Self::HmacSha256
        } else {
            Self::Bearer
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Webhook {
    endpoint: String,
    enabled: bool,
    events: Vec<String>,
    has_secret: bool,
    auth_mode: AuthMode,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WebhookInput {
    endpoint: String,
    enabled: bool,
    events: Vec<String>,
    bearer_token: Option<String>,
    clear_token: bool,
    #[serde(default)]
    auth_mode: AuthMode,
}

fn endpoint(value: &str) -> AppResult<Url> {
    let invalid = || {
        AppError::validation(
            "Use an HTTPS URL on port 443 with a public domain and no URL credentials, query, or fragment.",
        )
    };
    let url = Url::parse(value.trim()).map_err(|_| invalid())?;
    if value.len() > 512
        || url.scheme() != "https"
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    match url.host() {
        Some(Host::Domain(domain))
            if domain.contains('.')
                && !domain.ends_with('.')
                && ![
                    ".localhost",
                    ".local",
                    ".internal",
                    ".test",
                    ".invalid",
                    ".example",
                    ".onion",
                    ".home.arpa",
                ]
                .iter()
                .any(|suffix| domain.ends_with(suffix)) =>
        {
            Ok(url)
        }
        _ => Err(invalid()),
    }
}

fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let blocked = [
                ("0.0.0.0", 8),
                ("10.0.0.0", 8),
                ("100.64.0.0", 10),
                ("127.0.0.0", 8),
                ("169.254.0.0", 16),
                ("172.16.0.0", 12),
                ("192.0.0.0", 24),
                ("192.0.2.0", 24),
                ("192.88.99.0", 24),
                ("192.168.0.0", 16),
                ("198.18.0.0", 15),
                ("198.51.100.0", 24),
                ("203.0.113.0", 24),
                ("224.0.0.0", 3),
            ];
            !blocked.iter().any(|(subnet, bits)| {
                let mask = u32::MAX << (32 - bits);
                u32::from(ip) & mask
                    == u32::from(subnet.parse::<Ipv4Addr>().expect("static network")) & mask
            })
        }
        IpAddr::V6(ip) => {
            let [first, second, _, _, _, _, _, _] = ip.segments();
            first & 0xe000 == 0x2000
                && !(first == 0x2001 && (second <= 0x01ff || second == 0x0db8))
                && first != 0x2002
                && first != 0x3fff
        }
    }
}

pub async fn webhook(pool: &SqlitePool, workspace: &str) -> AppResult<Option<Webhook>> {
    sqlx::query("SELECT * FROM automation_webhooks WHERE workspace_id=?")
        .bind(workspace)
        .fetch_optional(pool)
        .await
        .map_err(repo::db)?
        .map(|row| {
            Ok(Webhook {
                endpoint: row.get("endpoint"),
                enabled: row.get("enabled"),
                events: serde_json::from_str(row.get("events")).map_err(|_| AppError::storage())?,
                has_secret: row.get::<Option<String>, _>("credential_ref").is_some(),
                auth_mode: AuthMode::from_db(row.get("auth_mode")),
            })
        })
        .transpose()
}

pub async fn save_webhook(
    pool: &SqlitePool,
    credentials: &CredentialManager,
    workspace: &str,
    mut input: WebhookInput,
) -> AppResult<()> {
    let url = endpoint(&input.endpoint)?;
    if input.events.is_empty()
        || input.events.len() > EVENTS.len()
        || input.events.iter().any(|event| !event_allowed(event))
    {
        return Err(AppError::validation(
            "Choose one or more supported webhook events.",
        ));
    }
    let key = input.bearer_token.take().map(zeroize::Zeroizing::new);
    if key.as_ref().is_some_and(|key| {
        input.clear_token
            || key.len() > 4096
            || key.len()
                < if input.auth_mode == AuthMode::HmacSha256 {
                    32
                } else {
                    1
                }
            || !key.bytes().all(|byte| byte.is_ascii_graphic())
    }) {
        return Err(AppError::validation(
            "Enter a valid token or signing secret. Signing secrets require at least 32 characters.",
        ));
    }
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(repo::db)?;
    let old: Option<(String, Option<String>, String)> = sqlx::query_as(
        "SELECT endpoint,credential_ref,auth_mode FROM automation_webhooks WHERE workspace_id=?",
    )
    .bind(workspace)
    .fetch_optional(&mut *tx)
    .await
    .map_err(repo::db)?;
    let changed = old.as_ref().is_some_and(|(previous, _, mode)| {
        previous != url.as_str() || mode != input.auth_mode.as_str()
    });
    let old_ref = old.and_then(|(_, credential, _)| credential);
    if changed && old_ref.is_some() && key.is_none() && !input.clear_token {
        return Err(AppError::validation(
            "Replace or clear the saved secret when changing the destination or authentication method.",
        ));
    }
    let revision = repo::id();
    let credential_ref = if input.clear_token {
        None
    } else if key.is_some() {
        Some(format!(
            "rowbeacon/automation/webhook/{workspace}/{revision}"
        ))
    } else {
        old_ref.clone()
    };
    if input.enabled && input.auth_mode == AuthMode::HmacSha256 && credential_ref.is_none() {
        return Err(AppError::validation(
            "Add a signing secret before enabling signed webhooks.",
        ));
    }
    if let Some(key) = &key
        && let Some(reference) = &credential_ref
    {
        credentials.store(reference, key).await?;
    }
    let saved:AppResult<()> = async{
        sqlx::query("INSERT INTO automation_webhooks(workspace_id,revision,endpoint,enabled,enabled_since,events,credential_ref,auth_mode) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(workspace_id) DO UPDATE SET
        revision=excluded.revision,endpoint=excluded.endpoint,enabled=excluded.enabled,enabled_since=excluded.enabled_since,events=excluded.events,credential_ref=excluded.credential_ref,auth_mode=excluded.auth_mode")
            .bind(workspace).bind(&revision).bind(url.as_str()).bind(input.enabled).bind(repo::now()).bind(repo::encode(&input.events)?)
            .bind(&credential_ref).bind(input.auth_mode.as_str()).execute(&mut *tx).await.map_err(repo::db)?;
        sqlx::query("UPDATE automation_webhook_deliveries SET status='superseded' WHERE workspace_id=? AND status IN ('queued','sending')")
            .bind(workspace).execute(&mut *tx).await.map_err(repo::db)?;
        tx.commit().await.map_err(repo::db)
    }.await;
    if saved.is_err()
        && key.is_some()
        && let Some(reference) = &credential_ref
    {
        let _ = credentials.delete(reference).await;
    }
    if saved.is_ok()
        && old_ref != credential_ref
        && let Some(reference) = &old_ref
    {
        let _ = credentials.delete(reference).await;
    }
    saved
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    pub id: String,
    pub attempts: i64,
    pub status: String,
    pub http_status: Option<i64>,
}

pub async fn history(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<Delivery>> {
    Ok(sqlx::query("SELECT * FROM automation_webhook_deliveries WHERE workspace_id=? ORDER BY rowid DESC LIMIT 50")
        .bind(workspace).fetch_all(pool).await.map_err(repo::db)?.into_iter().map(|r|Delivery{
            id:r.get("id"),attempts:r.get("attempts"),status:r.get("status"),http_status:r.get("http_status"),
        }).collect())
}

pub async fn queue_test(pool: &SqlitePool, workspace: &str) -> AppResult<()> {
    let count:i64=sqlx::query_scalar("SELECT count(*) FROM automation_webhook_deliveries WHERE workspace_id=? AND notification_id IS NULL AND next_at>?")
        .bind(workspace).bind(repo::now()-60).fetch_one(pool).await.map_err(repo::db)?;
    if count > 2 {
        return Err(AppError::validation("Wait before sending another test."));
    }
    let inserted=sqlx::query("INSERT INTO automation_webhook_deliveries SELECT ?,workspace_id,NULL,revision,0,?,'queued',NULL FROM automation_webhooks WHERE workspace_id=? AND enabled=1")
        .bind(repo::id()).bind(repo::now()).bind(workspace).execute(pool).await.map_err(repo::db)?;
    if inserted.rows_affected() != 1 {
        return Err(AppError::validation(
            "Save and enable a webhook before testing.",
        ));
    }
    Ok(())
}

fn signature(secret: &str, timestamp: i64, delivery: &str, body: &[u8]) -> AppResult<String> {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).map_err(|_| AppError::internal())?;
    mac.update(format!("{timestamp}.{delivery}.").as_bytes());
    mac.update(body);
    Ok(format!(
        "sha256={}",
        hex::encode(mac.finalize().into_bytes())
    ))
}

async fn post(
    url: Url,
    secret: Option<&str>,
    auth_mode: AuthMode,
    body: serde_json::Value,
    delivery: &str,
) -> AppResult<u16> {
    let unavailable = || AppError::validation("Webhook destination could not be reached.");
    let domain = url.host_str().ok_or_else(unavailable)?;
    let addresses: Vec<_> = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::net::lookup_host((domain, 443)),
    )
    .await
    .map_err(|_| unavailable())?
    .map_err(|_| unavailable())?
    .take(65)
    .collect();
    if addresses.is_empty()
        || addresses.len() > 64
        || addresses.iter().any(|entry| !public_ip(entry.ip()))
    {
        return Err(AppError::validation(
            "The webhook DNS answer includes a non-public address.",
        ));
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(domain, &addresses)
        .timeout(Duration::from_secs(6))
        .build()
        .map_err(|_| unavailable())?;
    let body = serde_json::to_vec(&body).map_err(|_| AppError::internal())?;
    let mut request = client
        .post(url)
        .header("Idempotency-Key", delivery)
        .header("Content-Type", "application/json");
    if let Some(secret) = secret {
        request = match auth_mode {
            AuthMode::Bearer => request.bearer_auth(secret),
            AuthMode::HmacSha256 => {
                let timestamp = repo::now();
                request.header("X-RowBeacon-Timestamp", timestamp).header(
                    "X-RowBeacon-Signature",
                    signature(secret, timestamp, delivery, &body)?,
                )
            }
        };
    } else if auth_mode == AuthMode::HmacSha256 {
        return Err(AppError::validation(
            "The webhook signing secret is unavailable.",
        ));
    }
    let request = request.body(body);
    let response = request.send().await.map_err(|_| unavailable())?;
    Ok(response.status().as_u16())
}

pub async fn tick(services: &Services) -> AppResult<()> {
    let pool = services.storage.pool();
    sqlx::query("INSERT OR IGNORE INTO automation_webhook_deliveries
        SELECT lower(hex(randomblob(16))),n.workspace_id,n.id,w.revision,0,?,'queued',NULL
        FROM automation_notifications n JOIN automation_webhooks w ON w.workspace_id=n.workspace_id
        WHERE w.enabled=1 AND n.created_at>w.enabled_since AND n.event IN (SELECT value FROM json_each(w.events))
        AND NOT EXISTS (SELECT 1 FROM automation_webhook_deliveries d WHERE d.notification_id=n.id AND d.revision=w.revision)
        ORDER BY n.created_at LIMIT 12")
        .bind(repo::now()).execute(pool).await.map_err(repo::db)?;
    let pending=sqlx::query("SELECT d.*,w.endpoint,w.credential_ref,w.auth_mode,n.event,n.severity,n.incident_id,n.run_id,n.created_at
        FROM automation_webhook_deliveries d JOIN automation_webhooks w ON w.workspace_id=d.workspace_id AND w.revision=d.revision
        LEFT JOIN automation_notifications n ON n.id=d.notification_id
        WHERE d.status='queued' AND d.next_at<=? AND d.attempts<3 AND w.enabled=1 ORDER BY d.next_at,d.id LIMIT 1")
        .bind(repo::now()).fetch_optional(pool).await.map_err(repo::db)?;
    let Some(row) = pending else {
        return Ok(());
    };
    let id: String = row.get("id");
    let attempts: i64 = row.get::<i64, _>("attempts") + 1;
    let revision: String = row.get("revision");
    let reserved=sqlx::query("UPDATE automation_webhook_deliveries SET status='sending',attempts=? WHERE id=? AND revision=? AND status='queued'")
        .bind(attempts).bind(&id).bind(revision).execute(pool).await.map_err(repo::db)?;
    if reserved.rows_affected() != 1 {
        return Ok(());
    }
    let body = json!({"event":row.get::<Option<String>,_>("event").unwrap_or_else(||"webhook.test".into()),
        "severity":row.get::<Option<String>,_>("severity"),"incidentId":row.get::<Option<String>,_>("incident_id"),
        "runId":row.get::<Option<String>,_>("run_id"),"createdAt":row.get::<Option<i64>,_>("created_at").unwrap_or_else(repo::now)});
    let credential: Option<String> = row.get("credential_ref");
    let response: AppResult<u16> = async {
        let url = endpoint(row.get("endpoint"))?;
        let secret = match credential {
            Some(reference) => Some(services.credentials.retrieve(&reference).await?),
            None => None,
        };
        post(
            url,
            secret.as_ref().map(|value| value.as_str()),
            AuthMode::from_db(row.get("auth_mode")),
            body,
            &id,
        )
        .await
    }
    .await;
    let status = response.ok();
    let (state, delay) = match status {
        Some(200..=299) => ("delivered", 0),
        Some(429 | 500..=599) if attempts < 3 => ("queued", 15_i64 << (attempts - 1)),
        _ => ("failed", 0),
    };
    sqlx::query("UPDATE automation_webhook_deliveries SET status=?,http_status=?,next_at=? WHERE id=? AND status='sending'")
        .bind(state).bind(status.map(i64::from)).bind(repo::now()+delay).bind(id).execute(pool).await.map_err(repo::db)?;
    Ok(())
}

#[cfg(desktop)]
async fn desktop(app: &tauri::AppHandle, pool: &SqlitePool) -> AppResult<()> {
    use tauri_plugin_notification::NotificationExt;
    let pending = sqlx::query(
        "SELECT n.id,n.event FROM automation_notifications n
        JOIN automation_notification_settings p ON p.workspace_id=n.workspace_id
        LEFT JOIN automation_runs r ON r.id=n.run_id
        LEFT JOIN automation_incidents i ON i.id=n.incident_id
        WHERE p.desktop_enabled=1 AND n.created_at>p.desktop_since
          AND n.event IN (SELECT value FROM json_each(p.events))
          AND n.severity IN (SELECT value FROM json_each(p.severities))
          AND (p.playbook_id IS NULL OR p.playbook_id=r.playbook_id)
          AND (p.connection_id IS NULL OR p.connection_id=r.connection_id)
          AND (p.rule_id IS NULL OR p.rule_id=i.rule_id)
          AND NOT EXISTS(SELECT 1 FROM automation_desktop_delivered d WHERE d.notification_id=n.id)
        ORDER BY n.created_at LIMIT 10",
    )
    .fetch_all(pool)
    .await
    .map_err(repo::db)?;
    for row in pending {
        let id: String = row.get("id");
        let event: String = row.get("event");
        let n = sqlx::query("INSERT OR IGNORE INTO automation_desktop_delivered VALUES(?)")
            .bind(id)
            .execute(pool)
            .await
            .map_err(repo::db)?;
        if n.rows_affected() == 1 {
            let text = match event.as_str() {
                "incident.detected" => "A verification incident needs review.",
                "schedule.missed" => "A scheduled execution was missed.",
                "schedule.needs_review" => "A schedule needs review.",
                "automation.paused" => "Automation was paused.",
                _ => "An automation execution needs review.",
            };
            if app
                .notification()
                .builder()
                .title("RowBeacon")
                .body(text)
                .show()
                .is_err()
            {
                tracing::warn!("desktop notification could not be displayed");
            }
        }
    }
    Ok(())
}

pub async fn run(services: std::sync::Arc<Services>, app: tauri::AppHandle) {
    #[cfg(not(desktop))]
    let _ = app;
    let mut timer = tokio::time::interval(Duration::from_secs(5));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        timer.tick().await;
        if services.automation.is_stopping() {
            break;
        }
        #[cfg(desktop)]
        if let Err(error) = desktop(&app, services.storage.pool()).await {
            tracing::warn!(
                code = error.code.as_str(),
                "desktop notification polling failed"
            );
        }
        if let Err(error) = tick(&services).await {
            tracing::warn!(code = error.code.as_str(), "webhook polling failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signature_binds_the_timestamp_delivery_and_exact_json_bytes() {
        let data = br#"{"event":"webhook.test"}"#;
        let secret = "correct horse battery staple and more";
        let expected = "sha256=70fd63a4a446f3bc61cb6e6c74fa0be6a11a9723290e13f0cbfbb365097bf413";
        assert_eq!(
            signature(secret, 1_700_000_000, "fixture", data).unwrap(),
            expected
        );
        assert_ne!(
            signature(secret, 1_700_000_001, "fixture", data).unwrap(),
            expected
        );
        assert_ne!(
            signature(secret, 1_700_000_000, "other", data).unwrap(),
            expected
        );
        assert_ne!(
            signature(secret, 1_700_000_000, "fixture", b"{} ").unwrap(),
            expected
        );
    }
    #[test]
    fn endpoint_requires_public_https_and_rejects_literal_or_credential_urls() {
        assert!(endpoint("https://hooks.example.org/events").is_ok());
        for value in [
            "http://hooks.example.org",
            "https://localhost",
            "https://127.0.0.1",
            "https://[::ffff:127.0.0.1]",
            "https://hooks.internal",
            "https://user:pass@example.org",
            "https://example.org:8443",
            "https://example.org?token=x",
        ] {
            assert!(endpoint(value).is_err(), "{value}");
        }
        for value in [
            "127.0.0.1",
            "100.64.1.2",
            "192.168.18.1",
            "169.254.169.254",
            "::ffff:8.8.8.8",
            "fe80::1",
            "2002:7f00:1::",
            "2001:db8::1",
        ] {
            assert!(!public_ip(value.parse().unwrap()), "{value}");
        }
        assert!(public_ip("8.8.8.8".parse().unwrap()));
    }
}
