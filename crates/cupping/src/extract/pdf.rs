use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use crate::extract::{Extracted, image, truncate_utf8};

pub const EXTRACTOR_ID: &str = "pdf-text";
pub const EXTRACTOR_VERSION: u32 = 2;
pub const MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 1024 * 1024;

static PDFTOTEXT_OK: OnceLock<bool> = OnceLock::new();
static PDFTOPPM_OK: OnceLock<bool> = OnceLock::new();

pub fn is_available() -> bool {
    *PDFTOTEXT_OK.get_or_init(|| Command::new("pdftotext").arg("-v").output().is_ok())
}

pub fn pdftoppm_available() -> bool {
    *PDFTOPPM_OK.get_or_init(|| Command::new("pdftoppm").arg("-v").output().is_ok())
}

pub fn accepts(content_type: &str, path: &str, size: u64) -> bool {
    if size > MAX_FILE_BYTES {
        return false;
    }
    content_type.eq_ignore_ascii_case("application/pdf")
        || path.to_lowercase().ends_with(".pdf")
}

pub struct PdfOcrOptions<'a> {
    pub enabled: bool,
    pub max_pages: u32,
    pub languages: &'a str,
    pub min_confidence: f32,
}

pub async fn extract(
    file: &Path,
    tmp_dir: &Path,
    max_pages: u32,
    timeout_secs: u64,
    ocr_opts: PdfOcrOptions<'_>,
) -> Result<Extracted, String> {
    if !is_available() {
        return Err("pdftotext not available".to_string());
    }
    let mut cmd = tokio::process::Command::new("pdftotext");
    cmd.arg("-l")
        .arg(max_pages.to_string())
        .arg("-enc")
        .arg("UTF-8")
        .arg(file)
        .arg("-")
        .kill_on_drop(true);

    let output = tokio::time::timeout(Duration::from_secs(timeout_secs.max(5)), cmd.output())
        .await
        .map_err(|_| "pdftotext timed out".to_string())?
        .map_err(|e| format!("pdftotext failed: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("pdftotext error: {}", stderr.trim()));
    }

    let raw_text = String::from_utf8_lossy(&output.stdout);
    let body = truncate_utf8(raw_text.trim(), MAX_TEXT_BYTES);

    // Count pages via form-feed separators; if < 20 chars/page, treat as scanned PDF
    let page_count = raw_text.matches('\x0c').count().max(1);
    let avg_chars = body.chars().count() / page_count;
    let mut ocr_text = String::new();

    if avg_chars < 20
        && ocr_opts.enabled
        && pdftoppm_available()
        && image::tesseract_available()
    {
        ocr_text = ocr_scanned_pdf(file, tmp_dir, timeout_secs, &ocr_opts).await;
    }

    Ok(Extracted {
        body,
        ocr_text,
        ..Default::default()
    })
}

async fn ocr_scanned_pdf(
    file: &Path,
    tmp_dir: &Path,
    timeout_secs: u64,
    ocr_opts: &PdfOcrOptions<'_>,
) -> String {
    let work = tmp_dir.join(format!("pdfocr_{}", uuid::Uuid::new_v4()));
    if fs::create_dir_all(&work).is_err() {
        return String::new();
    }
    let prefix = work.join("page");
    let mut cmd = tokio::process::Command::new("nice");
    cmd.arg("-n")
        .arg("10")
        .arg("pdftoppm")
        .arg("-png")
        .arg("-r")
        .arg("200")
        .arg("-f")
        .arg("1")
        .arg("-l")
        .arg(ocr_opts.max_pages.to_string())
        .arg(file)
        .arg(&prefix)
        .kill_on_drop(true);

    let ok = tokio::time::timeout(Duration::from_secs(timeout_secs.max(10)), cmd.output())
        .await
        .ok()
        .and_then(|r| r.ok())
        .map(|o| o.status.success())
        .unwrap_or(false);

    let mut combined = String::new();
    if ok {
        let mut pages: Vec<_> = fs::read_dir(&work)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
            .collect();
        pages.sort();
        for p in pages {
            if let Ok(txt) = image::run_tesseract_ocr(
                &p,
                ocr_opts.languages,
                ocr_opts.min_confidence,
                timeout_secs,
            )
            .await
            {
                if !txt.is_empty() {
                    if !combined.is_empty() {
                        combined.push('\n');
                    }
                    combined.push_str(&txt);
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&work);
    truncate_utf8(&combined, MAX_TEXT_BYTES)
}
