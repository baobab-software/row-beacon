use crate::core::errors::{AppError, AppResult};
use crate::database::query::{SqlDialect, validate_identifier};
use crate::features::verification::{Check, Config, Plan, SAMPLE_LIMIT};

pub(crate) fn plan(config: &Config) -> AppResult<Plan> {
    validate_identifier(&config.database, "database")?;
    if let Check::RowCount { minimum, maximum } = config.check {
        if minimum > maximum || config.permitted_violations != 0 {
            return Err(AppError::validation(
                "Use ordered row count bounds and zero permitted violations.",
            ));
        }
        let table = format!(
            "{}.{}",
            SqlDialect::Postgresql.quote_identifier(&config.schema)?,
            SqlDialect::Postgresql.quote_identifier(&config.table)?
        );
        return Ok(Plan {
            sql: format!(
                "SELECT evaluated, CASE WHEN evaluated BETWEEN $1::pg_catalog.text::pg_catalog.int8 AND $2::pg_catalog.text::pg_catalog.int8 THEN 0::pg_catalog.int8 ELSE 1::pg_catalog.int8 END, '[]'::pg_catalog.text FROM (SELECT pg_catalog.count(*) AS evaluated FROM ONLY {table}) counts"
            ),
            values: vec![minimum.to_string(), maximum.to_string()],
        });
    }
    let source = format!(
        "{}.{}",
        SqlDialect::Postgresql.quote_identifier(&config.schema)?,
        SqlDialect::Postgresql.quote_identifier(&config.table)?
    );
    let key = SqlDialect::Postgresql.quote_identifier(&config.key_column)?;
    let column = SqlDialect::Postgresql.quote_identifier(&config.column)?;
    let subject = format!("s.{column}");
    let mut values = Vec::new();
    let predicate = match &config.check {
        Check::RowCount { .. } => unreachable!("handled before row predicates"),
        Check::Missing => {
            format!("{subject} IS NULL OR pg_catalog.btrim({subject}::pg_catalog.text) = ''")
        }
        Check::Duplicate => format!(
            "{subject} IS NOT NULL AND pg_catalog.count(*) OVER (PARTITION BY {subject}) > 1"
        ),
        Check::Allowed { values: allowed } => {
            if allowed.is_empty()
                || allowed.len() > 40
                || allowed
                    .iter()
                    .any(|value| value.len() > 256 || value.contains('\0'))
            {
                return Err(AppError::validation(
                    "Enter between 1 and 40 bounded allowed values.",
                ));
            }
            values = allowed.clone();
            let parameters = (1..=values.len())
                .map(|index| format!("${index}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{subject} IS NOT NULL AND {subject}::pg_catalog.text NOT IN ({parameters})")
        }
        Check::Range { minimum, maximum } => {
            if ![minimum, maximum].into_iter().all(|value| {
                value.len() <= 80
                    && !value.is_empty()
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'.'))
                    && value.parse::<f64>().is_ok()
            }) {
                return Err(AppError::validation("Enter two finite decimal bounds."));
            }
            values.extend([minimum.clone(), maximum.clone()]);
            format!(
                "{subject} IS NOT NULL AND ({subject}::pg_catalog.numeric = 'NaN'::pg_catalog.numeric OR {subject}::pg_catalog.numeric NOT BETWEEN $1::pg_catalog.text::pg_catalog.numeric AND $2::pg_catalog.text::pg_catalog.numeric)"
            )
        }
        Check::Ordered { other_column } => {
            format!(
                "{subject} > s.{}",
                SqlDialect::Postgresql.quote_identifier(other_column)?
            )
        }
        Check::Balance {
            source_total,
            source_join,
            related_schema,
            related_table,
            related_join,
            related_amount,
            related_status,
            included_status,
            tolerance,
        } => {
            if included_status.is_empty()
                || included_status.len() > 256
                || included_status.contains('\0')
                || tolerance.is_empty()
                || tolerance.len() > 80
                || !tolerance.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                || tolerance.parse::<f64>().is_err()
            {
                return Err(AppError::validation(
                    "Enter an included payment status and a nonnegative decimal tolerance.",
                ));
            }
            let total = SqlDialect::Postgresql.quote_identifier(source_total)?;
            let source_key = SqlDialect::Postgresql.quote_identifier(source_join)?;
            let related = format!(
                "{}.{}",
                SqlDialect::Postgresql.quote_identifier(related_schema)?,
                SqlDialect::Postgresql.quote_identifier(related_table)?
            );
            let related_key = SqlDialect::Postgresql.quote_identifier(related_join)?;
            let amount = SqlDialect::Postgresql.quote_identifier(related_amount)?;
            let status = SqlDialect::Postgresql.quote_identifier(related_status)?;
            values.extend([included_status.clone(), tolerance.clone()]);
            format!("{subject} IS NOT NULL AND s.{total} IS NOT NULL AND s.{source_key} IS NOT NULL AND (
              {subject}::pg_catalog.numeric = 'NaN'::pg_catalog.numeric OR
              pg_catalog.abs(({subject}::pg_catalog.numeric - (s.{total}::pg_catalog.numeric - coalesce(
                (SELECT pg_catalog.sum(r.{amount}::pg_catalog.numeric) FROM ONLY {related} r
                WHERE r.{related_key} = s.{source_key} AND r.{status}::pg_catalog.text = $1), 0)))) > $2::pg_catalog.text::pg_catalog.numeric)")
        }
        Check::Orphan {
            related_schema,
            related_table,
            related_column,
        } => {
            let related = format!(
                "{}.{}",
                SqlDialect::Postgresql.quote_identifier(related_schema)?,
                SqlDialect::Postgresql.quote_identifier(related_table)?
            );
            let related_key = SqlDialect::Postgresql.quote_identifier(related_column)?;
            format!(
                "{subject} IS NOT NULL AND NOT EXISTS (SELECT 1 FROM ONLY {related} r WHERE r.{related_key} = {subject})"
            )
        }
    };
    let sql = format!(
        "WITH checks AS MATERIALIZED (SELECT s.{key} AS key, ({predicate}) AS violation FROM ONLY {source} s)
         SELECT pg_catalog.count(*) AS evaluated, pg_catalog.count(*) FILTER (WHERE violation) AS violations,
           (SELECT coalesce(pg_catalog.json_agg(pg_catalog.left(key::pg_catalog.text, 257) ORDER BY key), '[]'::pg_catalog.json)::pg_catalog.text
            FROM (SELECT key FROM checks WHERE violation ORDER BY key LIMIT {SAMPLE_LIMIT}) sample) AS sample
         FROM checks");
    Ok(Plan { sql, values })
}
