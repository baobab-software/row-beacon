use super::{
    model::{Action, Condition, Parameters, Playbook, RuleResult},
    records::{self, RecordRead},
    repository as repo,
};
use crate::{
    core::errors::{AppError, AppResult, ErrorCode},
    database::adapter::DatabaseConnection,
    features::{
        connections::ConnectionService,
        evidence::sha256_hex,
        investigations::{self, InvestigationInput, Priority, Status},
        verification,
    },
    storage::Storage,
};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub struct Trigger {
    pub schedule: Option<Dispatch>,
    pub selected_step: Option<String>,
    pub ai: Option<Arc<crate::features::ai::service::AiService>>,
}

pub struct Dispatch {
    pub id: String,
    pub due: i64,
    pub expected: i64,
    pub revision: String,
    pub next: Option<i64>,
}

#[derive(Default)]
pub struct Automation {
    jobs: Mutex<HashMap<String, Arc<Job>>>,
    stopping: AtomicBool,
    _instance_lock: Option<std::fs::File>,
}

type Query = (Arc<dyn DatabaseConnection>, String);

struct Job {
    workspace: String,
    cancelled: AtomicBool,
    cancel_signal: tokio::sync::Notify,
    query: Mutex<Option<Query>>,
}

struct Reservation<'a> {
    engine: &'a Automation,
    run: String,
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if let Ok(mut jobs) = self.engine.jobs.lock() {
            jobs.remove(&self.run);
        }
    }
}

#[derive(Default)]
struct StepResult {
    status: &'static str,
    rules: Vec<RuleResult>,
    incidents: Vec<(String, u32)>,
    investigations: Vec<String>,
    evidence: Vec<String>,
    integrity: Vec<Value>,
    records: Option<RecordRead>,
    metadata: Option<Value>,
    entries: Vec<String>,
    snapshots: Vec<String>,
    ai_review: Option<String>,
    reports: Vec<String>,
    comparison: Option<Value>,
}

impl StepResult {
    fn completed() -> Self {
        Self {
            status: "completed",
            ..Self::default()
        }
    }
}

struct Scope {
    fingerprint: String,
    connection_config: String,
    snapshots: BTreeMap<String, (verification::SnapshotSpec, verification::SnapshotData)>,
    rules: BTreeMap<String, (Option<String>, Vec<verification::Rule>)>,
}

fn scope_changed() -> AppError {
    AppError::validation(
        "The connection, rule versions or suite membership changed. Review and approve this playbook again.",
    )
}

async fn resolve_scope(
    pool: &SqlitePool,
    connections: &ConnectionService,
    workspace: &str,
    book: &Playbook,
) -> AppResult<Scope> {
    book.definition.validate()?;
    let profile = connections
        .profile(workspace, &book.definition.connection_id)
        .await?;
    let engine = connections.engine_definition(profile.config.engine);
    let dialect = engine
        .dialect
        .filter(|_| profile.config.read_only && engine.capabilities.supports_automation)
        .ok_or_else(|| {
            AppError::validation("Use a saved read-only connection that supports automation.")
        })?;
    let suites = verification::suites(pool, workspace).await?;
    let mut steps = BTreeMap::new();
    let mut snapshots = BTreeMap::new();
    let mut identity = Vec::new();
    let mut total = 0;
    for step in &book.definition.steps {
        let (suite, ids) = match &step.action {
            Action::VerifyRule { rule_id } => (None, vec![rule_id.clone()]),
            Action::VerifySuite { suite_id } => {
                let suite = suites
                    .iter()
                    .find(|suite| &suite.id == suite_id)
                    .ok_or_else(|| AppError::validation("A verification suite is unavailable."))?;
                (Some(suite_id.clone()), suite.rule_ids.clone())
            }
            Action::UseInvestigation { investigation_id } => {
                let case = investigations::get(pool, workspace, investigation_id).await?;
                if case.status == "archived"
                    || case.connection_id.as_deref() != Some(profile.id.as_str())
                {
                    return Err(AppError::validation(
                        "Choose an active investigation on the approved connection.",
                    ));
                }
                continue;
            }
            Action::CompareVerifications {
                baseline_run_id, ..
            } => {
                let baseline = verification::run(pool, workspace, baseline_run_id).await?;
                if baseline.config.connection_id != profile.id
                    || baseline.status != "completed"
                    || baseline.result.is_none()
                {
                    return Err(AppError::validation(
                        "Choose a completed verification run on the approved connection.",
                    ));
                }
                continue;
            }
            Action::CompareSnapshot { baseline_id } => {
                let (spec, data) = verification::snapshot(pool, workspace, baseline_id).await?;
                if spec.connection_id != book.definition.connection_id || data.truncated {
                    return Err(AppError::validation(
                        "Choose a complete baseline from the approved connection.",
                    ));
                }
                spec.validate()?;
                snapshots.insert(step.id.clone(), (spec, data));
                continue;
            }
            _ => continue,
        };
        total += ids.len();
        if total > 32 || ids.is_empty() {
            return Err(AppError::validation(
                "Use 1 to 32 verification rules per execution.",
            ));
        }
        let mut rules = Vec::new();
        for id in ids {
            let rule = verification::rule(pool, workspace, &id).await?;
            if !rule.enabled
                || rule.archived
                || rule.config.connection_id != book.definition.connection_id
            {
                return Err(AppError::validation(
                    "Use enabled verification rules on the approved connection.",
                ));
            }
            verification::plan(dialect, &rule.config)?;
            identity.push((&step.id, rule.id.clone(), rule.version));
            rules.push(rule);
        }
        steps.insert(step.id.clone(), (suite, rules));
    }
    let data = serde_json::to_vec(&(
        &book.definition,
        &profile.config,
        profile.environment,
        identity,
    ))
    .map_err(|_| AppError::internal())?;
    Ok(Scope {
        fingerprint: sha256_hex(&data),
        connection_config: repo::encode(&profile.config)?,
        rules: steps,
        snapshots,
    })
}

