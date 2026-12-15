use serde::{Deserialize, Serialize};

/// OpenCloud / ownCloud / WebDAV / TUS protocol constants.
pub mod headers {
    pub const DAV: &str = "dav";
    pub const DEPTH: &str = "depth";
    pub const DESTINATION: &str = "destination";
    pub const OVERWRITE: &str = "overwrite";
    pub const ACCEPT_RANGES: &str = "accept-ranges";
    pub const CONTENT_RANGE: &str = "content-range";

    pub const OC_FILEID: &str = "oc-fileid";
    pub const OC_ETAG: &str = "oc-etag";
    pub const OC_CHECKSUM: &str = "oc-checksum";
    pub const OC_TOTAL_LENGTH: &str = "oc-total-length";
    pub const X_OC_MTIME: &str = "x-oc-mtime";

    pub const TUS_RESUMABLE: &str = "tus-resumable";
    pub const TUS_VERSION: &str = "tus-version";
    pub const TUS_EXTENSION: &str = "tus-extension";
    pub const TUS_MAX_SIZE: &str = "tus-max-size";
    pub const UPLOAD_OFFSET: &str = "upload-offset";
    pub const UPLOAD_LENGTH: &str = "upload-length";
    pub const UPLOAD_METADATA: &str = "upload-metadata";
}

pub const TUS_PROTOCOL_VERSION: &str = "1.0.0";
pub const TUS_EXTENSIONS: &str = "creation,termination";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusPhpResponse {
    pub installed: bool,
    pub maintenance: bool,
    pub needs_db_upgrade: bool,
    pub version: String,
    pub versionstring: String,
    pub edition: String,
    pub productname: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TusCapability {
    #[serde(rename = "tus_support")]
    pub tus_support: TusSupportInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TusSupportInfo {
    pub version: String,
    pub resumable: String,
    pub extension: String,
    pub max_chunk_size: u64,
    pub http_method_override: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcsCapabilitiesPayload {
    pub ocs: OcsEnvelope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcsEnvelope {
    pub meta: OcsMeta,
    pub data: OcsData,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcsMeta {
    pub status: String,
    pub statuscode: u16,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcsData {
    pub version: OcsVersion,
    pub capabilities: OcsCapabilities,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcsVersion {
    pub major: u32,
    pub minor: u32,
    pub micro: u32,
    pub string: String,
    pub edition: String,
    pub product: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcsCapabilities {
    pub files: FilesCapability,
    pub dav: DavCapability,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilesCapability {
    pub bigfilechunking: bool,
    pub versioning: bool,
    pub tus_support: TusSupportInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DavCapability {
    pub chunking: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcsUserPayload {
    pub ocs: OcsUserEnvelope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcsUserEnvelope {
    pub meta: OcsMeta,
    pub data: OcsUserData,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcsUserData {
    pub id: String,
    #[serde(rename = "display-name")]
    pub display_name: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveListResponse {
    pub value: Vec<DriveItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveItem {
    pub id: String,
    pub name: String,
    pub drive_type: String,
    pub root: DriveRoot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveRoot {
    pub id: String,
    pub web_dav_url: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_php_serializes_expected_fields() {
        let status = StatusPhpResponse {
            installed: true,
            maintenance: false,
            needs_db_upgrade: false,
            version: "0.2.0".to_string(),
            versionstring: "0.2.0".to_string(),
            edition: "Community".to_string(),
            productname: "Mokka Barista".to_string(),
        };
        let v = serde_json::to_value(&status).unwrap();
        assert_eq!(v["installed"], true);
        assert_eq!(v["productname"], "Mokka Barista");
    }
}
