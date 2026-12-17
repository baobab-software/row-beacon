use crate::core::errors::{AppError, AppResult};
use printpdf::{
    Color, Mm, Op, ParsedFont, PdfDocument, PdfFontHandle, PdfPage, PdfSaveOptions, Point, Pt, Rgb,
    TextItem,
};
use serde_json::Value;

const FONT_BYTES: &[u8] = include_bytes!("../../assets/NotoSans-Regular.ttf");
const PAGE_W: f32 = 210.0;
const PAGE_H: f32 = 297.0;
const MARGIN_X: f32 = 16.0;
const MARGIN_TOP: f32 = 18.0;
const MARGIN_BOTTOM: f32 = 20.0;
const MM_PER_PT: f32 = 0.352_777_8;

struct PlacedLine {
    text: String,
    x: f32,
    y: f32,
    size: f32,
}

struct Layout {
    pages: Vec<Vec<PlacedLine>>,
    current: Vec<PlacedLine>,
    cursor: f32,
    max_height: f32,
    report_reference: String,
}

fn char_width_pt(character: char, size: f32) -> f32 {
    if character == ' ' {
        0.28 * size
    } else if character.is_ascii() {
        0.55 * size
    } else if character as u32 > 0x2E80 {
        1.0 * size
    } else {
        0.68 * size
    }
}

fn line_width_pt(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|character| char_width_pt(character, size))
        .sum()
}

