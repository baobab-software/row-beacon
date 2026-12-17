use crate::commands::query::RunningQueries;
use crate::core::{
    errors::{AppError, AppResult, ErrorCode},
    state::{AppState, Services},
};
use crate::features::{
    comparison::{
        self, ComparisonOptions, ComparisonSummary, DatasetComparison, DatasetSource,
        ResolvedCapture,
    },
    investigations::{self, EntryBody},
    verification::{self, Config, Rule, Run, Suite},
};
use serde::Serialize;
use std::sync::Arc;
use tauri::State;

async fn context(state: &AppState) -> AppResult<(Arc<Services>, String)> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    Ok((services, workspace))
}

#[tauri::command]
pub async fn verification_rules(state: State<'_, AppState>) -> AppResult<Vec<Rule>> {
    let (services, workspace) = context(&state).await?;
    verification::rules(services.storage.pool(), &workspace).await
}

#[tauri::command]
pub fn verification_preview(config: Config) -> AppResult<String> {
    Ok(verification::plan(&config)?.sql)
}

#[tauri::command]
pub async fn verification_save_rule(
    state: State<'_, AppState>,
    id: Option<String>,
    config: Config,
    enabled: bool,
    archived: bool,
) -> AppResult<Rule> {
    let (services, workspace) = context(&state).await?;
    verification::save(
        services.storage.pool(),
        &workspace,
        id,
        config,
        enabled,
        archived,
    )
    .await
}

#[tauri::command]
pub async fn verification_delete_rule(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation("Confirm deletion of this rule."));
    }
    let (services, workspace) = context(&state).await?;
    verification::delete_rule(services.storage.pool(), &workspace, &id).await
}

#[tauri::command]
pub async fn verification_suites(state: State<'_, AppState>) -> AppResult<Vec<Suite>> {
    let (services, workspace) = context(&state).await?;
    verification::suites(services.storage.pool(), &workspace).await
}

#[tauri::command]
pub async fn verification_save_suite(state: State<'_, AppState>, suite: Suite) -> AppResult<()> {
    let (services, workspace) = context(&state).await?;
    verification::save_suite(services.storage.pool(), &workspace, suite).await
}

#[tauri::command]
pub async fn verification_runs(
    state: State<'_, AppState>,
    jobs: State<'_, RunningQueries>,
    investigation_id: Option<String>,
    before_started_at: Option<String>,
    before_id: Option<String>,
) -> AppResult<Vec<Run>> {
    let (services, workspace) = context(&state).await?;
    let before = match (before_started_at.as_deref(), before_id.as_deref()) {
        (Some(started_at), Some(id)) => Some((started_at, id)),
        (None, None) => None,
        _ => return Err(AppError::validation("Provide a complete run cursor.")),
    };
    verification::runs(
        services.storage.pool(),
        &workspace,
        investigation_id.as_deref(),
        before,
        || jobs.active_ids(&workspace),
    )
    .await
}

#[tauri::command]
pub async fn verification_run(
    state: State<'_, AppState>,
    jobs: State<'_, RunningQueries>,
    rule_id: String,
    execution_id: String,
    investigation_id: Option<String>,
    suite_id: Option<String>,
) -> AppResult<Run> {
    if uuid::Uuid::parse_str(&execution_id).is_err() {
        return Err(AppError::validation("Invalid execution ID."));
    }
    let (services, workspace) = context(&state).await?;
    let guard = jobs.register_pending(&execution_id, workspace.clone())?;
    let pool = services.storage.pool();
    let rule = verification::rule(pool, &workspace, &rule_id).await?;
    if !rule.enabled || rule.archived {
        return Err(AppError::validation(
            "Enable the active rule before running it.",
        ));
    }
    if let Some(id) = &investigation_id {
        verify_association(&services, &workspace, id, &rule.config.connection_id).await?;
    }
    if let Some(id) = &suite_id {
        let suites = verification::suites(pool, &workspace).await?;
        if !suites
            .iter()
            .any(|suite| &suite.id == id && suite.rule_ids.contains(&rule_id))
        {
            return Err(AppError::validation(
                "This suite does not contain the selected rule.",
            ));
        }
    }
    let connection = services
        .connections
        .live_connection(&workspace, &rule.config.connection_id)
        .await?;
    jobs.attach_connection(&execution_id, Arc::clone(&connection))?;
    verification::start(
        pool,
        &workspace,
        &rule,
        &execution_id,
        investigation_id.as_deref(),
        suite_id.as_deref(),
    )
    .await?;
    let result = connection
        .verify_rule(&execution_id, &rule.config, guard.cancellation_flag())
        .await;
    match result {
        Ok(data) => {
            verification::finish(pool, &execution_id, "completed", Some(&data), None).await?
        }
        Err(error) => {
            verification::finish(
                pool,
                &execution_id,
                if error.code == ErrorCode::QueryCancelled {
                    "cancelled"
                } else {
                    "failed"
                },
                None,
                Some(&error.message),
            )
            .await?
        }
    }
    verification::run(pool, &workspace, &execution_id).await
}

