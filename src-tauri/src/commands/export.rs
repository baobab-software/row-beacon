use crate::core::errors::{AppError, AppResult, ErrorCode};
use crate::database::values::{DbValue, MAX_RESULT_BYTES, MAX_RESULT_ROWS};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, hash_map::Entry};
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

#[derive(Default)]
pub struct Exports(Mutex<HashMap<String, Arc<AtomicBool>>>);

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Csv,
    Json,
}

impl Format {
    fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    id: String,
    format: Format,
    columns: Vec<String>,
    rows: Vec<Vec<DbValue>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress<'a> {
    id: &'a str,
    written: usize,
    total: usize,
}

fn csv_cell(out: &mut impl Write, text: &str, protect: bool) -> io::Result<()> {
    out.write_all(b"\"")?;
    if protect
        && (text.starts_with(['\t', '\n', '\r'])
            || text
                .trim_start()
                .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']))
    {
        out.write_all(b"'")?;
    }
    for (index, chunk) in text.split('"').enumerate() {
        if index > 0 {
            out.write_all(b"\"\"")?;
        }
        out.write_all(chunk.as_bytes())?;
    }
    out.write_all(b"\"")
}

fn csv_row<'a>(
    out: &mut impl Write,
    values: impl Iterator<Item = (&'a str, bool)>,
) -> io::Result<()> {
    for (index, (value, protect)) in values.enumerate() {
        if index > 0 {
            out.write_all(b",")?;
        }
        csv_cell(out, value, protect)?;
    }
    out.write_all(b"\r\n")
}

fn write_export(
    path: &Path,
    input: &ExportRequest,
    cancelled: &AtomicBool,
    report: impl Fn(usize),
) -> io::Result<bool> {
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid destination"))?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    let mut out = BufWriter::new(file.as_file_mut());
    match input.format {
        Format::Csv => csv_row(
            &mut out,
            input.columns.iter().map(|value| (value.as_str(), true)),
        )?,
        Format::Json => {
            out.write_all(b"{\"columns\":")?;
            serde_json::to_writer(&mut out, &input.columns)?;
            out.write_all(b",\"rows\":[\n")?;
        }
    }
    for (index, row) in input.rows.iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            return Ok(false);
        }
        match input.format {
            Format::Csv => {
                let values = row.iter().map(DbValue::to_plain_text).collect::<Vec<_>>();
                csv_row(
                    &mut out,
                    values.iter().zip(row).map(|(value, cell)| {
                        (
                            value.as_deref().unwrap_or_default(),
                            !matches!(
                                cell,
                                DbValue::Decimal { .. }
                                    | DbValue::Integer { .. }
                                    | DbValue::Float { .. }
                            ) || value
                                .as_deref()
                                .is_some_and(|value| !is_safe_numeric(value)),
                        )
                    }),
                )?;
            }
            Format::Json => {
                if index > 0 {
                    out.write_all(b",\n")?;
                }
                serde_json::to_writer(&mut out, row)?;
            }
        }
        if (index + 1) % 50 == 0 {
            report(index + 1);
        }
    }
    if matches!(input.format, Format::Json) {
        out.write_all(b"\n]}\n")?;
    }
    out.flush()?;
    drop(out);
    if cancelled.load(Ordering::Relaxed) {
        return Ok(false);
    }
    file.as_file().sync_all()?;
    file.persist(path)?;
    report(input.rows.len());
    Ok(true)
}

fn is_safe_numeric(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E'))
        && value.parse::<f64>().is_ok()
}

