use mokkabarista_core::dav_path;
use quick_xml::Reader;
use quick_xml::events::Event;
use reqwest::{Client, Method, StatusCode, header};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteEntry {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub etag: String,
}

#[derive(Clone)]
pub struct DavClient {
    client: Client,
    base_url: String,
    token: String,
}

impl DavClient {
    pub fn new(server_url: &str, token: &str) -> Self {
        Self {
            client: Client::new(),
            base_url: format!("{}/dav", server_url.trim_end_matches('/')),
            token: token.to_string(),
        }
    }

    pub async fn list_recursive(&self, root: &str) -> Result<Vec<RemoteEntry>, String> {
        let mut all = Vec::new();
        let mut queue = vec![normalize_rel(root)];

        while let Some(dir) = queue.pop() {
            let children = self.propfind_depth_1(&dir).await?;
            for entry in children {
                if entry.is_dir {
                    queue.push(entry.path.clone());
                }
                all.push(entry);
            }
        }
        Ok(all)
    }

    async fn propfind_depth_1(&self, rel_path: &str) -> Result<Vec<RemoteEntry>, String> {
        let url = format!("{}{}", self.base_url, dav_path::encode_path(rel_path));
        let method = Method::from_bytes(b"PROPFIND").unwrap();
        let resp = self
            .client
            .request(method, &url)
            .bearer_auth(&self.token)
            .header("depth", "1")
            .send()
            .await
            .map_err(|e| format!("propfind failed: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("propfind returned {}", resp.status()));
        }
        let xml = resp.text().await.map_err(|e| format!("read xml failed: {e}"))?;
        Ok(parse_propfind_xml(&xml, rel_path))
    }

    pub async fn download(&self, rel_path: &str) -> Result<(Vec<u8>, String), String> {
        let url = format!("{}{}", self.base_url, dav_path::encode_path(&normalize_rel(rel_path)));
        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| format!("download failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("download returned {}", resp.status()));
        }
        let etag = resp
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("read bytes failed: {e}"))?;
        Ok((bytes.to_vec(), etag))
    }

    pub async fn upload(
        &self,
        rel_path: &str,
        data: &[u8],
        if_match: Option<&str>,
    ) -> Result<String, String> {
        let url = format!("{}{}", self.base_url, dav_path::encode_path(&normalize_rel(rel_path)));
        let mut req = self
            .client
            .put(&url)
            .bearer_auth(&self.token)
            .body(data.to_vec());
        if let Some(etag) = if_match {
            if !etag.is_empty() {
                req = req.header(header::IF_MATCH, etag);
            }
        }
        let resp = req.send().await.map_err(|e| format!("upload failed: {e}"))?;
        if resp.status() == StatusCode::PRECONDITION_FAILED {
            return Err("conflict: remote etag changed".to_string());
        }
        if !resp.status().is_success() {
            return Err(format!("upload returned {}", resp.status()));
        }
        let etag = resp
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        Ok(etag)
    }

    pub async fn mkdir(&self, rel_path: &str) -> Result<(), String> {
        let url = format!("{}{}", self.base_url, dav_path::encode_path(&normalize_rel(rel_path)));
        let method = Method::from_bytes(b"MKCOL").unwrap();
        let resp = self
            .client
            .request(method, &url)
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| format!("mkcol failed: {e}"))?;
        if resp.status().is_success() || resp.status() == StatusCode::METHOD_NOT_ALLOWED {
            Ok(())
        } else {
            Err(format!("mkcol returned {}", resp.status()))
        }
    }

    pub async fn delete(&self, rel_path: &str) -> Result<(), String> {
        let url = format!("{}{}", self.base_url, dav_path::encode_path(&normalize_rel(rel_path)));
        let resp = self
            .client
            .delete(&url)
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| format!("delete failed: {e}"))?;
        if resp.status().is_success() || resp.status() == StatusCode::NOT_FOUND {
            Ok(())
        } else {
            Err(format!("delete returned {}", resp.status()))
        }
    }
}

pub fn normalize_rel(raw: &str) -> String {
    let trimmed = raw.trim_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        format!("/{trimmed}")
    }
}

fn parse_propfind_xml(xml: &str, requested_path: &str) -> Vec<RemoteEntry> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut entries = Vec::new();
    let mut current: Option<RemoteEntry> = None;
    let mut current_tag = String::new();
    let norm_req = normalize_rel(requested_path);

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name.ends_with("response") {
                    current = Some(RemoteEntry {
                        path: String::new(),
                        is_dir: false,
                        size: 0,
                        etag: String::new(),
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
                        let decoded = dav_path::decode_path(rel)
                            .unwrap_or_else(|_| rel.to_string());
                        entry.path = normalize_rel(&decoded);
                    } else if current_tag.ends_with("getcontentlength") {
                        entry.size = text.parse().unwrap_or(0);
                    } else if current_tag.ends_with("getetag") {
                        entry.etag = text;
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