fn wrap_text(text: &str, size: f32, max_width_pt: f32) -> Vec<String> {
    let max_width_pt = max_width_pt.max(size * 2.0);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        if paragraph.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut line = String::new();
        let mut width = 0.0_f32;
        let mut wrote_any = false;
        for character in paragraph.chars() {
            let char_width = char_width_pt(character, size);
            if width + char_width > max_width_pt && !line.is_empty() {
                if let Some(position) = line.rfind(' ') {
                    let remainder = line[position + 1..].to_owned();
                    let head = line[..position].trim_end().to_owned();
                    if !head.is_empty() {
                        lines.push(head);
                        wrote_any = true;
                    }
                    line = remainder;
                    width = line_width_pt(&line, size);
                    if character == ' ' {
                        continue;
                    }
                    if width + char_width > max_width_pt && !line.is_empty() {
                        lines.push(std::mem::take(&mut line));
                        width = 0.0;
                        wrote_any = true;
                    }
                    line.push(character);
                    width += char_width;
                } else {
                    lines.push(std::mem::take(&mut line));
                    width = 0.0;
                    wrote_any = true;
                    if character == ' ' {
                        continue;
                    }
                    line.push(character);
                    width = char_width;
                }
            } else {
                line.push(character);
                width += char_width;
            }
        }
        if !line.is_empty() || !wrote_any {
            lines.push(line.trim_end().to_owned());
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

impl Layout {
    fn new(report_reference: &str) -> Self {
        Self {
            pages: Vec::new(),
            current: Vec::new(),
            cursor: 0.0,
            max_height: PAGE_H - MARGIN_TOP - MARGIN_BOTTOM,
            report_reference: report_reference.to_owned(),
        }
    }

    fn line_height(size: f32) -> f32 {
        size * MM_PER_PT * 1.38
    }

    fn finish_page(&mut self) {
        if !self.current.is_empty() {
            self.pages.push(std::mem::take(&mut self.current));
        }
        self.cursor = 0.0;
    }

    fn bump(&mut self, height: f32) {
        if !self.current.is_empty() && self.cursor + height > self.max_height {
            self.finish_page();
        } else if self.current.is_empty() {
            self.cursor = self.cursor.min(0.0);
        }
    }

    fn add_line(&mut self, text: &str, size: f32, x: f32) {
        let height = Self::line_height(size);
        self.bump(height);
        if self.cursor + height > self.max_height && !self.current.is_empty() {
            self.finish_page();
        }
        let y = PAGE_H - MARGIN_TOP - self.cursor - size * MM_PER_PT;
        self.current.push(PlacedLine {
            text: text.to_owned(),
            x,
            y,
            size,
        });
        self.cursor += height;
    }

    fn paragraph(&mut self, text: &str, size: f32, x: f32, width_mm: f32) {
        for line in wrap_text(text, size, width_mm * 2.834_646) {
            self.add_line(&line, size, x);
        }
    }

    fn heading(&mut self, text: &str) {
        self.cursor += 2.2;
        if self.cursor + Self::line_height(13.0) > self.max_height && !self.current.is_empty() {
            self.finish_page();
        }
        self.add_line(text, 13.0, MARGIN_X);
        self.cursor += 0.8;
    }

    fn table(&mut self, headers: &[&str], rows: &[Vec<String>], widths_mm: &[f32], size: f32) {
        let usable: f32 = widths_mm.iter().sum();
        if usable <= 0.0 {
            return;
        }
        let row_line_height = size * MM_PER_PT * 1.32;
        let row_padding = 1.1;
        let header_lines: Vec<Vec<String>> = headers
            .iter()
            .enumerate()
            .map(|(index, header)| wrap_text(header, size, widths_mm[index] * 2.834_646 - 1.5))
            .collect();
        let header_count = header_lines.iter().map(Vec::len).max().unwrap_or(1) as f32;
        let header_height = header_count * row_line_height + row_padding;
        if self.cursor + header_height > self.max_height && !self.current.is_empty() {
            self.finish_page();
        }
        let emit_row = |layout: &mut Layout, lines: &[Vec<String>], row_height: f32| {
            let line_count = lines.iter().map(Vec::len).max().unwrap_or(1);
            for line_index in 0..line_count {
                let mut x = MARGIN_X;
                let y = PAGE_H
                    - MARGIN_TOP
                    - layout.cursor
                    - (line_index as f32 + 1.0) * row_line_height
                    + row_padding * 0.25;
                for (column, cell_lines) in lines.iter().enumerate() {
                    if let Some(text) = cell_lines.get(line_index)
                        && !text.is_empty()
                    {
                        layout.current.push(PlacedLine {
                            text: text.clone(),
                            x,
                            y,
                            size,
                        });
                    }
                    x += widths_mm[column];
                }
            }
            layout.cursor += row_height;
        };
        emit_row(self, &header_lines, header_height);
        for row in rows {
            let wrapped: Vec<Vec<String>> = row
                .iter()
                .enumerate()
                .map(|(index, cell)| {
                    let width = widths_mm.get(index).copied().unwrap_or(20.0).max(8.0);
                    wrap_text(cell, size, width * 2.834_646 - 1.5)
                })
                .collect();
            let count = wrapped.iter().map(Vec::len).max().unwrap_or(1) as f32;
            let row_height = count * row_line_height + row_padding;
            if self.cursor + row_height > self.max_height && !self.current.is_empty() {
                self.finish_page();
                emit_row(self, &header_lines, header_height);
            }
            emit_row(self, &wrapped, row_height);
        }
        self.cursor += 1.5;
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn build_layout(content: &Value) -> Layout {
    let report_reference = text(content, "reportReference");
    let mut layout = Layout::new(report_reference);
    let title = text(content, "title");
    layout.paragraph(
        if title.is_empty() {
            "RowBeacon report"
        } else {
            title
        },
        18.0,
        MARGIN_X,
        PAGE_W - MARGIN_X * 2.0,
    );
    layout.cursor += 1.0;
    let meta = format!(
        "{} · revision {} · status {} · template {} v{}",
        if report_reference.is_empty() {
            "draft"
        } else {
            report_reference
        },
        content.get("revision").and_then(Value::as_i64).unwrap_or(0),
        text(content, "revisionStatus"),
        text(content, "templateId"),
        content
            .get("templateVersion")
            .and_then(Value::as_i64)
            .unwrap_or(0)
    );
    layout.paragraph(&meta, 9.0, MARGIN_X, PAGE_W - MARGIN_X * 2.0);
    let hash = text(content, "contentHash");
    if !hash.is_empty() {
        layout.paragraph(
            &format!("Content SHA-256: {hash}"),
            8.0,
            MARGIN_X,
            PAGE_W - MARGIN_X * 2.0,
        );
    }
    layout.paragraph(
        "Evidence hashes establish content match to a recorded digest only; they do not prove authorship, trusted time, or a formal chain of custody. Finding status reflects explicit user review.",
        8.5,
        MARGIN_X,
        PAGE_W - MARGIN_X * 2.0,
    );
    if let Some(sections) = content.get("sections").and_then(Value::as_array) {
        for section in sections {
            layout.heading(text(section, "title"));
            let body = text(section, "body");
            if body.is_empty() {
                layout.paragraph(
                    "No content was entered for this section.",
                    10.0,
                    MARGIN_X,
                    PAGE_W - MARGIN_X * 2.0,
                );
            } else {
                layout.paragraph(body, 10.0, MARGIN_X, PAGE_W - MARGIN_X * 2.0);
            }
        }
    }
    if let Some(findings) = content.get("findings").and_then(Value::as_array)
        && !findings.is_empty()
    {
        layout.heading("Selected findings table");
        let rows: Vec<Vec<String>> = findings
            .iter()
            .map(|finding| {
                vec![
                    text(finding, "title").to_owned(),
                    text(finding, "severity").to_owned(),
                    text(finding, "status").to_owned(),
                    text(finding, "description").to_owned(),
                ]
            })
            .collect();
        layout.table(
            &["Finding", "Severity", "Status", "Description"],
            &rows,
            &[45.0, 20.0, 22.0, 91.0],
            8.0,
        );
    }
    if let Some(evidence) = content.get("evidence").and_then(Value::as_array)
        && !evidence.is_empty()
    {
        layout.heading("Selected evidence table");
        let rows: Vec<Vec<String>> = evidence
            .iter()
            .map(|item| {
                vec![
                    text(item, "reference").to_owned(),
                    text(item, "title").to_owned(),
                    text(item, "evidenceType").to_owned(),
                    text(item, "integrityStatus").to_owned(),
                    text(item, "contentHash").to_owned(),
                ]
            })
            .collect();
        layout.table(
            &["Reference", "Title", "Type", "Integrity", "SHA-256"],
            &rows,
            &[27.0, 38.0, 24.0, 20.0, 69.0],
            7.5,
        );
    }
    if let Some(runs) = content.get("verificationRuns").and_then(Value::as_array)
        && !runs.is_empty()
    {
        layout.heading("Verification run table");
        let rows: Vec<Vec<String>> = runs
            .iter()
            .map(|run| {
                vec![
                    text(run, "ruleName").to_owned(),
                    run.get("ruleVersion")
                        .and_then(Value::as_i64)
                        .map(|version| version.to_string())
                        .unwrap_or_default(),
                    text(run, "status").to_owned(),
                    text(run, "outcome").to_owned(),
                    text(run, "violations").to_owned(),
                ]
            })
            .collect();
        layout.table(
            &["Rule", "Version", "Status", "Outcome", "Violations"],
            &rows,
            &[52.0, 18.0, 26.0, 34.0, 48.0],
            8.0,
        );
    }
    layout.finish_page();
    if layout.pages.is_empty() {
        layout.pages.push(Vec::new());
    }
    layout
}

fn build_page_ops(
    lines: &[PlacedLine],
    font_id: &printpdf::FontId,
    page_number: usize,
    page_count: usize,
    report_reference: &str,
) -> Vec<Op> {
    let mut ops = vec![
        Op::SetFillColor {
            col: Color::Rgb(Rgb::new(0.09, 0.11, 0.14, None)),
        },
        Op::StartTextSection,
    ];
    for line in lines {
        if line.text.is_empty() {
            continue;
        }
        ops.push(Op::SetFont {
            font: PdfFontHandle::External(font_id.clone()),
            size: Pt(line.size),
        });
        ops.push(Op::SetTextCursor {
            pos: Point::new(Mm(line.x), Mm(line.y)),
        });
        ops.push(Op::ShowText {
            items: vec![TextItem::Text(line.text.clone())],
        });
    }
    let footer = format!(
        "RowBeacon{} · Page {page_number} of {page_count}",
        if report_reference.is_empty() {
            String::new()
        } else {
            format!(" · {report_reference}")
        }
    );
    let footer: String = footer.chars().take(140).collect();
    ops.push(Op::SetFont {
        font: PdfFontHandle::External(font_id.clone()),
        size: Pt(8.0),
    });
    ops.push(Op::SetTextCursor {
        pos: Point::new(Mm(MARGIN_X), Mm(10.0)),
    });
    ops.push(Op::ShowText {
        items: vec![TextItem::Text(footer)],
    });
    ops.push(Op::EndTextSection);
    ops
}

pub fn render_pdf(content: &Value) -> AppResult<Vec<u8>> {
    let font =
        ParsedFont::from_bytes(FONT_BYTES, 0, &mut Vec::new()).ok_or_else(AppError::storage)?;
    let mut document = PdfDocument::new("RowBeacon report");
    let font_id = document.add_font(&font);
    let layout = build_layout(content);
    let page_count = layout.pages.len();
    let pages = layout
        .pages
        .iter()
        .enumerate()
        .map(|(index, lines)| {
            let ops = build_page_ops(
                lines,
                &font_id,
                index + 1,
                page_count,
                &layout.report_reference,
            );
            PdfPage::new(Mm(PAGE_W), Mm(PAGE_H), ops)
        })
        .collect();
    document.with_pages(pages);
    let mut warnings = Vec::new();
    let bytes = document.save(&PdfSaveOptions::default(), &mut warnings);
    if !bytes.starts_with(b"%PDF") {
        return Err(AppError::storage());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wraps_unicode_and_paginates_long_reports() {
        let long = "Long factual paragraph with Unicode café 東京. ".repeat(400);
        let content = json!({
            "title": "Report with Unicode — 東京",
            "reportReference": "RB-RPT-00001",
            "revision": 1,
            "revisionStatus": "finalized",
            "contentHash": "abc123",
            "templateId": "incident_investigation",
            "templateVersion": 1,
            "sections": [
                {"key": "objective", "title": "Objective", "body": long},
                {"key": "appendix", "title": "Appendix", "body": "Short end"}
            ],
            "findings": [
                {"title": "Finding", "severity": "high", "status": "observation", "description": "A very long description ".repeat(80)}
            ],
            "evidence": []
        });
        let bytes = render_pdf(&content).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        let mut warnings = Vec::new();
        let parsed = PdfDocument::parse(&bytes, &Default::default(), &mut warnings).unwrap();
        assert!(parsed.page_count() > 1, "long report should paginate");
        let extracted = parsed
            .extract_text()
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            extracted.contains("Page 1 of"),
            "page numbers should be present"
        );
    }
}
