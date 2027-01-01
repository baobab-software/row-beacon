use super::{driver_error, values};
use crate::core::errors::{AppError, AppResult};
use crate::database::{
    query::{QueryStatus, SqlDialect, StatementResult},
    values::{DbValue, MAX_RESULT_BYTES},
};
use futures_util::TryStreamExt;
use sqlparser::{
    ast::{SetExpr, Statement},
    parser::Parser,
    tokenizer::{Token, Tokenizer},
};
use sqlx::{Either, Executor, MySqlConnection, Row, Statement as _};
use std::time::Instant;

pub(super) fn statements(dialect: SqlDialect, sql: &str, explain: bool) -> AppResult<Vec<String>> {
    // MySQL executable comments and optimizer hints need independent review.
    // Reject block comments before parsing because the AST can omit them.
    if sql.contains("/*") {
        return Err(AppError::validation(
            "SQL editor queries do not support block comments or optimizer hints.",
        ));
    }
    let dialect = dialect.parser();
    let invalid_sql = || {
        AppError::validation(
            "The SQL could not be parsed. DELIMITER and stored programs are unsupported.",
        )
    };
    let tokens = Tokenizer::new(dialect, sql)
        .tokenize_with_location()
        .map_err(|_| invalid_sql())?;
    let mut segments = Vec::new();
    let mut start = 0;
    let mut chars = sql.char_indices();
    let (mut line, mut column) = (1, 1);
    for token in tokens
        .iter()
        .filter(|token| token.token == Token::SemiColon)
    {
        let location = token.span.start;
        // Map tokenizer character locations back to UTF-8 slices. Keep the
        // original text so the parser cannot change literal escape semantics.
        for (offset, character) in chars.by_ref() {
            if (line, column) == (location.line, location.column) {
                if character != ';' {
                    return Err(invalid_sql());
                }
                segments.push(&sql[start..offset]);
                start = offset + 1;
                column += 1;
                break;
            }
            if character == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
        }
    }
    segments.push(&sql[start..]);
    let mut result = Vec::new();
    for segment in segments {
        let ast = Parser::parse_sql(dialect, segment).map_err(|_| invalid_sql())?;
        match ast.as_slice() {
            [] => continue,
            [Statement::Query(query)]
                if query.locks.is_empty()
                    && matches!(&*query.body, SetExpr::Select(select) if select.into.is_none()) => {
            }
            [Statement::Insert(_) | Statement::Update { .. } | Statement::Delete(_)]
                if !explain => {}
            _ => {
                return Err(AppError::validation(
                    "The SQL editor supports SELECT, INSERT, UPDATE and DELETE. Use the transaction controls for transaction statements.",
                ));
            }
        }
        let segment = segment.trim();
        result.push(if explain {
            format!("EXPLAIN {segment}")
        } else {
            segment.to_owned()
        });
    }
    if result.is_empty() || result.len() > 100 || (explain && result.len() != 1) {
        return Err(AppError::validation(
            "Use one to 100 SQL statements, or one statement for Explain.",
        ));
    }
    Ok(result)
}

pub(super) async fn run(
    connection: &mut MySqlConnection,
    statements: &[String],
    max_rows: usize,
) -> AppResult<Vec<StatementResult>> {
    let mut remaining_rows = max_rows;
    let mut remaining_bytes = MAX_RESULT_BYTES;
    let mut results = Vec::with_capacity(statements.len());
    for (index, sql) in statements.iter().enumerate() {
        let start = Instant::now();
        let prepared = connection.prepare(sql).await.map_err(driver_error)?;
        let mut columns = values::columns(prepared.columns());
        let mut stream = connection.fetch_many(prepared.query());
        let mut rows = Vec::new();
        let mut affected_rows = 0;
        let mut truncated = false;
        // Consume all packets to leave the protocol synchronized, even when
        // the UI's result budget is exhausted. The request has a deadline.
        while let Some(part) = stream.try_next().await.map_err(driver_error)? {
            match part {
                Either::Left(result) => affected_rows += result.rows_affected(),
                Either::Right(row) => {
                    if columns.is_empty() {
                        // Some statements, including EXPLAIN, supply column
                        // metadata only when the server executes them.
                        columns = values::columns(row.columns());
                    }
                    if remaining_rows == 0 || truncated {
                        truncated = true;
                        continue;
                    }
                    let cells = values::decode(&row, None);
                    let bytes = cells.iter().map(DbValue::estimated_bytes).sum::<usize>();
                    if bytes <= remaining_bytes {
                        remaining_rows -= 1;
                        remaining_bytes -= bytes;
                        rows.push(cells);
                    } else {
                        truncated = true;
                        remaining_bytes = 0;
                    }
                }
            }
        }
        results.push(StatementResult {
            index,
            columns,
            rows,
            affected_rows,
            truncated,
            elapsed_ms: start.elapsed().as_millis() as u64,
            command: sql.split_ascii_whitespace().next().unwrap_or("").to_owned(),
            status: QueryStatus::Succeeded,
        });
    }
    Ok(results)
}
