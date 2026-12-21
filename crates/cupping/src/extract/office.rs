use std::fs::File;
use std::io::Read;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::Event;
use zip::ZipArchive;

use crate::extract::{Extracted, truncate_utf8};

pub const EXTRACTOR_ID: &str = "office";
pub const EXTRACTOR_VERSION: u32 = 1;
pub const MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;
const MAX_ENTRIES: usize = 2000;
const MAX_UNCOMPRESSED_TOTAL: u64 = 50 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 1024 * 1024;

pub fn accepts(content_type: &str, path: &str, size: u64) -> bool {
    if size > MAX_FILE_BYTES {
        return false;
    }
    let lower = path.to_lowercase();
    let by_ext = [".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp"]
        .iter()
        .any(|ext| lower.ends_with(ext));
    if by_ext {
        return true;
    }
    let ct = content_type.to_lowercase();
    ct.contains("officedocument") || ct.contains("opendocument")
}

pub fn extract(file: &Path) -> Result<Extracted, String> {
    let f = File::open(file).map_err(|e| format!("open office file failed: {e}"))?;
    let mut archive = ZipArchive::new(f).map_err(|e| format!("invalid zip archive: {e}"))?;

    if archive.len() > MAX_ENTRIES {
        return Err(format!("zip has too many entries ({})", archive.len()));
    }

    let mut total_read: u64 = 0;
    let mut out = String::new();

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("zip entry error: {e}"))?;
        let name = entry.name().to_string();
        if !is_relevant_xml(&name) {
            continue;
        }
        let declared = entry.size();
        if total_read.saturating_add(declared) > MAX_UNCOMPRESSED_TOTAL {
            return Err("zip exceeds uncompressed size limit".to_string());
        }

        let remaining = (MAX_UNCOMPRESSED_TOTAL - total_read) + 1;
        let mut buf = Vec::new();
        entry
            .by_ref()
            .take(remaining)
            .read_to_end(&mut buf)
            .map_err(|e| format!("zip read error: {e}"))?;
        total_read = total_read.saturating_add(buf.len() as u64);
        if total_read > MAX_UNCOMPRESSED_TOTAL {
            return Err("zip bomb detected: uncompressed limit exceeded".to_string());
        }

        let xml = String::from_utf8_lossy(&buf);
        extract_xml_text(&xml, &mut out);
        if out.len() >= MAX_TEXT_BYTES {
            break;
        }
    }

    Ok(Extracted {
        body: truncate_utf8(out.trim(), MAX_TEXT_BYTES),
        ..Default::default()
    })
}

fn is_relevant_xml(name: &str) -> bool {
    name == "word/document.xml"
        || name == "xl/sharedStrings.xml"
        || name == "content.xml"
        || name == "docProps/core.xml"
        || name == "meta.xml"
        || (name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
}

fn extract_xml_text(xml: &str, out: &mut String) {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    loop {
        match reader.read_event() {
            Ok(Event::Text(e)) => {
                if let Ok(txt) = e.unescape() {
                    let trimmed = txt.trim();
                    if !trimmed.is_empty() {
                        if !out.is_empty() {
                            out.push(' ');
                        }
                        out.push_str(trimmed);
                        if out.len() >= MAX_TEXT_BYTES {
                            break;
                        }
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn write_zip(entries: &[(&str, &[u8])]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("mokka_office_test_{}.zip", uuid::Uuid::new_v4()));
        let f = File::create(&p).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(data).unwrap();
        }
        zw.finish().unwrap();
        p
    }

    #[test]
    fn extracts_docx_xlsx_and_odt_text_and_metadata() {
        let docx = write_zip(&[
            (
                "docProps/core.xml",
                b"<cp:coreProperties><dc:title>Quartalsbericht</dc:title><dc:creator>Anna</dc:creator></cp:coreProperties>",
            ),
            (
                "word/document.xml",
                b"<w:document><w:body><w:p><w:r><w:t>Rechnung Stadtwerke</w:t></w:r></w:p></w:body></w:document>",
            ),
        ]);
        let res = extract(&docx).unwrap();
        assert!(res.body.contains("Quartalsbericht"));
        assert!(res.body.contains("Anna"));
        assert!(res.body.contains("Rechnung Stadtwerke"));
        let _ = std::fs::remove_file(docx);

        let xlsx = write_zip(&[(
            "xl/sharedStrings.xml",
            b"<sst><si><t>Espresso</t></si><si><t>Arabica</t></si></sst>",
        )]);
        let res = extract(&xlsx).unwrap();
        assert!(res.body.contains("Espresso"));
        assert!(res.body.contains("Arabica"));
        let _ = std::fs::remove_file(xlsx);

        let odt = write_zip(&[(
            "content.xml",
            b"<office:document-content><office:body><text:p>Hallo OpenDocument</text:p></office:body></office:document-content>",
        )]);
        let res = extract(&odt).unwrap();
        assert!(res.body.contains("Hallo OpenDocument"));
        let _ = std::fs::remove_file(odt);
    }

    #[test]
    fn rejects_zip_bomb_exceeding_uncompressed_limit() {
        let huge = vec![b'A'; 52 * 1024 * 1024];
        let bomb = write_zip(&[("content.xml", &huge)]);
        let res = extract(&bomb);
        assert!(res.is_err());
        let _ = std::fs::remove_file(bomb);
    }
}
