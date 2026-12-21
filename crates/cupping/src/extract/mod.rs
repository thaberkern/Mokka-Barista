pub mod geocode;
pub mod image;
pub mod office;
pub mod pdf;

use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct Extracted {
    pub body: String,
    pub ocr_text: String,
    pub photo_text: String,
    pub taken_at: Option<i64>,
}

pub fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

pub fn is_text_extractable(content_type: &str, path: &str) -> bool {
    let ct = content_type.to_lowercase();
    if ct.starts_with("text/")
        || ct == "application/json"
        || ct == "application/xml"
        || ct == "application/javascript"
    {
        return true;
    }
    let lower = path.to_lowercase();
    [
        ".txt", ".md", ".markdown", ".json", ".xml", ".yaml", ".yml", ".toml", ".csv", ".rs",
        ".log", ".ini", ".conf",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

pub fn extract_plain_text(file: &Path, max_bytes: usize) -> Result<Extracted, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("read text failed: {e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(Extracted {
        body: truncate_utf8(&text, max_bytes),
        ..Default::default()
    })
}