impl Automation {
    pub async fn open(storage: &Storage) -> AppResult<Self> {
        let path = storage.data_dir().join("automation.lock");
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .map_err(|_| AppError::storage())?;
        lock.try_lock().map_err(|_| {
            AppError::validation(
                "Another RowBeacon instance is already using this workspace storage.",
            )
        })?;
        recover(storage.pool()).await?;
        Ok(Self {
            _instance_lock: Some(lock),
            ..Self::default()
        })
    }
    pub fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::Acquire)
    }
    pub async fn approve(
        &self,
        storage: &Storage,
        connections: &ConnectionService,
        workspace: &str,
        id: &str,
        version: i64,
    ) -> AppResult<()> {
        let book = repo::get(storage.pool(), workspace, id, Some(version)).await?;
        let scope = resolve_scope(storage.pool(), connections, workspace, &book).await?;
        repo::approve(storage.pool(), workspace, &book, &scope.fingerprint).await
    }

    pub async fn start(
        self: &Arc<Self>,
        storage: Arc<Storage>,
        connections: Arc<ConnectionService>,
        workspace: String,
        book: Playbook,
        parameters: Parameters,
        trigger: Trigger,
    ) -> AppResult<String> {
        if self.stopping.load(Ordering::Acquire) {
            return Err(AppError::validation("Automation is shutting down."));
        }
        book.definition.validate_parameters(&parameters)?;
        if book.state != "enabled" {
            return Err(AppError::validation(
                "Enable the playbook before running it.",
            ));
        }
        if let Some(id) = &trigger.selected_step {
            let testable = book
                .definition
                .steps
                .iter()
                .any(|step| &step.id == id && step.action.can_test_independently());
            if !testable || trigger.schedule.is_some() {
                return Err(AppError::validation(
                    "Choose a read-only step that can run independently.",
                ));
            }
        }
        let pool = storage.pool();
        let scope = resolve_scope(pool, &connections, &workspace, &book).await?;
        let run = repo::id();
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(repo::db)?;
        let eligible: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM automation_playbooks p JOIN automation_approvals a ON a.playbook_id=p.id AND a.version=p.current_version
            WHERE p.id=? AND p.workspace_id=? AND p.current_version=? AND p.state='enabled' AND a.scope_hash=?
            AND NOT EXISTS(SELECT 1 FROM automation_controls WHERE workspace_id=p.workspace_id AND paused=1))")
            .bind(&book.id).bind(&workspace).bind(book.version).bind(&scope.fingerprint).fetch_one(&mut *tx).await.map_err(repo::db)?;
        if !eligible {
            return Err(scope_changed());
        }
        let (active, global, limit, history): (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
            (SELECT count(*) FROM automation_runs WHERE status='running' AND workspace_id=?),
            (SELECT count(*) FROM automation_runs WHERE status='running'),
            coalesce((SELECT concurrent_runs FROM automation_policy WHERE workspace_id=?),2),
            (SELECT count(*) FROM automation_runs WHERE workspace_id=?)",
        )
        .bind(&workspace)
        .bind(&workspace)
        .bind(&workspace)
        .fetch_one(&mut *tx)
        .await
        .map_err(repo::db)?;
        if active >= limit || global >= 4 {
            return Err(AppError::new(
                ErrorCode::SessionAlreadyExists,
                "Automation is at its concurrent execution limit.",
            ));
        }
        if history >= 5000 {
            return Err(AppError::validation(
                "Automation has reached its execution or history limit.",
            ));
        }
        let (schedule, due) = if let Some(dispatch) = &trigger.schedule {
            let next_state = if dispatch.next.is_some() {
                "enabled"
            } else {
                "completed"
            };
            let claimed = sqlx::query("UPDATE automation_schedules SET next_at=?,last_at=?,state=? WHERE id=? AND workspace_id=? AND playbook_id=? AND version=? AND state='enabled' AND next_at=? AND revision=?")
                .bind(dispatch.next).bind(dispatch.due).bind(next_state).bind(&dispatch.id).bind(&workspace)
                .bind(&book.id).bind(book.version).bind(dispatch.expected).bind(&dispatch.revision).execute(&mut *tx).await.map_err(repo::db)?;
            if claimed.rows_affected() != 1 {
                return Err(AppError::new(
                    ErrorCode::SessionAlreadyExists,
                    "This occurrence changed or has been claimed.",
                ));
            }
            (Some(&dispatch.id), Some(dispatch.due))
        } else {
            (None, None)
        };
        let inserted = sqlx::query("INSERT INTO automation_runs(id,workspace_id,playbook_id,version,connection_id,trigger,schedule_id,due_at,started_at,status)
            VALUES(?,?,?,?,?,?,?,?,?,'running') ON CONFLICT DO NOTHING")
            .bind(&run).bind(&workspace).bind(&book.id).bind(book.version).bind(&book.definition.connection_id)
            .bind(if schedule.is_some() { "scheduled" } else if trigger.selected_step.is_some() { "step_test" } else { "manual" }).bind(schedule).bind(due).bind(repo::now()).execute(&mut *tx).await.map_err(repo::db)?;
        if inserted.rows_affected() != 1 {
            return Err(AppError::new(
                ErrorCode::SessionAlreadyExists,
                "This connection already has an active run, or this occurrence has already run.",
            ));
        }
        tx.commit().await.map_err(repo::db)?;
        let job = Arc::new(Job {
            workspace: workspace.clone(),
            cancelled: AtomicBool::new(false),
            cancel_signal: tokio::sync::Notify::new(),
            query: Mutex::new(None),
        });
        {
            let mut jobs = self.jobs.lock().map_err(|_| AppError::internal())?;
            jobs.insert(run.clone(), job.clone());
        }
        let returned = run.clone();
        let engine = self.clone();
        tauri::async_runtime::spawn(async move {
            let _reservation = Reservation {
                engine: &engine,
                run: run.clone(),
            };
            let execution = Execution {
                storage: &storage,
                connections: &connections,
                workspace: &workspace,
                run: &run,
                book: &book,
                job: &job,
                ai: trigger.ai.as_deref(),
            };
            let result = match tokio::time::timeout(
                std::time::Duration::from_secs(180),
                execution.execute(scope, &parameters, trigger.selected_step.as_deref()),
            )
            .await
            {
                Ok(result) => result,
                Err(_) => {
                    let _ = engine.cancel(&workspace, &run).await;
                    Err(AppError::new(
                        ErrorCode::QueryTimeout,
                        "The workflow exceeded its time limit.",
                    ))
                }
            };
            let (status, error) = match result {
                Ok(true) => ("completed", None),
                Ok(false) => ("partially_completed", None),
                Err(error) if error.code == ErrorCode::QueryCancelled => {
                    ("cancelled", Some(error.code.as_str()))
                }
                Err(error) => ("failed", Some(error.code.as_str())),
            };
            if matches!(
                error,
                Some(
                    "CONNECTION_NOT_FOUND"
                        | "CONNECTION_TIMEOUT"
                        | "CONNECTION_LOST"
                        | "CONNECTION_REFUSED"
                        | "HOST_RESOLUTION_FAILED"
                        | "AUTHENTICATION_FAILED"
                        | "CREDENTIAL_NOT_FOUND"
                )
            ) {
                let _ =
                    repo::run_event(storage.pool(), &workspace, &run, "database.unavailable").await;
            }
            if let Err(error) = execution.finish(status, error).await {
                tracing::error!(
                    code = error.code.as_str(),
                    "automation terminal state could not be saved"
                );
            }
        });
        Ok(returned)
    }

    pub async fn cancel(&self, workspace: &str, run: &str) -> AppResult<bool> {
        let job = self
            .jobs
            .lock()
            .map_err(|_| AppError::internal())?
            .get(run)
            .filter(|job| job.workspace == workspace)
            .cloned();
        if let Some(job) = job {
            job.cancelled.store(true, Ordering::Release);
            job.cancel_signal.notify_one();
            let query = job.query.lock().map_err(|_| AppError::internal())?.clone();
            if let Some((connection, execution)) = query {
                let _ = connection.cancel(&execution).await;
            }
            return Ok(true);
        }
        Ok(false)
    }

    pub async fn shutdown(&self) {
        self.stopping.store(true, Ordering::Release);
        let jobs = self
            .jobs
            .lock()
            .map(|jobs| {
                jobs.iter()
                    .map(|(id, job)| (id.clone(), job.workspace.clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for (id, workspace) in jobs {
            let _ = self.cancel(&workspace, &id).await;
        }
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            while self.jobs.lock().is_ok_and(|jobs| !jobs.is_empty()) {
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
        })
        .await;
    }
}

pub async fn recover(pool: &SqlitePool) -> AppResult<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(repo::db)?;
    sqlx::query("UPDATE automation_runs SET status='interrupted',finished_at=?,error_code='INTERRUPTED' WHERE status='running'")
        .bind(repo::now()).execute(&mut *tx).await.map_err(repo::db)?;
    sqlx::query("UPDATE verification_runs SET status='failed',finished_at=?,error='Automation interrupted.' WHERE status='running' AND automation_run_id IN (SELECT id FROM automation_runs WHERE status='interrupted')")
        .bind(crate::features::query_library::timestamp()).execute(&mut *tx).await.map_err(repo::db)?;
    sqlx::query(
        "UPDATE automation_webhook_deliveries SET status='interrupted' WHERE status='sending'",
    )
    .execute(&mut *tx)
    .await
    .map_err(repo::db)?;
    tx.commit().await.map_err(repo::db)
}

struct Execution<'a> {
    storage: &'a Storage,
    connections: &'a ConnectionService,
    workspace: &'a str,
    run: &'a str,
    book: &'a Playbook,
    job: &'a Job,
    ai: Option<&'a crate::features::ai::service::AiService>,
}

