use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct ThumbnailCache {
    dir: PathBuf,
}

impl ThumbnailCache {
    pub fn open(dir: &Path) -> std::io::Result<Self> {
        fs::create_dir_all(dir)?;
        Ok(Self {
            dir: dir.to_path_buf(),
        })
    }

    pub fn get(&self, node_id: &str, w: u32, h: u32, format: &str, etag: &str) -> Option<Vec<u8>> {
        let path = self.entry_path(node_id, w, h, format, etag);
        fs::read(path).ok()
    }

    pub fn put(
        &self,
        node_id: &str,
        w: u32,
        h: u32,
        format: &str,
        etag: &str,
        bytes: &[u8],
    ) -> std::io::Result<()> {
        let path = self.entry_path(node_id, w, h, format, etag);
        fs::write(path, bytes)
    }

    pub fn invalidate_node(&self, node_id: &str) {
        let prefix = format!("{}_", sanitize_key(node_id));
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if name.starts_with(&prefix) {
                        let _ = fs::remove_file(entry.path());
                    }
                }
            }
        }
    }

    pub fn disk_usage(&self) -> (u64, u64) {
        let mut files = 0u64;
        let mut bytes = 0u64;
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if name.starts_with("stats.sqlite") {
                        continue;
                    }
                }
                if let Ok(meta) = entry.metadata() {
                    if meta.is_file() {
                        files += 1;
                        bytes = bytes.saturating_add(meta.len());
                    }
                }
            }
        }
        (files, bytes)
    }

    fn entry_path(&self, node_id: &str, w: u32, h: u32, format: &str, etag: &str) -> PathBuf {
        let safe_id = sanitize_key(node_id);
        let safe_etag = sanitize_key(etag);
        let safe_fmt = sanitize_key(format);
        self.dir
            .join(format!("{safe_id}_{w}x{h}_{safe_etag}.{safe_fmt}"))
    }
}

fn sanitize_key(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .collect()
}
