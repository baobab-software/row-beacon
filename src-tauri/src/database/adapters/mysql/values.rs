use crate::database::values::{ColumnMeta, DbValue, MAX_CELL_BYTES};
use sqlx::{
    Column, Row, TypeInfo, ValueRef,
    mysql::{MySqlColumn, MySqlRow, types::MySqlTime},
};

pub(super) fn columns(columns: &[MySqlColumn]) -> Vec<ColumnMeta> {
    columns
        .iter()
        .map(|column| ColumnMeta {
            name: column.name().to_owned(),
            type_name: column.type_info().name().to_owned(),
        })
        .collect()
}

pub(super) fn decode(row: &MySqlRow, columns: Option<&[ColumnMeta]>) -> Vec<DbValue> {
    row.columns()
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let kind = columns.and_then(|columns| columns.get(index)).map_or_else(
                || column.type_info().name(),
                |column| column.type_name.as_str(),
            );
            if row.try_get_raw(index).is_ok_and(|value| value.is_null()) {
                // SQLx reports zero dates as null, but the wire value still has bytes.
                if matches!(kind, "DATE" | "DATETIME" | "TIMESTAMP")
                    && row.try_get_unchecked::<&[u8], _>(index).is_ok()
                {
                    return DbValue::Other {
                        type_name: kind.to_owned(),
                        value: "Invalid MySQL zero date".to_owned(),
                    };
                }
                return DbValue::Null;
            }
            macro_rules! read {
                ($ty:ty, $map:expr) => {
                    row.try_get_unchecked::<$ty, _>(index).ok().map($map)
                };
            }
            let result = match kind {
                "TINYINT" | "BOOLEAN" | "SMALLINT" | "MEDIUMINT" | "INT" | "BIGINT" => {
                    // TINYINT(1) is a BOOLEAN alias, but MySQL allows values beyond 0 and 1.
                    read!(i64, DbValue::integer).or_else(|| read!(u64, DbValue::integer))
                }
                "TINYINT UNSIGNED" | "SMALLINT UNSIGNED" | "MEDIUMINT UNSIGNED"
                | "INT UNSIGNED" | "BIGINT UNSIGNED" | "YEAR" | "BIT" => {
                    read!(u64, DbValue::integer)
                }
                "FLOAT" => read!(f32, |value| DbValue::Float {
                    value: value.to_string()
                }),
                "DOUBLE" => read!(f64, |value| DbValue::Float {
                    value: value.to_string()
                }),
                "DECIMAL" => read!(&str, DbValue::decimal),
                "DATE" => read!(chrono::NaiveDate, |value| DbValue::Date {
                    value: value.to_string()
                }),
                "DATETIME" => read!(chrono::NaiveDateTime, |value| DbValue::Timestamp {
                    value: value.format("%Y-%m-%dT%H:%M:%S%.f").to_string()
                }),
                "TIMESTAMP" => read!(chrono::DateTime<chrono::Utc>, |value| DbValue::Timestamp {
                    value: value.to_rfc3339()
                }),
                "TIME" => read!(MySqlTime, |value| DbValue::Time {
                    value: value.to_string()
                }),
                // SQLx exposes MySQL JSON as text on the wire. Keep it intact so
                // large integers and the JSON null token survive IPC and exports.
                "JSON" => read!(&str, |value: &str| {
                    if value.len() <= MAX_CELL_BYTES {
                        DbValue::Json {
                            value: value.to_owned(),
                        }
                    } else {
                        DbValue::Other {
                            type_name: kind.to_owned(),
                            value: format!(
                                "JSON exceeds the display limit ({} bytes)",
                                value.len()
                            ),
                        }
                    }
                }),
                "BINARY" | "VARBINARY" | "TINYBLOB" | "BLOB" | "MEDIUMBLOB" | "LONGBLOB" => {
                    read!(&[u8], DbValue::binary)
                }
                "CHAR" | "VARCHAR" | "TINYTEXT" | "TEXT" | "MEDIUMTEXT" | "LONGTEXT" | "ENUM"
                | "SET" => read!(&str, DbValue::text),
                _ => None,
            };
            result.unwrap_or_else(|| DbValue::Other {
                type_name: kind.to_owned(),
                value: "Invalid or unsupported MySQL value".to_owned(),
            })
        })
        .collect()
}
