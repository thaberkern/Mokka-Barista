pub mod admin;
pub mod auth;
pub mod cli;
pub mod config;
pub mod events;
pub mod files;
pub mod health;
pub mod image_meta;
pub mod mcp;
pub mod notes;
pub mod ocs;
pub mod photos;
pub mod shares;
pub mod storage;
pub mod tasks;
pub mod tus;
pub mod webdav;
pub mod wopi;

use axum::{
    Router,
    middleware,
    routing::{any, delete, get, head, options, patch, post, put},
};

use crate::{config::Config, events::EventDispatcher, storage::Storage};

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub storage: Storage,
    pub events: EventDispatcher,
}

/// Largest body of a single TUS `PATCH`.
pub const TUS_MAX_CHUNK: usize = 256 * 1024 * 1024;

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(ocs::healthz))
        .route("/status.php", get(ocs::status_php))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route("/ocs/v1.php/cloud/capabilities", get(ocs::capabilities))
        .route("/ocs/v2.php/cloud/capabilities", get(ocs::capabilities))
        .route("/ocs/v1.php/cloud/user", get(ocs::ocs_user))
        .route("/ocs/v2.php/cloud/user", get(ocs::ocs_user))
        .route("/graph/v1.0/me/drives", get(ocs::graph_me_drives))
        .route("/api/me", get(shares::get_me))
        .route("/api/apps", get(shares::list_my_apps))
        .route(
            "/mcp",
            post(mcp::mcp_post)
                .get(mcp::mcp_get)
                .delete(mcp::mcp_delete)
                .layer(axum::extract::DefaultBodyLimit::max(4 * 1024 * 1024)),
        )
        .route("/api/tokens", get(mcp::list_tokens).post(mcp::create_token))
        .route("/api/tokens/{token_id}", delete(mcp::delete_token))
        .route("/api/mcp/audit", get(mcp::list_my_audit))
        .route("/api/admin/mcp/audit", get(mcp::list_admin_audit))
        .route("/api/tasks", get(tasks::list_tasks).post(tasks::create_task))
        .route("/api/tasks/tags", get(tasks::list_tags))
        .route(
            "/api/tasks/lists",
            get(tasks::get_lists).post(tasks::create_list),
        )
        .route(
            "/api/tasks/lists/{list_id}",
            patch(tasks::update_list).delete(tasks::delete_list),
        )
        .route(
            "/api/tasks/lists/{list_id}/shares",
            get(tasks::get_list_shares).post(tasks::create_list_share),
        )
        .route(
            "/api/tasks/lists/{list_id}/shares/{share_id}",
            delete(tasks::delete_list_share),
        )
        .route(
            "/api/tasks/lists/{list_id}/assignees",
            get(tasks::get_list_assignees),
        )
        .route(
            "/api/tasks/{task_id}",
            patch(tasks::update_task).delete(tasks::delete_task),
        )
        .route("/api/notes", get(notes::list_notes).post(notes::create_note))
        .route(
            "/api/notes/folders",
            get(notes::get_folders).post(notes::create_folder),
        )
        .route(
            "/api/notes/folders/{folder_id}",
            patch(notes::update_folder).delete(notes::delete_folder),
        )
        .route(
            "/api/notes/folders/{folder_id}/shares",
            get(notes::get_folder_shares).post(notes::create_folder_share),
        )
        .route(
            "/api/notes/folders/{folder_id}/shares/{share_id}",
            delete(notes::delete_folder_share),
        )
        .route("/api/notes/trash/empty", post(notes::empty_notes_trash))
        .route("/api/notes/assets/{asset_id}", get(notes::get_asset))
        .route(
            "/api/notes/{note_id}",
            get(notes::get_note)
                .put(notes::update_note)
                .delete(notes::trash_note),
        )
        .route("/api/notes/{note_id}/restore", post(notes::restore_note))
        .route("/api/notes/{note_id}/purge", delete(notes::purge_note))
        .route(
            "/api/notes/{note_id}/export-drive",
            post(notes::export_note_to_drive),
        )
        .route(
            "/api/notes/{note_id}/assets",
            post(notes::upload_asset)
                .layer(axum::extract::DefaultBodyLimit::max(notes::MAX_NOTE_ASSET_BYTES + 4096)),
        )
        .route(
            "/api/notes/{note_id}/shares",
            get(notes::get_note_shares).post(notes::create_note_share),
        )
        .route(
            "/api/notes/{note_id}/shares/{share_id}",
            delete(notes::delete_note_share),
        )
        .route("/api/me/lang", patch(shares::update_my_lang))
        .route("/api/me/usage", get(files::usage))
        .route("/api/trash", get(files::list_trash).post(files::trash_paths).delete(files::empty))
        .route("/api/trash/{id}", delete(files::purge))
        .route("/api/trash/{id}/restore", post(files::restore))
        .route("/api/zip", post(files::zip_download))
        .route("/api/image-meta", get(files::image_meta))
        .route("/api/photos", get(photos::get_photos))
        .route("/api/photos/timeline", get(photos::get_timeline))
        .route("/api/me/profile", patch(shares::update_my_profile))
        .route("/api/me/password", post(shares::change_my_password))
        .route(
            "/api/me/avatar",
            post(shares::upload_my_avatar).delete(shares::delete_my_avatar),
        )
        .route("/api/me/avatar/{user_id}", get(shares::get_avatar))
        .route(
            "/api/spaces",
            get(shares::list_spaces).post(shares::create_space),
        )
        .route("/api/access/filter", post(shares::filter_accessible_nodes))
        .route("/api/access/{node_id}", get(shares::check_access_single))
        .route("/api/share-targets", get(shares::list_share_targets))
        .route("/api/shares", get(shares::list_all_shared))
        .route(
            "/api/shares/{node_id}",
            get(shares::list_shares).post(shares::create_share),
        )
        .route("/api/shares/{node_id}/{share_id}", delete(shares::delete_share))
        .route("/api/favorites", get(shares::list_favorites))
        .route(
            "/api/favorites/{node_id}",
            post(shares::add_favorite).delete(shares::remove_favorite),
        )
        .route(
            "/api/admin/users",
            get(admin::list_users).post(admin::create_user),
        )
        .route("/api/admin/users/{id}", patch(admin::update_user).delete(admin::delete_user))
        .route("/api/admin/overview", get(admin::overview))
        .route("/api/admin/health", get(health::get_health))
        .route("/api/admin/health/retry-index", post(health::retry_index))
        .route(
            "/api/admin/health/cleanup-uploads",
            post(health::cleanup_uploads),
        )
        .route("/api/admin/health/rebuild-index", post(health::rebuild_index))
        .route(
            "/api/admin/health/rebuild-visual",
            post(health::rebuild_visual),
        )
        .route("/api/admin/users/{id}/password", post(admin::reset_password))
        .route(
            "/api/admin/groups",
            get(admin::list_groups).post(admin::create_group),
        )
        .route(
            "/api/admin/groups/{group_id}",
            patch(admin::rename_group).delete(admin::delete_group),
        )
        .route(
            "/api/admin/groups/{group_id}/members",
            post(admin::add_group_member),
        )
        .route(
            "/api/admin/groups/{group_id}/members/{user_id}",
            delete(admin::remove_group_member),
        )
        .route(
            "/api/admin/groups/{group_id}/apps/{app_id}",
            put(admin::set_group_app),
        )
        .route(
            "/api/admin/apps",
            get(admin::list_apps).post(admin::create_app),
        )
        .route(
            "/api/admin/apps/{app_id}",
            patch(admin::update_app).delete(admin::delete_app),
        )
        .route("/api/wopi/session/{file_id}", post(wopi::create_wopi_session))
        .route(
            "/wopi/files/{file_id}",
            get(wopi::check_file_info).post(wopi::file_lock_op),
        )
        .route(
            "/wopi/files/{file_id}/contents",
            get(wopi::get_file).post(wopi::put_file),
        )
        .route("/dav", any(webdav::handle_dav))
        .route("/dav/", any(webdav::handle_dav))
        .route("/dav/{*path}", any(webdav::handle_dav))
        .route("/remote.php/dav/files/{user}", any(webdav::handle_dav))
        .route("/remote.php/dav/files/{user}/", any(webdav::handle_dav))
        .route("/remote.php/dav/files/{user}/{*path}", any(webdav::handle_dav))
        .route(
            "/remote.php/dav/uploads/{user}/{upload_id}",
            any(webdav::handle_oc_uploads),
        )
        .route(
            "/remote.php/dav/uploads/{user}/{upload_id}/{item}",
            any(webdav::handle_oc_uploads),
        )
        .route("/tus", options(tus::tus_options).post(tus::tus_create))
        .route(
            "/tus/{id}",
            head(tus::tus_head)
                .patch(tus::tus_patch)
                .delete(tus::tus_delete)
                // One PATCH carries a whole chunk; axum's default of 2 MB is
                // far below what web and desktop clients send.
                .layer(axum::extract::DefaultBodyLimit::max(TUS_MAX_CHUNK)),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_auth,
        ))
        .with_state(state)
}
