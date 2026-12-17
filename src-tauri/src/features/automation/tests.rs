use super::{
    engine::{Automation, Trigger},
    model::{Definition, Parameters},
    repository as repo,
    schedule::{self, Cadence, Missed, SaveSchedule, Specification},
};
use crate::{
    core::state::Services,
    database::{
        model::{Environment, SslMode},
        registry::EngineRegistry,
        session_manager::SessionManager,
    },
    features::{
        ai::service::AiService,
        connections::{
            ConnectionService, models::ConnectionInput, validation::parse_connection_url,
        },
        settings::service::SettingsService,
        verification::{self, Check, Config},
        workspaces::service::WorkspaceService,
    },
    security::credentials::{CredentialManager, MemoryCredentialStore},
    storage::Storage,
};
use serde_json::json;
use std::{sync::Arc, time::Duration};

fn definition(connection: &str, rule: &str) -> Definition {
    serde_json::from_value(json!({
        "format":1,"name":"Payment integrity","connectionId":connection,
        "steps":[
            {"id":"verify","action":{"kind":"verify_rule","ruleId":rule}},
            {"id":"detect","when":{"kind":"failed","step":"verify"},"action":{"kind":"incident","source":"verify","severity":"high","cooldownSeconds":3600}},
            {"id":"notify","when":{"kind":"step_succeeded","step":"detect"},"action":{"kind":"notify","source":"detect"}},
            {"id":"investigate","when":{"kind":"step_succeeded","step":"detect"},"action":{"kind":"open_investigation","source":"detect"}},
            {"id":"evidence","when":{"kind":"step_succeeded","step":"investigate"},"action":{"kind":"capture_summary","source":"investigate"}},
            {"id":"integrity","dependsOn":["evidence"],"action":{"kind":"check_evidence","source":"evidence"}}
        ]
    })).unwrap()
}

#[test]
fn imports_reject_forward_dependencies_and_executable_actions() {
    let mut book = definition(&repo::id(), &repo::id());
    assert!(book.validate().is_ok());
    book.steps[0].depends_on.push("detect".into());
    assert!(book.validate().is_err());
    assert!(
        serde_json::from_value::<Definition>(json!({
            "format":1,"name":"Untrusted","connectionId":repo::id(),
            "steps":[{"id":"run","action":{"kind":"execute","script":"ignored"}}]
        }))
        .is_err()
    );
}

