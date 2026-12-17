use crate::core::{
    errors::{AppError, AppResult},
    state::{AppState, Services},
};
use crate::features::bundle::{
    self, BundleRecord, ExportBundleInput, ImportedReview, ReviewVerification,
};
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

#[tauri::command]
pub async fn bundle_list(
    state: State<'_, AppState>,
    offset: Option<u32>,
) -> AppResult<Vec<BundleRecord>> {
    let (services, workspace) = context(&state).await?;
    bundle::list_bundles(
        services.storage.pool(),
        &workspace,
        offset.unwrap_or(0).min(10_000),
    )
    .await
}

#[tauri::command]
pub async fn bundle_export(
    app: AppHandle,
    state: State<'_, AppState>,
    input: ExportBundleInput,
) -> AppResult<Option<BundleRecord>> {
    let (services, workspace) = context(&state).await?;
    let (send, receive) = oneshot::channel();
    app.dialog()
        .file()
        .set_file_name("rowbeacon-evidence-bundle.zip")
        .add_filter("RowBeacon evidence bundle", &["zip"])
        .save_file(move |path| {
            let _ = send.send(path);
        });
    let Some(path) = receive.await.map_err(|_| AppError::internal())? else {
        return Ok(None);
    };
    let destination: PathBuf = path
        .into_path()
        .map_err(|_| AppError::validation("Choose a local export destination."))?;
    let record = bundle::export_bundle(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        input,
        Some(&destination),
    )
    .await?;
    Ok(Some(record))
}

#[tauri::command]
pub async fn bundle_delete(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation(
            "Confirm deletion of the exported bundle.",
        ));
    }
    let (services, workspace) = context(&state).await?;
    bundle::delete_bundle(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &id,
    )
    .await
}

#[tauri::command]
pub async fn bundle_import(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Option<ImportedReview>> {
    let (services, workspace) = context(&state).await?;
    let (send, receive) = oneshot::channel();
    app.dialog()
        .file()
        .add_filter("RowBeacon evidence bundle", &["zip"])
        .pick_file(move |path| {
            let _ = send.send(path);
        });
    let Some(path) = receive.await.map_err(|_| AppError::internal())? else {
        return Ok(None);
    };
    let source: PathBuf = path
        .into_path()
        .map_err(|_| AppError::validation("Choose a local bundle file."))?;
    let source_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned);
    let review = bundle::import_bundle(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &source,
        source_name,
    )
    .await?;
    Ok(Some(review))
}

#[tauri::command]
pub async fn bundle_reviews(
    state: State<'_, AppState>,
    offset: Option<u32>,
) -> AppResult<Vec<ImportedReview>> {
    let (services, workspace) = context(&state).await?;
    bundle::list_reviews(
        services.storage.pool(),
        &workspace,
        offset.unwrap_or(0).min(10_000),
    )
    .await
}

#[tauri::command]
pub async fn bundle_review(state: State<'_, AppState>, id: String) -> AppResult<ImportedReview> {
    let (services, workspace) = context(&state).await?;
    bundle::get_review(services.storage.pool(), &workspace, &id).await
}

#[tauri::command]
pub async fn bundle_verify_review(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<ReviewVerification> {
    let (services, workspace) = context(&state).await?;
    bundle::verify_review(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &id,
    )
    .await
}

#[tauri::command]
pub async fn bundle_delete_review(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation(
            "Confirm deletion of the imported bundle review.",
        ));
    }
    let (services, workspace) = context(&state).await?;
    bundle::delete_review(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &id,
    )
    .await
}
