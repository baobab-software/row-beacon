use super::repository as repo;
use crate::{
    core::errors::{AppError, AppResult},
    database::values::{ColumnMeta, DbValue},
    features::{
        comparison::{self, DatasetRows, DatasetSource, DatasetSpec, ResolvedCapture},
        evidence::{self, AutomationRecordProvenance, CaptureRecordsInput, Sensitivity},
        investigations::{KeyPart, RecordRef},
        verification::{SnapshotData, SnapshotSpec},
    },
    storage::Storage,
};
use num_bigint::BigInt;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub struct RecordRead {
    pub spec: DatasetSpec,
    pub data: DatasetRows,
    pub captured_at: String,
}

impl RecordRead {
    pub fn snapshot(&self, name: &str) -> (SnapshotSpec, SnapshotData) {
        let spec = &self.spec;
        (
            SnapshotSpec {
                name: name.to_owned(),
                connection_id: spec.connection_id.clone(),
                database: spec.database.clone(),
                schema: spec.schema.clone(),
                table: spec.table.clone(),
                key_column: spec.key_column.clone(),
                key_filter: spec.key_filter.clone(),
                columns: spec.columns.clone(),
            },
            SnapshotData {
                key_type: self.data.key_type.clone(),
                effective_key_filter: None,
                column_types: self.data.column_types.clone(),
                rows: self.data.rows.clone(),
                truncated: self.data.truncated,
            },
        )
    }

    pub fn capture(&self) -> ResolvedCapture {
        let spec = &self.spec;
        ResolvedCapture {
            source: DatasetSource::Table {
                connection_id: spec.connection_id.clone(),
                database: spec.database.clone(),
                schema: spec.schema.clone(),
                table: spec.table.clone(),
                key_column: spec.key_column.clone(),
                columns: spec.columns.clone(),
                key_filter: spec.key_filter.clone(),
            },
            captured_at: self.captured_at.clone(),
            key_column: spec.key_column.clone(),
            columns: spec.columns.clone(),
            rows: self.data.clone(),
        }
    }

    pub fn bookmarks(&self) -> AppResult<Vec<RecordRef>> {
        let mut seen = BTreeSet::new();
        self.data
            .rows
            .iter()
            .take(20)
            .map(|row| {
                let key = row
                    .first()
                    .and_then(Option::as_ref)
                    .filter(|key| key.len() <= 256)
                    .ok_or_else(|| {
                        AppError::validation("Use a matching key up to 256 bytes for bookmarks.")
                    })?;
                if !seen.insert(key) {
                    return Err(AppError::validation(
                        "The selected bookmark key is not unique.",
                    ));
                }
                let spec = &self.spec;
                Ok(RecordRef {
                    connection_id: spec.connection_id.clone(),
                    database: spec.database.clone(),
                    schema: spec.schema.clone(),
                    table: spec.table.clone(),
                    key: vec![KeyPart {
                        column: spec.key_column.clone(),
                        value: key.clone(),
                    }],
                })
            })
            .collect()
    }
}

pub struct CaptureRequest<'a> {
    pub storage: &'a Storage,
    pub workspace: &'a str,
    pub investigation: &'a str,
    pub read: &'a RecordRead,
    pub columns: &'a [String],
    pub limit: usize,
    pub provenance: AutomationRecordProvenance<'a>,
}

pub async fn capture_records(request: CaptureRequest<'_>) -> AppResult<String> {
    let spec = &request.read.spec;
    let data = &request.read.data;
    let selected: Vec<_> = request
        .columns
        .iter()
        .map(|name| {
            spec.columns
                .iter()
                .position(|column| column == name)
                .ok_or_else(AppError::internal)
        })
        .collect::<AppResult<_>>()?;
    let columns = request
        .columns
        .iter()
        .zip(&selected)
        .map(|(name, index)| ColumnMeta {
            name: name.clone(),
            type_name: data.column_types[*index].clone(),
        })
        .collect();
    let rows = data
        .rows
        .iter()
        .take(request.limit)
        .map(|row| {
            request
                .columns
                .iter()
                .zip(&selected)
                .map(|(name, index)| {
                    if request.provenance.masked_columns.contains(name) {
                        DbValue::text("[redacted]")
                    } else {
                        row[*index + 1]
                            .as_deref()
                            .map(DbValue::text)
                            .unwrap_or(DbValue::Null)
                    }
                })
                .collect()
        })
        .collect();
    let case = crate::features::investigations::get(
        request.storage.pool(),
        request.workspace,
        request.investigation,
    )
    .await?;
    if case.status == "archived"
        || case.connection_id.as_deref() != Some(spec.connection_id.as_str())
    {
        return Err(AppError::validation(
            "Choose an active investigation on the approved connection.",
        ));
    }
    let item = evidence::capture_records(
        request.storage.pool(),
        request.storage.data_dir(),
        request.workspace,
        CaptureRecordsInput {
            investigation_id: request.investigation.to_owned(),
            connection_id: spec.connection_id.clone(),
            database: spec.database.clone(),
            schema: spec.schema.clone(),
            table: spec.table.clone(),
            title: "Approved automation record capture".to_owned(),
            description: "Only the approved columns and record limit are included.".to_owned(),
            sensitivity: Sensitivity::Confidential,
            columns,
            rows,
            truncated: data.truncated || data.rows.len() > request.limit,
        },
        Some(request.provenance),
    )
    .await?;
    Ok(item.id)
}

