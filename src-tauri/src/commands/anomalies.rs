use crate::commands::query::RunningQueries;
use crate::core::{
    errors::{AppError, AppResult, ErrorCode},
    state::AppState,
};
use crate::features::anomalies::{self, AnomalyDefinition, AnomalyRun, AnomalySpec};
use tauri::State;

async fn context(
    state: &AppState,
) -> AppResult<(std::sync::Arc<crate::core::state::Services>, String)> {
    let services = state.services()?;
    let workspace = services.active_workspace_id().await?;
    Ok((services, workspace))
}

#[tauri::command]
pub async fn anomaly_definitions(state: State<'_, AppState>) -> AppResult<Vec<AnomalyDefinition>> {
    let (services, workspace) = context(&state).await?;
    anomalies::definitions(services.storage.pool(), &workspace).await
}

#[tauri::command]
pub async fn anomaly_save(
    state: State<'_, AppState>,
    id: Option<String>,
    spec: AnomalySpec,
) -> AppResult<AnomalyDefinition> {
    let (services, workspace) = context(&state).await?;
    anomalies::save_definition(services.storage.pool(), &workspace, id, spec).await
}

#[tauri::command]
pub async fn anomaly_delete(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation(
            "Confirm deletion of the anomaly definition.",
        ));
    }
    let (services, workspace) = context(&state).await?;
    anomalies::delete_definition(services.storage.pool(), &workspace, &id).await
}

#[tauri::command]
pub async fn anomaly_runs(
    state: State<'_, AppState>,
    jobs: State<'_, RunningQueries>,
    investigation_id: Option<String>,
    before_started_at: Option<String>,
    before_id: Option<String>,
) -> AppResult<Vec<AnomalyRun>> {
    let (services, workspace) = context(&state).await?;
    let before = match (before_started_at.as_deref(), before_id.as_deref()) {
        (Some(started_at), Some(id)) => Some((started_at, id)),
        (None, None) => None,
        _ => return Err(AppError::validation("Provide a complete run cursor.")),
    };
    anomalies::runs(
        services.storage.pool(),
        &workspace,
        investigation_id.as_deref(),
        before,
        || jobs.active_ids(&workspace),
    )
    .await
}

