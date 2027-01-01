use crate::core::errors::{AppError, AppResult};
use crate::database::query::SqlDialect;
use serde::{Deserialize, Serialize};
use url::{Host, Url};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Groq,
    Ollama,
    Openai,
    Anthropic,
    Gemini,
    Custom,
}

impl Provider {
    pub fn url(self) -> &'static str {
        match self {
            Self::Groq => "https://api.groq.com/openai/v1",
            Self::Ollama => "http://127.0.0.1:11434",
            Self::Openai => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com/v1",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Self::Custom => "",
        }
    }

    pub fn requires_key(self) -> bool {
        !matches!(self, Self::Ollama | Self::Custom)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Json,
    Schema,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    pub provider: Provider,
    pub label: String,
    pub endpoint: String,
    pub enabled: bool,
    pub default_model: String,
    pub format: Format,
    pub stream: bool,
    pub timeout_seconds: u64,
    pub anthropic_version: Option<String>,
    #[serde(default)]
    pub pricing: Option<Pricing>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pricing {
    pub model: String,
    pub input_per_million: f64,
    pub output_per_million: f64,
}

impl Pricing {
    pub fn estimate(&self, model: &str, tokens: &Tokens) -> Option<f64> {
        if self.model != model {
            return None;
        }
        Some(
            (tokens.input? as f64 * self.input_per_million
                + tokens.output? as f64 * self.output_per_million)
                / 1_000_000.0,
        )
    }
}

fn loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        Some(Host::Domain(domain)) => domain == "localhost",
        _ => false,
    }
}

impl Preferences {
    pub fn validate(&mut self) -> AppResult<()> {
        self.label = self.label.trim().to_owned();
        self.default_model = self.default_model.trim().to_owned();
        if self.label.is_empty()
            || self.label.len() > 100
            || !(5..=120).contains(&self.timeout_seconds)
        {
            return Err(AppError::validation(
                "Enter a name and choose a timeout between 5 and 120 seconds.",
            ));
        }
        if !self.default_model.is_empty() {
            validate_model(self.provider, &self.default_model)?;
        }
        if !matches!(self.provider, Provider::Ollama | Provider::Custom)
            || self.endpoint.trim().is_empty() && self.provider == Provider::Ollama
        {
            self.endpoint = self.provider.url().into();
        }
        let url = Url::parse(self.endpoint.trim())
            .map_err(|_| AppError::validation("Enter a valid provider base URL."))?;
        if url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.as_str().len() > 512
            || !(url.scheme() == "https" || url.scheme() == "http" && loopback(&url))
        {
            return Err(AppError::validation(
                "Use HTTPS, or HTTP on loopback, without credentials, query parameters, or fragments.",
            ));
        }
        self.endpoint = url.as_str().trim_end_matches('/').into();
        if self.provider == Provider::Anthropic {
            let version = self
                .anthropic_version
                .get_or_insert_with(|| "2023-06-01".into());
            if chrono::NaiveDate::parse_from_str(version, "%Y-%m-%d").is_err()
                || version.len() != 10
            {
                return Err(AppError::validation(
                    "Enter the Anthropic API version as YYYY-MM-DD.",
                ));
            }
        } else {
            self.anthropic_version = None;
        }
        if let Some(pricing) = &mut self.pricing {
            pricing.model = pricing.model.trim().to_owned();
            validate_model(self.provider, &pricing.model)?;
            if [pricing.input_per_million, pricing.output_per_million]
                .iter()
                .any(|rate| !(0.0..=100_000.0).contains(rate))
            {
                return Err(AppError::validation(
                    "Enter valid USD rates per million tokens.",
                ));
            }
        }
        Ok(())
    }

    pub fn local(&self) -> bool {
        matches!(self.provider, Provider::Ollama | Provider::Custom)
            && Url::parse(&self.endpoint).is_ok_and(|url| loopback(&url))
    }
}

pub fn validate_model(provider: Provider, model: &str) -> AppResult<()> {
    if model.is_empty()
        || model.len() > 200
        || model.chars().any(char::is_control)
        || provider == Provider::Gemini
            && !model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err(AppError::validation("Enter a valid model identifier."));
    }
    Ok(())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Configuration {
    pub id: String,
    pub revision: String,
    #[serde(flatten)]
    pub preferences: Preferences,
    pub is_default: bool,
    pub has_key: bool,
    pub local: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    pub context_tokens: Option<u64>,
    pub text: Option<bool>,
    pub structured: Option<bool>,
    pub streaming: Option<bool>,
    pub status: &'static str,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    Schema,
    Ask,
    Sql,
    Explain,
    Correct,
    Visualization,
    Investigation,
    Verification,
    Report,
    Text,
}

