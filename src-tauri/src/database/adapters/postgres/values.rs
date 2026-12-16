use crate::database::values::DbValue;
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, SecondsFormat, Utc};
use sqlx::Column;
use sqlx::postgres::{PgRow, PgValueFormat};
use sqlx::{Row, TypeInfo, ValueRef};

/// Decode a PostgreSQL cell while preserving exact numeric and temporal
/// representation. Large text and binary values are bounded.
pub fn decode_cell(row: &PgRow, index: usize) -> DbValue {
    let type_name = row
        .columns()
        .get(index)
        .map(|column| column.type_info().name().to_owned())
        .unwrap_or_else(|| "UNKNOWN".to_owned());
    let raw = match row.try_get_raw(index) {
        Ok(raw) => raw,
        Err(_) => return unreadable(&type_name),
    };
    if raw.is_null() {
        return DbValue::Null;
    }
    match type_name.as_str() {
        "BOOL" => row
            .try_get_unchecked::<bool, _>(index)
            .map(|value| DbValue::Bool { value })
            .unwrap_or_else(|_| unreadable(&type_name)),
        "INT2" => row
            .try_get_unchecked::<i16, _>(index)
            .map(DbValue::integer)
            .unwrap_or_else(|_| unreadable(&type_name)),
        "INT4" => row
            .try_get_unchecked::<i32, _>(index)
            .map(DbValue::integer)
            .unwrap_or_else(|_| unreadable(&type_name)),
        "INT8" => row
            .try_get_unchecked::<i64, _>(index)
            .map(DbValue::integer)
            .unwrap_or_else(|_| unreadable(&type_name)),
        "OID" => row
            .try_get_unchecked::<sqlx::postgres::types::Oid, _>(index)
            .map(|value| DbValue::integer(value.0))
            .unwrap_or_else(|_| unreadable(&type_name)),
        "FLOAT4" => row
            .try_get_unchecked::<f32, _>(index)
            .map(|value| DbValue::Float {
                value: value.to_string(),
            })
            .unwrap_or_else(|_| unreadable(&type_name)),
        "FLOAT8" => row
            .try_get_unchecked::<f64, _>(index)
            .map(|value| DbValue::Float {
                value: value.to_string(),
            })
            .unwrap_or_else(|_| unreadable(&type_name)),
        "NUMERIC" => match raw.format() {
            PgValueFormat::Text => raw.as_str().ok().map(DbValue::decimal),
            PgValueFormat::Binary => raw
                .as_bytes()
                .ok()
                .and_then(binary_numeric)
                .map(DbValue::decimal),
        }
        .unwrap_or_else(|| unreadable(&type_name)),
        "JSON" | "JSONB" => (|| {
            let bytes = raw.as_bytes().ok()?;
            let json = if type_name == "JSONB" && raw.format() == PgValueFormat::Binary {
                bytes.strip_prefix(&[1])?
            } else {
                bytes
            };
            let text = std::str::from_utf8(json).ok()?;
            Some(if text.len() > crate::database::values::MAX_CELL_BYTES {
                DbValue::text(text)
            } else {
                DbValue::Json {
                    value: text.to_owned(),
                }
            })
        })()
        .unwrap_or_else(|| unreadable(&type_name)),
        "TIMESTAMPTZ" => row
            .try_get_unchecked::<DateTime<Utc>, _>(index)
            .map(|value| DbValue::Timestamp {
                value: value.to_rfc3339_opts(SecondsFormat::AutoSi, true),
            })
            .unwrap_or_else(|_| unreadable(&type_name)),
        "TIMESTAMP" => row
            .try_get_unchecked::<NaiveDateTime, _>(index)
            .map(|value| DbValue::Timestamp {
                value: value.format("%Y-%m-%dT%H:%M:%S%.f").to_string(),
            })
            .unwrap_or_else(|_| unreadable(&type_name)),
        "DATE" => row
            .try_get_unchecked::<NaiveDate, _>(index)
            .map(|value| DbValue::Date {
                value: value.format("%Y-%m-%d").to_string(),
            })
            .unwrap_or_else(|_| unreadable(&type_name)),
        "TIME" => row
            .try_get_unchecked::<NaiveTime, _>(index)
            .map(|value| DbValue::Time {
                value: value.format("%H:%M:%S%.f").to_string(),
            })
            .unwrap_or_else(|_| unreadable(&type_name)),
        "UUID" => row
            .try_get_unchecked::<uuid::Uuid, _>(index)
            .map(|value| DbValue::Uuid {
                value: value.to_string(),
            })
            .unwrap_or_else(|_| unreadable(&type_name)),
        "BYTEA" => row
            .try_get_unchecked::<Vec<u8>, _>(index)
            .map(|value| DbValue::binary(&value))
            .unwrap_or_else(|_| unreadable(&type_name)),
        "TEXT" | "VARCHAR" | "BPCHAR" | "CHAR" | "NAME" | "CITEXT" | "UNKNOWN" => row
            .try_get_unchecked::<String, _>(index)
            .map(|value| DbValue::text(&value))
            .unwrap_or_else(|_| unreadable(&type_name)),
        _ => row
            .try_get_unchecked::<String, _>(index)
            .map(|value| DbValue::text(&value))
            .unwrap_or_else(|_| unreadable(&type_name)),
    }
}

pub fn decode_row(row: &PgRow) -> Vec<DbValue> {
    (0..row.len())
        .map(|index| decode_cell(row, index))
        .collect()
}

fn unreadable(type_name: &str) -> DbValue {
    DbValue::Other {
        type_name: type_name.to_owned(),
        value: "[unreadable value]".to_owned(),
    }
}

fn binary_numeric(bytes: &[u8]) -> Option<String> {
    use std::fmt::Write;
    let header = bytes.get(..8)?;
    let count = u16::from_be_bytes([header[0], header[1]]) as usize;
    let weight = i16::from_be_bytes([header[2], header[3]]) as i32;
    let sign = u16::from_be_bytes([header[4], header[5]]);
    let scale = u16::from_be_bytes([header[6], header[7]]) as usize;
    match sign {
        0xc000 => return Some("NaN".to_owned()),
        0xd000 => return Some("Infinity".to_owned()),
        0xf000 => return Some("-Infinity".to_owned()),
        0 | 0x4000 => (),
        _ => return None,
    }
    let digits = bytes.get(8..)?;
    if digits.len() != 2 * count {
        return None;
    }
    let digit = |position: i32| {
        let index = weight - position;
        if index < 0 || index as usize >= count {
            return 0;
        }
        let index = index as usize * 2;
        u16::from_be_bytes([digits[index], digits[index + 1]])
    };
    let mut result = String::new();
    if sign == 0x4000 {
        result.push('-');
    }
    if weight >= 0 {
        write!(result, "{}", digit(weight)).ok()?;
        for pos in (0..weight).rev() {
            write!(result, "{:04}", digit(pos)).ok()?;
        }
    } else {
        result.push('0');
    }
    if scale > 0 {
        result.push('.');
        let end = result.len() + scale;
        for pos in 1..=scale.div_ceil(4) {
            write!(result, "{:04}", digit(-(pos as i32))).ok()?;
        }
        result.truncate(end);
    }
    Some(result)
}