#[tauri::command]
pub async fn anomaly_run(
    state: State<'_, AppState>,
    jobs: State<'_, RunningQueries>,
    anomaly_id: String,
    execution_id: String,
    investigation_id: Option<String>,
) -> AppResult<AnomalyRun> {
    if uuid::Uuid::parse_str(&execution_id).is_err() {
        return Err(AppError::validation("Invalid execution ID."));
    }
    let (services, workspace) = context(&state).await?;
    let pool = services.storage.pool();
    let definition = anomalies::definition(pool, &workspace, &anomaly_id).await?;
    let spec = definition.spec.clone();
    let guard = jobs.register_pending(&execution_id, workspace.clone())?;
    let is_local_snapshot = matches!(spec.method, anomalies::AnomalyMethod::SnapshotChange { .. });
    if is_local_snapshot {
        anomalies::start_run(
            pool,
            &workspace,
            &spec,
            Some(&definition.id),
            &execution_id,
            investigation_id.as_deref(),
        )
        .await?;
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            anomalies::detect_snapshot_change(pool, &workspace, &spec),
        )
        .await;
        match result {
            Ok(Ok(outcome)) => {
                anomalies::finish_run(pool, &execution_id, "completed", Some(&outcome), None)
                    .await?
            }
            Ok(Err(error)) => {
                anomalies::finish_run(pool, &execution_id, "failed", None, Some(&error.message))
                    .await?
            }
            Err(_) => {
                anomalies::finish_run(
                    pool,
                    &execution_id,
                    "failed",
                    None,
                    Some("Snapshot change detection timed out."),
                )
                .await?
            }
        }
        return anomalies::run(pool, &workspace, &execution_id).await;
    }
    let connection = services
        .connections
        .live_connection(&workspace, &spec.connection_id)
        .await?;
    jobs.attach_connection(&execution_id, std::sync::Arc::clone(&connection))?;
    anomalies::start_run(
        pool,
        &workspace,
        &spec,
        Some(&definition.id),
        &execution_id,
        investigation_id.as_deref(),
    )
    .await?;
    let result = connection
        .detect_anomalies(&execution_id, &spec, guard.cancellation_flag())
        .await;
    match result {
        Ok(outcome) => {
            anomalies::finish_run(pool, &execution_id, "completed", Some(&outcome), None).await?
        }
        Err(error) => {
            anomalies::finish_run(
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
    anomalies::run(pool, &workspace, &execution_id).await
}

#[tauri::command]
pub async fn anomaly_link_run(
    state: State<'_, AppState>,
    run_id: String,
    investigation_id: String,
    create_observation: bool,
) -> AppResult<()> {
    let (services, workspace) = context(&state).await?;
    anomalies::link_run(
        services.storage.pool(),
        &workspace,
        &run_id,
        &investigation_id,
        create_observation,
    )
    .await
}

#[tauri::command]
pub async fn anomaly_delete_run(
    state: State<'_, AppState>,
    id: String,
    confirmed: bool,
) -> AppResult<()> {
    if !confirmed {
        return Err(AppError::validation("Confirm deletion of the anomaly run."));
    }
    let (services, workspace) = context(&state).await?;
    anomalies::delete_run(services.storage.pool(), &workspace, &id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{
        adapter::DatabaseAdapter, adapters::postgres::PostgresAdapter, model::SslMode,
    };
    use crate::features::anomalies::{
        AnomalyMethod, OutlierStatistic, ThresholdOperator, tests::spec,
    };
    use crate::features::connections::validation::parse_connection_url;
    use crate::features::verification::{SnapshotData, SnapshotSpec, save_snapshot};

    async fn readonly_connection() -> Option<(
        std::sync::Arc<dyn crate::database::adapter::DatabaseConnection>,
        String,
    )> {
        let Ok(url) = std::env::var("ROWBEACON_POSTGRES_URL") else {
            return None;
        };
        let mut options = parse_connection_url(&url).unwrap().config;
        options.read_only = true;
        options.ssl_mode = SslMode::Disable;
        options.username = "rowbeacon_readonly".to_owned();
        let connection = PostgresAdapter
            .connect(&options, "rowbeacon_readonly")
            .await
            .unwrap();
        Some((connection, options.database))
    }

    #[tokio::test]
    async fn postgres_detects_deterministic_anomalies_explains_limits_and_handles_zero_variance() {
        let Some((connection, database)) = readonly_connection().await else {
            return;
        };
        let mut definition = spec();
        definition.database = database.clone();
        definition.method = AnomalyMethod::Threshold {
            operator: ThresholdOperator::GreaterThan,
            threshold: "500000".to_owned(),
        };
        let outcome = connection
            .detect_anomalies(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(outcome.outcome, "no_observations");
        assert!(outcome.evaluated > 100);

        // Payments intentionally use varied synthetic amounts. Use a low
        // threshold to guarantee a bounded, explainable set of observations.
        definition.method = AnomalyMethod::Threshold {
            operator: ThresholdOperator::GreaterThan,
            threshold: "-1".to_owned(),
        };
        let outcome = connection
            .detect_anomalies(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(outcome.outcome, "observations");
        assert_eq!(outcome.total_anomalies, outcome.evaluated);
        assert!(!outcome.observations.is_empty());
        assert!(outcome.truncated);
        let first = &outcome.observations[0];
        assert_eq!(first.method, "threshold");
        assert!(first.record_reference.is_some());
        assert!(first.reason.contains("threshold"));
        assert!(first.expected.starts_with("<= -1"));

        // A single-value column has zero variance and must be inconclusive
        // rather than reporting every non-median row as an outlier.
        definition.schema = "investigation_demo".to_owned();
        definition.table = "verification_invoices".to_owned();
        definition.column = Some("total_cents".to_owned());
        definition.key_column = Some("id".to_owned());
        definition.minimum_sample = 2;
        definition.method = AnomalyMethod::NumericOutlier {
            statistic: OutlierStatistic::Iqr,
            threshold: "1.5".to_owned(),
        };
        // Two distinct invoice totals are not zero variance; compare stable
        // payment status values through status distribution below.
        definition.method = AnomalyMethod::StatusDistribution {
            expected: vec!["settled".to_owned()],
            minimum_share_percent: Some("60".to_owned()),
        };
        definition.column = Some("status".to_owned());
        definition.schema = "investigation_demo".to_owned();
        definition.table = "verification_payments".to_owned();
        definition.minimum_sample = 3;
        let outcome = connection
            .detect_anomalies(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(outcome.outcome, "observations");
        assert_eq!(outcome.total_anomalies, 1);
        assert!(outcome.observations[0].observed.contains("failed"));

        // MAD on a constant column reports zero dispersion explicitly.
        definition.schema = "public".to_owned();
        definition.table = "support_tickets".to_owned();
        definition.column = Some("priority".to_owned());
        definition.method = AnomalyMethod::NumericOutlier {
            statistic: OutlierStatistic::Mad,
            threshold: "3".to_owned(),
        };
        assert!(
            connection
                .detect_anomalies(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default()
                )
                .await
                .is_err()
        );
        definition.column = Some("amount_cents".to_owned());
        definition.table = "payments".to_owned();
        definition.schema = "public".to_owned();
        definition.method = AnomalyMethod::NumericOutlier {
            statistic: OutlierStatistic::ZScore,
            threshold: "1".to_owned(),
        };
        definition.minimum_sample = 20;
        let outcome = connection
            .detect_anomalies(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &Default::default(),
            )
            .await
            .unwrap();
        assert!(matches!(
            outcome.outcome.as_str(),
            "observations" | "no_observations"
        ));
        if outcome.outcome == "observations" {
            assert!(
                outcome
                    .observations
                    .iter()
                    .all(|item| item.record_reference.is_some())
            );
            assert!(
                outcome
                    .observations
                    .iter()
                    .all(|item| item.expected.contains("between"))
            );
        }
        let _ = AnomalyRun::clone;
    }

    #[tokio::test]
    async fn postgres_row_count_reports_threshold_and_insufficient_samples() {
        let Some((connection, database)) = readonly_connection().await else {
            return;
        };
        let mut definition = spec();
        definition.database = database;
        definition.column = None;
        definition.key_column = None;
        definition.minimum_sample = 1;
        definition.table = "customers".to_owned();
        definition.method = AnomalyMethod::RowCount {
            minimum: Some(1_000_000),
            maximum: None,
        };
        let outcome = connection
            .detect_anomalies(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(outcome.outcome, "observations");
        assert_eq!(outcome.observations[0].method, "row_count");
        assert!(outcome.observations[0].expected.contains("at least"));

        definition.method = AnomalyMethod::RowCount {
            minimum: Some(0),
            maximum: Some(1_000_000),
        };
        definition.minimum_sample = 500;
        let outcome = connection
            .detect_anomalies(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(outcome.outcome, "inconclusive");
        assert!(outcome.note.as_deref().unwrap().contains("Insufficient"));
    }

    #[tokio::test]
    async fn snapshot_change_detects_changed_added_and_missing_records() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("rowbeacon.db");
        let storage = crate::storage::Storage::open(&path).await.unwrap();
        let pool = storage.pool();
        let workspace = "00000000-0000-0000-0000-000000000001";
        let source_spec = SnapshotSpec {
            name: "Baseline".to_owned(),
            connection_id: "00000000-0000-0000-0000-000000000002".to_owned(),
            database: "rowbeacon_test".to_owned(),
            schema: "investigation_demo".to_owned(),
            table: "registrations".to_owned(),
            key_column: "id".to_owned(),
            key_filter: None,
            columns: vec!["email".to_owned(), "onboarding_completed_at".to_owned()],
        };
        let baseline = save_snapshot(
            pool,
            workspace,
            None,
            &source_spec,
            &SnapshotData {
                effective_key_filter: None,
                key_type: "int8".to_owned(),
                column_types: vec!["text".to_owned(), "timestamptz".to_owned()],
                rows: vec![
                    vec![Some("1".into()), Some("a@example.test".into()), None],
                    vec![
                        Some("2".into()),
                        Some("b@example.test".into()),
                        Some("2026-01-01 00:00:00+00".into()),
                    ],
                    vec![
                        Some("4".into()),
                        Some("d@example.test".into()),
                        Some("2026-01-01 00:00:00+00".into()),
                    ],
                    vec![
                        Some("5".into()),
                        Some("e@example.test".into()),
                        Some("2026-01-01 00:00:00+00".into()),
                    ],
                ],
                truncated: false,
            },
        )
        .await
        .unwrap();
        let followup = save_snapshot(
            pool,
            workspace,
            None,
            &source_spec,
            &SnapshotData {
                effective_key_filter: None,
                key_type: "int8".to_owned(),
                column_types: vec!["text".to_owned(), "timestamptz".to_owned()],
                rows: vec![
                    vec![
                        Some("1".into()),
                        Some("a@example.test".into()),
                        Some("2026-01-02 00:00:00+00".into()),
                    ],
                    vec![Some("3".into()), Some("c@example.test".into()), None],
                    vec![
                        Some("4".into()),
                        Some("d@example.test".into()),
                        Some("2026-01-01 00:00:00+00".into()),
                    ],
                    vec![
                        Some("5".into()),
                        Some("e@example.test".into()),
                        Some("2026-01-01 00:00:00+00".into()),
                    ],
                ],
                truncated: false,
            },
        )
        .await
        .unwrap();
        let mut definition = spec();
        definition.schema = "investigation_demo".to_owned();
        definition.table = "registrations".to_owned();
        definition.column = Some("onboarding_completed_at".to_owned());
        definition.minimum_sample = 1;
        definition.method = AnomalyMethod::SnapshotChange {
            baseline_snapshot_id: baseline.clone(),
            followup_snapshot_id: followup.clone(),
            column: Some("onboarding_completed_at".to_owned()),
            maximum_changed_records: 0,
            maximum_changed_percent: None,
        };
        let outcome = anomalies::detect_snapshot_change(pool, workspace, &definition)
            .await
            .unwrap();
        assert_eq!(outcome.outcome, "observations");
        assert_eq!(outcome.total_anomalies, 3);
        assert_eq!(outcome.observations.len(), 3);
        assert!(
            outcome
                .observations
                .iter()
                .any(|item| item.reason.contains("changed"))
        );
        assert!(
            outcome
                .observations
                .iter()
                .any(|item| item.reason.contains("missing"))
        );
        assert!(
            outcome
                .observations
                .iter()
                .any(|item| item.reason.contains("added"))
        );
        assert!(
            outcome
                .observations
                .iter()
                .all(|item| item.record_reference.is_some())
        );

        definition.method = AnomalyMethod::SnapshotChange {
            baseline_snapshot_id: baseline,
            followup_snapshot_id: followup,
            column: None,
            maximum_changed_records: 10,
            maximum_changed_percent: Some("100".to_owned()),
        };
        let _ = baseline;
        let outcome = anomalies::detect_snapshot_change(pool, workspace, &definition)
            .await
            .unwrap();
        assert_eq!(outcome.outcome, "no_observations");
    }

    #[tokio::test]
    async fn postgres_outlier_methods_explain_extremes_and_zero_variance() {
        let Some((connection, database)) = readonly_connection().await else {
            return;
        };
        for (statistic, threshold) in [
            (OutlierStatistic::Iqr, "1.5"),
            (OutlierStatistic::ZScore, "3"),
            (OutlierStatistic::Mad, "3"),
        ] {
            let mut definition = spec();
            definition.database = database.clone();
            definition.schema = "analytics".to_owned();
            definition.table = "anomaly_metrics".to_owned();
            definition.column = Some("metric".to_owned());
            definition.key_column = Some("id".to_owned());
            definition.minimum_sample = 5;
            definition.method = AnomalyMethod::NumericOutlier {
                statistic,
                threshold: threshold.to_owned(),
            };
            let outcome = connection
                .detect_anomalies(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default(),
                )
                .await
                .unwrap();
            assert_eq!(outcome.outcome, "observations");
            assert_eq!(outcome.total_anomalies, 1);
            assert_eq!(outcome.evaluated, 40);
            assert_eq!(outcome.observations.len(), 1);
            let observation = &outcome.observations[0];
            assert_eq!(observation.method, "numeric_outlier");
            assert_eq!(observation.record_reference.as_deref(), Some("40"));
            assert_eq!(observation.observed, "10000");
            assert_eq!(observation.column.as_deref(), Some("metric"));
            assert!(observation.expected.contains("between"));
            assert!(
                observation
                    .reason
                    .contains(if statistic == OutlierStatistic::Iqr {
                        "Interquartile range"
                    } else if statistic == OutlierStatistic::ZScore {
                        "Z-score"
                    } else {
                        "Median absolute deviation"
                    })
            );

            definition.column = Some("constant_metric".to_owned());
            let outcome = connection
                .detect_anomalies(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default(),
                )
                .await
                .unwrap();
            assert_eq!(outcome.outcome, "inconclusive");
            assert!(outcome.observations.is_empty());
            assert!(outcome.note.as_deref().unwrap().contains("zero"));
        }
    }

    #[tokio::test]
    async fn postgres_keeps_full_counts_and_limits_diagnostic_samples() {
        let Some((connection, database)) = readonly_connection().await else {
            return;
        };
        let mut definition = spec();
        definition.database = database;
        definition.schema = "analytics".to_owned();
        definition.table = "review_statuses".to_owned();
        definition.column = Some("status".to_owned());
        definition.key_column = Some("id".to_owned());
        let cancelled = connection
            .detect_anomalies(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &std::sync::atomic::AtomicBool::new(true),
            )
            .await
            .unwrap_err();
        assert_eq!(cancelled.code, ErrorCode::QueryCancelled);
        for minimum_share_percent in [Some("0.4".to_owned()), None] {
            definition.method = AnomalyMethod::StatusDistribution {
                expected: vec!["expected".to_owned()],
                minimum_share_percent,
            };
            let result = connection
                .detect_anomalies(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default(),
                )
                .await
                .unwrap();
            assert_eq!(result.evaluated, 201);
            assert_eq!(result.total_anomalies, 100);
            assert_eq!(result.observations.len(), 50);
            assert!(result.observations[0].observed.contains("(truncated)"));
        }
        definition.column = Some("id".to_owned());
        definition.method = AnomalyMethod::Threshold {
            operator: ThresholdOperator::GreaterThan,
            threshold: "150".to_owned(),
        };
        let result = connection
            .detect_anomalies(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(result.total_anomalies, 51);
        assert_eq!(result.observations.len(), 50);
        assert!(result.truncated);

        definition.column = Some("precise_metric".to_owned());
        for statistic in [OutlierStatistic::Iqr, OutlierStatistic::Mad] {
            definition.method = AnomalyMethod::NumericOutlier {
                statistic,
                threshold: "1.5".to_owned(),
            };
            let result = connection
                .detect_anomalies(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default(),
                )
                .await
                .unwrap();
            assert_eq!(result.evaluated, 201);
            assert_eq!(result.outcome, "no_observations");
        }
    }

    #[tokio::test]
    async fn postgres_checks_exact_quartiles_and_finite_bounds() {
        let Some((connection, database)) = readonly_connection().await else {
            return;
        };
        let mut definition = spec();
        definition.database = database;
        definition.schema = "analytics".to_owned();
        definition.table = "review_numeric_precision".to_owned();
        definition.key_column = Some("id".to_owned());
        definition.minimum_sample = 3;
        for (column, statistic, threshold, total) in [
            ("quartile", OutlierStatistic::Iqr, "0.5", 1),
            ("midpoint", OutlierStatistic::Mad, "1.4", 2),
            ("invalid", OutlierStatistic::ZScore, "3", 0),
        ] {
            definition.column = Some(column.to_owned());
            definition.method = AnomalyMethod::NumericOutlier {
                statistic,
                threshold: threshold.to_owned(),
            };
            let result = connection
                .detect_anomalies(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default(),
                )
                .await
                .unwrap();
            assert_eq!(result.total_anomalies, total);
            assert_eq!(
                result.outcome,
                if total == 0 {
                    "inconclusive"
                } else {
                    "observations"
                }
            );
        }
    }

    #[tokio::test]
    async fn postgres_rejects_unsafe_anomaly_targets_and_requires_readonly_role() {
        let Some((connection, database)) = readonly_connection().await else {
            return;
        };
        let mut definition = spec();
        definition.database = database.clone();
        definition.column = Some("metric".to_owned());
        definition.key_column = Some("id".to_owned());
        definition.method = AnomalyMethod::Threshold {
            operator: ThresholdOperator::GreaterThan,
            threshold: "100".to_owned(),
        };
        definition.schema = "analytics".to_owned();
        definition.table = "missing_table".to_owned();
        assert!(
            connection
                .detect_anomalies(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default()
                )
                .await
                .is_err()
        );
        definition.table = "anomaly_metrics".to_owned();
        definition.column = Some("missing_column".to_owned());
        assert!(
            connection
                .detect_anomalies(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default()
                )
                .await
                .is_err()
        );
        definition.column = Some("status".to_owned());
        assert!(
            connection
                .detect_anomalies(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default()
                )
                .await
                .is_err()
        );
        definition.schema = "public".to_owned();
        definition.table = "data_types_demo".to_owned();
        definition.column = Some("ratio".to_owned());
        definition.key_column = Some("id".to_owned());
        assert!(
            connection
                .detect_anomalies(
                    &uuid::Uuid::new_v4().to_string(),
                    &definition,
                    &Default::default()
                )
                .await
                .is_err()
        );

        let Ok(url) = std::env::var("ROWBEACON_POSTGRES_URL") else {
            return;
        };
        let mut options = parse_connection_url(&url).unwrap().config;
        options.read_only = false;
        options.ssl_mode = SslMode::Disable;
        options.username = "rowbeacon_readonly".to_owned();
        let writable = PostgresAdapter
            .connect(&options, "rowbeacon_readonly")
            .await
            .unwrap();
        definition.schema = "analytics".to_owned();
        definition.table = "anomaly_metrics".to_owned();
        definition.column = Some("metric".to_owned());
        let error = writable
            .detect_anomalies(
                &uuid::Uuid::new_v4().to_string(),
                &definition,
                &Default::default(),
            )
            .await
            .unwrap_err();
        assert!(error.message.contains("read-only"));
    }
}
