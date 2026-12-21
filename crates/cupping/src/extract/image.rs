use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use mokkabarista_core::model::ImageMeta;

use crate::extract::{geocode, truncate_utf8};

pub const EXTRACTOR_ID: &str = "image";
pub const EXTRACTOR_VERSION: u32 = 1;
pub const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_MEGAPIXELS: u64 = 50_000_000;
pub const MIN_OCR_SIDE: u32 = 300;
pub const MAX_OCR_LONG_SIDE: u32 = 4000;
const MAX_OCR_BYTES: usize = 512 * 1024;

static TESSERACT_OK: OnceLock<bool> = OnceLock::new();

pub fn tesseract_available() -> bool {
    *TESSERACT_OK.get_or_init(|| {
        Command::new("tesseract")
            .arg("--version")
            .output()
            .is_ok()
    })
}

pub fn accepts(content_type: &str, path: &str, size: u64) -> bool {
    if size > MAX_FILE_BYTES {
        return false;
    }
    let lower = path.to_lowercase();
    let by_ext = [
        ".jpg", ".jpeg", ".png", ".webp", ".tif", ".tiff", ".heic", ".heif",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext));
    if by_ext {
        return true;
    }
    let ct = content_type.to_lowercase();
    ct.starts_with("image/") && !ct.contains("svg")
}

pub fn is_heic(content_type: &str, path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".heic")
        || lower.ends_with(".heif")
        || content_type.to_lowercase().contains("heic")
        || content_type.to_lowercase().contains("heif")
}

/// Builds searchable EXIF text (`photo_text`) and optional `taken_at` timestamp from `ImageMeta`.
pub fn build_photo_text(meta: &ImageMeta, geonames_path: Option<&Path>) -> (String, Option<i64>) {
    let mut parts: Vec<String> = Vec::new();
    if let Some(ref v) = meta.camera_make {
        parts.push(v.clone());
    }
    if let Some(ref v) = meta.camera_model {
        parts.push(v.clone());
    }
    if let Some(ref v) = meta.lens {
        parts.push(v.clone());
    }
    if let Some(ref dt) = meta.taken_at {
        // Expected formats like "2023-05-06 14:20:00" or "2023:05:06 14:20:00"
        let norm = dt.replace(':', "-");
        let date_part = norm.split([' ', 'T']).next().unwrap_or("");
        let segs: Vec<&str> = date_part.split('-').collect();
        if segs.len() >= 3 {
            let y = segs[0];
            let m = segs[1];
            let d = segs[2];
            parts.push(y.to_string());
            if let Ok(m_num) = m.parse::<usize>() {
                if let Some((de, en)) = month_names(m_num) {
                    parts.push(de.to_string());
                    parts.push(en.to_string());
                }
            }
            parts.push(format!("{y}-{m}-{d}"));
            parts.push(format!("{y}-{m}"));
        }
    }
    if let Some(ref gps) = meta.gps {
        parts.push("GPS".to_string());
        if let Some(place) = geocode::reverse_geocode(gps.latitude, gps.longitude, geonames_path) {
            parts.push(place);
        }
    }
    (parts.join(" "), None)
}

fn month_names(m: usize) -> Option<(&'static str, &'static str)> {
    const MONTHS: [(&str, &str); 12] = [
        ("Januar", "January"),
        ("Februar", "February"),
        ("März", "March"),
        ("April", "April"),
        ("Mai", "May"),
        ("Juni", "June"),
        ("Juli", "July"),
        ("August", "August"),
        ("September", "September"),
        ("Oktober", "October"),
        ("November", "November"),
        ("Dezember", "December"),
    ];
    MONTHS.get(m.checked_sub(1)?).copied()
}

pub async fn run_tesseract_ocr(
    file: &Path,
    languages: &str,
    min_confidence: f32,
    timeout_secs: u64,
) -> Result<String, String> {
    if !tesseract_available() {
        return Err("tesseract not available".to_string());
    }
    let mut cmd = tokio::process::Command::new("nice");
    cmd.arg("-n")
        .arg("10")
        .arg("tesseract")
        .arg(file)
        .arg("stdout")
        .arg("-l")
        .arg(languages)
        .arg("--psm")
        .arg("3")
        .arg("tsv")
        .kill_on_drop(true);

    let output = tokio::time::timeout(Duration::from_secs(timeout_secs.max(5)), cmd.output())
        .await
        .map_err(|_| "tesseract timed out".to_string())?
        .map_err(|e| format!("tesseract failed: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("tesseract error: {}", stderr.trim()));
    }

    let tsv = String::from_utf8_lossy(&output.stdout);
    Ok(truncate_utf8(&parse_tsv_words(&tsv, min_confidence), MAX_OCR_BYTES))
}

pub fn parse_tsv_words(tsv: &str, min_confidence: f32) -> String {
    let mut words = Vec::new();
    for line in tsv.lines().skip(1) {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 12 {
            continue;
        }
        let Ok(conf) = cols[10].trim().parse::<f32>() else {
            continue;
        };
        if conf < min_confidence {
            continue;
        }
        let text = cols[11].trim();
        if !text.is_empty() {
            words.push(text);
        }
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use mokkabarista_core::model::GpsPosition;

    #[test]
    fn builds_photo_text_with_months_iso_date_and_reverse_geocode() {
        let meta = ImageMeta {
            width: Some(4000),
            height: Some(3000),
            taken_at: Some("2023-05-06 14:20:00".to_string()),
            camera_make: Some("Canon".to_string()),
            camera_model: Some("EOS 1200D".to_string()),
            lens: Some("70-300mm".to_string()),
            gps: Some(GpsPosition {
                latitude: 48.1351,
                longitude: 11.5820,
                altitude: None,
            }),
            ..Default::default()
        };
        let (text, _) = build_photo_text(&meta, None);
        assert!(text.contains("Canon"));
        assert!(text.contains("EOS 1200D"));
        assert!(text.contains("2023"));
        assert!(text.contains("Mai"));
        assert!(text.contains("May"));
        assert!(text.contains("2023-05-06"));
        assert!(text.contains("GPS"));
        assert!(text.contains("München"));
    }

    #[test]
    fn filters_low_confidence_tsv_words() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                   5\t1\t1\t1\t1\t1\t0\t0\t10\t10\t88.5\tRechnung\n\
                   5\t1\t1\t1\t1\t2\t0\t0\t10\t10\t22.0\tnoise\n\
                   5\t1\t1\t1\t1\t3\t0\t0\t10\t10\t95.0\tStadtwerke\n";
        assert_eq!(parse_tsv_words(tsv, 60.0), "Rechnung Stadtwerke");
    }
}
