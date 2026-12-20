use quick_xml::Reader;
use quick_xml::events::Event;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DavEntry {
    pub id: String,
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub content_type: String,
    pub etag: String,
    pub mtime: i64,
}

/// Parses a WebDAV `207 Multi-Status` XML response into `DavEntry` items,
/// skipping the requested directory itself.
pub fn parse_propfind_xml(xml: &str, requested_path: &str) -> Vec<DavEntry> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut entries = Vec::new();
    let mut current: Option<DavEntry> = None;
    let mut current_tag = String::new();
    let norm_req = normalize_rel(requested_path);

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name.ends_with("response") {
                    current = Some(DavEntry {
                        id: String::new(),
                        path: String::new(),
                        name: String::new(),
                        is_dir: false,
                        size: 0,
                        content_type: String::new(),
                        etag: String::new(),
                        mtime: 0,
                    });
                } else if name.ends_with("collection") {
                    if let Some(ref mut entry) = current {
                        entry.is_dir = true;
                    }
                }
                current_tag = name;
            }
            Ok(Event::Empty(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name.ends_with("collection") {
                    if let Some(ref mut entry) = current {
                        entry.is_dir = true;
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if let Some(ref mut entry) = current {
                    let text = e.unescape().unwrap_or_default().to_string();
                    if current_tag.ends_with("href") {
                        let rel = text.strip_prefix("/dav").unwrap_or(&text);
                        let decoded = mokkabarista_core::dav_path::decode_path(rel)
                            .unwrap_or_else(|_| rel.to_string());
                        let norm = normalize_rel(&decoded);
                        entry.name = norm
                            .rsplit('/')
                            .next()
                            .unwrap_or("")
                            .to_string();
                        entry.path = norm;
                    } else if current_tag.ends_with("getcontentlength") {
                        entry.size = text.parse().unwrap_or(0);
                    } else if current_tag.ends_with("getcontenttype") {
                        entry.content_type = text;
                    } else if current_tag.ends_with("getetag") {
                        entry.etag = text;
                    } else if current_tag.ends_with("mtime") {
                        entry.mtime = text.parse().unwrap_or(0);
                    } else if current_tag.ends_with(":id") || current_tag == "id" {
                        entry.id = text;
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name.ends_with("response") {
                    if let Some(entry) = current.take() {
                        if entry.path != norm_req && !entry.path.is_empty() {
                            entries.push(entry);
                        }
                    }
                }
                current_tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }

    entries
}

pub fn normalize_rel(raw: &str) -> String {
    let trimmed = raw.trim_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        format!("/{trimmed}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_propfind_entries_and_skips_parent() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:oc="http://owncloud.org/ns">
  <D:response>
    <D:href>/dav/</D:href>
    <D:propstat><D:prop>
      <D:resourcetype><D:collection/></D:resourcetype>
      <D:getetag>"root"</D:getetag>
      <oc:id>root</oc:id>
    </D:prop></D:propstat>
  </D:response>
  <D:response>
    <D:href>/dav/photo.png</D:href>
    <D:propstat><D:prop>
      <D:resourcetype/>
      <D:getcontentlength>42</D:getcontentlength>
      <D:getcontenttype>image/png</D:getcontenttype>
      <D:getetag>"abc"</D:getetag>
      <oc:id>node-1</oc:id>
    </D:prop></D:propstat>
  </D:response>
</D:multistatus>"#;

        let entries = parse_propfind_xml(xml, "/");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "node-1");
        assert_eq!(entries[0].path, "/photo.png");
        assert_eq!(entries[0].name, "photo.png");
        assert_eq!(entries[0].size, 42);
        assert!(!entries[0].is_dir);
    }
}
