use base64::Engine as _;
use serde::{Deserialize, Serialize};

/// Hard bounds applied to every result set returned across IPC.
pub const MAX_CELL_BYTES: usize = 64 * 1024;
pub const MAX_RESULT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_RESULT_ROWS: u32 = 5_000;
pub const DEFAULT_RESULT_ROWS: u32 = 500;
pub const MAX_BROWSE_ROWS: u32 = 500;
pub const DEFAULT_BROWSE_ROWS: u32 = 100;
pub const MAX_BINARY_PREVIEW_BYTES: usize = 1024;

/// Database value that never silently becomes a lossy JavaScript number.
///
/// Integers, decimals, timestamps and UUIDs are carried as canonical strings;
/// JSON is carried as structured JSON; binary values carry a safe preview and
/// total byte length. `length` on text is the original UTF-8 byte length.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DbValue {
    Null,
    Bool {
        value: bool,
    },
    Integer {
        value: String,
    },
    Float {
        value: String,
    },
    Decimal {
        value: String,
    },
    Text {
        value: String,
        truncated: bool,
        length: usize,
    },
    Json {
        value: String,
    },
    Timestamp {
        value: String,
    },
    Date {
        value: String,
    },
    Time {
        value: String,
    },
    Uuid {
        value: String,
    },
    Binary {
        byte_length: usize,
        preview_base64: String,
    },
    Other {
        type_name: String,
        value: String,
    },
}

impl DbValue {
    pub fn integer(value: impl ToString) -> Self {
        DbValue::Integer {
            value: value.to_string(),
        }
    }

    pub fn decimal(value: impl ToString) -> Self {
        DbValue::Decimal {
            value: value.to_string(),
        }
    }

    pub fn text(value: &str) -> Self {
        let length = value.len();
        if length <= MAX_CELL_BYTES {
            return DbValue::Text {
                value: value.to_owned(),
                truncated: false,
                length,
            };
        }
        let end = value.floor_char_boundary(MAX_CELL_BYTES);
        DbValue::Text {
            value: value[..end].to_owned(),
            truncated: true,
            length,
        }
    }

    pub fn binary(value: &[u8]) -> Self {
        let preview = &value[..value.len().min(MAX_BINARY_PREVIEW_BYTES)];
        DbValue::Binary {
            byte_length: value.len(),
            preview_base64: base64::engine::general_purpose::STANDARD.encode(preview),
        }
    }

    /// Approximate serialized size used to bound result payloads.
    pub fn estimated_bytes(&self) -> usize {
        match self {
            DbValue::Null => 12,
            DbValue::Bool { .. } => 24,
            DbValue::Integer { value } | DbValue::Float { value } | DbValue::Decimal { value } => {
                value.len() + 32
            }
            DbValue::Text { value, .. } => value.len() + 48,
            DbValue::Json { value } => value.len() + 24,
            DbValue::Timestamp { value }
            | DbValue::Date { value }
            | DbValue::Time { value }
            | DbValue::Uuid { value } => value.len() + 32,
            DbValue::Binary { preview_base64, .. } => preview_base64.len() + 64,
            DbValue::Other { type_name, value } => type_name.len() + value.len() + 48,
        }
    }

    /// Plain human-readable text, used by CSV export and copy actions.
    pub fn to_plain_text(&self) -> Option<String> {
        match self {
            DbValue::Null => None,
            DbValue::Bool { value } => Some(value.to_string()),
            DbValue::Integer { value }
            | DbValue::Float { value }
            | DbValue::Decimal { value }
            | DbValue::Timestamp { value }
            | DbValue::Date { value }
            | DbValue::Time { value }
            | DbValue::Uuid { value } => Some(value.clone()),
            DbValue::Text { value, .. } => Some(value.clone()),
            DbValue::Json { value } => Some(value.clone()),
            DbValue::Binary {
                byte_length,
                preview_base64,
            } => Some(format!(
                "Base64: {preview_base64} ({byte_length} bytes total)"
            )),
            DbValue::Other { value, .. } => Some(value.clone()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnMeta {
    pub name: String,
    pub type_name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_text_at_a_utf8_boundary() {
        let value = "é".repeat(MAX_CELL_BYTES);
        let DbValue::Text {
            value: rendered,
            truncated,
            length,
        } = DbValue::text(&value)
        else {
            panic!("expected text");
        };
        assert!(truncated);
        assert_eq!(length, value.len());
        assert!(rendered.len() <= MAX_CELL_BYTES);
        assert!(value.starts_with(&rendered));
    }

    #[test]
    fn serializes_values_as_tagged_objects() {
        let json = serde_json::to_value(DbValue::integer("9007199254740993")).unwrap();
        assert_eq!(json["kind"], "integer");
        assert_eq!(json["value"], "9007199254740993");

        let null = serde_json::to_value(DbValue::Null).unwrap();
        assert_eq!(null["kind"], "null");

        let boolean = serde_json::to_value(DbValue::Bool { value: true }).unwrap();
        assert_eq!(boolean["kind"], "bool");
        assert_eq!(boolean["value"], true);
    }

    #[test]
    fn binary_values_keep_length_and_preview_only() {
        let bytes = vec![0u8; MAX_BINARY_PREVIEW_BYTES + 100];
        let DbValue::Binary {
            byte_length,
            preview_base64,
        } = DbValue::binary(&bytes)
        else {
            panic!("expected binary");
        };
        assert_eq!(byte_length, bytes.len());
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(preview_base64)
            .unwrap();
        assert_eq!(decoded, bytes[..MAX_BINARY_PREVIEW_BYTES]);
    }
}
