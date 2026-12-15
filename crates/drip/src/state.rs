use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const STATE_FILE_NAME: &str = ".mokkabarista-sync.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncState {
    pub entries: BTreeMap<String, SyncedEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncedEntry {
    pub is_dir: bool,
    pub remote_etag: String,
    pub local_hash: String,
    pub size: u64,
}

impl SyncState {
    pub fn load(local_dir: &Path) -> Result<Self, std::io::Error> {
        let path = local_dir.join(STATE_FILE_NAME);
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = fs::read(path)?;
        let state = serde_json::from_slice(&bytes).unwrap_or_default();
        Ok(state)
    }

    pub fn save(&self, local_dir: &Path) -> Result<(), std::io::Error> {
        let path = local_dir.join(STATE_FILE_NAME);
        let json = serde_json::to_vec_pretty(self).expect("serialize sync state");
        fs::write(path, json)
    }
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}