async fn verify_association(
    services: &Services,
    workspace: &str,
    case: &str,
    connection: &str,
) -> AppResult<()> {
    let case = investigations::get(services.storage.pool(), workspace, case).await?;
    if case.status == "archived" || case.connection_id.as_deref() != Some(connection) {
        return Err(AppError::validation(
            "Choose an active investigation using this connection.",
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn verification_link_run(
    state: State<'_, AppState>,
    run_id: String,
    investigation_id: String,
    create_finding: bool,
) -> AppResult<()> {
    let (services, workspace) = context(&state).await?;
    let pool = services.storage.pool();
    let run = verification::run(pool, &workspace, &run_id).await?;
    verify_association(
        &services,
        &workspace,
        &investigation_id,
        &run.config.connection_id,
    )
    .await?;
    let result = run
        .result
        .ok_or_else(|| AppError::validation("Choose a completed verification run."))?;
    if create_finding && result.outcome != "failed" {
        return Err(AppError::validation(
            "Choose a run that identified a violation.",
        ));
    }
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let updated = sqlx::query(
        "UPDATE verification_runs SET investigation_id=? WHERE id=? AND workspace_id=?
        AND (investigation_id IS NULL OR investigation_id=?) AND EXISTS(SELECT 1 FROM investigations
            WHERE id=? AND workspace_id=? AND connection_id=? AND status<>'archived')",
    )
    .bind(&investigation_id)
    .bind(&run.id)
    .bind(&workspace)
    .bind(&investigation_id)
    .bind(&investigation_id)
    .bind(&workspace)
    .bind(&run.config.connection_id)
    .execute(&mut *tx)
    .await
    .map_err(|_| AppError::storage())?;
    if updated.rows_affected() != 1 {
        return Err(AppError::validation(
            "The run link or investigation is unavailable.",
        ));
    }
    if create_finding {
        let text = format!(
            "Verification execution {} · rule {} version {} · {} violations out of {} records.",
            run.id, run.rule_id, run.version, result.violations, result.evaluated
        );
        let title: String = format!("Verification: {}", run.config.name)
            .chars()
            .take(40)
            .collect();
        let note = investigations::append_verification_evidence(
            &mut tx,
            &investigation_id,
            EntryBody::Note { text: text.clone() },
        )
        .await?;
        let finding = investigations::append_verification_evidence(
            &mut tx,
            &investigation_id,
            EntryBody::Finding {
                title,
                description: text,
                severity: run.config.severity,
                status: "observation".to_owned(),
                references: vec![note.clone()],
            },
        )
        .await?;
        sqlx::query("INSERT INTO investigation_finding_references VALUES(?,?)")
            .bind(finding)
            .bind(note)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    }
    investigations::record_verification_activity(&mut tx, &investigation_id, create_finding)
        .await?;
    tx.commit().await.map_err(|_| AppError::storage())?;

    Ok(())
}

#[tauri::command]
pub async fn verification_delete_run(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation(
            "Confirm deletion of the verification run.",
        ));
    }
    let (services, workspace) = context(&state).await?;
    let result = sqlx::query("DELETE FROM verification_runs WHERE id=? AND workspace_id=? AND investigation_id IS NULL AND status<>'running'")
        .bind(id).bind(workspace).execute(services.storage.pool()).await.map_err(|_| AppError::storage())?;
    if result.rows_affected() == 0 {
        return Err(AppError::validation(
            "Only unlinked, finished runs can be deleted.",
        ));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub introduced: Vec<String>,
    pub resolved: Vec<String>,
    pub persistent: Vec<String>,
}

#[tauri::command]
pub async fn verification_compare(
    state: State<'_, AppState>,
    baseline: String,
    followup: String,
) -> AppResult<Comparison> {
    let (services, workspace) = context(&state).await?;
    let pool = services.storage.pool();
    let old = verification::run(pool, &workspace, &baseline).await?;
    let new = verification::run(pool, &workspace, &followup).await?;
    if old.rule_id != new.rule_id
        || old.version != new.version
        || old.started_at > new.started_at
        || old.id == new.id
    {
        return Err(AppError::validation(
            "Select two runs in order from the same rule version.",
        ));
    }
    if matches!(old.config.check, verification::Check::RowCount { .. }) {
        return Err(AppError::validation(
            "Row count checks have no individual violation keys.",
        ));
    }
    match (old.result, new.result) {
        (Some(old), Some(new))
            if !old.truncated
                && !new.truncated
                && old.outcome != "inconclusive"
                && new.outcome != "inconclusive" =>
        {
            Ok(Comparison {
                introduced: new
                    .keys
                    .iter()
                    .filter(|key| !old.keys.contains(key))
                    .cloned()
                    .collect(),
                resolved: old
                    .keys
                    .iter()
                    .filter(|key| !new.keys.contains(key))
                    .cloned()
                    .collect(),
                persistent: new
                    .keys
                    .into_iter()
                    .filter(|key| old.keys.contains(key))
                    .collect(),
            })
        }
        _ => Err(AppError::validation(
            "Both runs must have complete violation keys and a conclusive result.",
        )),
    }
}

#[tauri::command]
pub async fn verification_snapshots(
    state: State<'_, AppState>,
    investigation_id: Option<String>,
) -> AppResult<Vec<verification::SnapshotSummary>> {
    let (services, workspace) = context(&state).await?;
    verification::snapshots(
        services.storage.pool(),
        &workspace,
        investigation_id.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn verification_capture(
    state: State<'_, AppState>,
    spec: verification::SnapshotSpec,
    investigation_id: Option<String>,
    confirmed: bool,
) -> AppResult<String> {
    if !confirmed {
        return Err(AppError::validation(
            "Confirm local capture of the selected values.",
        ));
    }
    spec.validate()?;
    let (services, workspace) = context(&state).await?;
    if let Some(id) = &investigation_id {
        verify_association(&services, &workspace, id, &spec.connection_id).await?;
    }
    let connection = services
        .connections
        .live_connection(&workspace, &spec.connection_id)
        .await?;
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        connection.verification_snapshot(&spec),
    )
    .await
    .map_err(|_| AppError::new(ErrorCode::QueryTimeout, "Snapshot timed out."))??;
    verification::save_snapshot(
        services.storage.pool(),
        &workspace,
        investigation_id.as_deref(),
        &spec,
        &result,
    )
    .await
}

#[tauri::command]
pub async fn verification_snapshot_data(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<verification::SnapshotData> {
    let (services, workspace) = context(&state).await?;
    Ok(
        verification::snapshot(services.storage.pool(), &workspace, &id)
            .await?
            .1,
    )
}

#[tauri::command]
pub async fn verification_delete_snapshot(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation("Confirm snapshot deletion."));
    }
    let (services, workspace) = context(&state).await?;
    let mut tx = services
        .storage
        .pool()
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let references: Vec<String> = sqlx::query_scalar(
        "SELECT json_extract(spec, '$.name') FROM verification_anomalies WHERE workspace_id=?
            AND json_extract(spec, '$.method.kind')='snapshot_change'
            AND (?=json_extract(spec, '$.method.baselineSnapshotId')
                OR ?=json_extract(spec, '$.method.followupSnapshotId'))
            ORDER BY updated_at DESC, id",
    )
    .bind(&workspace)
    .bind(&id)
    .bind(&id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| AppError::storage())?;
    if !references.is_empty() {
        let names = references
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let remaining = references.len().saturating_sub(5);
        let suffix = if remaining > 0 {
            format!(" and {remaining} more")
        } else {
            String::new()
        };
        return Err(AppError::validation(format!(
            "Change or delete the anomaly definitions that use this snapshot first: {names}{suffix}."
        )));
    }
    let deleted = sqlx::query("DELETE FROM verification_snapshots WHERE id=? AND workspace_id=?")
        .bind(id)
        .bind(workspace)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    if deleted.rows_affected() != 1 {
        return Err(AppError::validation("Snapshot is unavailable."));
    }
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(())
}

#[derive(Serialize)]
pub struct DatasetChange {
    key: String,
    columns: Vec<String>,
}

#[derive(Serialize)]
pub struct DatasetDifference {
    added: Vec<String>,
    missing: Vec<String>,
    changed: Vec<DatasetChange>,
    unchanged: usize,
}

#[tauri::command]
pub async fn verification_compare_snapshots(
    state: State<'_, AppState>,
    baseline: String,
    followup: String,
) -> AppResult<DatasetDifference> {
    if baseline == followup {
        return Err(AppError::validation("Choose two different snapshots."));
    }
    let (services, workspace) = context(&state).await?;
    let pool = services.storage.pool();
    let (old_spec, old) = verification::snapshot(pool, &workspace, &baseline).await?;
    let (new_spec, new) = verification::snapshot(pool, &workspace, &followup).await?;
    if old.truncated
        || new.truncated
        || old_spec.connection_id != new_spec.connection_id
        || old_spec.database != new_spec.database
        || old_spec.schema != new_spec.schema
        || old_spec.table != new_spec.table
        || old_spec.key_column != new_spec.key_column
        || old_spec.columns != new_spec.columns
        || old.filter_key(&old_spec) != new.filter_key(&new_spec)
        || old.key_type != new.key_type
        || old.column_types != new.column_types
    {
        return Err(AppError::validation(
            "Compare complete snapshots from the same source, key, key filter and ordered column mappings.",
        ));
    }
    let old_key_type = old.key_type.clone();
    let mapping = |rows: verification::SnapshotData| -> AppResult<std::collections::BTreeMap<String, Vec<Option<String>>>> {
        let mut map = std::collections::BTreeMap::new();
        for mut row in rows.rows {
            if row.len() != old_spec.columns.len() + 1 { return Err(AppError::storage()); }
            let key = row.remove(0).ok_or_else(AppError::storage)?;
            let key = comparison::canonical_key(&old_key_type, key);
            if map.insert(key, row).is_some() { return Err(AppError::validation("Snapshot keys are not uniquely represented.")); }
        }
        Ok(map)
    };
    let old = mapping(old)?;
    let new = mapping(new)?;
    let mut difference = DatasetDifference {
        added: vec![],
        missing: vec![],
        changed: vec![],
        unchanged: 0,
    };
    for (key, before) in &old {
        if let Some(after) = new.get(key) {
            let columns = old_spec
                .columns
                .iter()
                .zip(before.iter().zip(after))
                .filter_map(|(column, (old, new))| (old != new).then_some(column.clone()))
                .collect::<Vec<_>>();
            if columns.is_empty() {
                difference.unchanged += 1;
            } else {
                difference.changed.push(DatasetChange {
                    key: key.clone(),
                    columns,
                });
            }
        } else {
            difference.missing.push(key.clone());
        }
    }
    difference.added = new
        .keys()
        .filter(|key| !old.contains_key(*key))
        .cloned()
        .collect();
    Ok(difference)
}

async fn resolve_source(
    services: &Services,
    workspace: &str,
    source: &DatasetSource,
) -> AppResult<ResolvedCapture> {
    match source {
        DatasetSource::Snapshot { .. } => {
            comparison::resolve_snapshot(services.storage.pool(), workspace, source).await
        }
        DatasetSource::Table { .. } => {
            let spec = source
                .table_spec()?
                .ok_or_else(|| AppError::validation("Choose a dataset source."))?;
            spec.validate(comparison::MAX_COLUMNS)?;
            let allowed: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM connections WHERE workspace_id=? AND id=? AND engine='postgresql' AND read_only=1)",
            )
            .bind(workspace)
            .bind(&spec.connection_id)
            .fetch_one(services.storage.pool())
            .await
            .map_err(|_| AppError::storage())?;
            if !allowed {
                return Err(AppError::validation(
                    "Choose a read-only PostgreSQL profile in this workspace.",
                ));
            }
            let connection = services
                .connections
                .live_connection(workspace, &spec.connection_id)
                .await?;
            let rows = connection.comparison_rows(&spec).await?;
            Ok(ResolvedCapture {
                source: source.clone(),
                captured_at: crate::features::query_library::timestamp(),
                key_column: spec.key_column,
                columns: spec.columns,
                rows,
            })
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonResult {
    pub id: String,
    pub result: DatasetComparison,
}

#[tauri::command]
pub async fn verification_compare_datasets(
    state: State<'_, AppState>,
    baseline: DatasetSource,
    followup: DatasetSource,
    options: ComparisonOptions,
) -> AppResult<ComparisonResult> {
    baseline.validate()?;
    followup.validate()?;
    options.validate()?;
    let (services, workspace) = context(&state).await?;
    let pool = services.storage.pool();
    let outcome = async {
        let baseline = resolve_source(&services, &workspace, &baseline).await?;
        let followup = resolve_source(&services, &workspace, &followup).await?;
        comparison::compare_resolved(&options, baseline, followup)
    }
    .await;
    match outcome {
        Ok(result) => {
            let id = comparison::record_comparison(
                pool,
                &workspace,
                &baseline,
                &followup,
                &options,
                Some(&result),
                None,
            )
            .await?;
            Ok(ComparisonResult { id, result })
        }
        Err(error) => {
            let _ = comparison::record_comparison(
                pool,
                &workspace,
                &baseline,
                &followup,
                &options,
                None,
                Some(&error.message),
            )
            .await;
            Err(error)
        }
    }
}

#[tauri::command]
pub async fn verification_comparisons(
    state: State<'_, AppState>,
) -> AppResult<Vec<ComparisonSummary>> {
    let (services, workspace) = context(&state).await?;
    comparison::comparisons(services.storage.pool(), &workspace).await
}

#[tauri::command]
pub async fn verification_delete_comparison(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation("Confirm deletion of the comparison."));
    }
    let (services, workspace) = context(&state).await?;
    comparison::delete_comparison(services.storage.pool(), &workspace, &id).await
}

#[cfg(test)]
mod tests {
    use crate::database::{
        adapter::DatabaseAdapter, adapters::postgres::PostgresAdapter, model::SslMode,
    };
    use crate::features::comparison::{
        self, ComparisonOptions, DatasetSource, DatasetSpec, ResolvedCapture,
    };
    use crate::features::connections::validation::parse_connection_url;
    use crate::features::verification::{Check, SnapshotData, SnapshotSpec, tests::config};

    #[tokio::test]
    async fn postgres_counts_duplicates_and_captures_only_selected_columns() {
        let Ok(url) = std::env::var("ROWBEACON_POSTGRES_URL") else {
            return;
        };
        let mut options = parse_connection_url(&url).unwrap().config;
        options.read_only = true;
        options.ssl_mode = SslMode::Disable;
        options.username = "rowbeacon_readonly".to_owned();
        let connection = PostgresAdapter
            .connect(&options, "rowbeacon_readonly")
            .await
            .unwrap();
        let mut definition = config();
        definition.database = options.database.clone();
        let started = std::time::Instant::now();
        let result = connection
            .verify_rule(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &Default::default(),
            )
            .await
            .unwrap();
        eprintln!(
            "verification duplicate payment count: {} µs",
            started.elapsed().as_micros()
        );
        assert_eq!(result.evaluated, "600");
        assert!(result.violations.parse::<usize>().unwrap() > 1);
        assert!(result.truncated);
        assert_eq!(result.keys.len(), 50);
        assert_eq!(result.outcome, "failed");

        definition.column = "amount_cents".to_owned();
        definition.check = Check::Range {
            minimum: "99999999".to_owned(),
            maximum: "1".to_owned(),
        };
        assert!(
            connection
                .verify_rule(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default()
                )
                .await
                .is_err()
        );
        definition.check = Check::Range {
            minimum: "1".to_owned(),
            maximum: "100000000".to_owned(),
        };
        assert_eq!(
            connection
                .verify_rule(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default()
                )
                .await
                .unwrap()
                .outcome,
            "passed"
        );
        definition.column = "status".to_owned();
        definition.check = Check::Allowed {
            values: vec!["literal not in fixture".to_owned()],
        };
        assert_eq!(
            connection
                .verify_rule(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default()
                )
                .await
                .unwrap()
                .violations,
            "600"
        );

        definition.schema = "investigation_demo".to_owned();
        definition.table = "verification_invoices".to_owned();
        definition.column = "balance_cents".to_owned();
        definition.check = Check::Balance {
            source_total: "total_cents".to_owned(),
            source_join: "id".to_owned(),
            related_schema: "investigation_demo".to_owned(),
            related_table: "verification_payments".to_owned(),
            related_join: "invoice_id".to_owned(),
            related_amount: "amount_cents".to_owned(),
            related_status: "status".to_owned(),
            included_status: "settled".to_owned(),
            tolerance: "0.00".to_owned(),
        };
        let result = connection
            .verify_rule(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(result.violations, "1");
        assert_eq!(result.keys, ["1"]);

        let snapshot = connection
            .verification_snapshot(&SnapshotSpec {
                name: "Registration test".to_owned(),
                connection_id: definition.connection_id,
                database: options.database,
                schema: "investigation_demo".to_owned(),
                table: "registrations".to_owned(),
                key_column: "id".to_owned(),
                key_filter: Some("1".to_owned()),
                columns: vec!["onboarding_completed_at".to_owned()],
            })
            .await
            .unwrap();
        assert_eq!(snapshot.rows, vec![vec![Some("1".to_owned()), None]]);
        assert!(!snapshot.truncated);
    }

    #[tokio::test]
    async fn postgres_compares_bounded_datasets_snapshots_and_guardrails() {
        let Ok(url) = std::env::var("ROWBEACON_POSTGRES_URL") else {
            return;
        };
        let mut options = parse_connection_url(&url).unwrap().config;
        options.read_only = true;
        options.ssl_mode = SslMode::Disable;
        options.username = "rowbeacon_readonly".to_owned();
        let first = PostgresAdapter
            .connect(&options, "rowbeacon_readonly")
            .await
            .unwrap();
        let second = PostgresAdapter
            .connect(&options, "rowbeacon_readonly")
            .await
            .unwrap();
        let connection_id = uuid::Uuid::new_v4().to_string();
        let spec = DatasetSpec {
            connection_id: connection_id.clone(),
            database: options.database.clone(),
            schema: "analytics".to_owned(),
            table: "anomaly_metrics".to_owned(),
            key_column: "id".to_owned(),
            columns: vec!["metric".to_owned(), "status".to_owned()],
            key_filter: None,
        };
        let baseline = first.comparison_rows(&spec).await.unwrap();
        assert_eq!(baseline.rows.len(), 40);
        assert_eq!(baseline.key_type, "int8");
        assert_eq!(baseline.column_types, ["numeric", "text"]);
        assert!(!baseline.truncated);
        let followup = second.comparison_rows(&spec).await.unwrap();
        let source = DatasetSource::Table {
            connection_id: connection_id.clone(),
            database: spec.database.clone(),
            schema: spec.schema.clone(),
            table: spec.table.clone(),
            key_column: spec.key_column.clone(),
            columns: spec.columns.clone(),
            key_filter: None,
        };
        let comparison = comparison::compare_resolved(
            &ComparisonOptions::default(),
            ResolvedCapture {
                source: source.clone(),
                captured_at: "2026-01-01T00:00:00.000Z".to_owned(),
                key_column: spec.key_column.clone(),
                columns: spec.columns.clone(),
                rows: baseline.clone(),
            },
            ResolvedCapture {
                source: source.clone(),
                captured_at: "2026-01-01T00:00:01.000Z".to_owned(),
                key_column: spec.key_column.clone(),
                columns: spec.columns.clone(),
                rows: followup,
            },
        )
        .unwrap();
        assert_eq!(comparison.unchanged, 40);
        assert_eq!(comparison.added_count, 0);
        assert_eq!(comparison.missing_count, 0);
        assert_eq!(comparison.changed_count, 0);

        // Capture a real snapshot and compare it with a fresh bounded table
        // read, including the snapshot-key resolution path.
        let snapshot_spec = SnapshotSpec {
            name: "Metrics baseline".to_owned(),
            connection_id: connection_id.clone(),
            database: options.database.clone(),
            schema: "analytics".to_owned(),
            table: "anomaly_metrics".to_owned(),
            key_column: "id".to_owned(),
            key_filter: None,
            columns: spec.columns.clone(),
        };
        let captured = first.verification_snapshot(&snapshot_spec).await.unwrap();
        assert!(!captured.truncated);
        let directory = tempfile::tempdir().unwrap();
        let storage = crate::storage::Storage::open(&directory.path().join("rowbeacon.db"))
            .await
            .unwrap();
        let pool = storage.pool();
        let workspace = "00000000-0000-0000-0000-000000000001";
        let snapshot_id = crate::features::verification::save_snapshot(
            pool,
            workspace,
            None,
            &snapshot_spec,
            &captured,
        )
        .await
        .unwrap();
        let snapshot_source = DatasetSource::Snapshot {
            snapshot_id: snapshot_id.clone(),
        };
        let resolved_snapshot = comparison::resolve_snapshot(pool, workspace, &snapshot_source)
            .await
            .unwrap();
        let snapshot_comparison = comparison::compare_resolved(
            &ComparisonOptions::default(),
            ResolvedCapture {
                source: source.clone(),
                captured_at: "2026-01-01T00:00:00.000Z".to_owned(),
                key_column: spec.key_column.clone(),
                columns: spec.columns.clone(),
                rows: baseline.clone(),
            },
            resolved_snapshot,
        )
        .unwrap();
        assert_eq!(snapshot_comparison.unchanged, 40);
        assert_eq!(snapshot_comparison.changed_count, 0);

        // Real captured rows can also be compared with an adjusted local
        // snapshot to exercise added/missing records, ignored columns and
        // normalization through the complete snapshot resolution path.
        let mut adjusted = SnapshotData {
            effective_key_filter: None,
            key_type: captured.key_type.clone(),
            column_types: captured.column_types.clone(),
            rows: captured.rows.clone(),
            truncated: false,
        };
        for row in &mut adjusted.rows {
            if row[0].as_deref() == Some("1") {
                row[2] = Some(" ACTIVE ".to_owned());
            }
            if row[0].as_deref() == Some("2") {
                row[1] = Some("999999".to_owned());
            }
        }
        adjusted.rows.retain(|row| row[0].as_deref() != Some("3"));
        adjusted.rows.push(vec![
            Some("999".to_owned()),
            Some("999".to_owned()),
            Some("active".to_owned()),
        ]);
        let adjusted_id = crate::features::verification::save_snapshot(
            pool,
            workspace,
            None,
            &snapshot_spec,
            &adjusted,
        )
        .await
        .unwrap();
        let adjusted_source = DatasetSource::Snapshot {
            snapshot_id: adjusted_id,
        };
        let normalized_comparison = comparison::compare_resolved(
            &ComparisonOptions {
                ignore_columns: vec!["metric".to_owned()],
                normalization: "case_insensitive".to_owned(),
            },
            comparison::resolve_snapshot(pool, workspace, &snapshot_source)
                .await
                .unwrap(),
            comparison::resolve_snapshot(pool, workspace, &adjusted_source)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(normalized_comparison.added, ["999"]);
        assert_eq!(normalized_comparison.missing, ["3"]);
        assert_eq!(normalized_comparison.changed_count, 0);
        assert_eq!(normalized_comparison.unchanged, 39);
        assert_eq!(normalized_comparison.added_count, 1);
        assert_eq!(normalized_comparison.missing_count, 1);

        // Single-key filters stay parameterized and cannot widen the query.
        let filtered = first
            .comparison_rows(&DatasetSpec {
                key_filter: Some("40".to_owned()),
                ..spec.clone()
            })
            .await
            .unwrap();
        assert_eq!(filtered.rows.len(), 1);
        assert_eq!(filtered.rows[0][0].as_deref(), Some("40"));
        let structured = first
            .comparison_rows(&DatasetSpec {
                key_filter: Some("40 OR 1=1".to_owned()),
                ..spec.clone()
            })
            .await;
        assert!(structured.is_err());

        // Missing tables, columns, unsupported types and non-unique keys fail
        // with validation errors instead of broad or unsafe SQL.
        assert!(
            first
                .comparison_rows(&DatasetSpec {
                    table: "missing_table".to_owned(),
                    ..spec.clone()
                })
                .await
                .is_err()
        );
        assert!(
            first
                .comparison_rows(&DatasetSpec {
                    columns: vec!["missing_column".to_owned()],
                    ..spec.clone()
                })
                .await
                .is_err()
        );
        assert!(
            first
                .comparison_rows(&DatasetSpec {
                    schema: "public".to_owned(),
                    table: "data_types_demo".to_owned(),
                    columns: vec!["ratio".to_owned()],
                    ..spec.clone()
                })
                .await
                .is_err()
        );
        assert!(
            first
                .comparison_rows(&DatasetSpec {
                    schema: "public".to_owned(),
                    table: "customers".to_owned(),
                    key_column: "name".to_owned(),
                    columns: vec!["email".to_owned()],
                    ..spec.clone()
                })
                .await
                .is_err()
        );

        // The 100,000-row fixture is bounded to 1000 rows and marked
        // truncated; comparison refuses incomplete captures.
        let truncated = first
            .comparison_rows(&DatasetSpec {
                schema: "analytics".to_owned(),
                table: "paging_fixture".to_owned(),
                key_column: "id".to_owned(),
                columns: vec!["payload".to_owned()],
                ..spec.clone()
            })
            .await
            .unwrap();
        assert_eq!(truncated.rows.len(), comparison::MAX_ROWS);
        assert!(truncated.truncated);
        let paging_source = DatasetSource::Table {
            connection_id: connection_id.clone(),
            database: spec.database.clone(),
            schema: "analytics".to_owned(),
            table: "paging_fixture".to_owned(),
            key_column: "id".to_owned(),
            columns: vec!["payload".to_owned()],
            key_filter: None,
        };
        assert!(
            comparison::compare_resolved(
                &ComparisonOptions::default(),
                ResolvedCapture {
                    source: paging_source.clone(),
                    captured_at: "2026-01-01T00:00:00.000Z".to_owned(),
                    key_column: "id".to_owned(),
                    columns: vec!["payload".to_owned()],
                    rows: truncated.clone(),
                },
                ResolvedCapture {
                    source: paging_source,
                    captured_at: "2026-01-01T00:00:01.000Z".to_owned(),
                    key_column: "id".to_owned(),
                    columns: vec!["payload".to_owned()],
                    rows: truncated,
                },
            )
            .is_err()
        );

        // A writable profile setting is rejected even with a read-only
        // server role.
        let mut writable = options.clone();
        writable.read_only = false;
        let writable = PostgresAdapter
            .connect(&writable, "rowbeacon_readonly")
            .await
            .unwrap();
        assert!(writable.comparison_rows(&spec).await.is_err());

        // Store successful and failed comparisons locally, keep workspaces
        // isolated, and delete them on request.
        let id = comparison::record_comparison(
            pool,
            workspace,
            &source,
            &snapshot_source,
            &ComparisonOptions {
                ignore_columns: vec!["status".to_owned()],
                normalization: "trimmed".to_owned(),
            },
            Some(&snapshot_comparison),
            None,
        )
        .await
        .unwrap();
        let history = comparison::comparisons(pool, workspace).await.unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, id);
        assert_eq!(history[0].result.as_ref().unwrap().unchanged, 40);
        assert!(
            comparison::comparisons(pool, "other workspace")
                .await
                .unwrap()
                .is_empty()
        );
        let failed_id = comparison::record_comparison(
            pool,
            workspace,
            &source,
            &snapshot_source,
            &ComparisonOptions::default(),
            None,
            Some("Simulated comparison failure."),
        )
        .await
        .unwrap();
        assert_eq!(
            comparison::comparisons(pool, workspace)
                .await
                .unwrap()
                .len(),
            2
        );
        comparison::delete_comparison(pool, workspace, &id)
            .await
            .unwrap();
        assert!(
            comparison::delete_comparison(pool, workspace, &failed_id)
                .await
                .is_ok()
        );
        assert!(
            comparison::delete_comparison(pool, workspace, &id)
                .await
                .is_err()
        );
    }
}
