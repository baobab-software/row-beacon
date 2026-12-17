use crate::core::{
    errors::{AppError, AppResult},
    state::{AppState, Services},
};
use crate::features::evidence;
use crate::features::reports::{
    self, GenerateInput, Report, ReportRevision, ReportSummary, SaveDraftInput, Template,
};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

async fn context(state: &AppState) -> AppResult<(Arc<Services>, String)> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    Ok((services, workspace))
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Pdf,
    Html,
    Json,
}

impl ExportFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Html => "html",
            Self::Json => "json",
        }
    }
}

#[tauri::command]
pub async fn report_templates(state: State<'_, AppState>) -> AppResult<Vec<Template>> {
    let (services, _) = context(&state).await?;
    reports::templates(services.storage.pool()).await
}

#[tauri::command]
pub async fn report_generate(
    state: State<'_, AppState>,
    input: GenerateInput,
) -> AppResult<Report> {
    let (services, workspace) = context(&state).await?;
    reports::generate(services.storage.pool(), &workspace, input).await
}

#[tauri::command]
pub async fn report_list(
    state: State<'_, AppState>,
    offset: Option<u32>,
) -> AppResult<Vec<ReportSummary>> {
    let (services, workspace) = context(&state).await?;
    reports::list(
        services.storage.pool(),
        &workspace,
        offset.unwrap_or(0).min(10_000),
    )
    .await
}

#[tauri::command]
pub async fn report_get(state: State<'_, AppState>, id: String) -> AppResult<Report> {
    let (services, workspace) = context(&state).await?;
    reports::get(services.storage.pool(), &workspace, &id).await
}

#[tauri::command]
pub async fn report_save_draft(
    state: State<'_, AppState>,
    input: SaveDraftInput,
) -> AppResult<Report> {
    let (services, workspace) = context(&state).await?;
    reports::save_draft(services.storage.pool(), &workspace, input).await
}

#[tauri::command]
pub async fn report_finalize(state: State<'_, AppState>, id: String) -> AppResult<Report> {
    let (services, workspace) = context(&state).await?;
    reports::finalize(services.storage.pool(), &workspace, &id).await
}

#[tauri::command]
pub async fn report_revise(state: State<'_, AppState>, id: String) -> AppResult<Report> {
    let (services, workspace) = context(&state).await?;
    reports::revise(services.storage.pool(), &workspace, &id).await
}

#[tauri::command]
pub async fn report_revisions(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<Vec<ReportRevision>> {
    let (services, workspace) = context(&state).await?;
    reports::revisions(services.storage.pool(), &workspace, &id).await
}

#[tauri::command]
pub async fn report_delete(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation(
            "Confirm deletion of the draft report.",
        ));
    }
    let (services, workspace) = context(&state).await?;
    reports::delete_report(services.storage.pool(), &workspace, &id).await
}

async fn render_report(
    pool: &sqlx::SqlitePool,
    workspace: &str,
    id: &str,
    format: ExportFormat,
) -> AppResult<Vec<u8>> {
    match format {
        ExportFormat::Pdf => reports::render_pdf(pool, workspace, id).await,
        ExportFormat::Html => reports::render_html(pool, workspace, id).await,
        ExportFormat::Json => reports::render_json(pool, workspace, id).await,
    }
}

#[tauri::command]
pub async fn report_export(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    format: ExportFormat,
) -> AppResult<Option<String>> {
    let (services, workspace) = context(&state).await?;
    let report = reports::get(services.storage.pool(), &workspace, &id).await?;
    if report.current_revision < 1 {
        return Err(AppError::validation(
            "Finalize the report before exporting it.",
        ));
    }
    let extension = format.extension();
    let file_name = reports::export_file_name(&report, extension);
    let (send, receive) = oneshot::channel();
    app.dialog()
        .file()
        .set_file_name(file_name.clone())
        .add_filter(extension.to_ascii_uppercase(), &[extension])
        .save_file(move |path| {
            let _ = send.send(path);
        });
    let Some(path) = receive.await.map_err(|_| AppError::internal())? else {
        return Ok(None);
    };
    let destination: PathBuf = path
        .into_path()
        .map_err(|_| AppError::validation("Choose a local export destination."))?;
    let bytes = render_report(services.storage.pool(), &workspace, &id, format).await?;
    let managed_relative = format!(
        "reports/{workspace}/{id}-r{}.{extension}",
        report.current_revision
    );
    let managed_path = evidence::resolve_managed(services.storage.data_dir(), &managed_relative)?;
    evidence::write_atomic(&managed_path, &bytes)?;
    evidence::write_atomic(&destination, &bytes).map_err(|_| {
        AppError::validation("Could not write the export. Check the destination permissions.")
    })?;
    Ok(Some(destination.to_string_lossy().into_owned()))
}
