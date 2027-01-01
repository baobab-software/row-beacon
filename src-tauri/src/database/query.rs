use crate::core::errors::{AppError, AppResult};
use crate::database::values::{ColumnMeta, DbValue};
use serde::{Deserialize, Serialize};
use sqlparser::dialect::{Dialect, MySqlDialect, PostgreSqlDialect};
use sqlparser::parser::Parser;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SqlDialect {
    Postgresql,
    Mysql,
    Mariadb,
}

impl SqlDialect {
    pub(crate) fn parser(self) -> &'static dyn Dialect {
        match self {
            Self::Postgresql => &PostgreSqlDialect {},
            Self::Mysql | Self::Mariadb => &MySqlDialect {},
        }
    }

    pub fn restricted_search_schema(self) -> &'static str {
        match self {
            Self::Postgresql => "pg_catalog",
            Self::Mysql | Self::Mariadb => "information_schema",
        }
    }

    pub fn quote_identifier(self, name: &str) -> AppResult<String> {
        validate_identifier(name, "identifier")?;
        match self {
            Self::Mysql | Self::Mariadb => Ok(format!("`{}`", name.replace('`', "``"))),
            Self::Postgresql => Ok(format!("\"{}\"", name.replace('"', "\"\""))),
        }
    }
}

pub const MAX_SQL_BYTES: usize = 1024 * 1024;
pub const MIN_QUERY_TIMEOUT_MS: u32 = 1_000;
pub const MAX_QUERY_TIMEOUT_MS: u32 = 300_000;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryRequest {
    pub execution_id: String,
    #[serde(default)]
    pub database: Option<String>,
    #[serde(default)]
    pub schema: Option<String>,
    pub sql: String,
    #[serde(default)]
    pub explain: bool,
    #[serde(default)]
    pub max_rows: Option<u32>,
    #[serde(default)]
    pub timeout_ms: Option<u32>,
}

impl QueryRequest {
    pub fn validate(&self) -> AppResult<()> {
        if self.execution_id.trim().is_empty()
            || self.execution_id.len() > 80
            || !self
                .execution_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        {
            return Err(AppError::validation(
                "A valid execution identifier is required.",
            ));
        }
        if self.sql.trim().is_empty() {
            return Err(AppError::validation("Enter a SQL statement."));
        }
        if self.sql.len() > MAX_SQL_BYTES {
            return Err(AppError::validation(
                "Enter a SQL statement no larger than 1 MB.",
            ));
        }
        if let Some(schema) = self.schema.as_deref().filter(|value| !value.is_empty()) {
            validate_identifier(schema, "schema")?;
        }
        if let Some(database) = self.database.as_deref().filter(|value| !value.is_empty())
            && (database.len() > 128 || database.contains('\0'))
        {
            return Err(AppError::validation("The database name is invalid."));
        }
        if let Some(timeout) = self.timeout_ms
            && !(MIN_QUERY_TIMEOUT_MS..=MAX_QUERY_TIMEOUT_MS).contains(&timeout)
        {
            return Err(AppError::validation(
                "Choose a query timeout between 1 and 300 seconds.",
            ));
        }
        Ok(())
    }

