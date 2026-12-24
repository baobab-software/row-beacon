use crate::core::{
    errors::{AppError, AppResult},
    state::{AppState, Services},
};
use crate::features::evidence::{
    self, AttachmentInput, CaptureQueryInput, CaptureRecordsInput, EvidenceDetail, EvidenceFilter,
    EvidenceItem, EvidencePage, EvidenceReference, IntegrityReport, Preview, RedactionPreview,
    RedactionSpec, Sensitivity, SensitivitySuggestion, StorageUsage, VerificationEvidenceInput,
};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

async fn context(state: &AppState) -> AppResult<(Arc<Services>, String)> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    Ok((services, workspace))
}

#[tauri::command]
pub async fn evidence_list(
    state: State<'_, AppState>,
    filter: Option<EvidenceFilter>,
) -> AppResult<EvidencePage> {
    let (services, workspace) = context(&state).await?;
    evidence::list(
        services.storage.pool(),
        &workspace,
        filter.unwrap_or_default(),
    )
    .await
}

#[tauri::command]
pub async fn evidence_detail(state: State<'_, AppState>, id: String) -> AppResult<EvidenceDetail> {
    let (services, workspace) = context(&state).await?;
    evidence::detail(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &id,
    )
    .await
}

#[tauri::command]
pub async fn evidence_preview(state: State<'_, AppState>, id: String) -> AppResult<Preview> {
    let (services, workspace) = context(&state).await?;
    evidence::preview(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &id,
    )
    .await
}

#[tauri::command]
pub async fn evidence_verify(state: State<'_, AppState>, id: String) -> AppResult<IntegrityReport> {
    let (services, workspace) = context(&state).await?;
    evidence::check_integrity(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &id,
        true,
    )
    .await
}

#[tauri::command]
pub async fn evidence_delete(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation(
            "Confirm deletion of the evidence item.",
        ));
    }
    let (services, workspace) = context(&state).await?;
    evidence::delete_evidence(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &id,
    )
    .await
}

#[tauri::command]
pub async fn evidence_capture_query(
    state: State<'_, AppState>,
    input: CaptureQueryInput,
) -> AppResult<EvidenceItem> {
    let (services, workspace) = context(&state).await?;
    evidence::capture_query_result(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        input,
    )
    .await
}

#[tauri::command]
pub async fn evidence_capture_records(
    state: State<'_, AppState>,
    input: CaptureRecordsInput,
) -> AppResult<EvidenceItem> {
    let (services, workspace) = context(&state).await?;
    evidence::capture_database_records(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        input,
    )
    .await
}

#[tauri::command]
pub async fn evidence_capture_verification(
    state: State<'_, AppState>,
    input: VerificationEvidenceInput,
) -> AppResult<EvidenceItem> {
    let (services, workspace) = context(&state).await?;
    evidence::capture_verification_result(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        input,
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentRequest {
    #[serde(flatten)]
    pub input: AttachmentInput,
    pub path: String,
}

fn local_attachment_path(path: &str) -> AppResult<PathBuf> {
    if path.trim().is_empty() || path.len() > 4096 || path.contains('\0') {
        return Err(AppError::validation("Choose a readable attachment file."));
    }
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err(AppError::validation(
            "Choose a local attachment using the file picker.",
        ));
    }
    Ok(path)
}

#[tauri::command]
pub async fn evidence_capture_attachment(
    state: State<'_, AppState>,
    request: AttachmentRequest,
) -> AppResult<EvidenceItem> {
    let (services, workspace) = context(&state).await?;
    let path = local_attachment_path(&request.path)?;
    evidence::capture_attachment_file(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        request.input,
        &path,
    )
    .await
}

#[tauri::command]
pub async fn evidence_redaction_preview(
    state: State<'_, AppState>,
    id: String,
    spec: RedactionSpec,
) -> AppResult<RedactionPreview> {
    let (services, workspace) = context(&state).await?;
    evidence::redaction_preview(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &id,
        &spec,
    )
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactRequest {
    pub id: String,
    #[serde(default)]
    pub spec: RedactionSpec,
    pub title: String,
    pub description: String,
    pub sensitivity: Sensitivity,
}

#[tauri::command]
pub async fn evidence_redact(
    state: State<'_, AppState>,
    request: RedactRequest,
) -> AppResult<EvidenceItem> {
    let (services, workspace) = context(&state).await?;
    evidence::redact_evidence(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &request.id,
        &request.spec,
        request.title,
        request.description,
        request.sensitivity,
    )
    .await
}

#[tauri::command]
pub async fn evidence_references(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<Vec<EvidenceReference>> {
    let (services, workspace) = context(&state).await?;
    evidence::references(services.storage.pool(), &workspace, &id).await
}

#[tauri::command]
pub async fn evidence_finding_references(
    state: State<'_, AppState>,
    investigation_id: String,
    finding_id: String,
) -> AppResult<Vec<EvidenceReference>> {
    let (services, workspace) = context(&state).await?;
    evidence::finding_references(
        services.storage.pool(),
        &workspace,
        &investigation_id,
        &finding_id,
    )
    .await
}

#[tauri::command]
pub async fn evidence_link_finding(
    state: State<'_, AppState>,
    evidence_id: String,
    investigation_id: String,
    finding_id: String,
) -> AppResult<()> {
    let (services, workspace) = context(&state).await?;
    evidence::link_finding(
        services.storage.pool(),
        &workspace,
        &evidence_id,
        &investigation_id,
        &finding_id,
    )
    .await
}

#[tauri::command]
pub async fn evidence_unlink_finding(
    state: State<'_, AppState>,
    evidence_id: String,
    investigation_id: String,
    finding_id: String,
) -> AppResult<()> {
    let (services, workspace) = context(&state).await?;
    evidence::unlink_finding(
        services.storage.pool(),
        &workspace,
        &evidence_id,
        &investigation_id,
        &finding_id,
    )
    .await
}

#[tauri::command]
pub fn evidence_sensitivity_suggestions(
    fields: Vec<String>,
) -> AppResult<Vec<SensitivitySuggestion>> {
    if fields.len() > 200 || fields.iter().any(|field| field.len() > 256) {
        return Err(AppError::validation(
            "Provide at most 200 column names for sensitivity suggestions.",
        ));
    }
    Ok(evidence::sensitivity_suggestions(&fields))
}

#[tauri::command]
pub async fn evidence_storage_usage(state: State<'_, AppState>) -> AppResult<StorageUsage> {
    let (services, workspace) = context(&state).await?;
    evidence::storage_usage(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
    )
    .await
}

#[tauri::command]
pub async fn evidence_capture_schema_diagram(
    state: State<'_, AppState>,
    investigation_id: String,
    snapshot: crate::database::schema_graph::SchemaGraphCapture,
) -> AppResult<EvidenceItem> {
    let (services, workspace) = context(&state).await?;
    evidence::capture_schema_diagram(
        services.storage.pool(),
        services.storage.data_dir(),
        &workspace,
        &investigation_id,
        snapshot,
    )
    .await
}