impl Task {
    pub fn instruction(self) -> &'static str {
        match self {
            Self::Schema => {
                "Explain the supplied database schema, tables, columns, or foreign keys. Ask for schema metadata if it is missing. Do not guess relationships or produce SQL."
            }
            Self::Ask | Self::Sql => {
                "Generate one SELECT answering the question. Ask for clarification if the question or supplied schema is insufficient."
            }
            Self::Explain => {
                "Explain the supplied SQL in plain language, including any assumptions or edge cases."
            }
            Self::Correct => {
                "Explain the SQL error and propose one corrected SELECT. Ask for clarification when context is missing."
            }
            Self::Visualization => {
                "Suggest a visualization with chart type, fields, axes and aggregation. Do not invent or calculate unseen values."
            }
            Self::Investigation => {
                "Suggest investigation steps and clearly distinguish hypotheses from observations. If useful, propose one SELECT."
            }
            Self::Verification => {
                "Suggest a verification rule with its purpose, assertion, expected condition and assumptions. If useful, propose one SELECT."
            }
            Self::Report => {
                "Draft a report grounded in the supplied evidence. Cite only supplied evidence IDs, distinguish findings from gaps, and mark the output as a draft."
            }
            Self::Text => "Answer the question directly.",
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResponseKind {
    Answer,
    Clarification,
    Sql,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Answer {
    pub kind: ResponseKind,
    pub text: String,
    pub sql: String,
}

impl Answer {
    pub fn schema() -> serde_json::Value {
        serde_json::json!({
            "type": "object", "additionalProperties": false,
            "properties": {
                "kind": {"type": "string", "enum": ["answer", "clarification", "sql"]},
                "text": {"type": "string"}, "sql": {"type": "string"}
            },
            "required": ["kind", "text", "sql"]
        })
    }

    pub fn parse(task: Task, dialect: SqlDialect, output: String) -> AppResult<Self> {
        if task == Task::Text {
            if output.trim().is_empty() {
                return Err(super::invalid_response());
            }
            return Ok(Self {
                kind: ResponseKind::Answer,
                text: output,
                sql: String::new(),
            });
        }
        let answer: Self = serde_json::from_str(&output).map_err(|_| super::invalid_response())?;
        if answer.text.trim().is_empty() || answer.text.len() > 24_000 {
            return Err(super::invalid_response());
        }
        match answer.kind {
            ResponseKind::Sql
                if dialect == SqlDialect::Postgresql
                    && matches!(
                        task,
                        Task::Ask
                            | Task::Sql
                            | Task::Correct
                            | Task::Investigation
                            | Task::Verification
                    ) =>
            {
                if answer.sql.len() > 16_000
                    || !crate::database::query::is_investigation_query(dialect, &answer.sql)
                {
                    return Err(AppError::validation(
                        "The model proposed SQL outside the permitted read-only SELECT policy.",
                    ));
                }
            }
            ResponseKind::Clarification if answer.sql.is_empty() => {}
            ResponseKind::Answer
                if answer.sql.is_empty()
                    && (dialect != SqlDialect::Postgresql
                        || !matches!(task, Task::Ask | Task::Sql)) => {}
            _ => return Err(super::invalid_response()),
        }
        Ok(answer)
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub input: Option<u64>,
    pub output: Option<u64>,
}

impl Tokens {
    pub fn update(&mut self, input: Option<u64>, output: Option<u64>) {
        self.input = input.or(self.input);
        self.output = output.or(self.output);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mysql_sql_suggestions_remain_text_only() {
        let text = r#"{"kind":"answer","text":"Try SELECT id FROM `orders`","sql":""}"#;
        let answer = Answer::parse(Task::Sql, SqlDialect::Mysql, text.to_owned()).unwrap();
        assert!(matches!(answer.kind, ResponseKind::Answer));
        assert!(answer.sql.is_empty());

        let proposal = r#"{"kind":"sql","text":"Orders","sql":"SELECT id FROM orders"}"#;
        assert!(Answer::parse(Task::Sql, SqlDialect::Mysql, proposal.to_owned()).is_err());
        assert!(Answer::parse(Task::Sql, SqlDialect::Postgresql, proposal.to_owned()).is_ok());
    }
}
