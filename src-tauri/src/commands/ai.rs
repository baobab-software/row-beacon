use super::query::{RunInput, RunningQueries, run_in_workspace};
use crate::core::errors::{AppError, AppResult};
use crate::core::state::{AppState, Services};
use crate::database::metadata::ObjectKind;
use crate::database::query::QueryResult;
use crate::features::ai::models::{Configuration, Model, Task};
use crate::features::ai::service::{
    GenerateInput, GenerationResult, Progress, SaveInput, Target, UsageReport, approved_query,
};
use futures_util::{StreamExt, TryStreamExt};
use serde_json::{Value, json};
use tauri::{State, ipc::Channel};

#[tauri::command]
pub async fn ai_configurations(state: State<'_, AppState>) -> AppResult<Vec<Configuration>> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    services.ai.list(services.storage.pool(), &workspace).await
}

#[tauri::command]
pub async fn ai_save_configuration(
    state: State<'_, AppState>,
    input: SaveInput,
) -> AppResult<Configuration> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    services
        .ai
        .save(services.storage.pool(), &workspace, input)
        .await
}

#[tauri::command]
pub async fn ai_remove_configuration(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    services
        .ai
        .remove(services.storage.pool(), &workspace, &id)
        .await
}

#[tauri::command]
pub async fn ai_discover_models(
    state: State<'_, AppState>,
    id: String,
    revision: String,
) -> AppResult<Vec<Model>> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    services
        .ai
        .discover(services.storage.pool(), &workspace, &id, &revision)
        .await
}

async fn schema_context(services: &Services, workspace: &str, scope: &Target) -> AppResult<Value> {
    let connection = services
        .connections
        .live_connection(workspace, &scope.connection_id)
        .await?;
    let objects = connection
        .list_objects(&scope.database, Some(&scope.schema), true)
        .await?;
    let relations = objects
        .into_iter()
        .filter(|object| {
            matches!(
                object.kind,
                ObjectKind::Table | ObjectKind::View | ObjectKind::MaterializedView
            )
        })
        .collect::<Vec<_>>();
    let limited = relations.len() > 24;
    let tables: Vec<_> = futures_util::stream::iter(relations.into_iter().take(24))
        .map(|relation| {
            let connection = &connection;
            async move {
                let structure = connection.describe_table(&scope.database, &scope.schema, &relation.name).await?;
                let columns: Vec<_> = structure.columns.into_iter().take(40).map(|column| {
                    json!({"name":column.name,"type":column.data_type,"primaryKey":column.is_primary_key})
                }).collect();
                let relationships: Vec<_> = structure.relationships.into_iter().take(12).map(|key| {
                    json!({"sourceSchema":key.source_schema,"sourceTable":key.source_table,"sourceColumns":key.source_columns,
                           "targetSchema":key.target_schema,"targetTable":key.target_table,"targetColumns":key.target_columns})
                }).collect();
                Ok::<_, AppError>(json!({"name":relation.name,"columns":columns,"relationships":relationships}))
            }
        }).buffered(4).try_collect().await?;
    Ok(
        json!({"dialect":connection.dialect(),"schema":scope.schema,"tables":tables,"partial":limited,"columnLimit":40,"relationshipLimit":12}),
    )
}

