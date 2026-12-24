mod commands;
mod core;
mod database;
mod features;
mod security;
mod storage;

use commands::query::RunningQueries;
use core::state::AppState;
use std::sync::Arc;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "row_beacon_lib=info".into()),
        )
        .init();

    let mut builder = tauri::Builder::default();
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));
    }

    let app = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(AppState::new())
        .manage(RunningQueries::default())
        .manage(commands::export::Exports::default())
        .manage(commands::collaboration::DesktopHub::default())
        .setup(|app| {
            #[cfg(desktop)]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                #[cfg(any(windows, target_os = "linux"))]
                if let Err(error) = app.deep_link().register_all() {
                    tracing::warn!(%error, "deep-link registration failed");
                }
                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    let return_url = event.urls().iter().any(|url| {
                        url.scheme() == "rowbeacon"
                            && url.host_str().is_none_or(|host| host == "auth")
                            && url.path() == "/complete"
                    });
                    if return_url && let Some(window) = handle.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.unminimize();
                        let _ = window.set_focus();
                    }
                });
            }
            #[cfg(desktop)]
            if commands::automation::setup_tray(app).is_err() {
                tracing::warn!("system tray is unavailable");
            }
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                match state.initialize(&handle).await {
                    Ok(services) => {
                        commands::collaboration::spawn_pending_revocations(
                            handle.clone(),
                            services.clone(),
                        );
                        tauri::async_runtime::spawn(features::automation::delivery::run(
                            services.clone(),
                            handle.clone(),
                        ));
                        features::automation::schedule::run(services).await;
                    }
                    Err(error) => tracing::error!(code = error.code.as_str(), "startup failed"),
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::collaboration::collaboration_status,
            commands::collaboration::collaboration_health,
            commands::collaboration::collaboration_browser,
            commands::collaboration::collaboration_guest,
            commands::collaboration::collaboration_start,
            commands::collaboration::collaboration_poll,
            commands::collaboration::collaboration_cancel,
            commands::collaboration::collaboration_disconnect,
            commands::collaboration::collaboration_workspace,
            commands::automation::automation_playbooks,
            commands::automation::automation_versions,
            commands::automation::automation_save,
            commands::automation::automation_state,
            commands::automation::automation_approve,
            commands::automation::automation_run,
            commands::automation::automation_test_step,
            commands::automation::automation_policy,
            commands::automation::automation_cancel,
            commands::automation::automation_runs,
            commands::automation::automation_timeline,
            commands::automation::automation_incidents,
            commands::automation::automation_update_incident,
            commands::automation::automation_notifications,
            commands::automation::automation_mark_read,
            commands::automation::automation_paused,
            commands::automation::automation_schedules,
            commands::automation::automation_save_schedule,
            commands::automation::automation_schedule_state,
            commands::automation::automation_propose,
            commands::automation::automation_explain_incident,
            commands::automation::automation_validate,
            commands::automation::automation_notification_preferences,
            commands::automation::automation_webhook,
            commands::automation::automation_webhook_history,
            commands::automation::automation_test_webhook,
            commands::automation::automation_background,
            commands::ai::ai_configurations,
            commands::ai::ai_save_configuration,
            commands::ai::ai_remove_configuration,
            commands::ai::ai_discover_models,
            commands::ai::ai_generate,
            commands::ai::ai_cancel,
            commands::ai::ai_check_approval,
            commands::ai::ai_run_approved,
            commands::ai::ai_usage,
            commands::startup::initialize_application,
            commands::preferences::application_preferences,
            commands::startup::get_application_status,
            commands::startup::load_workspace,
            commands::startup::prepare_local_storage,
            commands::workspaces::list_workspaces,
            commands::workspaces::get_active_workspace,
            commands::workspaces::create_workspace,
            commands::workspaces::update_workspace,
            commands::workspaces::set_active_workspace,
            commands::connections::list_connections,
            commands::connections::get_connection,
            commands::connections::create_connection,
            commands::connections::update_connection,
            commands::connections::save_connection,
            commands::connections::duplicate_connection,
            commands::connections::delete_connection,
            commands::connections::remove_connection,
            commands::connections::test_connection,
            commands::connections::connect_database,
            commands::connections::open_connection,
            commands::connections::disconnect_database,
            commands::connections::get_connection_status,
            commands::connections::list_active_sessions,
            commands::connections::list_recent_connections,
            commands::connections::get_database_capabilities,
            commands::connections::parse_connection_url,
            commands::connections::check_credential_availability,
            commands::query::list_databases,
            commands::query::list_database_objects,
            commands::query::preview_table,
            commands::query::run_query,
            commands::verification::verification_rules,
            commands::verification::verification_preview,
            commands::verification::verification_save_rule,
            commands::verification::verification_delete_rule,
            commands::verification::verification_suites,
            commands::verification::verification_save_suite,
            commands::verification::verification_runs,
            commands::verification::verification_run,
            commands::verification::verification_link_run,
            commands::verification::verification_delete_run,
            commands::verification::verification_compare,
            commands::verification::verification_snapshots,
            commands::verification::verification_capture,
            commands::verification::verification_snapshot_data,
            commands::verification::verification_delete_snapshot,
            commands::verification::verification_compare_snapshots,
            commands::verification::verification_compare_datasets,
            commands::verification::verification_comparisons,
            commands::verification::verification_delete_comparison,
            commands::anomalies::anomaly_definitions,
            commands::anomalies::anomaly_save,
            commands::anomalies::anomaly_delete,
            commands::anomalies::anomaly_runs,
            commands::anomalies::anomaly_run,
            commands::anomalies::anomaly_delete_run,
            commands::anomalies::anomaly_link_run,
            commands::investigations::investigation_list,
            commands::investigations::investigation_get,
            commands::investigations::investigation_save,
            commands::investigations::investigation_delete,
            commands::investigations::investigation_entries,
            commands::investigations::investigation_save_entry,
            commands::investigations::investigation_delete_entry,
            commands::investigations::investigation_bookmark_query,
            commands::investigations::investigation_records,
            commands::query::stop_query,
            commands::query::list_schemas,
            commands::query::describe_table,
            commands::query::list_relationships,
            commands::query::get_schema_graph,
            commands::export::export_schema_diagram,
            commands::evidence::evidence_capture_schema_diagram,
            commands::query::query_needs_confirmation,
            commands::query::query_transaction,
            commands::query::saved_queries,
            commands::query::query_history_preferences,
            commands::query::delete_query_history,
            commands::query::list_query_history,
            commands::export::export_results,
            commands::export::cancel_export,
            commands::evidence::evidence_list,
            commands::evidence::evidence_detail,
            commands::evidence::evidence_preview,
            commands::evidence::evidence_verify,
            commands::evidence::evidence_delete,
            commands::evidence::evidence_capture_query,
            commands::evidence::evidence_capture_records,
            commands::evidence::evidence_capture_verification,
            commands::evidence::evidence_capture_attachment,
            commands::evidence::evidence_redaction_preview,
            commands::evidence::evidence_redact,
            commands::evidence::evidence_references,
            commands::evidence::evidence_finding_references,
            commands::evidence::evidence_link_finding,
            commands::evidence::evidence_unlink_finding,
            commands::evidence::evidence_sensitivity_suggestions,
            commands::evidence::evidence_storage_usage,
            commands::reports::report_templates,
            commands::reports::report_generate,
            commands::reports::report_list,
            commands::reports::report_get,
            commands::reports::report_save_draft,
            commands::reports::report_finalize,
            commands::reports::report_revise,
            commands::reports::report_revisions,
            commands::reports::report_delete,
            commands::reports::report_export,
            commands::bundle::bundle_list,
            commands::bundle::bundle_export,
            commands::bundle::bundle_delete,
            commands::bundle::bundle_import,
            commands::bundle::bundle_reviews,
            commands::bundle::bundle_review,
            commands::bundle::bundle_verify_review,
            commands::bundle::bundle_delete_review,
        ])
        .build(app_context())
        .expect("error while building tauri application");

    app.run(|handle, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            let handles = handle.try_state::<AppState>().and_then(|state| {
                state.services().ok().map(|services| {
                    (
                        Arc::clone(&services.automation),
                        Arc::clone(&services.connections),
                        Arc::clone(&services.storage),
                    )
                })
            });
            if let Some((automation, connections, storage)) = handles {
                tauri::async_runtime::block_on(async move {
                    automation.shutdown().await;
                    connections.shutdown().await;
                    storage.close().await;
                });
            }
        }
    });
}

#[cfg(test)]
fn app_context() -> tauri::Context<tauri::Wry> {
    tauri::test::mock_context(tauri::test::noop_assets())
}

#[cfg(not(test))]
fn app_context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

#[cfg(test)]
mod tests {
    use tauri::ipc::Origin;

    #[test]
    fn erd_commands_are_allowed_only_from_the_local_main_window() {
        let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        let authority = context.runtime_authority_mut();
        let remote = Origin::Remote {
            url: "https://example.test".parse().unwrap(),
        };

        for command in [
            "get_schema_graph",
            "export_schema_diagram",
            "evidence_capture_schema_diagram",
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
                    .is_none(),
                "{command} must be denied to other windows"
            );
            assert!(
                authority
                    .resolve_access(command, "main", "main", &remote)
                    .is_none(),
                "{command} must be denied to remote origins"
            );
        }
    }
}
