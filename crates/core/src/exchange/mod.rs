//! Export / import collection (task 013): JSON (định dạng gốc), XML (định dạng XML riêng của
//! rest_tool) và Postman Collection v2.1.
//!
//! RAM: export ghi thẳng ra một `String` từ collection đang có (không tạo cây trung gian chép
//! body). Import tạo cây tạm của định dạng nguồn rồi chuyển *bằng move* sang `Collection`;
//! cây tạm được giải phóng ngay sau đó.

mod postman;
mod xml;

use std::path::Path;

use serde::Deserialize;
use serde::de::IgnoredAny;
use thiserror::Error;

use crate::collection::{Collection, CollectionError, write_atomic};
use crate::model::BodyKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// File collection của rest_tool (ADR 0003).
    Json,
    /// XML của rest_tool, ánh xạ 1-1 với collection.
    Xml,
    /// Postman Collection v2.1 (đọc được cả v2.0).
    Postman,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::Json, Format::Xml, Format::Postman];

    /// Tên dùng trong CLI (`--format`).
    pub fn name(self) -> &'static str {
        match self {
            Format::Json => "json",
            Format::Xml => "xml",
            Format::Postman => "postman",
        }
    }

    /// Nhãn hiển thị trong GUI.
    pub fn label(self) -> &'static str {
        match self {
            Format::Json => "JSON (rest_tool)",
            Format::Xml => "XML",
            Format::Postman => "Postman v2.1",
        }
    }

    /// Đuôi file gợi ý khi export.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Json => ".json",
            Format::Xml => ".xml",
            Format::Postman => ".postman_collection.json",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|f| f.name().eq_ignore_ascii_case(name.trim()))
    }

    /// Đoán định dạng từ nội dung: bắt đầu bằng `<` là XML; JSON có `info` ở gốc là Postman,
    /// còn lại là JSON của rest_tool. Không dựng cây JSON (bỏ qua giá trị bằng `IgnoredAny`).
    pub fn detect(text: &str) -> Self {
        let t = strip_bom(text).trim_start();
        if t.starts_with('<') {
            return Format::Xml;
        }
        #[derive(Deserialize)]
        struct Probe {
            info: Option<IgnoredAny>,
        }
        match serde_json::from_str::<Probe>(t) {
            Ok(Probe { info: Some(_) }) => Format::Postman,
            _ => Format::Json,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ExchangeError {
    #[error("XML không hợp lệ (dòng {line}): {msg}")]
    Xml { line: usize, msg: String },
    #[error("file Postman không hợp lệ: {0}")]
    Postman(String),
    #[error(transparent)]
    Collection(#[from] CollectionError),
}

/// Kết quả export: nội dung file và cảnh báo (thứ định dạng đích không biểu diễn được).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exported {
    pub text: String,
    pub warnings: Vec<String>,
}

/// Kết quả import: collection (id đã cấp, chưa gộp vào đâu) và cảnh báo (thứ bị bỏ qua).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub collection: Collection,
    pub warnings: Vec<String>,
}

pub fn export(col: &Collection, format: Format) -> Exported {
    match format {
        Format::Json => Exported {
            text: col.to_json(),
            warnings: Vec::new(),
        },
        Format::Xml => Exported {
            text: xml::write(col),
            warnings: Vec::new(),
        },
        Format::Postman => postman::write(col),
    }
}

/// Đọc collection từ nội dung file. `format` = None: tự nhận diện (`Format::detect`).
pub fn import(text: &str, format: Option<Format>) -> Result<Imported, ExchangeError> {
    let text = strip_bom(text);
    match format.unwrap_or_else(|| Format::detect(text)) {
        Format::Json => Ok(Imported {
            collection: Collection::from_json(text)?,
            warnings: Vec::new(),
        }),
        Format::Xml => xml::read(text),
        Format::Postman => postman::read(text),
    }
}

/// Export rồi ghi file an toàn (file tạm + đổi tên, như khi lưu collection).
pub fn export_to_file(
    col: &Collection,
    format: Format,
    path: &Path,
) -> Result<Vec<String>, ExchangeError> {
    let out = export(col, format);
    write_atomic(path, out.text.as_bytes(), || Ok(()))
        .map_err(|e| CollectionError::Io(format!("{}: {e}", path.display())))?;
    Ok(out.warnings)
}

pub fn import_file(path: &Path, format: Option<Format>) -> Result<Imported, ExchangeError> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| CollectionError::Io(format!("{}: {e}", path.display())))?;
    import(&text, format)
}

fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn kind_name(k: BodyKind) -> &'static str {
    match k {
        BodyKind::None => "none",
        BodyKind::Text => "text",
        BodyKind::Json => "json",
        BodyKind::Xml => "xml",
        BodyKind::Form => "form",
        BodyKind::Multipart => "multipart",
    }
}

fn parse_kind(s: &str) -> Option<BodyKind> {
    BodyKind::ALL.into_iter().find(|k| kind_name(*k) == s)
}