impl Execution<'_> {
    async fn finish(&self, status: &str, error: Option<&str>) -> AppResult<()> {
        let pool = self.storage.pool();
        let mut tx = pool.begin().await.map_err(repo::db)?;
        sqlx::query("UPDATE automation_runs SET status=?,error_code=?,finished_at=? WHERE id=? AND status='running'")
            .bind(status).bind(error).bind(repo::now()).bind(self.run).execute(&mut *tx).await.map_err(repo::db)?;
        sqlx::query("UPDATE verification_runs SET status=?,finished_at=?,error=? WHERE automation_run_id=? AND status='running'")
            .bind(if status == "cancelled" { "cancelled" } else { "failed" })
            .bind(crate::features::query_library::timestamp()).bind(error).bind(self.run)
            .execute(&mut *tx).await.map_err(repo::db)?;
        if matches!(status, "failed" | "partially_completed") {
            sqlx::query("INSERT INTO automation_notifications (id,workspace_id,run_id,event,severity,created_at) VALUES(?,?,?,'automation.failed','medium',?)")
                .bind(repo::id()).bind(self.workspace).bind(self.run).bind(repo::now()).execute(&mut *tx).await.map_err(repo::db)?;
        }
        tx.commit().await.map_err(repo::db)
    }

    async fn execute(
        &self,
        mut scope: Scope,
        values: &Parameters,
        selected_step: Option<&str>,
    ) -> AppResult<bool> {
        let connection_id = &self.book.definition.connection_id;
        self.check_cancelled()?;
        let assert_scope = || async {
            let profile = self
                .connections
                .profile(self.workspace, connection_id)
                .await?;
            if repo::encode(&profile.config)? != scope.connection_config {
                return Err(scope_changed());
            }
            Ok::<_, AppError>(())
        };
        assert_scope().await?;
        if self
            .connections
            .live_connection(self.workspace, connection_id)
            .await
            .is_err()
        {
            match self
                .connections
                .connect(self.workspace, connection_id)
                .await
            {
                Err(e) if e.code != ErrorCode::SessionAlreadyExists => return Err(e),
                _ => {}
            }
        }
        let connection = self
            .connections
            .live_connection(self.workspace, connection_id)
            .await?;
        assert_scope().await?;
        connection.check_investigation_role().await?;
        let mut results: BTreeMap<String, StepResult> = BTreeMap::new();
        let mut clean = true;
        for (position, step) in self.book.definition.steps.iter().enumerate() {
            self.check_cancelled()?;
            let started = repo::now();
            if selected_step.is_some_and(|id| id != step.id) {
                continue;
            }
            let condition = if selected_step.is_some() {
                Some(true)
            } else {
                evaluate(step.when.as_ref(), &results, values)
            };
            let allowed = selected_step.is_some()
                || step
                    .depends_on
                    .iter()
                    .all(|id| results.get(id).is_some_and(|r| r.status == "completed"));
            let mut attempts = 0;
            let output = match (allowed, condition) {
                (false, _) | (_, Some(false)) => Ok(StepResult {
                    status: "skipped",
                    ..StepResult::default()
                }),
                (true, None) => Ok(StepResult {
                    status: "inconclusive",
                    ..StepResult::default()
                }),
                (true, Some(true)) => loop {
                    self.check_cancelled()?;
                    attempts += 1;
                    let output = self
                        .action(step, &results, &connection, &mut scope, values)
                        .await;
                    let transient = output.as_ref().err().is_some_and(|error| {
                        matches!(
                            error.code,
                            ErrorCode::ConnectionTimeout
                                | ErrorCode::ConnectionLost
                                | ErrorCode::QueryTimeout
                        )
                    });
                    if !step.action.can_auto_retry() || !transient || attempts >= 3 {
                        break output;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(
                        250 * (1 << (attempts - 1)),
                    ))
                    .await;
                },
            };
            let (result, error) = match output {
                Ok(result) => (result, None),
                Err(error) => (
                    StepResult {
                        status: "failed",
                        ..StepResult::default()
                    },
                    Some(error.code),
                ),
            };
            let data = json!({"rules":result.rules,"incidents":result.incidents.iter().map(|(id,_)|id).collect::<Vec<_>>(),"investigations":result.investigations,"evidence":result.evidence,"integrity":result.integrity,"metadata":result.metadata,"recordCount":result.records.as_ref().map(|read|read.data.rows.len()),"recordsTruncated":result.records.as_ref().is_some_and(|read|read.data.truncated),"entries":result.entries,"snapshots":result.snapshots,"aiReview":result.ai_review,"reports":result.reports,"comparison":result.comparison});
            sqlx::query("INSERT INTO automation_step_runs(run_id,step_id,position,status,result,error_code,started_at,finished_at,attempts) VALUES(?,?,?,?,?,?,?,?,?)")
                .bind(self.run)
                .bind(&step.id)
                .bind(position as i64)
                .bind(result.status)
                .bind(repo::encode(&data)?)
                .bind(error.map(ErrorCode::as_str))
                .bind(started)
                .bind(repo::now())
                .bind(attempts)
                .execute(self.storage.pool())
                .await
                .map_err(repo::db)?;
            if error.is_some()
                && matches!(step.action, Action::AiReview { .. })
                && !self.job.cancelled.load(Ordering::Acquire)
            {
                repo::run_event(self.storage.pool(), self.workspace, self.run, "ai.failed").await?;
            }
            if matches!(error, Some(ErrorCode::EvidenceQuotaReached)) {
                repo::run_event(
                    self.storage.pool(),
                    self.workspace,
                    self.run,
                    "evidence.limit_reached",
                )
                .await?;
            }
            clean &= !matches!(result.status, "failed" | "inconclusive");
            results.insert(step.id.clone(), result);
            self.check_cancelled()?;
        }
        Ok(clean)
    }

    fn check_cancelled(&self) -> AppResult<()> {
        if self.job.cancelled.load(Ordering::Acquire) {
            return Err(AppError::new(
                ErrorCode::QueryCancelled,
                "Automation cancelled.",
            ));
        }
        Ok(())
    }

    async fn action(
        &self,
        step: &super::model::Step,
        results: &BTreeMap<String, StepResult>,
        connection: &Arc<dyn DatabaseConnection>,
        scope: &mut Scope,
        values: &Parameters,
    ) -> AppResult<StepResult> {
        let pool = self.storage.pool();
        let mut result = StepResult::completed();
        match &step.action {
            Action::AiReview {
                source,
                provider_id,
                consent_revision,
                model,
                mode,
                share_aggregate,
            } => {
                use crate::features::ai::{
                    models::Task,
                    providers::{Message, Role},
                    service::GenerateInput,
                };
                if !share_aggregate {
                    return Err(AppError::validation(
                        "Aggregate sharing is disabled for this workflow.",
                    ));
                }
                let ai = self.ai.ok_or_else(|| {
                    AppError::new(ErrorCode::AiUnavailable, "AI assistance is unavailable.")
                })?;
                let source = completed(results, source)?;
                let aggregates = source.rules.iter().map(|rule| json!({"outcome":rule.outcome,"violations":rule.violations,"evaluated":rule.evaluated})).collect::<Vec<_>>();
                let input = GenerateInput {
                    id: repo::id(),
                    configuration_id: provider_id.clone(),
                    consent_revision: consent_revision.clone(),
                    model: model.clone(),
                    task: Task::Text,
                    messages: vec![Message {
                        role: Role::User,
                        content: format!(
                            "{} Use only the supplied aggregate counts. Label hypotheses and limitations. Never imply that a finding was verified or resolved.",
                            mode.instruction()
                        ),
                    }],
                    target: None,
                    include_schema: false,
                    investigation_id: None,
                    report_id: None,
                };
                let answer = tokio::select! {
                    _ = self.job.cancel_signal.notified() => return Err(AppError::new(ErrorCode::QueryCancelled,"Automation cancelled.")),
                    answer = ai.generate(pool,self.workspace,input,None,|| async { Ok(json!(aggregates)) }, |_| {}) => answer?,
                };
                result.ai_review = Some(answer.answer.text.chars().take(2_000).collect());
            }
            Action::SelectRecords { query } => {
                let spec = query.dataset(&self.book.definition.connection_id, values);
                let data = connection
                    .comparison_rows_limited(&spec, usize::from(query.max_records))
                    .await?;
                result.records = Some(RecordRead {
                    spec,
                    data,
                    captured_at: crate::features::query_library::timestamp(),
                });
            }
            Action::InspectTable {
                database,
                schema,
                table,
            } => {
                let structure = tokio::time::timeout(
                    std::time::Duration::from_secs(10),
                    connection.describe_table(database, schema, table),
                )
                .await
                .map_err(|_| {
                    AppError::new(ErrorCode::QueryTimeout, "Metadata lookup timed out.")
                })??;
                result.metadata = Some(json!({"database":database,"schema":schema,"table":table,
                    "columns":structure.columns.iter().take(32).map(|column| json!({"name":column.name,"type":column.udt_name,"nullable":column.nullable})).collect::<Vec<_>>(),
                    "relationships":structure.constraints.iter().filter(|constraint|constraint.kind == crate::database::metadata::ConstraintKind::ForeignKey).take(16)
                        .map(|relationship|json!({"name":relationship.name,"columns":relationship.columns,"schema":relationship.referenced_schema,"table":relationship.referenced_table,"referenceColumns":relationship.referenced_columns})).collect::<Vec<_>>(),
                    "columnLimit":32,"relationshipLimit":16,
                }));
            }
            Action::CompareRecords { before, after } => {
                result.comparison = Some(records::difference(
                    record_read(results, before)?,
                    record_read(results, after)?,
                )?);
            }
            Action::CompareVerifications {
                source,
                baseline_run_id,
            } => {
                let baseline = verification::run(pool, self.workspace, baseline_run_id).await?;
                let current = completed(results, source)?
                    .rules
                    .iter()
                    .find(|rule| rule.rule_id == baseline.rule_id)
                    .ok_or_else(|| {
                        AppError::validation(
                            "The verification step must include the baseline rule.",
                        )
                    })?;
                if current.scope != sha256_hex(repo::encode(&baseline.config)?.as_bytes()) {
                    return Err(AppError::validation(
                        "Compare equivalent versions of the verification rule.",
                    ));
                }
                let previous = baseline.result.ok_or_else(|| {
                    AppError::validation("The baseline has no verification outcome.")
                })?;
                let changed = previous.outcome != current.outcome
                    || previous.violations != current.violations.to_string()
                    || previous.evaluated != current.evaluated.to_string();
                result.comparison = Some(
                    json!({"baselineId":baseline_run_id,"verificationId":current.verification_id,
                    "database":baseline.config.database,"schema":baseline.config.schema,"table":baseline.config.table,"key":baseline.config.key_column,
                    "comparedAt":repo::now(),"added":0,"removed":0,"changed":usize::from(changed),"unchanged":usize::from(!changed),
                    "beforeOutcome":previous.outcome,"afterOutcome":current.outcome,"beforeViolations":previous.violations,"afterViolations":current.violations,
                    "limitation":"Compares the saved outcome and counts for the same verification configuration."}),
                );
            }
            Action::RecordNote { source, text }
            | Action::RecordObservation { source, text, .. } => {
                for case in &completed(results, source)?.investigations {
                    self.check_cancelled()?;
                    let body = match &step.action {
                        Action::RecordObservation {
                            title, severity, ..
                        } => investigations::EntryBody::Finding {
                            title: title.clone(),
                            description: text.clone(),
                            severity: severity.as_str().to_owned(),
                            status: "observation".to_owned(),
                            references: vec![],
                        },
                        _ => investigations::EntryBody::Note { text: text.clone() },
                    };
                    let id = repo::effect_id(&[self.workspace, self.run, &step.id, case])?;
                    result.entries.push(
                        investigations::save_automation_entry(pool, self.workspace, case, id, body)
                            .await?,
                    );
                }
            }
            Action::BookmarkRecords { source, records } => {
                let bookmarks = record_read(results, records)?.bookmarks()?;
                for case in &completed(results, source)?.investigations {
                    for record in &bookmarks {
                        self.check_cancelled()?;
                        let id = repo::effect_id(&[
                            self.workspace,
                            self.run,
                            &step.id,
                            case,
                            &record.key[0].value,
                        ])?;
                        let body = investigations::EntryBody::Bookmark {
                            record: record.clone(),
                            notes: "Approved automation bookmark".to_owned(),
                        };
                        result.entries.push(
                            investigations::save_automation_entry(
                                pool,
                                self.workspace,
                                case,
                                id,
                                body,
                            )
                            .await?,
                        );
                    }
                }
            }
            Action::CaptureRecords {
                source,
                records: read,
                columns,
                mask_columns,
                max_records,
            } => {
                let read = record_read(results, read)?;
                for case in &completed(results, source)?.investigations {
                    self.check_cancelled()?;
                    result.evidence.push(
                        records::capture_records(records::CaptureRequest {
                            storage: self.storage,
                            workspace: self.workspace,
                            investigation: case,
                            read,
                            columns,
                            limit: usize::from(*max_records),
                            provenance: crate::features::evidence::AutomationRecordProvenance {
                                run: self.run,
                                playbook: &self.book.id,
                                version: self.book.version,
                                step: &step.id,
                                masked_columns: mask_columns,
                            },
                        })
                        .await?,
                    );
                }
            }
            Action::SaveSnapshot { source, name } => {
                let read = record_read(results, source)?;
                let (spec, data) = read.snapshot(name);
                spec.validate()?;
                let id = repo::effect_id(&[self.workspace, self.run, &step.id])?;
                result.snapshots.push(
                    verification::save_snapshot_with_id(
                        pool,
                        self.workspace,
                        None,
                        &spec,
                        &data,
                        id,
                    )
                    .await?,
                );
            }
            Action::VerifyRule { .. } | Action::VerifySuite { .. } => {
                let (suite, rules) = scope
                    .rules
                    .remove(&step.id)
                    .ok_or_else(AppError::internal)?;
                for rule in rules {
                    self.check_cancelled()?;
                    let execution = repo::id();
                    verification::start_with_automation(
                        pool,
                        self.workspace,
                        &rule,
                        &execution,
                        None,
                        suite.as_deref(),
                        Some(self.run),
                    )
                    .await?;
                    *self.job.query.lock().map_err(|_| AppError::internal())? =
                        Some((connection.clone(), execution.clone()));
                    let outcome = connection
                        .verify_rule(&execution, &rule.config, &self.job.cancelled)
                        .await;
                    *self.job.query.lock().map_err(|_| AppError::internal())? = None;
                    match outcome {
                        Ok(outcome) => {
                            verification::finish(
                                pool,
                                &execution,
                                "completed",
                                Some(&outcome),
                                None,
                            )
                            .await?;
                            result.rules.push(RuleResult {
                                rule_id: rule.id,
                                verification_id: execution,
                                outcome: outcome.outcome,
                                violations: outcome
                                    .violations
                                    .parse()
                                    .map_err(|_| AppError::internal())?,
                                evaluated: outcome
                                    .evaluated
                                    .parse()
                                    .map_err(|_| AppError::internal())?,
                                scope: sha256_hex(repo::encode(&rule.config)?.as_bytes()),
                            });
                        }
                        Err(error) => {
                            let status = if error.code == ErrorCode::QueryCancelled {
                                "cancelled"
                            } else {
                                "failed"
                            };
                            verification::finish(
                                pool,
                                &execution,
                                status,
                                None,
                                Some(error.code.as_str()),
                            )
                            .await?;
                            return Err(error);
                        }
                    }
                }
            }
            Action::Incident {
                source,
                severity,
                cooldown_seconds,
                recurrence,
            } => {
                let Some(verified) = results
                    .get(source)
                    .filter(|result| result.status == "completed")
                else {
                    return Ok(StepResult {
                        status: "inconclusive",
                        ..StepResult::default()
                    });
                };
                for rule in verified
                    .rules
                    .iter()
                    .filter(|rule| rule.outcome == "failed")
                {
                    self.check_cancelled()?;
                    let id = repo::detect(
                        pool,
                        self.workspace,
                        self.book,
                        self.run,
                        &step.id,
                        rule,
                        (*severity, *recurrence),
                    )
                    .await?;
                    result.incidents.push((id, *cooldown_seconds));
                }
            }
            Action::Notify { source } => {
                let source = completed(results, source)?;
                for (incident, cooldown) in &source.incidents {
                    self.check_cancelled()?;
                    repo::notify_incident(pool, self.workspace, self.run, incident, *cooldown)
                        .await?;
                }
            }
            Action::CompareSnapshot { baseline_id } => {
                let (spec, baseline) = scope
                    .snapshots
                    .remove(&step.id)
                    .ok_or_else(AppError::internal)?;
                let followup = tokio::time::timeout(
                    std::time::Duration::from_secs(20),
                    connection.verification_snapshot(&spec),
                )
                .await
                .map_err(|_| {
                    AppError::new(ErrorCode::QueryTimeout, "Snapshot comparison timed out.")
                })??;
                self.check_cancelled()?;
                let (distributions, aggregates) = records::changed_profiles(
                    &spec.columns,
                    &baseline.column_types,
                    &baseline.rows,
                    &followup.rows,
                );
                let before_count = baseline.rows.len();
                let after_count = followup.rows.len();
                let diff = verification::compare_snapshot_data(&spec, baseline, &spec, followup)?;
                result.comparison = Some(json!({
                    "baselineId":baseline_id,"database":spec.database,"schema":spec.schema,"table":spec.table,
                    "key":spec.key_column,"columns":spec.columns,"comparedAt":repo::now(),
                    "added":diff.added.len(),"removed":diff.missing.len(),"changed":diff.changed.len(),"unchanged":diff.unchanged,
                    "beforeCount":before_count,"afterCount":after_count,"changedDistributions":distributions,"changedAggregates":aggregates,
                    "limitation":"Changes occurred between the two captured observations. The comparison does not establish when they happened.",
                }));
            }
            Action::CaptureSummary { source } => {
                let source = completed(results, source)?;
                for investigation in &source.investigations {
                    self.check_cancelled()?;
                    let verification_run: String = sqlx::query_scalar("SELECT id FROM verification_runs WHERE automation_run_id=? AND workspace_id=? AND investigation_id=? AND status='completed' ORDER BY started_at DESC,id LIMIT 1")
                        .bind(self.run).bind(self.workspace).bind(investigation).fetch_optional(pool).await.map_err(repo::db)?
                        .ok_or_else(|| AppError::validation("Run a completed verification before capturing a verification summary."))?;
                    let captured = crate::features::evidence::capture_automation_summary(
                        pool,
                        self.storage.data_dir(),
                        self.workspace,
                        crate::features::evidence::AutomationEvidence {
                            investigation,
                            verification_run: &verification_run,
                            automation_run: self.run,
                            playbook: &self.book.id,
                            version: self.book.version,
                            step: &step.id,
                        },
                    )
                    .await?;
                    result.evidence.push(captured.id);
                }
            }
            Action::CheckEvidence { source } => {
                for id in &completed(results, source)?.evidence {
                    self.check_cancelled()?;
                    let integrity = crate::features::evidence::check_integrity(
                        pool,
                        self.storage.data_dir(),
                        self.workspace,
                        id,
                        true,
                    )
                    .await?;
                    if integrity.status != crate::features::evidence::IntegrityStatus::Verified {
                        result.status = "failed";
                    }
                    result
                        .integrity
                        .push(json!({"id": id, "status": integrity.status}));
                }
            }
            Action::ReportDraft {
                source,
                template_id,
            } => {
                let source = completed(results, source)?;
                for case in &source.investigations {
                    self.check_cancelled()?;
                    let report = crate::features::reports::generate(
                        pool,
                        self.workspace,
                        crate::features::reports::GenerateInput {
                            investigation_id: Some(case.clone()),
                            template_id: template_id.clone(),
                            title: Some("Automated investigation draft".into()),
                            finding_ids: None,
                            evidence_ids: None,
                        },
                    )
                    .await?;
                    result.reports.push(report.id);
                }
            }
            Action::CreateInvestigation { title } => {
                let id = repo::effect_id(&[self.workspace, self.run, &step.id])?;
                let input = InvestigationInput {
                    id: None,
                    connection_id: Some(self.book.definition.connection_id.clone()),
                    title: title.clone(),
                    description: "Created from an approved workflow.".to_owned(),
                    objective: "Review the automation execution and supporting results.".to_owned(),
                    status: Status::Open,
                    priority: Priority::Medium,
                    category: "Automation".to_owned(),
                    tags: vec![],
                };
                investigations::associate_automation_run(
                    pool,
                    self.workspace,
                    &id,
                    self.run,
                    &self.book.definition.connection_id,
                    Some(input),
                )
                .await?;
                result.investigations.push(id);
            }
            Action::UseInvestigation { investigation_id } => {
                investigations::associate_automation_run(
                    pool,
                    self.workspace,
                    investigation_id,
                    self.run,
                    &self.book.definition.connection_id,
                    None,
                )
                .await?;
                result.investigations.push(investigation_id.clone());
            }
            Action::OpenInvestigation { source } => {
                let source = completed(results, source)?;
                for (incident, _) in &source.incidents {
                    self.check_cancelled()?;
                    let case = investigations::open_automation_case(
                        pool,
                        self.workspace,
                        incident,
                        self.run,
                        InvestigationInput {
                            id: None,
                            connection_id: Some(self.book.definition.connection_id.clone()),
                            title: "Automated verification needs review".into(),
                            description: "A verification check detected a condition for review."
                                .into(),
                            objective: "Review the verification outcome and determine next steps."
                                .into(),
                            status: Status::Open,
                            priority: Priority::Medium,
                            category: "Automation".into(),
                            tags: vec![],
                        },
                    )
                    .await?;
                    result.investigations.extend(case);
                }
            }
        }
        Ok(result)
    }
}

