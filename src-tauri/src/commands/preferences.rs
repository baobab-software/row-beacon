use crate::core::errors::{AppError, AppResult};
use crate::core::state::AppState;
use crate::features::settings::{models::SettingScope, repository};
use serde_json::{Map, Value};
use tauri::State;

#[tauri::command]
pub async fn application_preferences(
    state: State<'_, AppState>,
    settings: Option<Map<String, Value>>,
) -> AppResult<Option<Map<String, Value>>> {
    let services = state.services()?;
    let pool = services.storage.pool();
    if let Some(settings) = settings {
        let valid = settings.len() <= 128
            && settings.iter().all(|(key, value)| {
                !key.is_empty()
                    && key.len() <= 80
                    && key
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                    && (value.is_boolean()
                        || value.is_number()
                        || value.as_str().is_some_and(|text| text.len() <= 500))
            });
        if !valid {
            return Err(AppError::validation(
                "Application preferences contain invalid values.",
            ));
        }
        let payload = serde_json::to_string(&settings).map_err(|_| AppError::storage())?;
        repository::set(
            pool,
            SettingScope::Application,
            "",
            "ui_preferences",
            &payload,
        )
        .await?;
        return Ok(Some(settings));
    }
    repository::get(pool, SettingScope::Application, "", "ui_preferences")
        .await?
        .map(|json| serde_json::from_str(&json).map_err(|_| AppError::storage()))
        .transpose()
}
