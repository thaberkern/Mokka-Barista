use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::dav::{DavClient, RemoteEntry};
use crate::state::{STATE_FILE_NAME, SyncState, SyncedEntry, hash_bytes};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub uploaded: usize,
    pub downloaded: usize,
    pub deleted_local: usize,
    pub deleted_remote: usize,
    pub conflicts: usize,
}

#[derive(Debug, Clone)]
struct LocalEntry {
    is_dir: bool,
    hash: String,
    size: u64,
}

pub async fn sync_once(client: &DavClient, local_dir: &Path) -> Result<SyncReport, String> {
    fs::create_dir_all(local_dir).map_err(|e| format!("create local_dir failed: {e}"))?;

    let mut state = SyncState::load(local_dir).map_err(|e| format!("load state failed: {e}"))?;
    let local_map = scan_local(local_dir)?;
    let remote_list = client.list_recursive("/").await?;
    let remote_map: BTreeMap<String, RemoteEntry> = remote_list
        .into_iter()
        .map(|e| (e.path.clone(), e))
        .collect();

    let mut all_paths: BTreeSet<String> = BTreeSet::new();
    all_paths.extend(local_map.keys().cloned());
    all_paths.extend(remote_map.keys().cloned());
    all_paths.extend(state.entries.keys().cloned());

    // Process directories first (shortest path first), then files
    let mut dirs_first: Vec<String> = all_paths.into_iter().collect();
    dirs_first.sort_by_key(|p| {
        let is_dir = local_map
            .get(p)
            .map(|l| l.is_dir)
            .or_else(|| remote_map.get(p).map(|r| r.is_dir))
            .unwrap_or(false);
        (!is_dir, p.len(), p.clone())
    });

    let mut report = SyncReport::default();
    let mut new_entries = state.entries.clone();
    let mut delete_remote_queue = Vec::new();
    let mut delete_local_queue = Vec::new();

    for path in dirs_first {
        if is_conflict_copy(&path) {
            continue;
        }
        let local = local_map.get(&path);
        let remote = remote_map.get(&path);
        let prev = state.entries.get(&path);

        match (local, remote, prev) {
            // New local only -> create remote
            (Some(l), None, None) => {
                if l.is_dir {
                    client.mkdir(&path).await?;
                    new_entries.insert(
                        path.clone(),
                        SyncedEntry {
                            is_dir: true,
                            remote_etag: String::new(),
                            local_hash: String::new(),
                            size: 0,
                        },
                    );
                } else {
                    let bytes = fs::read(local_path(local_dir, &path))
                        .map_err(|e| format!("read {path} failed: {e}"))?;
                    let etag = client.upload(&path, &bytes, None).await?;
                    new_entries.insert(
                        path.clone(),
                        SyncedEntry {
                            is_dir: false,
                            remote_etag: etag,
                            local_hash: l.hash.clone(),
                            size: l.size,
                        },
                    );
                    report.uploaded += 1;
                }
            }
            // New remote only -> download to local
            (None, Some(r), None) => {
                let target = local_path(local_dir, &path);
                if r.is_dir {
                    fs::create_dir_all(&target).map_err(|e| format!("mkdir {path} failed: {e}"))?;
                    new_entries.insert(
                        path.clone(),
                        SyncedEntry {
                            is_dir: true,
                            remote_etag: r.etag.clone(),
                            local_hash: String::new(),
                            size: 0,
                        },
                    );
                } else {
                    if let Some(parent) = target.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let (bytes, etag) = client.download(&path).await?;
                    fs::write(&target, &bytes).map_err(|e| format!("write {path} failed: {e}"))?;
                    new_entries.insert(
                        path.clone(),
                        SyncedEntry {
                            is_dir: false,
                            remote_etag: etag,
                            local_hash: hash_bytes(&bytes),
                            size: bytes.len() as u64,
                        },
                    );
                    report.downloaded += 1;
                }
            }
            // Deleted locally -> delete remote (unless remote changed too)
            (None, Some(r), Some(p)) => {
                if r.etag == p.remote_etag || r.is_dir {
                    delete_remote_queue.push((path.clone(), r.is_dir));
                    new_entries.remove(&path);
                } else {
                    let target = local_path(local_dir, &path);
                    let (bytes, etag) = client.download(&path).await?;
                    fs::write(&target, &bytes).map_err(|e| format!("write {path} failed: {e}"))?;
                    new_entries.insert(
                        path.clone(),
                        SyncedEntry {
                            is_dir: false,
                            remote_etag: etag,
                            local_hash: hash_bytes(&bytes),
                            size: bytes.len() as u64,
                        },
                    );
                    report.downloaded += 1;
                }
            }
            // Deleted remotely -> delete local (unless local changed too)
            (Some(l), None, Some(p)) => {
                if l.hash == p.local_hash || l.is_dir {
                    delete_local_queue.push((path.clone(), l.is_dir));
                    new_entries.remove(&path);
                } else {
                    let bytes = fs::read(local_path(local_dir, &path))
                        .map_err(|e| format!("read {path} failed: {e}"))?;
                    let etag = client.upload(&path, &bytes, None).await?;
                    new_entries.insert(
                        path.clone(),
                        SyncedEntry {
                            is_dir: false,
                            remote_etag: etag,
                            local_hash: l.hash.clone(),
                            size: l.size,
                        },
                    );
                    report.uploaded += 1;
                }
            }
            // Present on both
            (Some(l), Some(r), prev_opt) => {
                if l.is_dir || r.is_dir {
                    continue;
                }
                let (local_changed, remote_changed) = match prev_opt {
                    Some(p) => (l.hash != p.local_hash, r.etag != p.remote_etag),
                    None => (true, true),
                };

                match (local_changed, remote_changed) {
                    (false, false) => {}
                    (true, false) => {
                        let bytes = fs::read(local_path(local_dir, &path))
                            .map_err(|e| format!("read {path} failed: {e}"))?;
                        let expected = prev_opt.map(|p| p.remote_etag.as_str());
                        let etag = client.upload(&path, &bytes, expected).await?;
                        new_entries.insert(
                            path.clone(),
                            SyncedEntry {
                                is_dir: false,
                                remote_etag: etag,
                                local_hash: l.hash.clone(),
                                size: l.size,
                            },
                        );
                        report.uploaded += 1;
                    }
                    (false, true) => {
                        let (bytes, etag) = client.download(&path).await?;
                        fs::write(local_path(local_dir, &path), &bytes)
                            .map_err(|e| format!("write {path} failed: {e}"))?;
                        new_entries.insert(
                            path.clone(),
                            SyncedEntry {
                                is_dir: false,
                                remote_etag: etag,
                                local_hash: hash_bytes(&bytes),
                                size: bytes.len() as u64,
                            },
                        );
                        report.downloaded += 1;
                    }
                    (true, true) => {
                        // Conflict: preserve local copy, download remote
                        let target = local_path(local_dir, &path);
                        let local_bytes =
                            fs::read(&target).map_err(|e| format!("read {path} failed: {e}"))?;
                        let (remote_bytes, etag) = client.download(&path).await?;
                        if hash_bytes(&remote_bytes) != l.hash {
                            let conflict_target = make_conflict_path(&target);
                            fs::write(&conflict_target, &local_bytes)
                                .map_err(|e| format!("write conflict copy failed: {e}"))?;
                            fs::write(&target, &remote_bytes)
                                .map_err(|e| format!("write {path} failed: {e}"))?;
                            report.conflicts += 1;
                            report.downloaded += 1;
                        }
                        new_entries.insert(
                            path.clone(),
                            SyncedEntry {
                                is_dir: false,
                                remote_etag: etag,
                                local_hash: hash_bytes(&remote_bytes),
                                size: remote_bytes.len() as u64,
                            },
                        );
                    }
                }
            }
            (None, None, Some(_)) => {
                new_entries.remove(&path);
            }
            (None, None, None) => {}
        }
    }

    // Delete deepest paths first so files are removed before parent dirs
    delete_remote_queue.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    for (path, _) in delete_remote_queue {
        client.delete(&path).await?;
        report.deleted_remote += 1;
    }

    delete_local_queue.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    for (path, is_dir) in delete_local_queue {
        let target = local_path(local_dir, &path);
        if target.exists() {
            if is_dir {
                let _ = fs::remove_dir_all(&target);
            } else {
                let _ = fs::remove_file(&target);
            }
            report.deleted_local += 1;
        }
    }

    state.entries = new_entries;
    state
        .save(local_dir)
        .map_err(|e| format!("save state failed: {e}"))?;

    Ok(report)
}

