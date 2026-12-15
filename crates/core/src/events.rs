use serde::{Deserialize, Serialize};

/// Domain events emitted by `mokkabarista-boiler` for downstream services (`ristretto`, `cupping`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobEvent {
    FileUpserted {
        node_id: String,
        path: String,
        content_type: String,
        size: u64,
        etag: String,
    },
    FileDeleted {
        node_id: String,
        path: String,
    },
    NodeMoved {
        node_id: String,
        old_path: String,
        new_path: String,
    },
}
