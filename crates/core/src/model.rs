use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    File,
    Directory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeMetadata {
    pub id: String,
    pub parent_id: Option<String>,
    #[serde(default = "default_owner")]
    pub owner_id: String,
    pub path: String,
    pub name: String,
    pub kind: NodeKind,
    pub size: u64,
    pub content_type: String,
    pub etag: String,
    pub created_at: i64,
    pub updated_at: i64,
}

fn default_owner() -> String {
    "admin".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceInfo {
    pub id: String,
    pub name: String,
    pub root_id: String,
    #[serde(default)]
    pub root_path: String,
    #[serde(default = "default_space_color")]
    pub color: String,
    #[serde(default = "default_owner")]
    pub owner_id: String,
    #[serde(default)]
    pub created_at: i64,
}

fn default_space_color() -> String {
    "#143642".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TusUploadSession {
    pub id: String,
    pub target_path: String,
    pub offset: u64,
    pub length: Option<u64>,
    pub content_type: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UserRole {
    Admin,
    User,
}

impl UserRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::User => "user",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "admin" => Some(Self::Admin),
            "user" => Some(Self::User),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserAccount {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub email: String,
    pub role: UserRole,
    pub active: bool,
    #[serde(default = "default_lang")]
    pub lang: String,
    pub created_at: i64,
}

fn default_lang() -> String {
    "en".to_string()
}

pub fn normalize_lang(raw: &str) -> &'static str {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed == "de" || trimmed.starts_with("de-") || trimmed.starts_with("de_") {
        "de"
    } else {
        "en"
    }
}

/// Image properties read from the file header and its EXIF data. Every
/// field is optional: many images carry only some of them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageMeta {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub lens: Option<String>,
    /// Capture time as written by the camera (local time, no zone),
    /// `YYYY-MM-DDTHH:MM:SS`.
    pub taken_at: Option<String>,
    /// Exposure time, e.g. `1/250` or `2 s`.
    pub exposure_time: Option<String>,
    pub f_number: Option<f64>,
    pub iso: Option<u32>,
    /// Focal length in mm.
    pub focal_length: Option<f64>,
    pub focal_length_35mm: Option<u32>,
    /// Whether the flash fired.
    pub flash: Option<bool>,
    pub software: Option<String>,
    pub gps: Option<GpsPosition>,
}

/// Where a photo was taken, in decimal degrees (WGS 84).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GpsPosition {
    pub latitude: f64,
    pub longitude: f64,
    /// Meters above sea level.
    pub altitude: Option<f64>,
}

/// An item in the trash: the node lives under `/.trash/{id}` until it is
/// restored or purged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashEntry {
    pub id: String,
    pub node_id: String,
    pub name: String,
    pub original_path: String,
    /// "file" or "directory".
    pub kind: String,
    pub size: u64,
    pub deleted_by: String,
    pub deleted_at: i64,
}

/// A user as shown in the admin area: account plus activity and usage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminUserSummary {
    #[serde(flatten)]
    pub user: UserAccount,
    /// Unix time of the last successful sign-in (password auth), 0 = never.
    #[serde(default)]
    pub last_seen_at: i64,
    /// Total size of all files owned by the user.
    #[serde(default)]
    pub storage_bytes: u64,
    #[serde(default)]
    pub has_avatar: bool,
}

/// Who has access to a space: a user or group share on its root folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceMember {
    pub target_kind: String,
    pub target_id: String,
    /// Display name of the user or name of the group.
    pub name: String,
    pub permission: String,
}

/// A space as shown in the admin area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminSpaceSummary {
    #[serde(flatten)]
    pub space: SpaceInfo,
    /// Display name of the owner (empty if the owner no longer exists).
    #[serde(default)]
    pub owner_name: String,
    #[serde(default)]
    pub members: Vec<SpaceMember>,
    #[serde(default)]
    pub storage_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppKind {
    Builtin,
    External,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    pub id: String,
    pub kind: AppKind,
    pub name: String,
    pub url: String,
    pub icon: String,
    pub sort_order: i32,
    pub always_enabled: bool,
}

/// Everything the admin area needs in one request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminOverview {
    pub users: Vec<AdminUserSummary>,
    pub groups: Vec<GroupInfo>,
    pub spaces: Vec<AdminSpaceSummary>,
    #[serde(default)]
    pub apps: Vec<AppInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupInfo {
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
    #[serde(default)]
    pub disabled_apps: Vec<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiTokenInfo {
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub prefix: String,
    pub scopes: Vec<String>,
    pub expires_at: Option<i64>,
    pub last_used_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedApiToken {
    pub token: ApiTokenInfo,
    pub secret: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokensListResponse {
    pub tokens: Vec<ApiTokenInfo>,
    pub available_scopes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpAuditEntry {
    pub id: i64,
    pub created_at: i64,
    pub user_id: String,
    pub username: String,
    pub token_name: String,
    pub tool_name: String,
    pub target: String,
    pub ok: bool,
    pub error_summary: Option<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedContent {
    pub node_id: String,
    pub etag: String,
    pub body: String,
    pub ocr_text: String,
    pub photo_text: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoStreamItem {
    pub id: String,
    pub path: String,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    pub etag: String,
    /// "image" | "video"
    pub kind: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Effective sort timestamp (Unix seconds): EXIF taken_at or fallback updated_at
    pub timestamp: i64,
    /// ISO day "YYYY-MM-DD" for day grouping
    pub day_key: String,
    pub is_favorite: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoStreamPage {
    pub items: Vec<PhotoStreamItem>,
    pub next_cursor: Option<String>,
    pub total_media: u64,
    pub other_files_count: u64,
    pub subfolders: Vec<NodeMetadata>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoTimelineBucket {
    pub year: i32,
    pub month: u32,
    pub count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShareTargetKind {
    User,
    Group,
}

impl ShareTargetKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Group => "group",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "user" => Some(Self::User),
            "group" => Some(Self::Group),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SharePermission {
    Read,
    Write,
}

impl SharePermission {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "read" => Some(Self::Read),
            "write" => Some(Self::Write),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareEntry {
    pub id: String,
    pub node_id: String,
    pub target_kind: ShareTargetKind,
    pub target_id: String,
    pub permission: SharePermission,
    pub created_by: String,
    pub created_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_metadata_roundtrip_json() {
        let node = NodeMetadata {
            id: "node-1".to_string(),
            parent_id: Some("root".to_string()),
            owner_id: "admin".to_string(),
            path: "/docs/readme.txt".to_string(),
            name: "readme.txt".to_string(),
            kind: NodeKind::File,
            size: 12,
            content_type: "text/plain".to_string(),
            etag: "\"abc\"".to_string(),
            created_at: 100,
            updated_at: 200,
        };
        let json = serde_json::to_string(&node).unwrap();
        let parsed: NodeMetadata = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, node);
    }

    #[test]
    fn normalize_lang_falls_back_to_english() {
        assert_eq!(normalize_lang("de"), "de");
        assert_eq!(normalize_lang("DE-AT"), "de");
        assert_eq!(normalize_lang("en"), "en");
        assert_eq!(normalize_lang("fr"), "en");
        assert_eq!(normalize_lang(""), "en");
    }
}