fn scan_local(root: &Path) -> Result<BTreeMap<String, LocalEntry>, String> {
    let mut map = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|e| format!("read_dir failed: {e}"))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let fname = entry.file_name();
            let fname_str = fname.to_string_lossy();
            if fname_str == STATE_FILE_NAME {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .map_err(|e| format!("strip_prefix failed: {e}"))?;
            let rel_str = format!("/{}", rel.to_string_lossy().replace('\\', "/"));

            if path.is_dir() {
                map.insert(
                    rel_str,
                    LocalEntry {
                        is_dir: true,
                        hash: String::new(),
                        size: 0,
                    },
                );
                stack.push(path);
            } else if path.is_file() {
                let bytes = fs::read(&path).map_err(|e| format!("read file failed: {e}"))?;
                map.insert(
                    rel_str,
                    LocalEntry {
                        is_dir: false,
                        hash: hash_bytes(&bytes),
                        size: bytes.len() as u64,
                    },
                );
            }
        }
    }
    Ok(map)
}

fn local_path(root: &Path, rel_path: &str) -> PathBuf {
    let clean = rel_path.trim_start_matches('/');
    root.join(clean)
}

fn is_conflict_copy(path: &str) -> bool {
    path.contains(".conflict-")
}

fn make_conflict_path(target: &Path) -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let new_name = match target.extension().and_then(|e| e.to_str()) {
        Some(ext) => format!("{stem}.conflict-{ts}.{ext}"),
        None => format!("{stem}.conflict-{ts}"),
    };
    target.with_file_name(new_name)
}
