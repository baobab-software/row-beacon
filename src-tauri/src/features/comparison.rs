//! Bounded dataset comparison.
//!
//! Datasets are read independently from their source, matched locally using an
//! explicit unique key and compared without copying records into any source
//! database. Every result records capture times and consistency caveats.

use crate::core::errors::{AppError, AppResult};
use crate::database::query::validate_identifier;
use crate::features::query_library::timestamp;
use crate::features::verification;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_ROWS: usize = 1000;
pub const MAX_COLUMNS: usize = 12;
pub const MAX_KEY_CHARS: usize = 256;
pub const SAMPLE_LIMIT: usize = 50;
pub const MAX_COMPARISONS: i64 = 200;
const PERSIST_SAMPLE_LIMIT: usize = 20;
const PERSIST_KEY_CHARS: usize = 128;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DatasetSpec {
    pub connection_id: String,
    pub database: String,
    pub schema: String,
    pub table: String,
    pub key_column: String,
    pub columns: Vec<String>,
    pub key_filter: Option<String>,
}

impl DatasetSpec {
    pub fn validate(&self, max_columns: usize) -> AppResult<()> {
        if uuid::Uuid::parse_str(&self.connection_id).is_err() {
            return Err(AppError::validation("Choose a read-only connection."));
        }
        validate_identifier(&self.database, "database")?;
        validate_identifier(&self.schema, "schema")?;
        validate_identifier(&self.table, "table")?;
        validate_identifier(&self.key_column, "key")?;
        if self.columns.is_empty() || self.columns.len() > max_columns {
            return Err(AppError::validation(format!(
                "Choose between 1 and {max_columns} columns."
            )));
        }
        if self.columns.iter().collect::<BTreeSet<_>>().len() != self.columns.len() {
            return Err(AppError::validation("Choose distinct columns."));
        }
        for column in &self.columns {
            validate_identifier(column, "column")?;
        }
        if self.columns.contains(&self.key_column) {
            return Err(AppError::validation(
                "Do not include the matching key among the compared columns.",
            ));
        }
        if self
            .key_filter
            .as_ref()
            .is_some_and(|value| value.len() > 1024 || value.contains('\0'))
        {
            return Err(AppError::validation(
                "Choose a bounded record key filter of at most 1024 characters.",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DatasetSource {
    Table {
        connection_id: String,
        database: String,
        schema: String,
        table: String,
        key_column: String,
        columns: Vec<String>,
        key_filter: Option<String>,
    },
    Snapshot {
        snapshot_id: String,
    },
}

impl DatasetSource {
    pub fn validate(&self) -> AppResult<()> {
        match self {
            DatasetSource::Table {
                connection_id,
                database,
                schema,
                table,
                key_column,
                columns,
                key_filter,
            } => DatasetSpec {
                connection_id: connection_id.clone(),
                database: database.clone(),
                schema: schema.clone(),
                table: table.clone(),
                key_column: key_column.clone(),
                columns: columns.clone(),
                key_filter: key_filter.clone(),
            }
            .validate(MAX_COLUMNS),
            DatasetSource::Snapshot { snapshot_id } => {
                if uuid::Uuid::parse_str(snapshot_id).is_err() {
                    return Err(AppError::validation("Choose a local snapshot."));
                }
                Ok(())
            }
        }
    }

    pub fn table_spec(&self) -> AppResult<Option<DatasetSpec>> {
        match self {
            DatasetSource::Table {
                connection_id,
                database,
                schema,
                table,
                key_column,
                columns,
                key_filter,
            } => Ok(Some(DatasetSpec {
                connection_id: connection_id.clone(),
                database: database.clone(),
                schema: schema.clone(),
                table: table.clone(),
                key_column: key_column.clone(),
                columns: columns.clone(),
                key_filter: key_filter.clone(),
            })),
            DatasetSource::Snapshot { .. } => Ok(None),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComparisonOptions {
    #[serde(default)]
    pub ignore_columns: Vec<String>,
    #[serde(default = "default_normalization")]
    pub normalization: String,
}

fn default_normalization() -> String {
    "exact".to_owned()
}

impl Default for ComparisonOptions {
    fn default() -> Self {
        Self {
            ignore_columns: Vec::new(),
            normalization: default_normalization(),
        }
    }
}

impl ComparisonOptions {
    pub fn validate(&self) -> AppResult<()> {
        if !matches!(
            self.normalization.as_str(),
            "exact" | "trimmed" | "case_insensitive"
        ) {
            return Err(AppError::validation(
                "Choose exact, trimmed or case_insensitive value comparison.",
            ));
        }
        if self.ignore_columns.len() > MAX_COLUMNS
            || self.ignore_columns.iter().collect::<BTreeSet<_>>().len()
                != self.ignore_columns.len()
        {
            return Err(AppError::validation(
                "Choose at most 12 distinct columns to ignore.",
            ));
        }
        for column in &self.ignore_columns {
            validate_identifier(column, "column")?;
        }
        Ok(())
    }

    fn normalize(&self, value: &Option<String>) -> Option<String> {
        value
            .as_ref()
            .map(|value| match self.normalization.as_str() {
                "trimmed" => value.trim().to_owned(),
                "case_insensitive" => value.trim().to_lowercase(),
                _ => value.clone(),
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DatasetRows {
    pub key_type: String,
    pub column_types: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
    pub truncated: bool,
}

#[derive(Clone, Debug)]
pub struct ResolvedCapture {
    pub source: DatasetSource,
    pub captured_at: String,
    pub key_column: String,
    pub columns: Vec<String>,
    pub rows: DatasetRows,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DatasetCaptureSummary {
    pub source: DatasetSource,
    pub captured_at: String,
    pub row_count: usize,
    pub key_column: String,
    pub columns: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DatasetChange {
    pub key: String,
    pub columns: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DatasetComparison {
    pub baseline: DatasetCaptureSummary,
    pub followup: DatasetCaptureSummary,
    pub added: Vec<String>,
    pub added_count: usize,
    pub missing: Vec<String>,
    pub missing_count: usize,
    pub changed: Vec<DatasetChange>,
    pub changed_count: usize,
    pub unchanged: usize,
    pub truncated: bool,
    pub normalization: String,
    pub ignored_columns: Vec<String>,
    pub note: String,
}

async fn load_snapshot(
    pool: &SqlitePool,
    workspace: &str,
    snapshot_id: &str,
) -> AppResult<(
    String,
    verification::SnapshotSpec,
    verification::SnapshotData,
)> {
    let row = sqlx::query(
        "SELECT captured_at,source,payload FROM verification_snapshots WHERE workspace_id=? AND id=?",
    )
    .bind(workspace)
    .bind(snapshot_id)
    .fetch_optional(pool)
    .await
    .map_err(|_| AppError::storage())?
    .ok_or_else(|| AppError::validation("Snapshot is unavailable."))?;
    let source: String = row.get("source");
    let payload: String = row.get("payload");
    Ok((
        row.get("captured_at"),
        serde_json::from_str(&source).map_err(|_| AppError::storage())?,
        serde_json::from_str(&payload).map_err(|_| AppError::storage())?,
    ))
}

/// Resolves a local snapshot source into a complete, validated capture.
pub async fn resolve_snapshot(
    pool: &SqlitePool,
    workspace: &str,
    source: &DatasetSource,
) -> AppResult<ResolvedCapture> {
    let DatasetSource::Snapshot { snapshot_id } = source else {
        return Err(AppError::validation(
            "A live table source is read through its database connection.",
        ));
    };
    let (captured_at, spec, data) = load_snapshot(pool, workspace, snapshot_id).await?;
    if data.truncated {
        return Err(AppError::validation(
            "Compare complete snapshots only; capture a narrower selection.",
        ));
    }
    Ok(ResolvedCapture {
        source: source.clone(),
        captured_at,
        key_column: spec.key_column,
        columns: spec.columns,
        rows: DatasetRows {
            key_type: data.key_type,
            column_types: data.column_types,
            rows: data.rows,
            truncated: false,
        },
    })
}

/// Canonicalizes a captured key for matching. Numeric keys are matched by
/// value, matching PostgreSQL's `trim_scale` (so `1.0` and `1.00` both match
/// `1`), including for previously stored snapshots. Text keys are unchanged.
pub fn canonical_key(key_type: &str, key: String) -> String {
    if key_type != "numeric" || !key.contains('.') {
        return key;
    }
    if !key
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'+' | b'-'))
    {
        return key;
    }
    let trimmed = key.trim_end_matches('0');
    let trimmed = trimmed.strip_suffix('.').unwrap_or(trimmed);
    if trimmed.is_empty() || matches!(trimmed, "-" | "+" | "-0" | "+0" | "0") {
        return "0".to_owned();
    }
    trimmed.to_owned()
}

pub fn compare_resolved(
    options: &ComparisonOptions,
    baseline: ResolvedCapture,
    followup: ResolvedCapture,
) -> AppResult<DatasetComparison> {
    options.validate()?;
    if let DatasetSource::Snapshot { snapshot_id: left } = &baseline.source
        && let DatasetSource::Snapshot { snapshot_id: right } = &followup.source
        && left == right
    {
        return Err(AppError::validation("Choose two different snapshots."));
    }
    if baseline.columns != followup.columns {
        return Err(AppError::validation(
            "Choose matching compared columns in the same order for both datasets.",
        ));
    }
    let columns = baseline.columns.clone();
    if baseline.rows.truncated || followup.rows.truncated {
        return Err(AppError::validation(
            "Dataset exceeds the bounded comparison limit; narrow the selection with a key filter or a smaller snapshot.",
        ));
    }
    if baseline.rows.column_types.len() != columns.len()
        || followup.rows.column_types.len() != columns.len()
    {
        return Err(AppError::validation(
            "Captured column metadata does not match the selected columns.",
        ));
    }
    if baseline.rows.key_type != followup.rows.key_type {
        return Err(AppError::validation(
            "Matching keys must have the same PostgreSQL type in both datasets.",
        ));
    }
    let ignored: BTreeSet<&String> = options.ignore_columns.iter().collect();
    for column in &options.ignore_columns {
        if !columns.contains(column) {
            return Err(AppError::validation(format!(
                "Ignored column \"{column}\" is not in the selected columns."
            )));
        }
    }
    let compared: Vec<(usize, &String)> = columns
        .iter()
        .enumerate()
        .filter(|(_, name)| !ignored.contains(name))
        .collect();
    for (index, name) in &compared {
        if baseline.rows.column_types[*index] != followup.rows.column_types[*index] {
            return Err(AppError::validation(format!(
                "Column \"{name}\" has incompatible types in the selected datasets."
            )));
        }
    }
    let index = |capture: &ResolvedCapture| -> AppResult<BTreeMap<String, Vec<Option<String>>>> {
        let mut records = BTreeMap::new();
        for row in &capture.rows.rows {
            if row.len() != columns.len() + 1 {
                return Err(AppError::validation(
                    "Captured row shape does not match the selected columns.",
                ));
            }
            let key = row[0]
                .clone()
                .ok_or_else(|| AppError::validation("Comparison keys must not be NULL."))?;
            let key = canonical_key(&baseline.rows.key_type, key);
            if key.chars().count() > MAX_KEY_CHARS {
                return Err(AppError::validation(
                    "Comparison keys must be at most 256 characters.",
                ));
            }
            if records.insert(key, row[1..].to_vec()).is_some() {
                return Err(AppError::validation(
                    "Comparison keys are not unique in a dataset; choose a unique matching key.",
                ));
            }
        }
        Ok(records)
    };
    let old = index(&baseline)?;
    let new = index(&followup)?;
    let mut added = Vec::new();
    let mut missing = Vec::new();
    let mut changed = Vec::new();
    let mut unchanged = 0usize;
    for (key, before) in &old {
        match new.get(key) {
            None => missing.push(key.clone()),
            Some(after) => {
                let differing = compared
                    .iter()
                    .filter_map(|(position, name)| {
                        (options.normalize(&before[*position])
                            != options.normalize(&after[*position]))
                        .then_some((*name).clone())
                    })
                    .collect::<Vec<_>>();
                if differing.is_empty() {
                    unchanged += 1;
                } else {
                    changed.push(DatasetChange {
                        key: key.clone(),
                        columns: differing,
                    });
                }
            }
        }
    }
    for key in new.keys() {
        if !old.contains_key(key) {
            added.push(key.clone());
        }
    }
    let added_count = added.len();
    let missing_count = missing.len();
    let changed_count = changed.len();
    let truncated =
        added_count > SAMPLE_LIMIT || missing_count > SAMPLE_LIMIT || changed_count > SAMPLE_LIMIT;
    added.truncate(SAMPLE_LIMIT);
    missing.truncate(SAMPLE_LIMIT);
    changed.truncate(SAMPLE_LIMIT);
    let baseline_rows = old.len();
    let followup_rows = new.len();
    Ok(DatasetComparison {
        baseline: DatasetCaptureSummary {
            source: baseline.source,
            captured_at: baseline.captured_at,
            row_count: baseline_rows,
            key_column: baseline.key_column,
            columns: columns.clone(),
        },
        followup: DatasetCaptureSummary {
            source: followup.source,
            captured_at: followup.captured_at,
            row_count: followup_rows,
            key_column: followup.key_column,
            columns,
        },
        added,
        added_count,
        missing,
        missing_count,
        changed,
        changed_count,
        unchanged,
        truncated,
        normalization: options.normalization.clone(),
        ignored_columns: options.ignore_columns.clone(),
        note: "Each source was read independently. Records were matched using the configured key; captures may represent different points in time.".to_owned(),
    })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonSummary {
    pub id: String,
    pub baseline: DatasetSource,
    pub followup: DatasetSource,
    pub options: ComparisonOptions,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub status: String,
    pub result: Option<DatasetComparison>,
    pub error: Option<String>,
}

fn summary_row(row: sqlx::sqlite::SqliteRow) -> AppResult<ComparisonSummary> {
    let result: Option<String> = row.get("result");
    Ok(ComparisonSummary {
        id: row.get("id"),
        baseline: serde_json::from_str(row.get("baseline")).map_err(|_| AppError::storage())?,
        followup: serde_json::from_str(row.get("followup")).map_err(|_| AppError::storage())?,
        options: serde_json::from_str(row.get("options")).map_err(|_| AppError::storage())?,
        started_at: row.get("started_at"),
        finished_at: row.get("finished_at"),
        status: row.get("status"),
        result: result
            .map(|value| serde_json::from_str(&value))
            .transpose()
            .map_err(|_| AppError::storage())?,
        error: row.get("error"),
    })
}

const COMPARISON_SELECT: &str = "SELECT id,baseline,followup,options,started_at,finished_at,status,result,error FROM verification_comparisons";

pub async fn record_comparison(
    pool: &SqlitePool,
    workspace: &str,
    baseline: &DatasetSource,
    followup: &DatasetSource,
    options: &ComparisonOptions,
    result: Option<&DatasetComparison>,
    error: Option<&str>,
) -> AppResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let baseline = serde_json::to_string(baseline).map_err(|_| AppError::storage())?;
    let followup = serde_json::to_string(followup).map_err(|_| AppError::storage())?;
    let options_json = serde_json::to_string(options).map_err(|_| AppError::storage())?;
    let result_json = result.map(storable_result).transpose()?;
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|_| AppError::storage())?;
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM verification_comparisons WHERE workspace_id=?")
            .bind(workspace)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| AppError::storage())?;
    if count >= MAX_COMPARISONS {
        return Err(AppError::validation(
            "Delete unused comparisons to free local verification storage.",
        ));
    }
    let now = timestamp();
    sqlx::query("INSERT INTO verification_comparisons(id,workspace_id,baseline,followup,options,started_at,finished_at,status,result,error) VALUES(?,?,?,?,?,?,?,?,?,?)")
        .bind(&id)
        .bind(workspace)
        .bind(baseline)
        .bind(followup)
        .bind(options_json)
        .bind(&now)
        .bind(&now)
        .bind(if result.is_some() { "completed" } else { "failed" })
        .bind(result_json)
        .bind(error)
        .execute(&mut *tx)
        .await
        .map_err(|_| AppError::storage())?;
    tx.commit().await.map_err(|_| AppError::storage())?;
    Ok(id)
}

fn storable_result(result: &DatasetComparison) -> AppResult<String> {
    let mut compact = result.clone();
    compact.truncated |= [
        compact.added.len(),
        compact.missing.len(),
        compact.changed.len(),
    ]
    .into_iter()
    .any(|count| count > PERSIST_SAMPLE_LIMIT);
    compact.added.truncate(PERSIST_SAMPLE_LIMIT);
    compact.missing.truncate(PERSIST_SAMPLE_LIMIT);
    compact.changed.truncate(PERSIST_SAMPLE_LIMIT);
    for key in compact.added.iter_mut().chain(compact.missing.iter_mut()) {
        compact.truncated |= truncate(key);
    }
    for change in &mut compact.changed {
        compact.truncated |= truncate(&mut change.key);
    }
    loop {
        let json = serde_json::to_string(&compact).map_err(|_| AppError::storage())?;
        if json.len() <= super::verification::RESULT_BYTE_LIMIT {
            return Ok(json);
        }
        if compact.changed.pop().is_none()
            && compact.added.pop().is_none()
            && compact.missing.pop().is_none()
        {
            return Err(AppError::storage());
        }
        compact.truncated = true;
    }
}

fn truncate(value: &mut String) -> bool {
    if value.chars().count() <= PERSIST_KEY_CHARS {
        return false;
    }
    *value = value.chars().take(PERSIST_KEY_CHARS).collect::<String>() + "…";
    true
}

pub async fn comparisons(pool: &SqlitePool, workspace: &str) -> AppResult<Vec<ComparisonSummary>> {
    sqlx::query(&format!(
        "{COMPARISON_SELECT} WHERE workspace_id=? ORDER BY started_at DESC,id LIMIT 200"
    ))
    .bind(workspace)
    .fetch_all(pool)
    .await
    .map_err(|_| AppError::storage())?
    .into_iter()
    .map(summary_row)
    .collect()
}

pub async fn delete_comparison(pool: &SqlitePool, workspace: &str, id: &str) -> AppResult<()> {
    let removed = sqlx::query("DELETE FROM verification_comparisons WHERE workspace_id=? AND id=?")
        .bind(workspace)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|_| AppError::storage())?;
    if removed.rows_affected() == 0 {
        return Err(AppError::validation("Comparison is unavailable."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capture(rows: Vec<Vec<Option<String>>>, columns: Vec<&str>) -> ResolvedCapture {
        ResolvedCapture {
            source: DatasetSource::Table {
                connection_id: "00000000-0000-0000-0000-000000000002".to_owned(),
                database: "rowbeacon_test".to_owned(),
                schema: "public".to_owned(),
                table: "customers".to_owned(),
                key_column: "id".to_owned(),
                columns: columns.iter().map(|value| (*value).to_owned()).collect(),
                key_filter: None,
            },
            captured_at: "2026-01-01T00:00:00.000Z".to_owned(),
            key_column: "id".to_owned(),
            columns: columns.iter().map(|value| (*value).to_owned()).collect(),
            rows: DatasetRows {
                key_type: "int8".to_owned(),
                column_types: vec!["text".to_owned(); columns.len()],
                rows,
                truncated: false,
            },
        }
    }

    #[test]
    fn canonicalizes_numeric_keys_by_value_only() {
        assert_eq!(canonical_key("numeric", "1.0".to_owned()), "1");
        assert_eq!(canonical_key("numeric", "1.00".to_owned()), "1");
        assert_eq!(canonical_key("numeric", "1.2300".to_owned()), "1.23");
        assert_eq!(canonical_key("numeric", "100".to_owned()), "100");
        assert_eq!(canonical_key("numeric", "-0.00".to_owned()), "0");
        assert_eq!(canonical_key("numeric", "0.00".to_owned()), "0");
        assert_eq!(canonical_key("text", "1.00".to_owned()), "1.00");
        assert_eq!(canonical_key("int8", "1.0".to_owned()), "1.0");
    }

    #[test]
    fn matches_numeric_keys_regardless_of_display_scale() {
        let value = |text: &str| Some(text.to_owned());
        let mut baseline = capture(vec![vec![value("1.0"), value("Ada")]], vec!["name"]);
        baseline.rows.key_type = "numeric".to_owned();
        let mut followup = capture(vec![vec![value("1.00"), value("Ada")]], vec!["name"]);
        followup.rows.key_type = "numeric".to_owned();
        let report = compare_resolved(
            &ComparisonOptions {
                ignore_columns: vec![],
                normalization: "exact".to_owned(),
            },
            baseline,
            followup,
        )
        .unwrap();
        assert!(report.added.is_empty());
        assert!(report.missing.is_empty());
        assert!(report.changed.is_empty());
        assert_eq!(report.unchanged, 1);
    }

    #[test]
    fn reports_added_missing_and_changed_with_normalization() {
        let value = |text: &str| Some(text.to_owned());
        let baseline = capture(
            vec![
                vec![value("1"), value(" Ada ")],
                vec![value("2"), value("Grace")],
                vec![value("3"), value("Alan")],
            ],
            vec!["name"],
        );
        let followup = capture(
            vec![
                vec![value("1"), value("ada")],
                vec![value("2"), value("Grace Hopper")],
                vec![value("4"), value("Katherine")],
            ],
            vec!["name"],
        );
        let report = compare_resolved(
            &ComparisonOptions {
                ignore_columns: vec![],
                normalization: "case_insensitive".to_owned(),
            },
            baseline,
            followup,
        )
        .unwrap();
        assert_eq!(report.added, ["4"]);
        assert_eq!(report.missing, ["3"]);
        assert_eq!(report.changed.len(), 1);
        assert_eq!(report.changed[0].key, "2");
        assert_eq!(report.changed[0].columns, ["name"]);
        assert_eq!(report.unchanged, 1);
    }

    #[test]
    fn ignores_selected_columns_when_detecting_changes() {
        let value = |text: &str| Some(text.to_owned());
        let baseline = capture(
            vec![vec![value("1"), value("a"), value("old")]],
            vec!["name", "notes"],
        );
        let followup = capture(
            vec![vec![value("1"), value("a"), value("new")]],
            vec!["name", "notes"],
        );
        let report = compare_resolved(
            &ComparisonOptions {
                ignore_columns: vec!["notes".to_owned()],
                normalization: "exact".to_owned(),
            },
            baseline,
            followup,
        )
        .unwrap();
        assert_eq!(report.changed_count, 0);
        assert_eq!(report.unchanged, 1);
        assert_eq!(report.ignored_columns, ["notes"]);
    }

    #[test]
    fn applies_trimmed_and_exact_normalization() {
        let value = |text: &str| Some(text.to_owned());
        let baseline = capture(vec![vec![value("1"), value(" Ada ")]], vec!["name"]);
        let followup = capture(vec![vec![value("1"), value("Ada")]], vec!["name"]);
        let exact = compare_resolved(
            &ComparisonOptions::default(),
            baseline.clone(),
            followup.clone(),
        )
        .unwrap();
        assert_eq!(exact.changed_count, 1);
        assert_eq!(exact.changed[0].columns, ["name"]);
        let trimmed = compare_resolved(
            &ComparisonOptions {
                ignore_columns: vec![],
                normalization: "trimmed".to_owned(),
            },
            baseline,
            followup,
        )
        .unwrap();
        assert_eq!(trimmed.changed_count, 0);
        assert_eq!(trimmed.unchanged, 1);
        assert!(
            ComparisonOptions {
                ignore_columns: vec![],
                normalization: "unknown".to_owned(),
            }
            .validate()
            .is_err()
        );
        assert!(
            ComparisonOptions {
                ignore_columns: vec![String::new()],
                normalization: "exact".to_owned(),
            }
            .validate()
            .is_err()
        );
        let value = |text: &str| Some(text.to_owned());
        assert!(
            compare_resolved(
                &ComparisonOptions {
                    ignore_columns: vec!["other".to_owned()],
                    normalization: "exact".to_owned(),
                },
                capture(vec![vec![value("1"), value("Ada")]], vec!["name"]),
                capture(vec![vec![value("1"), value("Ada")]], vec!["name"]),
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn persists_comparisons_across_reopening() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("rowbeacon.db");
        let storage = crate::storage::Storage::open(&path).await.unwrap();
        let workspace = "00000000-0000-0000-0000-000000000001";
        let source = DatasetSource::Table {
            connection_id: "00000000-0000-0000-0000-000000000002".to_owned(),
            database: "rowbeacon_test".to_owned(),
            schema: "public".to_owned(),
            table: "customers".to_owned(),
            key_column: "id".to_owned(),
            columns: vec!["name".to_owned()],
            key_filter: None,
        };
        let followup_source = DatasetSource::Snapshot {
            snapshot_id: uuid::Uuid::new_v4().to_string(),
        };
        let result = compare_resolved(
            &ComparisonOptions::default(),
            capture(
                vec![vec![Some("1".to_owned()), Some("Ada".to_owned())]],
                vec!["name"],
            ),
            capture(
                vec![vec![Some("1".to_owned()), Some("Grace".to_owned())]],
                vec!["name"],
            ),
        )
        .unwrap();
        let id = record_comparison(
            storage.pool(),
            workspace,
            &source,
            &followup_source,
            &ComparisonOptions::default(),
            Some(&result),
            None,
        )
        .await
        .unwrap();
        storage.close().await;
        let reopened = crate::storage::Storage::open(&path).await.unwrap();
        let history = comparisons(reopened.pool(), workspace).await.unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, id);
        assert_eq!(history[0].result.as_ref().unwrap().changed_count, 1);
        assert!(
            comparisons(reopened.pool(), "other workspace")
                .await
                .unwrap()
                .is_empty()
        );
        delete_comparison(reopened.pool(), workspace, &id)
            .await
            .unwrap();
        assert!(
            comparisons(reopened.pool(), workspace)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn rejects_duplicate_keys_and_mismatched_column_sets() {
        let value = |text: &str| Some(text.to_owned());
        let duplicate = capture(
            vec![vec![value("1"), value("a")], vec![value("1"), value("b")]],
            vec!["name"],
        );
        let other = capture(vec![vec![value("1"), value("a")]], vec!["name"]);
        assert!(compare_resolved(&ComparisonOptions::default(), duplicate, other.clone()).is_err());
        let mismatched = capture(vec![vec![value("1"), value("a")]], vec!["email"]);
        assert!(compare_resolved(&ComparisonOptions::default(), other, mismatched).is_err());
    }
}
