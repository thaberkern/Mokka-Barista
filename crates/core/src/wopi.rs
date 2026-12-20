use serde::{Deserialize, Serialize};

pub mod headers {
    pub const X_WOPI_OVERRIDE: &str = "x-wopi-override";
    pub const X_WOPI_LOCK: &str = "x-wopi-lock";
    pub const X_WOPI_OLD_LOCK: &str = "x-wopi-oldlock";
    pub const X_WOPI_ITEM_VERSION: &str = "x-wopi-itemversion";
    pub const X_WOPI_LOCK_FAILURE_REASON: &str = "x-wopi-lockfailurereason";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WopiOverride {
    Lock,
    Unlock,
    RefreshLock,
    GetLock,
    UnlockAndRelock,
}

impl WopiOverride {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "LOCK" => Some(Self::Lock),
            "UNLOCK" => Some(Self::Unlock),
            "REFRESH_LOCK" => Some(Self::RefreshLock),
            "GET_LOCK" => Some(Self::GetLock),
            "UNLOCK_AND_RELOCK" => Some(Self::UnlockAndRelock),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_snake_case)]
pub struct CheckFileInfoResponse {
    pub BaseFileName: String,
    pub OwnerId: String,
    pub Size: u64,
    pub UserId: String,
    pub UserFriendlyName: String,
    pub Version: String,
    pub UserCanWrite: bool,
    pub SupportsLocks: bool,
    pub SupportsGetLock: bool,
    pub SupportsUpdate: bool,
    /// Origin of the page embedding the editor; Collabora only sends
    /// postMessage events (e.g. `UI_Close`) to this origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub PostMessageOrigin: Option<String>,
    /// Show a close button in the editor that sends `UI_Close` to the host page.
    #[serde(default)]
    pub ClosePostMessage: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WopiSessionResponse {
    pub action_url: String,
    pub access_token: String,
    pub access_token_ttl: i64,
}

pub fn office_mime_type(ext: &str) -> Option<&'static str> {
    match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
        "odt" => Some("application/vnd.oasis.opendocument.text"),
        "ods" => Some("application/vnd.oasis.opendocument.spreadsheet"),
        "odp" => Some("application/vnd.oasis.opendocument.presentation"),
        "odg" => Some("application/vnd.oasis.opendocument.graphics"),
        "docx" => Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        "xlsx" => Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        "pptx" => Some("application/vnd.openxmlformats-officedocument.presentationml.presentation"),
        "doc" => Some("application/msword"),
        "xls" => Some("application/vnd.ms-excel"),
        "ppt" => Some("application/vnd.ms-powerpoint"),
        "rtf" => Some("application/rtf"),
        "csv" => Some("text/csv"),
        _ => None,
    }
}

pub fn is_supported_office_file(path: &str) -> bool {
    path.rsplit('.')
        .next()
        .and_then(office_mime_type)
        .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_office_extensions_and_overrides() {
        assert!(is_supported_office_file("/docs/report.docx"));
        assert!(is_supported_office_file("/docs/budget.ods"));
        assert!(!is_supported_office_file("/docs/photo.png"));
        assert_eq!(WopiOverride::parse("LOCK"), Some(WopiOverride::Lock));
        assert_eq!(
            WopiOverride::parse("REFRESH_LOCK"),
            Some(WopiOverride::RefreshLock)
        );
    }
}