    pub fn effective_max_rows(&self) -> usize {
        self.max_rows
            .unwrap_or(crate::database::values::DEFAULT_RESULT_ROWS)
            .clamp(1, crate::database::values::MAX_RESULT_ROWS) as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QueryStatus {
    Succeeded,
    Failed,
    Cancelled,
    Timeout,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatementResult {
    pub index: usize,
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Vec<DbValue>>,
    pub affected_rows: u64,
    pub elapsed_ms: u64,
    pub truncated: bool,
    pub command: String,
    pub status: QueryStatus,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryResult {
    pub execution_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provenance: Option<QueryProvenance>,
    pub statements: Vec<StatementResult>,
    pub columns: Vec<ColumnMeta>,
    pub rows: Vec<Vec<DbValue>>,
    pub affected_rows: u64,
    pub elapsed_ms: u64,
    pub truncated: bool,
    pub status: QueryStatus,
}

impl QueryResult {
    pub fn from_statements(
        execution_id: String,
        statements: Vec<StatementResult>,
        elapsed_ms: u64,
    ) -> Self {
        let primary = statements
            .iter()
            .rev()
            .find(|statement| !statement.columns.is_empty())
            .or_else(|| statements.last());
        Self {
            execution_id,
            provenance: None,
            columns: primary
                .map(|statement| statement.columns.clone())
                .unwrap_or_default(),
            rows: primary
                .map(|statement| statement.rows.clone())
                .unwrap_or_default(),
            affected_rows: statements
                .iter()
                .map(|statement| statement.affected_rows)
                .sum(),
            elapsed_ms,
            truncated: statements.iter().any(|statement| statement.truncated),
            status: QueryStatus::Succeeded,
            statements,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryProvenance {
    pub connection_id: String,
    pub database: String,
    pub schema: Option<String>,
    pub environment: crate::database::model::Environment,
    pub executed_at: String,
    pub explained: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionStatus {
    pub active: bool,
    pub database: Option<String>,
    pub read_only: bool,
    pub aborted: bool,
    pub started_at: Option<String>,
}

impl TransactionStatus {
    pub fn inactive() -> Self {
        Self {
            active: false,
            database: None,
            read_only: false,
            aborted: false,
            started_at: None,
        }
    }
}

pub const MAX_IDENTIFIER_LEN: usize = 128;

/// Validate an identifier used in dynamically generated SQL. Quoting is still
/// applied by the driver; this rejects control characters and absurd lengths.
pub fn validate_identifier(value: &str, label: &str) -> AppResult<()> {
    if value.is_empty()
        || value.len() > MAX_IDENTIFIER_LEN
        || value.contains('\0')
        || value.chars().any(char::is_control)
    {
        return Err(AppError::validation(format!(
            "The {label} name is invalid."
        )));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatementCategory {
    Read,
    Write,
    Transaction,
    Maintenance,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatementClassification {
    pub category: StatementCategory,
    pub keyword: String,
    pub mutating: bool,
    pub destructive: bool,
    pub requires_confirmation: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SqlClassification {
    pub statements: Vec<StatementClassification>,
    pub multiple: bool,
    pub mutating: bool,
    pub destructive: bool,
    pub requires_confirmation: bool,
    pub parsed: bool,
}

const READ_KEYWORDS: &[&str] = &[
    "SELECT", "SHOW", "VALUES", "TABLE", "EXPLAIN", "DESCRIBE", "DESC",
];
const WRITE_KEYWORDS: &[&str] = &[
    "INSERT", "UPDATE", "DELETE", "MERGE", "REPLACE", "COPY", "CALL", "DO", "LOCK",
];
const MAINTENANCE_KEYWORDS: &[&str] = &[
    "CREATE", "ALTER", "DROP", "TRUNCATE", "GRANT", "REVOKE", "COMMENT", "ANALYZE", "VACUUM",
    "REINDEX", "CLUSTER", "REFRESH", "SET", "RESET", "DISCARD",
];
const TRANSACTION_KEYWORDS: &[&str] = &[
    "BEGIN",
    "START",
    "COMMIT",
    "END",
    "ROLLBACK",
    "ABORT",
    "SAVEPOINT",
    "RELEASE",
];
const DESTRUCTIVE_KEYWORDS: &[&str] = &[
    "DROP", "TRUNCATE", "DELETE", "UPDATE", "ALTER", "REVOKE", "GRANT",
];

/// Classify SQL statements using the PostgreSQL dialect parser first, falling
/// back to a quote-aware first-keyword scan when the parser rejects syntax.
/// Classification is for UX and read-only pre-checks; the database enforces
/// read-only mode and permissions.
pub fn classify_sql(dialect: SqlDialect, sql: &str) -> SqlClassification {
    let parsed_statements = Parser::parse_sql(dialect.parser(), sql).ok();
    let (texts, parsed) = match parsed_statements {
        Some(statements) if !statements.is_empty() => (
            statements
                .into_iter()
                .map(|statement| statement.to_string())
                .collect::<Vec<_>>(),
            true,
        ),
        _ => (split_statements(sql), false),
    };
    let statements: Vec<StatementClassification> = texts
        .iter()
        .map(|text| classify_statement_text(text))
        .collect();
    let mutating = statements.iter().any(|statement| statement.mutating);
    let destructive = statements.iter().any(|statement| statement.destructive);
    let requires_confirmation = statements
        .iter()
        .any(|statement| statement.requires_confirmation);
    SqlClassification {
        multiple: statements.len() > 1,
        statements,
        mutating,
        destructive,
        requires_confirmation,
        parsed,
    }
}

pub fn is_read_only_statement(dialect: SqlDialect, sql: &str) -> bool {
    use sqlparser::ast::Statement;
    matches!(
        Parser::parse_sql(dialect.parser(), sql).as_deref(),
        Ok([Statement::Query(_) | Statement::ShowVariable { .. } | Statement::Explain { .. }])
    )
}

pub fn is_unconfirmed_read(dialect: SqlDialect, sql: &str) -> bool {
    if dialect != SqlDialect::Postgresql {
        return false;
    }
    use sqlparser::ast::{SetExpr, Statement};
    fn read_body(body: &SetExpr) -> bool {
        match body {
            SetExpr::Select(select) => select.into.is_none(),
            SetExpr::Values(_) | SetExpr::Table(_) => true,
            SetExpr::Query(query) => {
                query.with.is_none() && query.locks.is_empty() && read_body(&query.body)
            }
            SetExpr::SetOperation { left, right, .. } => read_body(left) && read_body(right),
            _ => false,
        }
    }
    match Parser::parse_sql(dialect.parser(), sql).as_deref() {
        Ok([Statement::Query(query)]) => {
            query.with.is_none() && query.locks.is_empty() && read_body(&query.body)
        }
        Ok([Statement::ShowVariable { .. }]) => true,
        _ => false,
    }
}

/// Gate investigation input before the independent PostgreSQL read-only transaction.
/// PostgreSQL role grants still control side effects through server objects.
pub fn is_investigation_query(dialect: SqlDialect, sql: &str) -> bool {
    use sqlparser::{
        ast::Statement,
        tokenizer::{Token, Tokenizer, Whitespace},
    };
    if !is_unconfirmed_read(dialect, sql)
        || !matches!(
            Parser::parse_sql(dialect.parser(), sql).as_deref(),
            Ok([Statement::Query(_)])
        )
    {
        return false;
    }
    let Ok(tokens) = Tokenizer::new(dialect.parser(), sql).tokenize() else {
        return false;
    };
    let tokens = tokens
        .iter()
        .filter(|token| {
            !matches!(
                token,
                Token::Whitespace(
                    Whitespace::Space
                        | Whitespace::Tab
                        | Whitespace::Newline
                        | Whitespace::SingleLineComment { .. }
                        | Whitespace::MultiLineComment(_)
                )
            )
        })
        .collect::<Vec<_>>();
    tokens.windows(2).enumerate().all(|(index, pair)| {
        let [Token::Word(word), Token::LParen] = pair else { return true; };
        if word.quote_style.is_none() && matches!(word.value.to_ascii_lowercase().as_str(), "in" | "exists" | "from" | "as" | "where" | "and" | "or" | "select") {
            return true;
        }
        index >= 2 && matches!(tokens[index-1], Token::Period) &&
            matches!(tokens[index-2], Token::Word(schema) if schema.quote_style.is_none() && schema.value.eq_ignore_ascii_case("pg_catalog"))
            && word.quote_style.is_none()
            && matches!(word.value.to_ascii_lowercase().as_str(), "count"|"sum"|"min"|"max"|"avg")
    })
}

fn classify_statement_text(text: &str) -> StatementClassification {
    let keyword = first_keyword(text).unwrap_or_default();
    let category = if TRANSACTION_KEYWORDS.contains(&keyword.as_str()) {
        StatementCategory::Transaction
    } else if READ_KEYWORDS.contains(&keyword.as_str()) {
        StatementCategory::Read
    } else if WRITE_KEYWORDS.contains(&keyword.as_str()) {
        StatementCategory::Write
    } else if MAINTENANCE_KEYWORDS.contains(&keyword.as_str()) {
        StatementCategory::Maintenance
    } else {
        StatementCategory::Unknown
    };
    let destructive = DESTRUCTIVE_KEYWORDS.contains(&keyword.as_str());
    let mutating = matches!(
        category,
        StatementCategory::Write | StatementCategory::Maintenance
    );
    StatementClassification {
        category,
        keyword,
        mutating,
        destructive,
        requires_confirmation: mutating,
    }
}

fn first_keyword(text: &str) -> Option<String> {
    let mut chars = text.chars().peekable();
    loop {
        while matches!(chars.peek(), Some(ch) if ch.is_whitespace()) {
            chars.next();
        }
        if chars.peek() == Some(&'-') {
            let mut clone = chars.clone();
            clone.next();
            if clone.next() == Some('-') {
                for ch in chars.by_ref() {
                    if ch == '\n' {
                        break;
                    }
                }
                continue;
            }
            break;
        }
        if chars.peek() == Some(&'/') {
            let mut clone = chars.clone();
            clone.next();
            if clone.next() == Some('*') {
                chars.next();
                chars.next();
                let mut previous = '\0';
                for ch in chars.by_ref() {
                    if previous == '*' && ch == '/' {
                        break;
                    }
                    previous = ch;
                }
                continue;
            }
        }
        break;
    }
    let keyword: String = chars.take_while(|ch| ch.is_ascii_alphabetic()).collect();
    if keyword.is_empty() {
        None
    } else {
        Some(keyword.to_ascii_uppercase())
    }
}

/// Quote-aware statement splitter used as a parser fallback. PostgreSQL still
/// executes the original script; this is only for classification.
pub fn split_statements(sql: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut chars = sql.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;
    let mut in_line_comment = false;
    let mut block_comment_depth = 0usize;
    let mut dollar_tag: Option<String> = None;

    while let Some(ch) = chars.next() {
        if in_line_comment {
            current.push(ch);
            if ch == '\n' {
                in_line_comment = false;
            }
            continue;
        }
        if block_comment_depth > 0 {
            current.push(ch);
            if ch == '*' && chars.peek() == Some(&'/') {
                current.push(chars.next().unwrap_or('/'));
                block_comment_depth -= 1;
            } else if ch == '/' && chars.peek() == Some(&'*') {
                current.push(chars.next().unwrap_or('*'));
                block_comment_depth += 1;
            }
            continue;
        }
        if let Some(tag) = dollar_tag.as_deref() {
            current.push(ch);
            if ch == '$' {
                let mut lookahead: String =
                    chars.clone().take(tag.len().saturating_sub(1)).collect();
                lookahead.insert(0, '$');
                if lookahead == tag {
                    // Consume the remaining tag characters.
                    let remaining = tag.len().saturating_sub(1);
                    for _ in 0..remaining {
                        current.push(chars.next().unwrap_or_default());
                    }
                    dollar_tag = None;
                }
            }
            continue;
        }
        if in_single || in_double {
            current.push(ch);
            if in_single && ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    current.push(chars.next().unwrap_or('\''));
                } else {
                    in_single = false;
                }
            } else if in_double && ch == '"' {
                if chars.peek() == Some(&'"') {
                    current.push(chars.next().unwrap_or('"'));
                } else {
                    in_double = false;
                }
            }
            continue;
        }
        if ch == '-' && chars.peek() == Some(&'-') {
            current.push(ch);
            current.push(chars.next().unwrap_or('-'));
            in_line_comment = true;
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'*') {
            current.push(ch);
            current.push(chars.next().unwrap_or('*'));
            block_comment_depth = 1;
            continue;
        }
        if ch == '\'' {
            in_single = true;
            current.push(ch);
            continue;
        }
        if ch == '"' {
            in_double = true;
            current.push(ch);
            continue;
        }
        if ch == '$' {
            let mut tag = String::from("$");
            let mut clone = chars.clone();
            while let Some(next) = clone.peek() {
                if next.is_ascii_alphanumeric() || *next == '_' {
                    tag.push(*next);
                    clone.next();
                } else {
                    break;
                }
            }
            if clone.peek() == Some(&'$') {
                tag.push('$');
                for expected in tag.chars().skip(1) {
                    if chars.peek() == Some(&expected) {
                        current.push(chars.next().unwrap_or(expected));
                    }
                }
                dollar_tag = Some(tag);
                current.push('$');
                continue;
            }
        }
        if ch == ';' {
            if !current.trim().is_empty() {
                statements.push(current.trim().to_owned());
            }
            current.clear();
        } else {
            current.push(ch);
        }
    }
    if !current.trim().is_empty() {
        statements.push(current.trim().to_owned());
    }
    statements
}

/// Build an EXPLAIN statement for engines that support it. Only one statement
/// is accepted, and only statements that can be explained.
pub fn explain_sql(dialect: SqlDialect, sql: &str) -> AppResult<String> {
    let statements = split_statements(sql);
    if statements.len() != 1 {
        return Err(AppError::validation(
            "Explain accepts one statement at a time.",
        ));
    }
    let statement = statements[0].trim();
    let classification = classify_statement_text(statement);
    if !matches!(
        classification.keyword.as_str(),
        "SELECT" | "WITH" | "INSERT" | "UPDATE" | "DELETE" | "VALUES" | "TABLE" | "MERGE"
    ) {
        return Err(AppError::validation(
            "Explain accepts a SELECT, WITH, or data modification statement.",
        ));
    }
    match dialect {
        SqlDialect::Postgresql | SqlDialect::Mysql | SqlDialect::Mariadb => {
            Ok(format!("EXPLAIN {statement}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_reads_writes_and_destructive_statements() {
        let select = classify_sql(SqlDialect::Postgresql, "SELECT * FROM customers");
        assert_eq!(select.statements[0].category, StatementCategory::Read);
        assert!(!select.mutating);
        assert!(select.parsed);

        let delete = classify_sql(SqlDialect::Postgresql, "DELETE FROM orders WHERE id = $1");
        assert_eq!(delete.statements[0].category, StatementCategory::Write);
        assert!(delete.mutating);
        assert!(delete.destructive);
        assert!(delete.requires_confirmation);

        let multi = classify_sql(
            SqlDialect::Postgresql,
            "SELECT 1; -- comment;\nUPDATE orders SET status = 'paid' WHERE id = 1;",
        );
        assert!(multi.multiple);
        assert_eq!(multi.statements.len(), 2);
        assert!(multi.mutating);
    }

    #[test]
    fn splitter_ignores_semicolons_inside_strings_and_comments() {
        let statements =
            split_statements("SELECT 'a;b'; SELECT $$c;d$$; /* e;f */ SELECT 3 -- g;\n");
        assert_eq!(statements.len(), 3);
        assert!(statements[0].contains("'a;b'"));
        assert!(statements[1].contains("$$c;d$$"));
    }

    #[test]
    fn reason_about_non_parser_syntax_without_blocking_execution() {
        let classification = classify_sql(
            SqlDialect::Postgresql,
            "DO $$ BEGIN INSERT INTO audit_log VALUES (1); END $$;",
        );
        assert_eq!(
            classification.statements[0].category,
            StatementCategory::Write
        );
        assert!(classification.mutating);
    }

    #[test]
    fn validates_execution_id_sql_size_and_timeout() {
        let request = QueryRequest {
            execution_id: "abc-123".into(),
            database: None,
            schema: None,
            sql: "SELECT 1".into(),
            explain: false,
            max_rows: None,
            timeout_ms: Some(1_000),
        };
        assert!(request.validate().is_ok());

        let mut invalid = request.clone();
        invalid.execution_id = "../bad".into();
        assert!(invalid.validate().is_err());

        let mut invalid = request.clone();
        invalid.sql = " ".into();
        assert!(invalid.validate().is_err());

        let mut invalid = request;
        invalid.timeout_ms = Some(500_000);
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn explain_only_accepts_explainable_single_statements() {
        assert_eq!(
            explain_sql(SqlDialect::Postgresql, "SELECT 1;").unwrap(),
            "EXPLAIN SELECT 1"
        );
        assert!(explain_sql(SqlDialect::Postgresql, "SELECT 1; SELECT 2").is_err());
        assert!(explain_sql(SqlDialect::Postgresql, "DROP TABLE customers").is_err());
    }

    #[test]
    fn identifier_quoting_escapes_quotes_and_rejects_control_characters() {
        assert_eq!(
            SqlDialect::Postgresql
                .quote_identifier("order\"items")
                .unwrap(),
            "\"order\"\"items\""
        );
        assert!(
            SqlDialect::Postgresql
                .quote_identifier("bad\nname")
                .is_err()
        );
        assert!(SqlDialect::Postgresql.quote_identifier("").is_err());
    }
}
