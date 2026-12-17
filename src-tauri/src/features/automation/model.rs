use crate::core::errors::{AppError, AppResult};
use chrono::{DateTime, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

pub type Parameters = BTreeMap<String, Value>;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Definition {
    pub format: u32,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub author: Option<String>,
    pub connection_id: String,
    #[serde(default)]
    pub parameters: Vec<Parameter>,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Parameter {
    pub name: String,
    pub kind: ParameterKind,
    #[serde(default)]
    pub choices: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ParameterKind {
    String,
    Integer,
    Decimal,
    Boolean,
    Date,
    Timestamp,
    Uuid,
    Enumeration,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Step {
    pub id: String,
    pub action: Action,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub when: Option<Condition>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    AiReview {
        source: String,
        provider_id: String,
        consent_revision: String,
        model: String,
        mode: AiReviewMode,
        share_aggregate: bool,
    },
    SelectRecords {
        query: RecordQuery,
    },
    InspectTable {
        database: String,
        schema: String,
        table: String,
    },
    CompareRecords {
        before: String,
        after: String,
    },
    CompareVerifications {
        source: String,
        baseline_run_id: String,
    },
    RecordNote {
        source: String,
        text: String,
    },
    RecordObservation {
        source: String,
        title: String,
        text: String,
        severity: Severity,
    },
    BookmarkRecords {
        source: String,
        records: String,
    },
    CaptureRecords {
        source: String,
        records: String,
        columns: Vec<String>,
        #[serde(default)]
        mask_columns: Vec<String>,
        max_records: u16,
    },
    SaveSnapshot {
        source: String,
        name: String,
    },
    VerifyRule {
        rule_id: String,
    },
    VerifySuite {
        suite_id: String,
    },
    Incident {
        source: String,
        severity: Severity,
        #[serde(default)]
        cooldown_seconds: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recurrence: Option<Recurrence>,
    },
    Notify {
        source: String,
    },
    UseInvestigation {
        investigation_id: String,
    },
    CreateInvestigation {
        title: String,
    },
    OpenInvestigation {
        source: String,
    },
    CompareSnapshot {
        baseline_id: String,
    },
    CaptureSummary {
        source: String,
    },
    CheckEvidence {
        source: String,
    },
    ReportDraft {
        source: String,
        template_id: String,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AiReviewMode {
    Explain,
    SuggestActions,
    DraftSummary,
}

impl AiReviewMode {
    pub fn instruction(self) -> &'static str {
        match self {
            Self::Explain => "Explain the aggregate verification results.",
            Self::SuggestActions => {
                "Suggest follow-up checks and investigation actions for a human to review."
            }
            Self::DraftSummary => "Draft a short incident summary for a human to review.",
        }
    }
}

impl Action {
    pub fn can_test_independently(&self) -> bool {
        self.can_auto_retry()
            || matches!(
                self,
                Self::VerifyRule { .. } | Self::VerifySuite { .. } | Self::CompareSnapshot { .. }
            )
    }
    pub fn can_auto_retry(&self) -> bool {
        matches!(self, Self::SelectRecords { .. } | Self::InspectTable { .. })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordQuery {
    pub database: String,
    pub schema: String,
    pub table: String,
    pub key_column: String,
    pub columns: Vec<String>,
    pub key_parameter: Option<String>,
    pub max_records: u16,
}

impl RecordQuery {
    pub fn dataset(
        &self,
        connection_id: &str,
        values: &Parameters,
    ) -> crate::features::comparison::DatasetSpec {
        crate::features::comparison::DatasetSpec {
            connection_id: connection_id.to_owned(),
            database: self.database.clone(),
            schema: self.schema.clone(),
            table: self.table.clone(),
            key_column: self.key_column.clone(),
            columns: self.columns.clone(),
            key_filter: self
                .key_parameter
                .as_ref()
                .and_then(|name| values.get(name))
                .map(|value| {
                    value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string())
                }),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Recurrence {
    Reopen,
    LinkedIncident,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IncidentStatus {
    New,
    Acknowledged,
    Investigating,
    Resolved,
    Dismissed,
}

impl IncidentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Acknowledged => "acknowledged",
            Self::Investigating => "investigating",
            Self::Resolved => "resolved",
            Self::Dismissed => "dismissed",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Condition {
    Passed {
        step: String,
    },
    Failed {
        step: String,
    },
    ViolationsExceed {
        step: String,
        parameter: String,
    },
    DatasetChanged {
        step: String,
    },
    RecordsFound {
        step: String,
    },
    NoRecords {
        step: String,
    },
    CountAbove {
        step: String,
        parameter: String,
    },
    CountBelow {
        step: String,
        parameter: String,
    },
    NumericAbove {
        step: String,
        column: String,
        parameter: String,
    },
    NumericBelow {
        step: String,
        column: String,
        parameter: String,
    },
    StepSucceeded {
        step: String,
    },
    StepFailed {
        step: String,
    },
}

fn key(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn uuid(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok()
}

impl Definition {
    pub fn validate(&self) -> AppResult<()> {
        if self.format != 1
            || self.name.trim().is_empty()
            || self.name.len() > 120
            || self.description.len() > 2000
            || self.category.len() > 80
            || self
                .author
                .as_ref()
                .is_some_and(|author| author.len() > 120)
            || !uuid(&self.connection_id)
            || !(1..=24).contains(&self.steps.len())
            || self.parameters.len() > 16
        {
            return Err(AppError::validation(
                "Check the playbook name, format, connection and step limits.",
            ));
        }
        let mut parameter_names = HashSet::new();
        for p in &self.parameters {
            if !key(&p.name)
                || !parameter_names.insert(p.name.as_str())
                || p.choices.len() > 24
                || p.choices.iter().any(|v| v.is_empty() || v.len() > 120)
                || (p.kind == ParameterKind::Enumeration) == p.choices.is_empty()
            {
                return Err(AppError::validation(
                    "Parameters need unique identifiers and valid enumeration choices.",
                ));
            }
        }
        let mut prior: BTreeMap<&str, &Action> = BTreeMap::new();
        for step in &self.steps {
            let references = step
                .depends_on
                .iter()
                .all(|id| prior.contains_key(id.as_str()));
            if !key(&step.id)
                || prior.contains_key(step.id.as_str())
                || !references
                || step.depends_on.len() > 8
            {
                return Err(AppError::validation(
                    "Step identifiers must be unique and dependencies must appear earlier.",
                ));
            }
            let verified = |source: &str| {
                matches!(
                    prior.get(source),
                    Some(Action::VerifyRule { .. } | Action::VerifySuite { .. })
                )
            };
            let records = |source: &str| match prior.get(source) {
                Some(Action::SelectRecords { query }) => Some(query),
                _ => None,
            };
            let case = |source: &str| {
                matches!(
                    prior.get(source),
                    Some(
                        Action::OpenInvestigation { .. }
                            | Action::UseInvestigation { .. }
                            | Action::CreateInvestigation { .. }
                    )
                )
            };
            let text_ok = |text: &str, max: usize| {
                !text.trim().is_empty() && text.len() <= max && !text.contains('\0')
            };
            match &step.action {
                Action::AiReview {
                    source,
                    provider_id,
                    consent_revision,
                    model,
                    share_aggregate,
                    ..
                } if !verified(source)
                    || !uuid(provider_id)
                    || !uuid(consent_revision)
                    || !text_ok(model, 200)
                    || !share_aggregate =>
                {
                    return Err(AppError::validation(
                        "Choose an earlier verification step and explicitly approve aggregate sharing with the selected AI configuration.",
                    ));
                }
                Action::SelectRecords { query } => {
                    query
                        .dataset(&self.connection_id, &Parameters::new())
                        .validate(6)?;
                    if !(1..=100).contains(&query.max_records)
                        || query.key_parameter.as_ref().is_some_and(|name| {
                            !self
                                .parameters
                                .iter()
                                .any(|parameter| &parameter.name == name)
                        })
                    {
                        return Err(AppError::validation(
                            "Choose 1 to 100 records and a declared key parameter if filtering.",
                        ));
                    }
                }
                Action::InspectTable {
                    database,
                    schema,
                    table,
                } => {
                    let validate = crate::database::query::validate_identifier;
                    validate(database, "database")?;
                    validate(schema, "schema")?;
                    validate(table, "table")?;
                }
                Action::CompareRecords { before, after }
                    if records(before).is_none() || records(after).is_none() || before == after =>
                {
                    return Err(AppError::validation(
                        "Choose two distinct earlier record reads.",
                    ));
                }
                Action::CompareVerifications {
                    source,
                    baseline_run_id,
                } if !verified(source) || !uuid(baseline_run_id) => {
                    return Err(AppError::validation(
                        "Choose a completed verification baseline and an earlier verification step.",
                    ));
                }
                Action::RecordNote { source, text } if !case(source) || !text_ok(text, 2000) => {
                    return Err(AppError::validation(
                        "Choose an earlier investigation step and enter a note up to 2,000 bytes.",
                    ));
                }
                Action::RecordObservation {
                    source,
                    title,
                    text,
                    ..
                } if !case(source) || !text_ok(title, 160) || !text_ok(text, 2000) => {
                    return Err(AppError::validation(
                        "Choose an earlier investigation step, title and observation text.",
                    ));
                }
                Action::BookmarkRecords {
                    source,
                    records: step,
                } if !case(source) || records(step).is_none() => {
                    return Err(AppError::validation(
                        "Choose an investigation and an earlier record read for bookmarks.",
                    ));
                }
                Action::CaptureRecords {
                    source,
                    records: step,
                    columns,
                    mask_columns,
                    max_records,
                } => {
                    let query = records(step).ok_or_else(|| {
                        AppError::validation("Choose an earlier record read for evidence capture.")
                    })?;
                    if !case(source)
                        || !text_ok(source, 64)
                        || !(1..=query.max_records).contains(max_records)
                        || columns.is_empty()
                        || columns.len() > query.columns.len()
                        || columns.iter().collect::<HashSet<_>>().len() != columns.len()
                        || !columns.iter().all(|column| query.columns.contains(column))
                        || mask_columns.iter().collect::<HashSet<_>>().len() != mask_columns.len()
                        || !mask_columns.iter().all(|column| columns.contains(column))
                    {
                        return Err(AppError::validation(
                            "Approve an investigation, a record limit, allowed read columns and columns to mask.",
                        ));
                    }
                }
                Action::SaveSnapshot { source, name }
                    if records(source).is_none() || !text_ok(name, 120) =>
                {
                    return Err(AppError::validation(
                        "Name the snapshot and choose an earlier record read.",
                    ));
                }
                Action::VerifyRule { rule_id } if !uuid(rule_id) => {
                    return Err(AppError::validation("Choose a saved verification rule."));
                }
                Action::VerifySuite { suite_id } if !uuid(suite_id) => {
                    return Err(AppError::validation("Choose a saved verification suite."));
                }
                Action::Incident {
                    source,
                    cooldown_seconds,
                    ..
                } if !verified(source) || *cooldown_seconds > 604800 => {
                    return Err(AppError::validation(
                        "An incident needs a previous verification step and a cooldown of at most seven days.",
                    ));
                }
                Action::UseInvestigation { investigation_id } if !uuid(investigation_id) => {
                    return Err(AppError::validation(
                        "Choose a saved investigation on this connection.",
                    ));
                }
                Action::CreateInvestigation { title } if !text_ok(title, 160) => {
                    return Err(AppError::validation(
                        "Give the investigation a title up to 160 bytes.",
                    ));
                }
                Action::CompareSnapshot { baseline_id } if !uuid(baseline_id) => {
                    return Err(AppError::validation("Choose a stored baseline snapshot."));
                }
                Action::CaptureSummary { source } | Action::ReportDraft { source, .. }
                    if !matches!(
                        prior.get(source.as_str()),
                        Some(
                            Action::OpenInvestigation { .. }
                                | Action::UseInvestigation { .. }
                                | Action::CreateInvestigation { .. }
                        )
                    ) =>
                {
                    return Err(AppError::validation(
                        "Select an earlier investigation step.",
                    ));
                }
                Action::CheckEvidence { source }
                    if !matches!(
                        prior.get(source.as_str()),
                        Some(Action::CaptureSummary { .. } | Action::CaptureRecords { .. })
                    ) =>
                {
                    return Err(AppError::validation(
                        "Select an earlier evidence capture step.",
                    ));
                }
                Action::ReportDraft { template_id, .. } if !key(template_id) => {
                    return Err(AppError::validation("Choose a report template."));
                }
                Action::Notify { source } | Action::OpenInvestigation { source }
                    if !matches!(prior.get(source.as_str()), Some(Action::Incident { .. })) =>
                {
                    return Err(AppError::validation("Select an earlier incident step."));
                }
                _ => {}
            }
            match &step.when {
                Some(Condition::Passed { step } | Condition::Failed { step })
                    if !verified(step) =>
                {
                    return Err(AppError::validation(
                        "Select an earlier verification step for the condition.",
                    ));
                }
                Some(Condition::ViolationsExceed { step, parameter })
                    if !verified(step)
                        || !self
                            .parameters
                            .iter()
                            .any(|p| p.name == *parameter && p.kind == ParameterKind::Integer) =>
                {
                    return Err(AppError::validation(
                        "Violation thresholds require an earlier verification step and an integer parameter.",
                    ));
                }
                Some(Condition::DatasetChanged { step })
                    if !matches!(
                        prior.get(step.as_str()),
                        Some(
                            Action::CompareSnapshot { .. }
                                | Action::CompareRecords { .. }
                                | Action::CompareVerifications { .. }
                        )
                    ) =>
                {
                    return Err(AppError::validation(
                        "Select an earlier snapshot comparison.",
                    ));
                }
                Some(Condition::RecordsFound { step } | Condition::NoRecords { step })
                    if records(step).is_none() =>
                {
                    return Err(AppError::validation(
                        "Choose an earlier record read for the condition.",
                    ));
                }
                Some(
                    Condition::CountAbove { step, parameter }
                    | Condition::CountBelow { step, parameter },
                ) if records(step).is_none()
                    || !self
                        .parameters
                        .iter()
                        .any(|p| p.name == *parameter && p.kind == ParameterKind::Integer) =>
                {
                    return Err(AppError::validation(
                        "Choose an earlier record read and an integer limit.",
                    ));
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
                ) if !records(step).is_some_and(|query| query.columns.contains(column))
                    || !self.parameters.iter().any(|p| {
                        p.name == *parameter
                            && matches!(p.kind, ParameterKind::Integer | ParameterKind::Decimal)
                    }) =>
                {
                    return Err(AppError::validation(
                        "Choose an approved numeric read column and an integer or decimal parameter.",
                    ));
                }
                Some(Condition::StepSucceeded { step } | Condition::StepFailed { step })
                    if !prior.contains_key(step.as_str()) =>
                {
                    return Err(AppError::validation(
                        "Select an earlier step for the condition.",
                    ));
                }
                _ => {}
            }
            prior.insert(step.id.as_str(), &step.action);
        }
        Ok(())
    }

    pub fn validate_parameters(&self, values: &Parameters) -> AppResult<()> {
        if values.len() != self.parameters.len() {
            return Err(AppError::validation(
                "Supply each declared parameter exactly once.",
            ));
        }
        for parameter in &self.parameters {
            if !values
                .get(&parameter.name)
                .is_some_and(|value| parameter.accepts(value))
            {
                return Err(AppError::validation(format!(
                    "Check the value for parameter {}.",
                    parameter.name
                )));
            }
        }
        Ok(())
    }
}

impl Parameter {
    fn accepts(&self, value: &Value) -> bool {
        let string = value
            .as_str()
            .filter(|s| s.len() <= 500 && !s.chars().any(char::is_control));
        match self.kind {
            ParameterKind::String => string.is_some(),
            ParameterKind::Integer => value.as_i64().is_some(),
            ParameterKind::Decimal => string.is_some_and(|s| {
                let number = s.strip_prefix('-').unwrap_or(s);
                let mut parts = number.split('.');
                let digits =
                    |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
                number.len() <= 40
                    && parts.next().is_some_and(digits)
                    && parts.next().is_none_or(digits)
                    && parts.next().is_none()
            }),
            ParameterKind::Boolean => value.is_boolean(),
            ParameterKind::Date => string
                .is_some_and(|s| s.len() == 10 && NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()),
            ParameterKind::Timestamp => {
                string.is_some_and(|s| DateTime::parse_from_rfc3339(s).is_ok())
            }
            ParameterKind::Uuid => string.is_some_and(uuid),
            ParameterKind::Enumeration => {
                string.is_some_and(|s| self.choices.iter().any(|choice| choice == s))
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playbook {
    pub id: String,
    pub version: i64,
    pub state: String,
    pub approved: bool,
    pub definition: Definition,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleResult {
    pub rule_id: String,
    pub verification_id: String,
    pub outcome: String,
    pub violations: i64,
    pub evaluated: i64,
    pub scope: String,
}
