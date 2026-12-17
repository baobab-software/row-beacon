use crate::core::errors::{AppError, AppResult};
use crate::features::evidence::{self, EvidenceItem};
use crate::features::investigations::{self, EntryBody, Investigation};
use crate::features::query_library::timestamp;
use crate::features::report_pdf;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};

pub const MAX_REPORT_TITLE: usize = 200;
pub const MAX_SECTION_BODY: usize = 200_000;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateSection {
    pub key: String,
    pub title: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: i64,
    pub sections: Vec<TemplateSection>,
    pub built_in: bool,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportSection {
    pub key: String,
    pub title: String,
    pub body: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportFinding {
    pub id: String,
    pub title: String,
    pub description: String,
    pub severity: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportEvidence {
    pub id: String,
    pub reference: String,
    pub title: String,
    pub evidence_type: String,
    pub captured_at: String,
    pub content_hash: String,
    pub integrity_status: String,
    pub sensitivity: String,
    pub redaction_status: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportVerificationRun {
    pub id: String,
    pub rule_name: String,
    pub rule_version: i64,
    pub status: String,
    pub outcome: Option<String>,
    pub evaluated: Option<String>,
    pub violations: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub rule_config: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportContent {
    pub title: String,
    pub template_id: String,
    pub template_version: i64,
    pub investigation_id: Option<String>,
    pub investigation_reference: Option<String>,
    pub generated_at: String,
    pub application_version: String,
    pub sections: Vec<ReportSection>,
    pub findings: Vec<ReportFinding>,
    pub evidence: Vec<ReportEvidence>,
    pub verification_runs: Vec<ReportVerificationRun>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateInput {
    pub investigation_id: Option<String>,
    pub template_id: String,
    pub title: Option<String>,
    pub finding_ids: Option<Vec<String>>,
    pub evidence_ids: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDraftInput {
    pub id: String,
    pub title: String,
    pub sections: Vec<ReportSection>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub id: String,
    pub reference: String,
    pub investigation_id: Option<String>,
    pub title: String,
    pub template_id: String,
    pub template_version: i64,
    pub status: String,
    pub current_revision: i64,
    pub draft: ReportContent,
    pub created_at: String,
    pub updated_at: String,
    pub finalized_at: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportSummary {
    pub id: String,
    pub reference: String,
    pub investigation_id: Option<String>,
    pub title: String,
    pub template_id: String,
    pub template_version: i64,
    pub status: String,
    pub current_revision: i64,
    pub created_at: String,
    pub updated_at: String,
    pub finalized_at: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportRevision {
    pub id: String,
    pub report_id: String,
    pub revision: i64,
    pub status: String,
    pub investigation_reference: Option<String>,
    pub template_id: String,
    pub template_version: i64,
    pub content: ReportContent,
    pub content_hash: String,
    pub included_findings: Vec<String>,
    pub included_evidence: Vec<String>,
    pub created_at: String,
    pub finalized_at: Option<String>,
    pub application_version: String,
}

pub async fn templates(pool: &SqlitePool) -> AppResult<Vec<Template>> {
    let rows =
        sqlx::query("SELECT * FROM report_templates ORDER BY built_in DESC, name ASC LIMIT 100")
            .fetch_all(pool)
            .await
            .map_err(|_| AppError::storage())?;
    rows.into_iter()
        .map(|row| {
            let sections: Vec<TemplateSection> =
                serde_json::from_str(row.get("sections")).map_err(|_| AppError::storage())?;
            Ok(Template {
                id: row.get("id"),
                name: row.get("name"),
                description: row.get("description"),
                version: row.get("version"),
                sections,
                built_in: row.get("built_in"),
                updated_at: row.get("updated_at"),
            })
        })
        .collect()
}

async fn template(pool: &SqlitePool, id: &str) -> AppResult<Template> {
    let row = sqlx::query("SELECT * FROM report_templates WHERE id=?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("Choose a report template."))?;
    let sections: Vec<TemplateSection> =
        serde_json::from_str(row.get("sections")).map_err(|_| AppError::storage())?;
    Ok(Template {
        id: row.get("id"),
        name: row.get("name"),
        description: row.get("description"),
        version: row.get("version"),
        sections,
        built_in: row.get("built_in"),
        updated_at: row.get("updated_at"),
    })
}

fn validate_content(content: &ReportContent) -> AppResult<()> {
    if content.title.trim().is_empty() || content.title.trim().len() > MAX_REPORT_TITLE {
        return Err(AppError::validation(
            "Enter a report title of up to 200 characters.",
        ));
    }
    if content.sections.len() > 100 {
        return Err(AppError::validation(
            "A report may contain at most 100 sections.",
        ));
    }
    let mut keys = std::collections::BTreeSet::new();
    for section in &content.sections {
        if section.key.is_empty()
            || section.key.len() > 100
            || section.title.trim().is_empty()
            || section.title.len() > 200
            || section.body.len() > MAX_SECTION_BODY
            || section.body.contains('\0')
        {
            return Err(AppError::validation(
                "Enter valid section titles and keep section text within 200,000 bytes.",
            ));
        }
        if !keys.insert(section.key.as_str()) {
            return Err(AppError::validation("Section keys must be distinct."));
        }
    }
    Ok(())
}

fn finding_lines(findings: &[ReportFinding]) -> String {
    if findings.is_empty() {
        return "No findings were selected for this report.".to_owned();
    }
    findings
        .iter()
        .map(|finding| {
            format!(
                "- [{} · {}] {}: {}",
                finding.severity.to_uppercase(),
                finding.status.replace('_', " "),
                finding.title,
                finding.description
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn evidence_lines(evidence: &[ReportEvidence]) -> String {
    if evidence.is_empty() {
        return "No evidence was selected for this report.".to_owned();
    }
    evidence
        .iter()
        .map(|item| {
            format!(
                "- {} · {} · {} · captured {} · integrity: {} · sensitivity: {} · redaction: {} · SHA-256: {}",
                item.reference,
                item.title,
                item.evidence_type.replace('_', " "),
                item.captured_at,
                item.integrity_status.replace('_', " "),
                item.sensitivity,
                item.redaction_status,
                item.content_hash
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn run_lines(runs: &[ReportVerificationRun]) -> String {
    if runs.is_empty() {
        return "No verification runs were recorded for this investigation.".to_owned();
    }
    runs.iter()
        .map(|run| {
            let outcome = run
                .outcome
                .as_deref()
                .map(|value| value.replace('_', " "))
                .unwrap_or_else(|| run.status.clone());
            format!(
                "- {} (rule v{}, run {}) · outcome: {} · evaluated: {} · violations: {} · started {}",
                run.rule_name,
                run.rule_version,
                run.id,
                outcome,
                run.evaluated.as_deref().unwrap_or("not available"),
                run.violations.as_deref().unwrap_or("not available"),
                run.started_at
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn rule_lines(runs: &[ReportVerificationRun]) -> String {
    if runs.is_empty() {
        return "No verification rules were selected for this report.".to_owned();
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut lines = Vec::new();
    for run in runs {
        if !seen.insert((run.rule_name.clone(), run.rule_version)) {
            continue;
        }
        lines.push(format!(
            "- {} · rule version {} · configuration: {}",
            run.rule_name, run.rule_version, run.rule_config
        ));
    }
    lines.join("\n")
}

fn fill_section(
    key: &str,
    investigation: Option<&Investigation>,
    findings: &[ReportFinding],
    evidence: &[ReportEvidence],
    runs: &[ReportVerificationRun],
) -> String {
    match key {
        "executive_summary" => format!(
            "This report records {} selected finding(s), {} selected evidence item(s), and {} verification run(s){}.\nNo conclusion is asserted beyond the recorded status of each item. Every finding remains in the review status explicitly assigned by the user.",
            findings.len(),
            evidence.len(),
            runs.len(),
            investigation
                .map(|item| format!(" for {} ({})", item.reference, item.title))
                .unwrap_or_default()
        ),
        "investigation_reference" => match investigation {
            Some(item) => format!(
                "Reference: {}\nTitle: {}\nStatus: {}\nPriority: {}\nCategory: {}\nCreated: {}\nUpdated: {}",
                item.reference,
                item.title,
                item.status.replace('_', " "),
                item.priority,
                item.category,
                item.created_at,
                item.updated_at
            ),
            None => "No investigation was selected.".to_owned(),
        },
        "objective" => match investigation {
            Some(item) if !item.objective.trim().is_empty() => item.objective.clone(),
            _ => "No investigation objective was recorded.".to_owned(),
        },
        "scope" => match investigation {
            Some(item) if !item.description.trim().is_empty() => item.description.clone(),
            Some(item) => format!(
                "Selected evidence covers database/schema/object metadata where recorded. Investigation category: {}.",
                item.category
            ),
            None => "No investigation scope was recorded.".to_owned(),
        },
        "environments" => {
            let mut lines = Vec::new();
            if let Some(item) = investigation
                && let Some(name) = &item.connection_name
            {
                lines.push(format!(
                    "- Connection profile: {} (environment: {})",
                    name,
                    item.environment.as_deref().unwrap_or("not specified")
                ));
            }
            for item in evidence {
                if item.evidence_type.contains("database")
                    || item.evidence_type.contains("query")
                    || item.evidence_type.contains("verification")
                {
                    lines.push(format!("- {}: {}", item.reference, item.title));
                }
            }
            if lines.is_empty() {
                "No database environments were recorded.".to_owned()
            } else {
                lines.join("\n")
            }
        }
        "methodology" => "RowBeacon captured the selected facts locally from user-selected read-only workspace data and user-provided attachments. Structured evidence was serialized in a versioned canonical JSON format and stored with a SHA-256 digest. Integrity checks compare managed content against the recorded digest and size; they do not establish authorship, authenticity, trusted time, or a formal chain of custody.".to_owned(),
        "timeline" => match investigation {
            Some(item) => format!(
                "Investigation created at {}. Last updated at {}. Resolved at: {}. Archived at: {}.\nSelected evidence capture times:\n{}",
                item.created_at,
                item.updated_at,
                item.resolved_at.as_deref().unwrap_or("not resolved"),
                item.archived_at.as_deref().unwrap_or("not archived"),
                evidence
                    .iter()
                    .map(|entry| format!("- {} · {} · {}", entry.captured_at, entry.reference, entry.title))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
            None => "No investigation timeline was selected.".to_owned(),
        },
        "observations" => {
            let observations: Vec<ReportFinding> = findings
                .iter()
                .filter(|finding| finding.status != "verified")
                .cloned()
                .collect();
            finding_lines(&observations)
        }
        "verified_findings" => {
            let verified: Vec<ReportFinding> = findings
                .iter()
                .filter(|finding| finding.status == "verified")
                .cloned()
                .collect();
            finding_lines(&verified)
        }
        "supporting_evidence" => evidence_lines(evidence),
        "verification_results" | "execution_outcomes" => run_lines(runs),
        "rule_definitions" => rule_lines(runs),
        "violations" => {
            let lines: Vec<String> = runs
                .iter()
                .map(|run| {
                    format!(
                        "- {} (rule v{}, run {}): {} violation(s) reported · keys captured: {}",
                        run.rule_name,
                        run.rule_version,
                        run.id,
                        run.violations.as_deref().unwrap_or("unknown"),
                        run.rule_config
                            .get("check")
                            .map(Value::to_string)
                            .unwrap_or_else(|| "not recorded".to_owned())
                    )
                })
                .collect();
            if lines.is_empty() {
                "No verification violations were recorded.".to_owned()
            } else {
                lines.join("\n")
            }
        }
        "expected_vs_actual" => {
            if runs.is_empty() {
                "No expected-versus-actual verification outcomes were recorded.".to_owned()
            } else {
                runs.iter()
                    .map(|run| {
                        format!(
                            "- {}: evaluated={}, violations={}, outcome={}",
                            run.rule_name,
                            run.evaluated.as_deref().unwrap_or("not available"),
                            run.violations.as_deref().unwrap_or("not available"),
                            run.outcome.as_deref().unwrap_or(&run.status)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
        "recommendations" => "No recommendations were entered. Add factual, user-reviewed recommendations before finalizing this report.".to_owned(),
        "resolution_status" => match investigation {
            Some(item) => format!(
                "Investigation status: {}. Resolved at: {}. This section reports the recorded workflow status only; it does not certify that underlying data or business issues are resolved.",
                item.status.replace('_', " "),
                item.resolved_at.as_deref().unwrap_or("not resolved")
            ),
            None => "No investigation status was selected.".to_owned(),
        },
        "limitations" => "Evidence hashes establish whether stored content matches a known SHA-256 digest and size. RowBeacon does not provide public-key signatures, trusted timestamps, notarization, or tamper-proof storage. Verification rules evaluate configured database queries and do not prove business correctness or accounting settlement. Findings are verified only by explicit user action; verification run outcomes never change finding status automatically. Attachments and imported bundles are treated as untrusted data.".to_owned(),
        "evidence_references" => {
            if evidence.is_empty() {
                "No evidence identifiers were selected.".to_owned()
            } else {
                evidence
                    .iter()
                    .map(|item| format!("- {} · SHA-256 {}", item.reference, item.content_hash))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
        "appendix" => format!(
            "Generated by RowBeacon {} at {}. Evidence format version {}. Bundles contain a versioned manifest and SHA-256 checksums for each included file.",
            APP_VERSION,
            timestamp(),
            evidence::FORMAT_VERSION
        ),
        "reconciliation_scope" => "This report records the configured reconciliation scope from selected evidence and verification rule configurations. It does not classify records as settled funds unless the configured rules explicitly establish that outcome.".to_owned(),
        "expected_totals" | "observed_totals" => "No separate totals were entered. Refer to the recorded verification results and selected evidence for evaluated values.".to_owned(),
        "discrepancies" => run_lines(runs),
        "relevant_transactions" => evidence_lines(evidence),
        "baseline" | "followup" => run_lines(runs),
        "resolved_violations" | "persistent_violations" | "new_violations" => "Comparison outcomes are recorded separately in the verification comparison workspace. No comparison result was automatically inferred for this draft.".to_owned(),
        "comparison_limitations" => "Recorded comparisons reflect the captured baseline and follow-up datasets at their recorded capture times. They do not establish that external systems remained unchanged between captures.".to_owned(),
        "compared_sources" => evidence_lines(evidence),
        "capture_timestamps" => evidence
            .iter()
            .map(|item| format!("- {} · {} · {}", item.reference, item.title, item.captured_at))
            .collect::<Vec<_>>()
            .join("\n"),
        "matching_keys" | "added_records" | "removed_records" | "changed_values" | "unmatched_records" => "No data-comparison result was selected for this section. Enter factual details from a saved comparison if required.".to_owned(),
        _ => "No content was entered for this section.".to_owned(),
    }
}

fn report_row(row: sqlx::sqlite::SqliteRow) -> AppResult<Report> {
    let draft: String = row.get("draft_content");
    Ok(Report {
        id: row.get("id"),
        reference: row.get("reference"),
        investigation_id: row.get("investigation_id"),
        title: row.get("title"),
        template_id: row.get("template_id"),
        template_version: row.get("template_version"),
        status: row.get("status"),
        current_revision: row.get("current_revision"),
        draft: serde_json::from_str(&draft).map_err(|_| AppError::storage())?,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        finalized_at: row.get("finalized_at"),
    })
}

pub async fn get(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<Report> {
    report_row(
        sqlx::query("SELECT * FROM reports WHERE workspace_id=? AND id=?")
            .bind(workspace)
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|_| AppError::storage())?
            .ok_or_else(|| AppError::validation("Report is unavailable in this workspace."))?,
    )
}

pub async fn list(
    pool: &SqlitePool,
    workspace: &str,
    offset: u32,
) -> AppResult<Vec<ReportSummary>> {
    let rows = sqlx::query("SELECT id,reference,investigation_id,title,template_id,template_version,status,current_revision,created_at,updated_at,finalized_at FROM reports WHERE workspace_id=? ORDER BY updated_at DESC,id DESC LIMIT 100 OFFSET ?")
        .bind(workspace)
        .bind(offset)
        .fetch_all(pool)
        .await
        .map_err(|_| AppError::storage())?;
    rows.into_iter()
        .map(|row| {
            Ok(ReportSummary {
                id: row.get("id"),
                reference: row.get("reference"),
                investigation_id: row.get("investigation_id"),
                title: row.get("title"),
                template_id: row.get("template_id"),
                template_version: row.get("template_version"),
                status: row.get("status"),
                current_revision: row.get("current_revision"),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
                finalized_at: row.get("finalized_at"),
            })
        })
        .collect()
}

fn finding_snapshot(
    id: &str,
    body: &str,
    created_at: &str,
    updated_at: &str,
) -> AppResult<ReportFinding> {
    let EntryBody::Finding {
        title,
        description,
        severity,
        status,
        ..
    } = serde_json::from_str(body).map_err(|_| AppError::storage())?
    else {
        return Err(AppError::storage());
    };
    Ok(ReportFinding {
        id: id.to_owned(),
        title,
        description,
        severity,
        status,
        created_at: created_at.to_owned(),
        updated_at: updated_at.to_owned(),
    })
}

fn evidence_snapshot(item: &EvidenceItem) -> AppResult<ReportEvidence> {
    Ok(ReportEvidence {
        id: item.id.clone(),
        reference: item.reference.clone(),
        title: item.title.clone(),
        evidence_type: item.evidence_type.as_str().to_owned(),
        captured_at: item.captured_at.clone(),
        content_hash: item.content_hash.clone(),
        integrity_status: item.last_integrity_status.as_str().to_owned(),
        sensitivity: item.sensitivity.as_str().to_owned(),
        redaction_status: serde_json::to_value(item.redaction_status)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "none".to_owned()),
    })
}

pub async fn generate(
    pool: &SqlitePool,
    workspace: &str,
    input: GenerateInput,
) -> AppResult<Report> {
    let template = template(pool, &input.template_id).await?;
    let investigation = match input.investigation_id.as_deref() {
        Some(id) => Some(investigations::get(pool, workspace, id).await?),
        None => None,
    };
    let requested_findings: Option<std::collections::BTreeSet<String>> =
        input.finding_ids.map(|ids| ids.into_iter().collect());
    let mut findings = Vec::new();
    if let Some(case) = &investigation {
        let rows = sqlx::query("SELECT id,body,created_at,updated_at FROM investigation_entries WHERE investigation_id=? AND kind='finding' ORDER BY created_at DESC,id DESC LIMIT 1000")
            .bind(&case.id)
            .fetch_all(pool)
            .await
            .map_err(|_| AppError::storage())?;
        let mut selected_count = 0;
        for row in rows {
            let snapshot = finding_snapshot(
                row.get("id"),
                row.get("body"),
                row.get("created_at"),
                row.get("updated_at"),
            )?;
            if requested_findings
                .as_ref()
                .is_some_and(|selected| selected.contains(&snapshot.id))
            {
                selected_count += 1;
                findings.push(snapshot);
            } else if requested_findings.is_none() {
                findings.push(snapshot);
            }
        }
        if let Some(requested) = &requested_findings
            && selected_count != requested.len()
        {
            return Err(AppError::validation(
                "A selected finding is unavailable in this investigation.",
            ));
        }
    } else if requested_findings
        .as_ref()
        .is_some_and(|ids| !ids.is_empty())
    {
        return Err(AppError::validation(
            "Choose an investigation before selecting findings.",
        ));
    }

    let requested_evidence: Option<std::collections::BTreeSet<String>> =
        input.evidence_ids.map(|ids| ids.into_iter().collect());
    let mut evidence = Vec::new();
    let mut candidate_ids: Vec<String> = Vec::new();
    if let Some(case) = &investigation {
        let rows = sqlx::query("SELECT DISTINCT i.id FROM evidence_items i LEFT JOIN evidence_references r ON r.evidence_id=i.id AND r.investigation_id=? WHERE i.workspace_id=? AND i.deleted_at IS NULL AND (i.investigation_id=? OR r.id IS NOT NULL) ORDER BY i.captured_at DESC,i.id DESC LIMIT 2000")
            .bind(&case.id)
            .bind(workspace)
            .bind(&case.id)
            .fetch_all(pool)
            .await
            .map_err(|_| AppError::storage())?;
        candidate_ids = rows
            .into_iter()
            .map(|row| row.get::<String, _>("id"))
            .collect();
    } else if let Some(requested) = &requested_evidence {
        candidate_ids = requested.iter().cloned().collect();
    }
    let mut selected_evidence_count = 0;
    for id in &candidate_ids {
        if requested_evidence
            .as_ref()
            .is_some_and(|selected| !selected.contains(id))
        {
            continue;
        }
        let item = evidence::get_item(pool, workspace, id).await?;
        if item.deleted_at.is_some() {
            continue;
        }
        selected_evidence_count += 1;
        evidence.push(evidence_snapshot(&item)?);
    }
    if let Some(requested) = &requested_evidence
        && selected_evidence_count != requested.len()
    {
        return Err(AppError::validation(
            "A selected evidence item is unavailable in this workspace.",
        ));
    }

    let mut verification_runs = Vec::new();
    if let Some(case) = &investigation {
        let runs =
            crate::features::verification::runs(pool, workspace, Some(&case.id), None, || {
                Ok(vec![])
            })
            .await?;
        for run in runs {
            let config = &run.config;
            verification_runs.push(ReportVerificationRun {
                id: run.id,
                rule_name: config.name.clone(),
                rule_version: run.version,
                status: run.status.clone(),
                outcome: run.result.as_ref().map(|result| result.outcome.clone()),
                evaluated: run.result.as_ref().map(|result| result.evaluated.clone()),
                violations: run.result.as_ref().map(|result| result.violations.clone()),
                started_at: run.started_at,
                finished_at: run.finished_at,
                rule_config: json!({
                    "severity": config.severity,
                    "database": config.database,
                    "schema": config.schema,
                    "table": config.table,
                    "column": config.column,
                    "keyColumn": config.key_column,
                    "check": config.check,
                    "permittedViolations": config.permitted_violations,
                    "tags": config.tags,
                }),
            });
        }
    }

    let sections = template
        .sections
        .iter()
        .map(|section| ReportSection {
            key: section.key.clone(),
            title: section.title.clone(),
            body: fill_section(
                &section.key,
                investigation.as_ref(),
                &findings,
                &evidence,
                &verification_runs,
            ),
        })
        .collect::<Vec<_>>();
    let title = input
        .title
        .map(|title| title.trim().to_owned())
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| {
            investigation
                .as_ref()
                .map(|case| format!("{} — {}", template.name, case.reference))
                .unwrap_or_else(|| template.name.clone())
        });
    if title.len() > MAX_REPORT_TITLE {
        return Err(AppError::validation(
            "Enter a report title of up to 200 characters.",
        ));
    }
    let now = timestamp();
    let content = ReportContent {
        title: title.clone(),
        template_id: template.id.clone(),
        template_version: template.version,
        investigation_id: investigation.as_ref().map(|case| case.id.clone()),
        investigation_reference: investigation.as_ref().map(|case| case.reference.clone()),
        generated_at: now.clone(),
        application_version: APP_VERSION.to_owned(),
        sections,
        findings,
        evidence,
        verification_runs,
    };
    validate_content(&content)?;
    let encoded = serde_json::to_string(&content).map_err(|_| AppError::storage())?;
    let id = uuid::Uuid::new_v4().to_string();
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM reports WHERE workspace_id=?")
        .bind(workspace)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    if count >= 2000 {
        return Err(AppError::validation(
            "This workspace has reached its report limit.",
        ));
    }
    let reference =
        crate::features::evidence::next_reference(&mut tx, workspace, "report", "RB-RPT").await?;
    sqlx::query("INSERT INTO reports(id,reference,workspace_id,investigation_id,title,template_id,template_version,status,current_revision,draft_content,created_at,updated_at,finalized_at) VALUES(?,?,?,?,?,?,?,'draft',0,?,?,?,NULL)")
        .bind(&id)
        .bind(&reference)
        .bind(workspace)
        .bind(&content.investigation_id)
        .bind(&title)
        .bind(&template.id)
        .bind(template.version)
        .bind(&encoded)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    for item in &content.evidence {
        sqlx::query("INSERT OR IGNORE INTO report_evidence_links(report_id,revision,evidence_id) VALUES(?,0,?)")
            .bind(&id)
            .bind(&item.id)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    }
    tx.commit().await.map_err(|_| AppError::storage())?;
    get(pool, workspace, &id).await
}

pub async fn save_draft(
    pool: &SqlitePool,
    workspace: &str,
    input: SaveDraftInput,
) -> AppResult<Report> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let row = sqlx::query("SELECT * FROM reports WHERE workspace_id=? AND id=?")
        .bind(workspace)
        .bind(&input.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("Report is unavailable in this workspace."))?;
    let status: String = row.get("status");
    if status != "draft" {
        return Err(AppError::validation(
            "Finalized reports are immutable. Start a new revision before editing.",
        ));
    }
    let mut content: ReportContent =
        serde_json::from_str(row.get("draft_content")).map_err(|_| AppError::storage())?;
    content.title = input.title.trim().to_owned();
    content.sections = input.sections;
    validate_content(&content)?;
    let encoded = serde_json::to_string(&content).map_err(|_| AppError::storage())?;
    let now = timestamp();
    sqlx::query("UPDATE reports SET title=?,draft_content=?,updated_at=? WHERE workspace_id=? AND id=? AND status='draft'")
        .bind(&content.title)
        .bind(&encoded)
        .bind(&now)
        .bind(workspace)
        .bind(&input.id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    sqlx::query("DELETE FROM report_evidence_links WHERE report_id=? AND revision=0")
        .bind(&input.id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    for item in &content.evidence {
        sqlx::query("INSERT OR IGNORE INTO report_evidence_links(report_id,revision,evidence_id) VALUES(?,0,?)")
            .bind(&input.id)
            .bind(&item.id)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    }
    tx.commit().await.map_err(|_| AppError::storage())?;
    get(pool, workspace, &input.id).await
}

pub async fn revise(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<Report> {
    let report = get(pool, workspace, id).await?;
    if report.status == "draft" {
        return Err(AppError::validation(
            "This report already has an editable draft.",
        ));
    }
    if report.status == "archived" {
        return Err(AppError::validation("Archived reports cannot be revised."));
    }
    let now = timestamp();
    sqlx::query("UPDATE reports SET status='draft',finalized_at=NULL,updated_at=? WHERE workspace_id=? AND id=? AND status<>'draft'")
        .bind(&now)
        .bind(workspace)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    get(pool, workspace, id).await
}

pub async fn finalize(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<Report> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let row = sqlx::query("SELECT * FROM reports WHERE workspace_id=? AND id=?")
        .bind(workspace)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?
        .ok_or_else(|| AppError::validation("Report is unavailable in this workspace."))?;
    let status: String = row.get("status");
    if status != "draft" {
        return Err(AppError::validation(
            "Only draft reports can be finalized. Start a new revision to create another finalized revision.",
        ));
    }
    let content: ReportContent =
        serde_json::from_str(row.get("draft_content")).map_err(|_| AppError::storage())?;
    validate_content(&content)?;
    let current_revision: i64 = row.get("current_revision");
    if current_revision >= 1000 {
        return Err(AppError::validation(
            "This report has reached its revision limit.",
        ));
    }
    let now = timestamp();
    let revision = current_revision + 1;
    let content_value = serde_json::to_value(&content).map_err(|_| AppError::storage())?;
    let content_hash = evidence::sha256_hex(&evidence::canonical_bytes(&content_value)?);
    let encoded = serde_json::to_string(&content).map_err(|_| AppError::storage())?;
    let findings = serde_json::to_string(
        &content
            .findings
            .iter()
            .map(|finding| finding.id.clone())
            .collect::<Vec<_>>(),
    )
    .map_err(|_| AppError::storage())?;
    let evidence_ids = serde_json::to_string(
        &content
            .evidence
            .iter()
            .map(|item| item.id.clone())
            .collect::<Vec<_>>(),
    )
    .map_err(|_| AppError::storage())?;
    let investigation_reference = content.investigation_reference.clone();
    if current_revision > 0 {
        sqlx::query("UPDATE report_revisions SET status='superseded' WHERE workspace_id=? AND report_id=? AND revision=? AND status='finalized'")
            .bind(workspace)
            .bind(id)
            .bind(current_revision)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    }
    sqlx::query("INSERT INTO report_revisions(id,workspace_id,report_id,revision,status,investigation_reference,template_id,template_version,content,content_hash,included_findings,included_evidence,created_at,finalized_at,application_version) VALUES(?,?,?,?,'finalized',?,?,?,?,?,?,?,?,?,?)")
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(workspace)
        .bind(id)
        .bind(revision)
        .bind(investigation_reference)
        .bind(&content.template_id)
        .bind(content.template_version)
        .bind(&encoded)
        .bind(&content_hash)
        .bind(&findings)
        .bind(&evidence_ids)
        .bind(&now)
        .bind(&now)
        .bind(APP_VERSION)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    sqlx::query("UPDATE reports SET status='finalized',current_revision=?,updated_at=?,finalized_at=? WHERE workspace_id=? AND id=?")
        .bind(revision)
        .bind(&now)
        .bind(&now)
        .bind(workspace)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    for item in &content.evidence {
        sqlx::query("INSERT OR IGNORE INTO report_evidence_links(report_id,revision,evidence_id) VALUES(?,?,?)")
            .bind(id)
            .bind(revision)
            .bind(&item.id)
            .execute(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    }
    tx.commit().await.map_err(|_| AppError::storage())?;
    get(pool, workspace, id).await
}

pub async fn get_revision(
    pool: &SqlitePool,
    workspace: &str,
    report_id: &str,
    revision: i64,
) -> AppResult<ReportRevision> {
    let row = sqlx::query(
        "SELECT * FROM report_revisions WHERE workspace_id=? AND report_id=? AND revision=?",
    )
    .bind(workspace)
    .bind(report_id)
    .bind(revision)
    .fetch_optional(pool)
    .await
    .map_err(|_| AppError::storage())?
    .ok_or_else(|| AppError::validation("Report revision is unavailable."))?;
    let content: String = row.get("content");
    let included_findings: String = row.get("included_findings");
    let included_evidence: String = row.get("included_evidence");
    Ok(ReportRevision {
        id: row.get("id"),
        report_id: row.get("report_id"),
        revision: row.get("revision"),
        status: row.get("status"),
        investigation_reference: row.get("investigation_reference"),
        template_id: row.get("template_id"),
        template_version: row.get("template_version"),
        content: serde_json::from_str(&content).map_err(|_| AppError::storage())?,
        content_hash: row.get("content_hash"),
        included_findings: serde_json::from_str(&included_findings)
            .map_err(|_| AppError::storage())?,
        included_evidence: serde_json::from_str(&included_evidence)
            .map_err(|_| AppError::storage())?,
        created_at: row.get("created_at"),
        finalized_at: row.get("finalized_at"),
        application_version: row.get("application_version"),
    })
}

async fn latest_revision(
    pool: &SqlitePool,
    workspace: &str,
    report_id: &str,
) -> AppResult<(Report, ReportRevision)> {
    let report = get(pool, workspace, report_id).await?;
    if report.current_revision < 1 {
        return Err(AppError::validation(
            "Finalize the report before exporting it.",
        ));
    }
    let revision = get_revision(pool, workspace, report_id, report.current_revision).await?;
    Ok((report, revision))
}

pub async fn render_json(
    pool: &SqlitePool,
    workspace: &str,
    report_id: &str,
) -> AppResult<Vec<u8>> {
    let (report, revision) = latest_revision(pool, workspace, report_id).await?;
    let value = json!({
        "format": "rowbeacon-report-export",
        "formatVersion": 1,
        "exportedAt": timestamp(),
        "reportReference": report.reference,
        "revision": revision.revision,
        "revisionStatus": revision.status,
        "contentHash": revision.content_hash,
        "hashAlgorithm": "sha256",
        "content": revision.content,
    });
    serde_json::to_vec_pretty(&value).map_err(|_| AppError::storage())
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for character in input.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(character),
        }
    }
    out
}

pub async fn render_html(
    pool: &SqlitePool,
    workspace: &str,
    report_id: &str,
) -> AppResult<Vec<u8>> {
    let (report, revision) = latest_revision(pool, workspace, report_id).await?;
    let content = &revision.content;
    let mut html = String::new();
    html.push_str("<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">");
    html.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">");
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    html.push_str("<title>");
    html.push_str(&escape_html(&content.title));
    html.push_str("</title><style>body{font-family:system-ui,sans-serif;max-width:900px;margin:2rem auto;padding:0 1rem;color:#1f2937;line-height:1.5}h1,h2{color:#111827}.meta{color:#4b5563;font-size:.9rem}.section{margin:1.5rem 0}.body{white-space:pre-wrap}.hash{font-family:ui-monospace,monospace;font-size:.8rem;word-break:break-all}table{border-collapse:collapse;width:100%;margin:1rem 0}th,td{border:1px solid #d1d5db;padding:.4rem;text-align:left;vertical-align:top;font-size:.85rem}th{background:#f3f4f6}.note{border-left:4px solid #6b7280;padding:.5rem 1rem;background:#f9fafb}</style></head><body>");
    html.push_str("<h1>");
    html.push_str(&escape_html(&content.title));
    html.push_str("</h1><p class=\"meta\">");
    html.push_str(&format!(
        "{} · revision {} · status {} · finalized {} · template {} v{}",
        escape_html(&report.reference),
        revision.revision,
        escape_html(&revision.status),
        escape_html(revision.finalized_at.as_deref().unwrap_or("not finalized")),
        escape_html(&content.template_id),
        content.template_version
    ));
    html.push_str("</p><p class=\"hash\">Content SHA-256: ");
    html.push_str(&escape_html(&revision.content_hash));
    html.push_str("</p><p class=\"note\">Evidence hashes establish content match to a recorded digest only. They do not prove authorship, trusted time, or a formal chain of custody. Finding status reflects explicit user review.</p>");
    if let Some(reference) = &content.investigation_reference {
        html.push_str("<p class=\"meta\">Investigation: ");
        html.push_str(&escape_html(reference));
        html.push_str("</p>");
    }
    for section in &content.sections {
        html.push_str("<section class=\"section\"><h2>");
        html.push_str(&escape_html(&section.title));
        html.push_str("</h2><div class=\"body\">");
        html.push_str(&escape_html(&section.body));
        html.push_str("</div></section>");
    }
    if !content.findings.is_empty() {
        html.push_str("<h2>Selected findings</h2><table><thead><tr><th>Finding</th><th>Severity</th><th>Status</th><th>Description</th></tr></thead><tbody>");
        for finding in &content.findings {
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape_html(&finding.title),
                escape_html(&finding.severity),
                escape_html(&finding.status),
                escape_html(&finding.description)
            ));
        }
        html.push_str("</tbody></table>");
    }
    if !content.evidence.is_empty() {
        html.push_str("<h2>Selected evidence</h2><table><thead><tr><th>Reference</th><th>Title</th><th>Type</th><th>Captured</th><th>Integrity</th><th>SHA-256</th></tr></thead><tbody>");
        for item in &content.evidence {
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"hash\">{}</td></tr>",
                escape_html(&item.reference),
                escape_html(&item.title),
                escape_html(&item.evidence_type),
                escape_html(&item.captured_at),
                escape_html(&item.integrity_status),
                escape_html(&item.content_hash)
            ));
        }
        html.push_str("</tbody></table>");
    }
    if !content.verification_runs.is_empty() {
        html.push_str("<h2>Verification runs</h2><table><thead><tr><th>Rule</th><th>Version</th><th>Status</th><th>Outcome</th><th>Evaluated</th><th>Violations</th></tr></thead><tbody>");
        for run in &content.verification_runs {
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape_html(&run.rule_name),
                run.rule_version,
                escape_html(&run.status),
                escape_html(run.outcome.as_deref().unwrap_or("not available")),
                escape_html(run.evaluated.as_deref().unwrap_or("not available")),
                escape_html(run.violations.as_deref().unwrap_or("not available"))
            ));
        }
        html.push_str("</tbody></table>");
    }
    html.push_str(&format!(
        "<p class=\"meta\">Exported by RowBeacon {}. Report JSON and bundle manifests carry SHA-256 content hashes.</p></body></html>",
        escape_html(APP_VERSION)
    ));
    Ok(html.into_bytes())
}

pub async fn render_pdf(pool: &SqlitePool, workspace: &str, report_id: &str) -> AppResult<Vec<u8>> {
    let (report, revision) = latest_revision(pool, workspace, report_id).await?;
    let mut value = serde_json::to_value(&revision.content).map_err(|_| AppError::storage())?;
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "reportReference".to_owned(),
            Value::String(report.reference),
        );
        object.insert(
            "contentHash".to_owned(),
            Value::String(revision.content_hash),
        );
        object.insert("revision".to_owned(), json!(revision.revision));
        object.insert("revisionStatus".to_owned(), Value::String(revision.status));
    }
    report_pdf::render_pdf(&value)
}

pub fn export_file_name(report: &Report, extension: &str) -> String {
    format!("rowbeacon-{}.{extension}", report.reference.to_lowercase())
}

pub async fn revisions(
    pool: &SqlitePool,
    workspace: &str,
    report_id: &str,
) -> AppResult<Vec<ReportRevision>> {
    get(pool, workspace, report_id).await?;
    let rows = sqlx::query("SELECT * FROM report_revisions WHERE workspace_id=? AND report_id=? ORDER BY revision DESC LIMIT 1000")
        .bind(workspace)
        .bind(report_id)
        .fetch_all(pool)
        .await
        .map_err(|_| AppError::storage())?;
    rows.into_iter()
        .map(|row| {
            let content: String = row.get("content");
            let included_findings: String = row.get("included_findings");
            let included_evidence: String = row.get("included_evidence");
            Ok(ReportRevision {
                id: row.get("id"),
                report_id: row.get("report_id"),
                revision: row.get("revision"),
                status: row.get("status"),
                investigation_reference: row.get("investigation_reference"),
                template_id: row.get("template_id"),
                template_version: row.get("template_version"),
                content: serde_json::from_str(&content).map_err(|_| AppError::storage())?,
                content_hash: row.get("content_hash"),
                included_findings: serde_json::from_str(&included_findings)
                    .map_err(|_| AppError::storage())?,
                included_evidence: serde_json::from_str(&included_evidence)
                    .map_err(|_| AppError::storage())?,
                created_at: row.get("created_at"),
                finalized_at: row.get("finalized_at"),
                application_version: row.get("application_version"),
            })
        })
        .collect()
}

pub async fn delete_report(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<()> {
    let report = get(pool, workspace, id).await?;
    if report.status != "draft" {
        return Err(AppError::validation(
            "Finalized reports are retained as immutable records and cannot be deleted.",
        ));
    }
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    sqlx::query("DELETE FROM report_evidence_links WHERE report_id=?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    sqlx::query("DELETE FROM reports WHERE workspace_id=? AND id=?")
        .bind(workspace)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::values::{ColumnMeta, DbValue};
    use crate::features::evidence::{CaptureQueryInput, Sensitivity};
    use crate::storage::Storage;

    async fn fixture() -> (tempfile::TempDir, Storage, String, Investigation) {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(&dir.path().join("rowbeacon.db"))
            .await
            .unwrap();
        let workspace = "00000000-0000-0000-0000-000000000001".to_owned();
        sqlx::query(
            "INSERT INTO connections (id, workspace_id, name, engine, read_only, created_at, updated_at)
             VALUES ('conn-1', ?, 'Synthetic read-only', 'postgresql', 1, '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .bind(&workspace)
        .execute(storage.pool())
        .await
        .unwrap();
        let investigation = investigations::save(
            storage.pool(),
            &workspace,
            investigations::InvestigationInput {
                id: None,
                connection_id: None,
                title: "Synthetic incident".to_owned(),
                description: "Scope description".to_owned(),
                objective: "Record factual findings".to_owned(),
                status: investigations::Status::Open,
                priority: investigations::Priority::High,
                category: "Other".to_owned(),
                tags: vec![],
            },
        )
        .await
        .unwrap();
        (dir, storage, workspace, investigation)
    }

    async fn finding(
        storage: &Storage,
        workspace: &str,
        investigation: &str,
        title: &str,
        status: &str,
    ) -> String {
        let notes = if status == "verified" {
            vec![
                investigations::save_entry(
                    storage.pool(),
                    workspace,
                    investigation,
                    None,
                    EntryBody::Note {
                        text: "Supporting note".to_owned(),
                    },
                    false,
                )
                .await
                .unwrap(),
            ]
        } else {
            vec![]
        };
        investigations::save_entry(
            storage.pool(),
            workspace,
            investigation,
            None,
            EntryBody::Finding {
                title: title.to_owned(),
                description: "Observed row <script>alert(1)</script>".to_owned(),
                severity: "high".to_owned(),
                status: status.to_owned(),
                references: notes,
            },
            status == "verified",
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn templates_exist_and_draft_respects_selection() {
        let (_dir, storage, workspace, investigation) = fixture().await;
        let templates = templates(storage.pool()).await.unwrap();
        assert_eq!(templates.len(), 5);
        let selected = finding(
            &storage,
            &workspace,
            &investigation.id,
            "Selected finding",
            "observation",
        )
        .await;
        let excluded = finding(
            &storage,
            &workspace,
            &investigation.id,
            "Excluded finding",
            "observation",
        )
        .await;
        assert_ne!(selected, excluded);
        let report = generate(
            storage.pool(),
            &workspace,
            GenerateInput {
                investigation_id: Some(investigation.id.clone()),
                template_id: "incident_investigation".to_owned(),
                title: None,
                finding_ids: Some(vec![selected.clone()]),
                evidence_ids: Some(vec![]),
            },
        )
        .await
        .unwrap();
        assert_eq!(report.status, "draft");
        assert_eq!(report.reference, "RB-RPT-00001");
        assert_eq!(report.draft.findings.len(), 1);
        assert_eq!(report.draft.findings[0].id, selected);
        assert!(
            !serde_json::to_string(&report.draft)
                .unwrap()
                .contains("Excluded finding")
        );
        assert!(report.draft.findings[0].status == "observation");
        let section = report
            .draft
            .sections
            .iter()
            .find(|section| section.key == "verified_findings")
            .unwrap();
        assert!(!section.body.contains("Selected finding"));
    }

    #[tokio::test]
    async fn finalization_is_immutable_and_exports_escape_content() {
        let (dir, storage, workspace, investigation) = fixture().await;
        let selected = finding(
            &storage,
            &workspace,
            &investigation.id,
            "Finding <b>bold</b>",
            "verified",
        )
        .await;
        let evidence = evidence::capture_query_result(
            storage.pool(),
            dir.path(),
            &workspace,
            CaptureQueryInput {
                investigation_id: investigation.id.clone(),
                connection_id: "conn-1".to_owned(),
                database: Some("synthetic".to_owned()),
                schema: Some("public".to_owned()),
                query_execution_id: Some("exec-7".to_owned()),
                title: "Sensitive query result".to_owned(),
                description: "Captured rows".to_owned(),
                sensitivity: Sensitivity::Confidential,
                columns: vec![ColumnMeta {
                    name: "id".to_owned(),
                    type_name: "int8".to_owned(),
                }],
                rows: vec![vec![DbValue::integer("9007199254740993")]],
                truncated: false,
            },
        )
        .await
        .unwrap();
        // Capture validates the investigation, not the connection profile.
        let report = generate(
            storage.pool(),
            &workspace,
            GenerateInput {
                investigation_id: Some(investigation.id.clone()),
                template_id: "incident_investigation".to_owned(),
                title: Some("Report <script>alert('x')</script>".to_owned()),
                finding_ids: Some(vec![selected]),
                evidence_ids: Some(vec![evidence.id.clone()]),
            },
        )
        .await
        .unwrap();
        assert!(
            render_html(storage.pool(), &workspace, &report.id)
                .await
                .is_err()
        );
        let finalized = finalize(storage.pool(), &workspace, &report.id)
            .await
            .unwrap();
        assert_eq!(finalized.status, "finalized");
        assert_eq!(finalized.current_revision, 1);
        assert!(
            finalize(storage.pool(), &workspace, &report.id)
                .await
                .is_err()
        );
        assert!(
            save_draft(
                storage.pool(),
                &workspace,
                SaveDraftInput {
                    id: report.id.clone(),
                    title: "Changed after finalization".to_owned(),
                    sections: finalized.draft.sections.clone(),
                }
            )
            .await
            .is_err()
        );
        let revision = get_revision(storage.pool(), &workspace, &report.id, 1)
            .await
            .unwrap();
        assert_eq!(
            revision.content_hash,
            evidence::sha256_hex(
                &evidence::canonical_bytes(&serde_json::to_value(&revision.content).unwrap())
                    .unwrap()
            )
        );
        assert!(revision.included_evidence.contains(&evidence.id));

        let html = String::from_utf8(
            render_html(storage.pool(), &workspace, &report.id)
                .await
                .unwrap(),
        )
        .unwrap();
        assert!(!html.contains("<script>alert"));
        assert!(html.contains("&lt;script&gt;alert"));
        assert!(html.contains("RB-EV-00001"));
        let json = render_json(storage.pool(), &workspace, &report.id)
            .await
            .unwrap();
        let value: Value = serde_json::from_slice(&json).unwrap();
        assert_eq!(
            value["content"]["evidence"][0]["contentHash"],
            evidence.content_hash
        );

        let html_path = dir.path().join("report.html");
        std::fs::write(html_path, html).unwrap();
        let json_path = dir.path().join("report.json");
        std::fs::write(json_path, &json).unwrap();

        let revised = revise(storage.pool(), &workspace, &report.id)
            .await
            .unwrap();
        assert_eq!(revised.status, "draft");
        let mut sections = revised.draft.sections.clone();
        sections.push(ReportSection {
            key: "appendix_extra".to_owned(),
            title: "Appendix note".to_owned(),
            body: "Revised report content with Unicode: café — 東京".to_owned(),
        });
        save_draft(
            storage.pool(),
            &workspace,
            SaveDraftInput {
                id: report.id.clone(),
                title: revised.title.clone(),
                sections,
            },
        )
        .await
        .unwrap();
        let second = finalize(storage.pool(), &workspace, &report.id)
            .await
            .unwrap();
        assert_eq!(second.current_revision, 2);
        let old = get_revision(storage.pool(), &workspace, &report.id, 1)
            .await
            .unwrap();
        assert_eq!(old.status, "superseded");
        let pdf = render_pdf(storage.pool(), &workspace, &report.id)
            .await
            .unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        let pdf_path = dir.path().join("report.pdf");
        std::fs::write(pdf_path, &pdf).unwrap();
    }
}