#[tokio::test]
async fn approved_payment_playbook_runs_on_postgres_and_deduplicates_incidents() {
    let Ok(url) = std::env::var("ROWBEACON_POSTGRES_URL") else {
        return;
    };
    let harness = sqlx::PgPool::connect(&url).await.unwrap();
    sqlx::query("CREATE TABLE IF NOT EXISTS analytics.automation_payments(id bigint PRIMARY KEY, payment_reference text NOT NULL)").execute(&harness).await.unwrap();
    sqlx::query("GRANT SELECT ON analytics.automation_payments TO rowbeacon_readonly")
        .execute(&harness)
        .await
        .unwrap();
    sqlx::query("DELETE FROM analytics.automation_payments")
        .execute(&harness)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO analytics.automation_payments VALUES (1,'synthetic-one'),(2,'synthetic-two')",
    )
    .execute(&harness)
    .await
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let storage = Arc::new(
        Storage::open(&dir.path().join("automation.sqlite"))
            .await
            .unwrap(),
    );
    let workspaces = Arc::new(WorkspaceService::new(storage.clone()));
    let workspace = workspaces.ensure_default().await.unwrap().id;
    let registry = Arc::new(EngineRegistry::new());
    let credentials = Arc::new(CredentialManager::new(Arc::new(
        MemoryCredentialStore::default(),
    )));
    let connections = Arc::new(ConnectionService::new(
        storage.clone(),
        credentials.clone(),
        registry.clone(),
        Arc::new(SessionManager::new(registry)),
    ));
    let mut config = parse_connection_url(&url).unwrap().config;
    config.read_only = true;
    config.username = "rowbeacon_readonly".into();
    config.ssl_mode = SslMode::Disable;
    let profile = connections
        .save(
            &workspace,
            ConnectionInput {
                id: None,
                workspace_id: None,
                name: "Automation fixture".into(),
                environment: Environment::Development,
                config,
                color: None,
                description: None,
                password: Some("rowbeacon_readonly".into()),
                remember_password: false,
            },
        )
        .await
        .unwrap();
    let rule = verification::save(
        storage.pool(),
        &workspace,
        None,
        Config {
            name: "Duplicate payment references".into(),
            description: String::new(),
            severity: "high".into(),
            connection_id: profile.id.clone(),
            database: profile.config.database.clone(),
            schema: "analytics".into(),
            table: "automation_payments".into(),
            column: "payment_reference".into(),
            key_column: "id".into(),
            check: Check::Duplicate,
            permitted_violations: 0,
            tags: vec![],
        },
        true,
        false,
    )
    .await
    .unwrap();
    let book = repo::save(
        storage.pool(),
        &workspace,
        None,
        definition(&profile.id, &rule.id),
    )
    .await
    .unwrap();
    assert!(!book.approved);
    repo::set_state(storage.pool(), &workspace, &book.id, "enabled")
        .await
        .unwrap();
    let engine = Arc::new(Automation::open(&storage).await.unwrap());
    assert!(Automation::open(&storage).await.is_err());
    let start = || async {
        let book = repo::get(storage.pool(), &workspace, &book.id, None)
            .await
            .unwrap();
        engine
            .start(
                storage.clone(),
                connections.clone(),
                workspace.clone(),
                book,
                Parameters::new(),
                Trigger {
                    schedule: None,
                    selected_step: None,
                    ai: None,
                },
            )
            .await
    };
    assert!(start().await.is_err());
    engine
        .approve(&storage, &connections, &workspace, &book.id, book.version)
        .await
        .unwrap();
    let services = Services {
        storage: storage.clone(),
        workspaces: workspaces.clone(),
        settings: Arc::new(SettingsService::new(storage.clone(), workspaces)),
        connections: connections.clone(),
        automation: engine.clone(),
        ai: Arc::new(AiService::new(credentials.clone()).unwrap()),
        credentials,
    };
    let begun = std::time::Instant::now();
    let passing = start().await.unwrap();
    let initial = await_run(storage.pool(), &workspace, &passing).await;
    assert_eq!(initial[0]["result"]["rules"][0]["outcome"], "passed");
    assert!(
        repo::incidents(storage.pool(), &workspace, 0)
            .await
            .unwrap()
            .is_empty()
    );
    let schedule_id = schedule::save(
        storage.pool(),
        &workspace,
        SaveSchedule {
            id: None,
            playbook_id: book.id.clone(),
            version: book.version,
            parameters: Parameters::new(),
            specification: Specification {
                cadence: Cadence::Interval,
                timezone: "UTC".into(),
                starts_local: (chrono::Utc::now() + chrono::Duration::minutes(3))
                    .format("%Y-%m-%dT%H:%M")
                    .to_string(),
                interval_minutes: Some(1),
                missed: Missed::Latest,
            },
        },
    )
    .await
    .unwrap();
    let due = schedule::list(storage.pool(), &workspace).await.unwrap()[0]
        .next_at
        .unwrap();
    schedule::set_state(storage.pool(), &workspace, &schedule_id, "paused")
        .await
        .unwrap();
    schedule::tick(&services, due).await.unwrap();
    assert_eq!(
        schedule::list(storage.pool(), &workspace).await.unwrap()[0].next_at,
        Some(due)
    );
    schedule::set_state(storage.pool(), &workspace, &schedule_id, "enabled")
        .await
        .unwrap();

    // Only the external harness can mutate these synthetic records.
    sqlx::query(
        "UPDATE analytics.automation_payments SET payment_reference='synthetic-one' WHERE id=2",
    )
    .execute(&harness)
    .await
    .unwrap();
    for at in [due, due + 60] {
        let (first, second) =
            tokio::join!(schedule::tick(&services, at), schedule::tick(&services, at));
        first.unwrap();
        second.unwrap();
        let id: String =
            sqlx::query_scalar("SELECT id FROM automation_runs WHERE schedule_id=? AND due_at=?")
                .bind(&schedule_id)
                .bind(at)
                .fetch_one(storage.pool())
                .await
                .unwrap();
        let steps = await_run(storage.pool(), &workspace, &id).await;
        assert_eq!(steps[0]["result"]["rules"][0]["outcome"], "failed");
        assert_eq!(steps[4]["result"]["evidence"].as_array().unwrap().len(), 1);
        let evidence = steps[4]["result"]["evidence"][0].as_str().unwrap();
        let item = crate::features::evidence::get_item(storage.pool(), &workspace, evidence)
            .await
            .unwrap();
        assert_eq!(item.capture_method, "automation_verification_summary");
        assert!(item.source_records.is_none());
        assert_eq!(item.content_hash.len(), 64);
        assert_eq!(steps[5]["result"]["integrity"][0]["status"], "verified");
        let linked: Option<String> = sqlx::query_scalar(
            "SELECT investigation_id FROM verification_runs WHERE automation_run_id=?",
        )
        .bind(&id)
        .fetch_one(storage.pool())
        .await
        .unwrap();
        assert_eq!(
            linked.as_deref(),
            steps[3]["result"]["investigations"][0].as_str()
        );
    }
    let incidents = repo::incidents(storage.pool(), &workspace, 0)
        .await
        .unwrap();
    assert_eq!(incidents.len(), 1);
    assert_eq!(incidents[0].occurrences, 2);
    assert!(incidents[0].investigation_id.is_some());
    assert_eq!(
        repo::notifications(storage.pool(), &workspace)
            .await
            .unwrap()
            .len(),
        1
    );
    sqlx::query(
        "UPDATE analytics.automation_payments SET payment_reference='synthetic-two' WHERE id=2",
    )
    .execute(&harness)
    .await
    .unwrap();
    schedule::tick(&services, due + 120).await.unwrap();
    let corrected: String =
        sqlx::query_scalar("SELECT id FROM automation_runs WHERE schedule_id=? AND due_at=?")
            .bind(&schedule_id)
            .bind(due + 120)
            .fetch_one(storage.pool())
            .await
            .unwrap();
    assert_eq!(
        await_run(storage.pool(), &workspace, &corrected).await[0]["result"]["rules"][0]["outcome"],
        "passed"
    );
    let incident = &incidents[0];
    repo::update_incident(
        storage.pool(),
        &workspace,
        &incident.id,
        super::model::IncidentStatus::Resolved,
        super::model::Severity::High,
        "Synthetic correction confirmed",
    )
    .await
    .unwrap();
    assert_eq!(
        repo::incidents(storage.pool(), &workspace, 0)
            .await
            .unwrap()[0]
            .status,
        "resolved"
    );
    let mut changed = rule.config;
    changed.permitted_violations = 9_000;
    verification::save(
        storage.pool(),
        &workspace,
        Some(rule.id.clone()),
        changed,
        true,
        false,
    )
    .await
    .unwrap();
    assert!(start().await.is_err());
    let elapsed = begun.elapsed();
    eprintln!(
        "Four automation runs, two captures and duplicate scheduler ticks: {} ms",
        elapsed.as_millis()
    );
    use crate::features::evidence::{self, RedactionStatus};
    let expanded: Definition = serde_json::from_value(json!({
        "format": 1,"name":"Approved bounded payment review","connectionId":profile.id,
        "parameters":[{"name":"reference","kind":"string"},{"name":"minimum","kind":"integer"}],
        "steps":[
            {"id":"read","action":{"kind":"select_records","query":{"database":profile.config.database,"schema":"analytics","table":"automation_payments","keyColumn":"payment_reference","columns":["id"],"keyParameter":"reference","maxRecords":5}}},
            {"id":"guard","when":{"kind":"count_above","step":"read","parameter":"minimum"},"action":{"kind":"verify_rule","ruleId":rule.id}},
            {"id":"snapshot","when":{"kind":"records_found","step":"read"},"action":{"kind":"save_snapshot","source":"read","name":"Approved payment record"}},
            {"id":"describe","action":{"kind":"inspect_table","database":profile.config.database,"schema":"analytics","table":"automation_payments"}},
            {"id":"detect","action":{"kind":"incident","source":"guard","severity":"high","recurrence":"linked_incident"}},
            {"id":"case","action":{"kind":"open_investigation","source":"detect"}},
            {"id":"observation","action":{"kind":"record_observation","source":"case","title":"Payment review","text":"Review this verification.","severity":"medium"}},
            {"id":"notes","action":{"kind":"record_note","source":"case","text":"Check the payment reference."}},
            {"id":"bookmarks","action":{"kind":"bookmark_records","source":"case","records":"read"}},
            {"id":"capture","action":{"kind":"capture_records","source":"case","records":"read","columns":["id"],"maskColumns":["id"],"maxRecords":1}},
            {"id":"integrity","action":{"kind":"check_evidence","source":"capture"}}
        ]
    })).unwrap();
    let mut expanded = expanded;
    // Match by the unique primary key. Use the text column as the masked evidence.
    let crate::features::automation::model::Action::SelectRecords { query } =
        &mut expanded.steps[0].action
    else {
        panic!()
    };
    query.key_column = "id".into();
    query.columns = vec!["payment_reference".into()];
    query.key_parameter = Some("payment_id".into());
    expanded.parameters[0].name = "payment_id".into();
    expanded.parameters[0].kind = super::model::ParameterKind::Integer;
    let crate::features::automation::model::Action::CaptureRecords {
        columns,
        mask_columns,
        ..
    } = &mut expanded.steps[9].action
    else {
        panic!()
    };
    *columns = vec!["payment_reference".into()];
    *mask_columns = columns.clone();
    let mut checked = verification::rule(storage.pool(), &workspace, &rule.id)
        .await
        .unwrap()
        .config;
    checked.permitted_violations = 0;
    verification::save(
        storage.pool(),
        &workspace,
        Some(rule.id.clone()),
        checked,
        true,
        false,
    )
    .await
    .unwrap();
    sqlx::query(
        "UPDATE analytics.automation_payments SET payment_reference='synthetic-one' WHERE id=2",
    )
    .execute(&harness)
    .await
    .unwrap();
    let expanded = repo::save(storage.pool(), &workspace, None, expanded)
        .await
        .unwrap();
    repo::set_state(storage.pool(), &workspace, &expanded.id, "enabled")
        .await
        .unwrap();
    engine
        .approve(
            &storage,
            &connections,
            &workspace,
            &expanded.id,
            expanded.version,
        )
        .await
        .unwrap();
    let expanded = repo::get(storage.pool(), &workspace, &expanded.id, None)
        .await
        .unwrap();
    let parameters = Parameters::from([
        ("payment_id".into(), json!(1)),
        ("minimum".into(), json!(0)),
    ]);
    let run = engine
        .start(
            storage.clone(),
            connections.clone(),
            workspace.clone(),
            expanded.clone(),
            parameters.clone(),
            Trigger {
                schedule: None,
                selected_step: None,
                ai: None,
            },
        )
        .await
        .unwrap();
    let steps = await_run_steps(storage.pool(), &workspace, &run, 11).await;
    assert_eq!(steps[0]["result"]["recordCount"], 1);
    assert_eq!(
        steps[3]["result"]["metadata"]["table"],
        "automation_payments"
    );
    for step in &steps[6..9] {
        assert_eq!(step["result"]["entries"].as_array().unwrap().len(), 1);
    }
    let capture = steps[9]["result"]["evidence"][0].as_str().unwrap();
    let item = evidence::get_item(storage.pool(), &workspace, capture)
        .await
        .unwrap();
    assert_eq!(item.redaction_status, RedactionStatus::Redacted);
    let preview = evidence::preview(storage.pool(), storage.data_dir(), &workspace, capture)
        .await
        .unwrap();
    let envelope = preview.json.unwrap();
    assert!(!envelope.to_string().contains("synthetic-one"));
    assert_eq!(envelope["content"]["rows"][0][0]["value"], "[redacted]");
    assert_eq!(steps[10]["result"]["integrity"][0]["status"], "verified");
    let rejected = Parameters::from([
        ("payment_id".into(), json!("1 OR 1=1")),
        ("minimum".into(), json!(0)),
    ]);
    assert!(
        engine
            .start(
                storage.clone(),
                connections.clone(),
                workspace.clone(),
                expanded.clone(),
                rejected,
                Trigger {
                    schedule: None,
                    selected_step: Some("read".into()),
                    ai: None
                }
            )
            .await
            .is_err()
    );
    let check = engine
        .start(
            storage.clone(),
            connections.clone(),
            workspace.clone(),
            expanded.clone(),
            parameters.clone(),
            Trigger {
                schedule: None,
                selected_step: Some("read".into()),
                ai: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        await_run_steps(storage.pool(), &workspace, &check, 1).await[0]["result"]["recordCount"],
        1
    );
    let first = steps[4]["result"]["incidents"][0].as_str().unwrap();
    repo::update_incident(
        storage.pool(),
        &workspace,
        first,
        super::model::IncidentStatus::Resolved,
        super::model::Severity::High,
        "Fixture recurrence verified",
    )
    .await
    .unwrap();
    let recurrence = engine
        .start(
            storage.clone(),
            connections.clone(),
            workspace.clone(),
            expanded,
            parameters,
            Trigger {
                schedule: None,
                selected_step: None,
                ai: None,
            },
        )
        .await
        .unwrap();
    let recurrence = await_run_steps(storage.pool(), &workspace, &recurrence, 11).await;
    let next = recurrence[4]["result"]["incidents"][0].as_str().unwrap();
    assert_ne!(first, next);
    let rows = repo::incidents(storage.pool(), &workspace, 0)
        .await
        .unwrap();
    assert_eq!(
        rows.iter()
            .find(|row| row.id == next)
            .unwrap()
            .recurred_from
            .as_deref(),
        Some(first)
    );
    assert_eq!(
        rows.iter().find(|row| row.id == first).unwrap().status,
        "resolved"
    );
    super::policy::save(
        storage.pool(),
        &workspace,
        super::policy::Policy {
            history_days: 7,
            evidence_days: Some(7),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    super::policy::prune(&storage, repo::now() + 8 * 86_400)
        .await
        .unwrap();
    assert!(
        evidence::get_item(storage.pool(), &workspace, capture)
            .await
            .unwrap()
            .deleted_at
            .is_some()
    );
    assert!(
        repo::timeline(storage.pool(), &workspace, &check)
            .await
            .unwrap()
            .is_empty()
    );
    sqlx::query(
        "UPDATE analytics.automation_payments SET payment_reference='synthetic-two' WHERE id=2",
    )
    .execute(&harness)
    .await
    .unwrap();
    engine.shutdown().await;
    drop(services);
    drop(engine);
    connections.shutdown().await;
    drop(connections);
    storage.pool().close().await;
    drop(storage);

    let restarted = Storage::open(&dir.path().join("automation.sqlite"))
        .await
        .unwrap();
    let interrupted = repo::id();
    sqlx::query("INSERT INTO automation_runs(id,workspace_id,playbook_id,version,connection_id,trigger,started_at,status) VALUES(?,?,?,?,?,'manual',?,'running')")
        .bind(&interrupted).bind(&workspace).bind(&book.id).bind(book.version).bind(&profile.id).bind(repo::now()).execute(restarted.pool()).await.unwrap();
    let _engine = Automation::open(&restarted).await.unwrap();
    let status: String = sqlx::query_scalar("SELECT status FROM automation_runs WHERE id=?")
        .bind(interrupted)
        .fetch_one(restarted.pool())
        .await
        .unwrap();
    assert_eq!(status, "interrupted");
    assert_eq!(
        schedule::list(restarted.pool(), &workspace).await.unwrap()[0].next_at,
        Some(due + 180)
    );
    harness.close().await;
}

async fn await_run(pool: &sqlx::SqlitePool, workspace: &str, id: &str) -> Vec<serde_json::Value> {
    await_run_steps(pool, workspace, id, 6).await
}

async fn await_run_steps(
    pool: &sqlx::SqlitePool,
    workspace: &str,
    id: &str,
    count: usize,
) -> Vec<serde_json::Value> {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let status: String =
                sqlx::query_scalar("SELECT status FROM automation_runs WHERE id=?")
                    .bind(id)
                    .fetch_one(pool)
                    .await
                    .unwrap();
            if status != "running" {
                let steps = repo::timeline(pool, workspace, id).await.unwrap();
                assert_eq!(status, "completed", "{steps:#?}");
                assert_eq!(steps.len(), count);
                return steps;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap()
}