const DECIMAL_SCALE: usize = 1024;

fn scaled_decimal(value: &str) -> Option<BigInt> {
    let (whole, fractional) = value.split_once('.').unwrap_or((value, ""));
    let digits = whole.strip_prefix('-').unwrap_or(whole);
    if digits.is_empty()
        || value.len() > DECIMAL_SCALE
        || !digits
            .bytes()
            .chain(fractional.bytes())
            .all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let coefficient = format!("{whole}{fractional}").parse::<BigInt>().ok()?;
    Some(coefficient * BigInt::from(10).pow((DECIMAL_SCALE - fractional.len()) as u32))
}

fn sum(column_type: &str, rows: &[Vec<Option<String>>], column: usize) -> Option<BigInt> {
    if !matches!(column_type, "numeric" | "int2" | "int4" | "int8") {
        return None;
    }
    let mut values = rows
        .iter()
        .filter_map(|row| row.get(column + 1)?.as_deref());
    let first = scaled_decimal(values.next()?)?;
    values.try_fold(first, |sum, value| Some(sum + scaled_decimal(value)?))
}

pub fn numeric_order(read: &RecordRead, column: &str, limit: &Value) -> Option<std::cmp::Ordering> {
    if read.data.truncated {
        return None;
    }
    let position = read.spec.columns.iter().position(|name| name == column)?;
    let limit = limit
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| limit.to_string());
    Some(
        sum(
            read.data.column_types.get(position)?,
            &read.data.rows,
            position,
        )?
        .cmp(&scaled_decimal(&limit)?),
    )
}

pub fn changed_profiles(
    columns: &[String],
    types: &[String],
    before: &[Vec<Option<String>>],
    after: &[Vec<Option<String>>],
) -> (Vec<String>, Vec<String>) {
    let mut distributions = Vec::new();
    let mut aggregates = Vec::new();
    for (index, name) in columns.iter().enumerate() {
        fn distribution(
            rows: &[Vec<Option<String>>],
            index: usize,
        ) -> BTreeMap<Option<&str>, usize> {
            let mut counts = BTreeMap::new();
            for row in rows {
                *counts
                    .entry(row.get(index + 1).and_then(Option::as_deref))
                    .or_insert(0) += 1;
            }
            counts
        }
        if distribution(before, index) != distribution(after, index) {
            distributions.push(name.clone());
        }
        if let Some(column_type) = types.get(index)
            && let (Some(a), Some(b)) = (
                sum(column_type, before, index),
                sum(column_type, after, index),
            )
            && a != b
        {
            aggregates.push(name.clone());
        }
    }
    (distributions, aggregates)
}

pub fn difference(before: &RecordRead, after: &RecordRead) -> AppResult<Value> {
    let diff =
        comparison::compare_resolved(&Default::default(), before.capture(), after.capture())?;
    let (changed_distributions, changed_aggregates) = changed_profiles(
        &before.spec.columns,
        &before.data.column_types,
        &before.data.rows,
        &after.data.rows,
    );
    Ok(json!({
        "database":after.spec.database,"schema":after.spec.schema,"table":after.spec.table,"key":after.spec.key_column,
        "beforeCount":diff.baseline.row_count,"afterCount":diff.followup.row_count,"comparedAt":repo::now(),
        "beforeCapturedAt":before.captured_at,"afterCapturedAt":after.captured_at,"changedDistributions":changed_distributions,"changedAggregates":changed_aggregates,
        "added":diff.added_count,"removed":diff.missing_count,"changed":diff.changed_count,"unchanged":diff.unchanged,"limitation":diff.note,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregate_comparison_preserves_large_exact_decimals() {
        let cases = |value: &str| vec![vec![Some("key".into()), Some(value.into())]];
        let (distributions, aggregates) = changed_profiles(
            &["amount".into()],
            &["numeric".into()],
            &cases("9007199254740993.01"),
            &cases("9007199254740993.02"),
        );
        assert_eq!(aggregates, ["amount"]);
        assert_eq!(distributions, ["amount"]);
        assert_eq!(scaled_decimal("-0.2"), scaled_decimal("-0.20"));
        assert_eq!(scaled_decimal("NaN"), None);
    }
}
