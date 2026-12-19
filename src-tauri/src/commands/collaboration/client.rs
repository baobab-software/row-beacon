use crate::core::errors::{AppError, AppResult, ErrorCode};
use reqwest::{Client, Method, StatusCode};
use serde_json::Value;
use std::{sync::LazyLock, time::Duration};
use url::Url;

static CLIENT: LazyLock<Result<Client, reqwest::Error>> = LazyLock::new(|| {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(12))
        .build()
});

pub(super) async fn request(
    hub: &Url,
    path: &str,
    method: Method,
    token: Option<&str>,
    body: Option<Value>,
) -> AppResult<(StatusCode, Value)> {
    let target = hub.join(path).map_err(|_| AppError::internal())?;
    if target.origin() != hub.origin() {
        return Err(AppError::internal());
    }
    let client = CLIENT.as_ref().map_err(|_| AppError::internal())?;
    let mut req = client.request(method, target);
    if let Some(token) = token {
        req = req.bearer_auth(token);
    }
    if let Some(body) = body {
        req = req.json(&body);
    }
    let network = || {
        AppError::new(
            ErrorCode::ConnectionRefused,
            "Could not reach the configured RowBeacon Hub.",
        )
    };
    let mut reply = req.send().await.map_err(|_| network())?;
    let status = reply.status();
    let mut bytes = Vec::new();
    while let Some(chunk) = reply.chunk().await.map_err(|_| network())? {
        if bytes.len() + chunk.len() > 2 * 1024 * 1024 {
            return Err(AppError::validation(
                "The Hub response exceeds the size limit.",
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok((
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    ))
}
pub(super) fn success(status: StatusCode, value: Value) -> AppResult<Value> {
    if status.is_success() && !value.is_null() {
        return Ok(value);
    }
    Err(match status.as_u16() {
        401 => AppError::new(
            ErrorCode::AuthenticationFailed,
            "Your Hub session expired. Sign in again.",
        ),
        403 => AppError::validation("Your role does not allow this action."),
        404 => AppError::new(
            ErrorCode::SharedItemUnavailable,
            "The workspace or item is unavailable.",
        ),
        409 => AppError::new(
            ErrorCode::SharedItemConflict,
            "The shared item changed. Review the current version before saving again.",
        ),
        _ => AppError::validation("The Hub could not complete this request."),
    })
}