#[tauri::command]
pub async fn ai_generate(
    state: State<'_, AppState>,
    input: GenerateInput,
    progress: Channel<Progress>,
) -> AppResult<GenerationResult> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    let pool = services.storage.pool();
    let scope = input.target.clone().filter(|_| input.include_schema);
    let investigation = input.investigation_id.clone();
    let report = input.report_id.clone();
    let execution_target = input.target.clone();
    let task = input.task;
    let dialect = match &execution_target {
        Some(target) => {
            let profile = services
                .connections
                .profile(&workspace, &target.connection_id)
                .await?;
            let definition = services
                .connections
                .engine_definition(profile.config.engine);
            Some(
                definition
                    .dialect
                    .filter(|dialect| {
                        definition.capabilities.supports_investigations
                            || matches!(
                                dialect,
                                crate::database::query::SqlDialect::Mysql
                                    | crate::database::query::SqlDialect::Mariadb
                            )
                    })
                    .ok_or_else(|| {
                        AppError::validation("Ask Data is unavailable for this database engine.")
                    })?,
            )
        }
        // Preserve SQL drafting without a connection using the reference dialect.
        None => None,
    };
    services.ai.generate(pool, &workspace, input, dialect, || async {
        let schema = match scope {
            Some(scope) => schema_context(&services, &workspace, &scope).await?,
            None => Value::Null,
        };
        let investigation = if let Some(id) = investigation {
            let case = crate::features::investigations::get(pool, &workspace, &id).await?;
            if let Some(target) = &execution_target && case.connection_id.as_deref() != Some(&target.connection_id) {
                return Err(AppError::validation("Select the investigation's associated connection."));
            }
            if task == Task::Investigation {
                json!({"reference":case.reference,"title":case.title,"objective":case.objective,"status":case.status})
            } else { Value::Null }
        } else { Value::Null };
        let report = if let Some(id) = report.filter(|_| task == Task::Report) {
            let report = crate::features::reports::get(pool, &workspace, &id).await?;
            let evidence: Vec<_> = report.draft.evidence.iter().take(24).map(|item| {
                json!({"id":item.reference,"title":item.title,"type":item.evidence_type,"integrity":item.integrity_status,
                       "sensitivity":item.sensitivity,"redaction":item.redaction_status})
            }).collect();
            let verification: Vec<_> = report.draft.verification_runs.iter().take(24).map(|run| {
                json!({"id":run.id,"rule":run.rule_name,"status":run.status,"outcome":run.outcome,
                       "evaluated":run.evaluated,"violations":run.violations})
            }).collect();
            json!({"reference":report.reference,"title":report.title,"evidence":evidence,"verification":verification})
        } else { Value::Null };
        if schema.is_null() && investigation.is_null() && report.is_null() { return Ok(Value::Null); }
        Ok(json!({"databaseSchema":schema,"investigation":investigation,"report":report}))
    }, |update| { let _ = progress.send(update); }).await
}

#[tauri::command]
pub async fn ai_cancel(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    services.ai.cancel(&workspace, id)
}

#[tauri::command]
pub async fn ai_check_approval(state: State<'_, AppState>, approval_id: String) -> AppResult<()> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    let approval = services.ai.pending_approval(&workspace, &approval_id)?;
    if let Some(case) = &approval.investigation_id {
        let (_, id) = super::investigations::connection(&services, &workspace, case).await?;
        if id != approval.target.connection_id {
            return Err(AppError::validation(
                "Select the associated investigation connection.",
            ));
        }
        return Ok(());
    }
    let profile = services
        .connections
        .profile(&workspace, &approval.target.connection_id)
        .await?;
    if !profile.config.read_only {
        return Err(AppError::new(
            crate::core::errors::ErrorCode::ReadOnlyConnection,
            "Enable read-only mode on the saved connection, then reconnect.",
        ));
    }
    let connection = services
        .connections
        .live_connection(&workspace, &approval.target.connection_id)
        .await?;
    connection.check_investigation_role().await
}

#[tauri::command]
pub async fn ai_run_approved(
    state: State<'_, AppState>,
    jobs: State<'_, RunningQueries>,
    approval_id: String,
    execution_id: String,
    approved: bool,
) -> AppResult<QueryResult> {
    if !approved {
        return Err(AppError::validation(
            "Review and approve the proposed SQL before running it.",
        ));
    }
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    let approval = services.ai.pending_approval(&workspace, &approval_id)?;
    let id = approval.target.connection_id.clone();
    let investigation_id = approval.investigation_id.clone();
    let query = approved_query(approval, execution_id)?;
    run_in_workspace(
        &services,
        &jobs,
        workspace,
        RunInput {
            id,
            investigation_id,
            investigation_query_name: Some("Approved AI query".into()),
            confirmed: true,
            query,
        },
        Some(&approval_id),
    )
    .await
}

#[tauri::command]
pub async fn ai_usage(state: State<'_, AppState>) -> AppResult<UsageReport> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    services.ai.usage(services.storage.pool(), &workspace).await
}

#[cfg(test)]
mod tests {
    use tauri::ipc::Origin;

    #[test]
    fn ai_commands_are_allowed_only_for_the_local_main_window() {
        let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let authority = context.runtime_authority_mut();
        let remote = Origin::Remote {
            url: "https://example.test".parse().unwrap(),
        };

        for command in [
            "ai_configurations",
            "ai_save_configuration",
            "ai_remove_configuration",
            "ai_discover_models",
            "ai_generate",
            "ai_cancel",
            "ai_check_approval",
            "ai_run_approved",
            "ai_usage",
        ] {
            assert!(
                authority
                    .resolve_access(command, "main", "main", &Origin::Local)
                    .is_some(),
                "{command} must be callable from the local main window"
            );
            assert!(
                authority
                    .resolve_access(command, "secondary", "secondary", &Origin::Local)
                    .is_none()
            );
            assert!(
                authority
                    .resolve_access(command, "main", "main", &remote)
                    .is_none()
            );
        }
    }
}
