use axum::{Extension, Json, extract::State, http::StatusCode, response::IntoResponse};
use mokkabarista_core::protocol::{
    DavCapability, DriveItem, DriveListResponse, DriveRoot, FilesCapability, OcsCapabilities,
    OcsCapabilitiesPayload, OcsData, OcsEnvelope, OcsMeta, OcsUserData, OcsUserEnvelope,
    OcsUserPayload, OcsVersion, StatusPhpResponse, TUS_EXTENSIONS, TUS_PROTOCOL_VERSION,
    TusSupportInfo,
};

use crate::{AppState, auth::AuthContext};

pub async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, "ok")
}

pub async fn status_php() -> impl IntoResponse {
    let version = env!("CARGO_PKG_VERSION").to_string();
    Json(StatusPhpResponse {
        installed: true,
        maintenance: false,
        needs_db_upgrade: false,
        version: version.clone(),
        versionstring: version,
        edition: "Community".to_string(),
        productname: "Mokka Barista".to_string(),
    })
}

pub async fn capabilities(State(state): State<AppState>) -> impl IntoResponse {
    let version = env!("CARGO_PKG_VERSION").to_string();
    Json(OcsCapabilitiesPayload {
        ocs: OcsEnvelope {
            meta: OcsMeta {
                status: "ok".to_string(),
                statuscode: 100,
                message: "OK".to_string(),
            },
            data: OcsData {
                version: OcsVersion {
                    major: 0,
                    minor: 2,
                    micro: 0,
                    string: version,
                    edition: "Community".to_string(),
                    product: "Mokka Barista".to_string(),
                },
                capabilities: OcsCapabilities {
                    files: FilesCapability {
                        bigfilechunking: true,
                        versioning: false,
                        tus_support: TusSupportInfo {
                            version: TUS_PROTOCOL_VERSION.to_string(),
                            resumable: TUS_PROTOCOL_VERSION.to_string(),
                            extension: TUS_EXTENSIONS.to_string(),
                            max_chunk_size: state.config.tus_max_size,
                            http_method_override: String::new(),
                        },
                    },
                    dav: DavCapability {
                        chunking: "1.0".to_string(),
                    },
                },
            },
        },
    })
}

pub async fn ocs_user(Extension(auth): Extension<AuthContext>) -> impl IntoResponse {
    let user = auth.username;
    Json(OcsUserPayload {
        ocs: OcsUserEnvelope {
            meta: OcsMeta {
                status: "ok".to_string(),
                statuscode: 100,
                message: "OK".to_string(),
            },
            data: OcsUserData {
                id: user.clone(),
                display_name: user.clone(),
                email: format!("{user}@mokkabarista.local"),
            },
        },
    })
}

pub async fn graph_me_drives(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> impl IntoResponse {
    let user = &auth.username;
    let mut drives = vec![DriveItem {
        id: "personal".to_string(),
        name: "Personal".to_string(),
        drive_type: "personal".to_string(),
        root: DriveRoot {
            id: "root".to_string(),
            web_dav_url: format!("/remote.php/dav/files/{user}"),
        },
    }];
    if let Ok(spaces) = state
        .storage
        .list_spaces_for_user(&auth.user_id, auth.role)
    {
        for sp in spaces {
            drives.push(DriveItem {
                id: sp.id,
                name: sp.name,
                drive_type: "project".to_string(),
                root: DriveRoot {
                    id: sp.root_id,
                    web_dav_url: format!("/remote.php/dav/files/{user}{}", sp.root_path),
                },
            });
        }
    }
    Json(DriveListResponse { value: drives })
}
