use serde::{Deserialize, Serialize};

use crate::model::ShareTargetKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoteSharePerm {
    Read,
    Write,
}

impl NoteSharePerm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteFolder {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    pub sort_order: i32,
    /// Effective permission: "owner" | "write" | "read"
    pub access: String,
    pub note_count: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteSummary {
    pub id: String,
    pub owner_id: String,
    pub folder_id: Option<String>,
    pub title: String,
    pub excerpt: String,
    pub pinned: bool,
    pub tags: Vec<String>,
    /// Effective permission: "owner" | "write" | "read"
    pub access: String,
    pub version: i64,
    pub deleted_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteDetail {
    pub summary: NoteSummary,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteShare {
    pub id: String,
    /// "note" | "folder"
    pub resource_kind: String,
    pub resource_id: String,
    pub target_kind: ShareTargetKind,
    pub target_id: String,
    pub target_name: String,
    pub perm: NoteSharePerm,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteTagCount {
    pub tag: String,
    pub count: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteSmartCounts {
    pub all: u64,
    pub pinned: u64,
    pub shared: u64,
    pub trash: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteFoldersOverview {
    pub folders: Vec<NoteFolder>,
    pub counts: NoteSmartCounts,
    pub tags: Vec<NoteTagCount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteAssetInfo {
    pub id: String,
    pub url: String,
    pub content_type: String,
    pub size: u64,
}