#[tauri::command]
pub async fn export_results(
    app: AppHandle,
    jobs: State<'_, Exports>,
    input: ExportRequest,
) -> AppResult<bool> {
    if uuid::Uuid::parse_str(&input.id).is_err()
        || input.columns.is_empty()
        || input.columns.len() > 2000
        || input.columns.iter().any(|column| column.len() > 256)
        || input.rows.len() > MAX_RESULT_ROWS as usize
        || input
            .rows
            .iter()
            .any(|row| row.len() != input.columns.len())
        || input
            .rows
            .iter()
            .flatten()
            .map(DbValue::estimated_bytes)
            .sum::<usize>()
            > MAX_RESULT_BYTES
    {
        return Err(AppError::validation(
            "The result export is invalid or exceeds its size limit.",
        ));
    }
    let cancelled = Arc::new(AtomicBool::new(false));
    let id = input.id.clone();
    match jobs
        .0
        .lock()
        .map_err(|_| AppError::internal())?
        .entry(id.clone())
    {
        Entry::Vacant(entry) => {
            entry.insert(Arc::clone(&cancelled));
        }
        Entry::Occupied(_) => return Err(AppError::validation("This export is already running.")),
    }
    let result = async {
        let (send, receive) = oneshot::channel();
        let extension = input.format.extension();
        app.dialog()
            .file()
            .set_file_name(format!("rowbeacon-results.{extension}"))
            .add_filter(extension.to_ascii_uppercase(), &[extension])
            .save_file(move |path| {
                let _ = send.send(path);
            });
        let Some(path) = receive.await.map_err(|_| AppError::internal())? else {
            return Ok(false);
        };
        let path = path
            .into_path()
            .map_err(|_| AppError::validation("Choose a local export destination."))?;
        tauri::async_runtime::spawn_blocking(move || {
            write_export(&path, &input, &cancelled, |written| {
                let _ = app.emit_to(
                    "main",
                    "query-export-progress",
                    Progress {
                        id: &input.id,
                        written,
                        total: input.rows.len(),
                    },
                );
            })
        })
        .await
        .map_err(|_| AppError::internal())?
        .map_err(|_| {
            AppError::new(
                ErrorCode::ExportFailed,
                "Could not write the export. Check the destination permissions.",
            )
        })
    }
    .await;
    if let Ok(mut jobs) = jobs.0.lock() {
        jobs.remove(&id);
    }
    result
}

#[tauri::command]
pub fn cancel_export(jobs: State<'_, Exports>, id: String) -> AppResult<()> {
    if let Some(export) = jobs.0.lock().map_err(|_| AppError::internal())?.get(&id) {
        export.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagramFormat {
    Svg,
    Png,
    Pdf,
    Json,
    Mermaid,
}

#[tauri::command]
pub async fn export_schema_diagram(
    app: AppHandle,
    format: DiagramFormat,
    encoded: String,
) -> AppResult<bool> {
    use base64::Engine as _;
    const MAX_ENCODED: usize = 32 * 1024 * 1024;
    if encoded.len() > MAX_ENCODED {
        return Err(AppError::validation(
            "The diagram export exceeds the file size limit.",
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| AppError::validation("The diagram export is invalid."))?;
    let (extension, prefix): (&str, &[u8]) = match format {
        DiagramFormat::Svg => ("svg", b"<svg "),
        DiagramFormat::Png => ("png", b"\x89PNG\r\n\x1a\n"),
        DiagramFormat::Pdf => ("pdf", b"%PDF-"),
        DiagramFormat::Json => ("json", b"{"),
        DiagramFormat::Mermaid => ("mmd", b"flowchart LR"),
    };
    if !bytes.starts_with(prefix) {
        return Err(AppError::validation(
            "The diagram does not match the selected file format.",
        ));
    }
    let (send, receive) = oneshot::channel();
    app.dialog()
        .file()
        .set_file_name(format!("rowbeacon-erd.{extension}"))
        .add_filter(extension.to_ascii_uppercase(), &[extension])
        .save_file(move |path| {
            let _ = send.send(path);
        });
    let Some(path) = receive.await.map_err(|_| AppError::internal())? else {
        return Ok(false);
    };
    let path = path
        .into_path()
        .map_err(|_| AppError::validation("Choose a local export destination."))?;
    tokio::task::spawn_blocking(move || crate::features::evidence::write_atomic(&path, &bytes))
        .await
        .map_err(|_| AppError::internal())?
        .map_err(|_| {
            AppError::new(
                ErrorCode::ExportFailed,
                "Could not write the diagram export.",
            )
        })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_exact_values_and_neutralizes_formula_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("results");
        let mut export = ExportRequest {
            id: String::new(),
            format: Format::Csv,
            columns: vec!["=column".into(), "number".into(), "nullable".into()],
            rows: vec![vec![
                DbValue::text(" =\"unsafe\""),
                DbValue::integer("-9007199254740993"),
                DbValue::Null,
            ]],
        };
        let active = AtomicBool::new(false);
        assert!(write_export(&path, &export, &active, |_| {}).unwrap());
        let csv = std::fs::read_to_string(&path).unwrap();
        assert!(csv.contains("\"'=column\""));
        assert!(csv.contains("' =\"\"unsafe\"\""));
        assert!(csv.contains("\"-9007199254740993\""));
        export.format = Format::Json;
        assert!(write_export(&path, &export, &active, |_| {}).unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(json["rows"][0][1]["value"], "-9007199254740993");
        assert_eq!(json["rows"][0][2]["kind"], "null");
        active.store(true, Ordering::Relaxed);
        assert!(!write_export(&path, &export, &active, |_| {}).unwrap());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