fn record_read<'a>(
    results: &'a BTreeMap<String, StepResult>,
    source: &str,
) -> AppResult<&'a RecordRead> {
    completed(results, source)?
        .records
        .as_ref()
        .ok_or_else(|| AppError::validation("A required record read is unavailable."))
}

fn completed<'a>(
    results: &'a BTreeMap<String, StepResult>,
    source: &str,
) -> AppResult<&'a StepResult> {
    results
        .get(source)
        .filter(|result| result.status == "completed")
        .ok_or_else(|| AppError::validation("A required step has no completed result."))
}

fn evaluate(
    condition: Option<&Condition>,
    results: &BTreeMap<String, StepResult>,
    values: &Parameters,
) -> Option<bool> {
    let check = |step: &str| {
        results
            .get(step)
            .filter(|r| r.status == "completed" && !r.rules.is_empty())
            .map(|r| &r.rules)
    };
    match condition {
        None => Some(true),
        Some(Condition::DatasetChanged { step }) => {
            let comparison = results.get(step)?.comparison.as_ref()?;
            Some(["added", "removed", "changed"].iter().any(|key| {
                comparison
                    .get(key)
                    .and_then(Value::as_u64)
                    .is_some_and(|count| count > 0)
            }))
        }
        Some(Condition::RecordsFound { step } | Condition::NoRecords { step }) => {
            let read = record_read(results, step).ok()?;
            let found = !read.data.rows.is_empty();
            if !found && read.data.truncated {
                return None;
            }
            Some(found == matches!(condition, Some(Condition::RecordsFound { .. })))
        }
        Some(
            Condition::CountAbove { step, parameter } | Condition::CountBelow { step, parameter },
        ) => {
            let read = record_read(results, step).ok()?;
            if read.data.truncated {
                return None;
            }
            let count = i64::try_from(read.data.rows.len()).ok()?;
            let threshold = values.get(parameter)?.as_i64()?;
            Some(if matches!(condition, Some(Condition::CountAbove { .. })) {
                count > threshold
            } else {
                count < threshold
            })
        }
        Some(
            Condition::NumericAbove {
                step,
                column,
                parameter,
            }
            | Condition::NumericBelow {
                step,
                column,
                parameter,
            },
        ) => {
            let ordering = records::numeric_order(
                record_read(results, step).ok()?,
                column,
                values.get(parameter)?,
            )?;
            Some(
                if matches!(condition, Some(Condition::NumericAbove { .. })) {
                    ordering.is_gt()
                } else {
                    ordering.is_lt()
                },
            )
        }
        Some(Condition::StepSucceeded { step }) => {
            results.get(step).map(|r| r.status == "completed")
        }
        Some(Condition::StepFailed { step }) => results.get(step).map(|r| r.status == "failed"),
        Some(Condition::Passed { step } | Condition::Failed { step }) => {
            let rules = check(step)?;
            if rules.iter().any(|r| r.outcome == "failed") {
                return Some(matches!(condition, Some(Condition::Failed { .. })));
            }
            if rules.iter().all(|r| r.outcome == "passed") {
                return Some(matches!(condition, Some(Condition::Passed { .. })));
            }
            None
        }
        Some(Condition::ViolationsExceed { step, parameter }) => {
            let rules = check(step)?;
            if rules.iter().any(|r| r.outcome == "inconclusive") {
                return None;
            }
            let total = rules
                .iter()
                .try_fold(0_i64, |sum, r| sum.checked_add(r.violations))?;
            Some(total > values.get(parameter)?.as_i64()?)
        }
    }
}
