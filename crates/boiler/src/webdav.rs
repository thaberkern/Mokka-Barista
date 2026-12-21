use axum::{
    body::{Body, Bytes},
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, Method, Request, StatusCode, header},
    response::{IntoResponse, Response},
};
use mokkabarista_core::{
    dav_path,
    events::JobEvent,
    model::{NodeKind, NodeMetadata},
    protocol::headers,
};
use quick_xml::escape::escape;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::{AppState, auth::AuthContext, storage::StorageError};

pub async fn handle_dav(State(state): State<AppState>, req: Request<axum::body::Body>) -> Response {
    let method = req.method().clone();
    let uri_path = req.uri().path().to_string();
    let req_headers = req.headers().clone();
    let auth_ctx = req.extensions().get::<AuthContext>().cloned();
    if let Some(ref auth) = auth_ctx {
        if let Err(resp) = crate::auth::require_app(&state, auth, "drive") {
            return resp;
        }
    }

    let (mount_prefix, raw_rel_path) = split_dav_mount(&uri_path);
    let rel_path = match dav_path::decode_path(&raw_rel_path) {
        Ok(p) => p,
        Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    };
    // The trash is managed through /api/trash only.
    if crate::storage::normalize_path(&rel_path).is_ok_and(|p| crate::storage::is_trash_path(&p)) {
        return StatusCode::NOT_FOUND.into_response();
    }

    match method.as_str() {
        "OPTIONS" => {
            let mut res = StatusCode::NO_CONTENT.into_response();
            res.headers_mut()
                .insert(headers::DAV, HeaderValue::from_static("1, 2"));
            res.headers_mut().insert(
                header::ALLOW,
                HeaderValue::from_static(
                    "OPTIONS, PROPFIND, GET, HEAD, PUT, MKCOL, DELETE, MOVE, COPY",
                ),
            );
            res
        }
        "PROPFIND" => handle_propfind(&state, &mount_prefix, &rel_path, &req_headers, auth_ctx.as_ref()),
        "GET" | "HEAD" => handle_get(
            &state,
            &rel_path,
            &req_headers,
            auth_ctx.as_ref(),
            method == Method::HEAD,
        )
        .await,
        "MKCOL" => handle_mkcol(&state, &rel_path, auth_ctx.as_ref()),
        "PUT" => {
            let body_bytes = match axum::body::to_bytes(
                req.into_body(),
                state.config.tus_max_size as usize,
            )
            .await
            {
                Ok(b) => b,
                Err(_) => return (StatusCode::PAYLOAD_TOO_LARGE, "Body too large").into_response(),
            };
            handle_put(&state, &rel_path, &req_headers, auth_ctx.as_ref(), body_bytes)
        }
        "DELETE" => handle_delete(&state, &rel_path, &req_headers, auth_ctx.as_ref()),
        "MOVE" => handle_move_or_copy(&state, &mount_prefix, &rel_path, &req_headers, auth_ctx.as_ref(), true),
        "COPY" => handle_move_or_copy(&state, &mount_prefix, &rel_path, &req_headers, auth_ctx.as_ref(), false),
        _ => (StatusCode::METHOD_NOT_ALLOWED, "Method not allowed").into_response(),
    }
}

pub async fn handle_oc_uploads(
    State(state): State<AppState>,
    Path(params): Path<Vec<(String, String)>>,
    req: Request<axum::body::Body>,
) -> Response {
    let method = req.method().clone();
    let req_headers = req.headers().clone();

    let user = params
        .iter()
        .find(|(k, _)| k == "user")
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    let upload_id = params
        .iter()
        .find(|(k, _)| k == "upload_id")
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    let item = params
        .iter()
        .find(|(k, _)| k == "item")
        .map(|(_, v)| v.as_str());

    match (method.as_str(), item) {
        ("MKCOL", None) => match state.storage.create_oc_upload(user, upload_id) {
            Ok(()) => StatusCode::CREATED.into_response(),
            Err(StorageError::AlreadyExists(_)) => {
                (StatusCode::METHOD_NOT_ALLOWED, "Upload already exists").into_response()
            }
            Err(e) => map_storage_error(e),
        },
        ("PUT", Some(chunk_name)) => {
            let body_bytes = match axum::body::to_bytes(
                req.into_body(),
                state.config.tus_max_size as usize,
            )
            .await
            {
                Ok(b) => b,
                Err(_) => return (StatusCode::PAYLOAD_TOO_LARGE, "Chunk too large").into_response(),
            };
            match state
                .storage
                .put_oc_chunk(user, upload_id, chunk_name, &body_bytes)
            {
                Ok(()) => StatusCode::CREATED.into_response(),
                Err(e) => map_storage_error(e),
            }
        }
        ("MOVE", Some(".file")) => {
            let Some(raw_dest) = req_headers
                .get(headers::DESTINATION)
                .and_then(|v| v.to_str().ok())
            else {
                return (StatusCode::BAD_REQUEST, "Missing Destination header").into_response();
            };
            let mount_prefix = format!("/remote.php/dav/files/{user}");
            let Some(target_path) = parse_destination(raw_dest, &mount_prefix) else {
                return (StatusCode::BAD_REQUEST, "Invalid Destination header").into_response();
            };
            let mtime = parse_oc_mtime(&req_headers);
            let content_type = req_headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok());

            match state.storage.assemble_oc_upload(
                user,
                upload_id,
                &target_path,
                content_type,
                mtime,
            ) {
                Ok((node, created)) => {
                    state.events.emit(JobEvent::FileUpserted {
                        node_id: node.id.clone(),
                        path: node.path.clone(),
                        content_type: node.content_type.clone(),
                        size: node.size,
                        etag: node.etag.clone(),
                    });
                    let status = if created {
                        StatusCode::CREATED
                    } else {
                        StatusCode::NO_CONTENT
                    };
                    let mut res = status.into_response();
                    apply_node_headers(res.headers_mut(), &node);
                    res
                }
                Err(e) => map_storage_error(e),
            }
        }
        ("DELETE", None) => match state.storage.delete_oc_upload(user, upload_id) {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(e) => map_storage_error(e),
        },
        _ => (StatusCode::METHOD_NOT_ALLOWED, "Method not allowed").into_response(),
    }
}

fn handle_propfind(
    state: &AppState,
    mount_prefix: &str,
    rel_path: &str,
    req_headers: &HeaderMap,
    auth_ctx: Option<&AuthContext>,
) -> Response {
    let depth = req_headers
        .get(headers::DEPTH)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("1");

    let node = match state.storage.get_node(rel_path) {
        Ok(n) => n,
        Err(e) => return map_storage_error(e),
    };
    if rel_path != "/" {
        if let Some(auth) = auth_ctx {
            match state
                .storage
                .check_node_access(&node.id, &auth.user_id, auth.role, false)
            {
                Ok(true) => {}
                Ok(false) => return (StatusCode::FORBIDDEN, "Access denied").into_response(),
                Err(e) => return map_storage_error(e),
            }
        }
    }

    let mut nodes = vec![node.clone()];
    if depth != "0" && node.kind == NodeKind::Directory {
        match state.storage.list_children(rel_path) {
            Ok(children) => {
                for child in children {
                    if rel_path == "/" && child.path == "/spaces" {
                        continue;
                    }
                    if let Some(auth) = auth_ctx {
                        if let Ok(false) = state.storage.check_node_access(
                            &child.id,
                            &auth.user_id,
                            auth.role,
                            false,
                        ) {
                            continue;
                        }
                    }
                    nodes.push(child);
                }
            }
            Err(e) => return map_storage_error(e),
        }
    }

    let xml = build_multistatus_xml(mount_prefix, &nodes);
    let mut res = (StatusCode::MULTI_STATUS, xml).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    res
}

async fn handle_get(
    state: &AppState,
    rel_path: &str,
    req_headers: &HeaderMap,
    auth_ctx: Option<&AuthContext>,
    head_only: bool,
) -> Response {
    let node = match state.storage.get_node(rel_path) {
        Ok(n) => n,
        Err(e) => return map_storage_error(e),
    };
    if let Some(auth) = auth_ctx {
        match state
            .storage
            .check_node_access(&node.id, &auth.user_id, auth.role, false)
        {
            Ok(true) => {}
            Ok(false) => return (StatusCode::FORBIDDEN, "Access denied").into_response(),
            Err(e) => return map_storage_error(e),
        }
    }
    if node.kind == NodeKind::Directory {
        return (StatusCode::METHOD_NOT_ALLOWED, "Cannot GET directory").into_response();
    }

    let blob_path = state.storage.blob_path(&node.id);
    let meta = match tokio::fs::metadata(&blob_path).await {
        Ok(m) => m,
        Err(e) => return map_storage_error(StorageError::Io(e)),
    };
    let total_len = meta.len() as usize;

    if let Some(range_hdr) = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        match parse_byte_range(range_hdr, total_len) {
            Some((start, end)) => {
                let slice_len = end - start + 1;
                let mut res = if head_only {
                    StatusCode::PARTIAL_CONTENT.into_response()
                } else {
                    let mut file = match tokio::fs::File::open(&blob_path).await {
                        Ok(f) => f,
                        Err(e) => return map_storage_error(StorageError::Io(e)),
                    };
                    if let Err(e) = file.seek(std::io::SeekFrom::Start(start as u64)).await {
                        return map_storage_error(StorageError::Io(e));
                    }
                    let stream = ReaderStream::new(file.take(slice_len as u64));
                    (StatusCode::PARTIAL_CONTENT, Body::from_stream(stream)).into_response()
                };
                apply_node_headers(res.headers_mut(), &node);
                res.headers_mut()
                    .insert(headers::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                if let Ok(cr) = HeaderValue::from_str(&format!("bytes {start}-{end}/{total_len}")) {
                    res.headers_mut().insert(headers::CONTENT_RANGE, cr);
                }
                if let Ok(ct) = HeaderValue::from_str(&node.content_type) {
                    res.headers_mut().insert(header::CONTENT_TYPE, ct);
                }
                if let Ok(len) = HeaderValue::from_str(&slice_len.to_string()) {
                    res.headers_mut().insert(header::CONTENT_LENGTH, len);
                }
                return res;
            }
            None => {
                let mut res = (StatusCode::RANGE_NOT_SATISFIABLE, "Invalid Range").into_response();
                if let Ok(cr) = HeaderValue::from_str(&format!("bytes */{total_len}")) {
                    res.headers_mut().insert(headers::CONTENT_RANGE, cr);
                }
                return res;
            }
        }
    }

    let mut res = if head_only {
        StatusCode::OK.into_response()
    } else {
        let file = match tokio::fs::File::open(&blob_path).await {
            Ok(f) => f,
            Err(e) => return map_storage_error(StorageError::Io(e)),
        };
        let stream = ReaderStream::new(file);
        (StatusCode::OK, Body::from_stream(stream)).into_response()
    };

    apply_node_headers(res.headers_mut(), &node);
    res.headers_mut()
        .insert(headers::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if let Ok(ct) = HeaderValue::from_str(&node.content_type) {
        res.headers_mut().insert(header::CONTENT_TYPE, ct);
    }
    if let Ok(len) = HeaderValue::from_str(&total_len.to_string()) {
        res.headers_mut().insert(header::CONTENT_LENGTH, len);
    }
    res
}

fn handle_mkcol(state: &AppState, rel_path: &str, auth_ctx: Option<&AuthContext>) -> Response {
    let owner_id = auth_ctx.map(|a| a.user_id.as_str()).unwrap_or("admin");
    if let Some(auth) = auth_ctx {
        let parent_path = parent_of(rel_path);
        if parent_path != "/" {
            if let Ok(parent) = state.storage.get_node(&parent_path) {
                if let Ok(false) = state.storage.check_node_access(
                    &parent.id,
                    &auth.user_id,
                    auth.role,
                    true,
                ) {
                    return (StatusCode::FORBIDDEN, "Access denied").into_response();
                }
            }
        }
    }
    match state.storage.create_dir_owned(rel_path, owner_id) {
        Ok(node) => {
            let mut res = StatusCode::CREATED.into_response();
            apply_node_headers(res.headers_mut(), &node);
            res
        }
        Err(StorageError::AlreadyExists(_)) => {
            (StatusCode::METHOD_NOT_ALLOWED, "Directory already exists").into_response()
        }
        Err(e) => map_storage_error(e),
    }
}

fn handle_put(
    state: &AppState,
    rel_path: &str,
    req_headers: &HeaderMap,
    auth_ctx: Option<&AuthContext>,
    body: Bytes,
) -> Response {
    if let Some(auth) = auth_ctx {
        if let Ok(existing) = state.storage.get_node(rel_path) {
            if let Ok(false) = state.storage.check_node_access(
                &existing.id,
                &auth.user_id,
                auth.role,
                true,
            ) {
                return (StatusCode::FORBIDDEN, "Write access denied").into_response();
            }
        } else {
            let parent_path = parent_of(rel_path);
            if parent_path != "/" {
                if let Ok(parent) = state.storage.get_node(&parent_path) {
                    if let Ok(false) = state.storage.check_node_access(
                        &parent.id,
                        &auth.user_id,
                        auth.role,
                        true,
                    ) {
                        return (StatusCode::FORBIDDEN, "Write access denied").into_response();
                    }
                }
            }
        }
    }

    if let Some(resp) = check_etag_preconditions(state, rel_path, req_headers) {
        return resp;
    }

    let content_type = req_headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());
    let mtime = parse_oc_mtime(req_headers);
    let owner_id = auth_ctx.map(|a| a.user_id.as_str()).unwrap_or("admin");

    match state
        .storage
        .put_file_owned(rel_path, &body, content_type, mtime, owner_id)
    {
        Ok((node, created)) => {
            state.events.emit(JobEvent::FileUpserted {
                node_id: node.id.clone(),
                path: node.path.clone(),
                content_type: node.content_type.clone(),
                size: node.size,
                etag: node.etag.clone(),
            });
            let status = if created {
                StatusCode::CREATED
            } else {
                StatusCode::NO_CONTENT
            };
            let mut res = status.into_response();
            apply_node_headers(res.headers_mut(), &node);
            res
        }
        Err(e) => map_storage_error(e),
    }
}

fn handle_delete(
    state: &AppState,
    rel_path: &str,
    req_headers: &HeaderMap,
    auth_ctx: Option<&AuthContext>,
) -> Response {
    if let Some(auth) = auth_ctx {
        if let Ok(existing) = state.storage.get_node(rel_path) {
            if let Ok(false) = state.storage.check_node_access(
                &existing.id,
                &auth.user_id,
                auth.role,
                true,
            ) {
                return (StatusCode::FORBIDDEN, "Write access denied").into_response();
            }
        }
    }
    if let Some(resp) = check_etag_preconditions(state, rel_path, req_headers) {
        return resp;
    }

    match state.storage.delete_node(rel_path) {
        Ok(deleted) => {
            state.events.emit(JobEvent::FileDeleted {
                node_id: deleted.id,
                path: deleted.path,
            });
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => map_storage_error(e),
    }
}

fn handle_move_or_copy(
    state: &AppState,
    mount_prefix: &str,
    rel_path: &str,
    req_headers: &HeaderMap,
    auth_ctx: Option<&AuthContext>,
    is_move: bool,
) -> Response {
    if let Some(auth) = auth_ctx {
        if let Ok(src_node) = state.storage.get_node(rel_path) {
            if let Ok(false) = state.storage.check_node_access(
                &src_node.id,
                &auth.user_id,
                auth.role,
                is_move,
            ) {
                return (StatusCode::FORBIDDEN, "Access denied").into_response();
            }
        }
    }
    let Some(raw_dest) = req_headers
        .get(headers::DESTINATION)
        .and_then(|v| v.to_str().ok())
    else {
        return (StatusCode::BAD_REQUEST, "Missing Destination header").into_response();
    };

    let Some(dest_rel) = parse_destination(raw_dest, mount_prefix) else {
        return (StatusCode::BAD_REQUEST, "Invalid Destination header").into_response();
    };
    // The destination needs write access too: the node it replaces, or the
    // folder it is created in.
    if let Some(auth) = auth_ctx {
        match state.storage.can_write_target(&dest_rel, &auth.user_id, auth.role) {
            Ok(true) => {}
            Ok(false) => return (StatusCode::FORBIDDEN, "Access denied on destination").into_response(),
            Err(e) => return map_storage_error(e),
        }
    }
    let overwrite = req_headers
        .get(headers::OVERWRITE)
        .and_then(|v| v.to_str().ok())
        .map(|v| !v.eq_ignore_ascii_case("F"))
        .unwrap_or(true);

    let result = if is_move {
        state.storage.move_node(rel_path, &dest_rel, overwrite)
    } else {
        state.storage.copy_node(rel_path, &dest_rel, overwrite)
    };

    match result {
        Ok((node, created)) => {
            if is_move {
                state.events.emit(JobEvent::NodeMoved {
                    node_id: node.id.clone(),
                    old_path: rel_path.to_string(),
                    new_path: node.path.clone(),
                });
            } else if node.kind == NodeKind::File {
                state.events.emit(JobEvent::FileUpserted {
                    node_id: node.id.clone(),
                    path: node.path.clone(),
                    content_type: node.content_type.clone(),
                    size: node.size,
                    etag: node.etag.clone(),
                });
            }
            let status = if created {
                StatusCode::CREATED
            } else {
                StatusCode::NO_CONTENT
            };
            let mut res = status.into_response();
            apply_node_headers(res.headers_mut(), &node);
            res
        }
        Err(e) => map_storage_error(e),
    }
}

fn check_etag_preconditions(
    state: &AppState,
    rel_path: &str,
    req_headers: &HeaderMap,
) -> Option<Response> {
    let existing = state.storage.get_node(rel_path).ok();

    if let Some(if_match) = req_headers
        .get(header::IF_MATCH)
        .and_then(|v| v.to_str().ok())
    {
        let matched = match &existing {
            Some(node) => if_match == "*" || if_match == node.etag,
            None => false,
        };
        if !matched {
            return Some((StatusCode::PRECONDITION_FAILED, "If-Match failed").into_response());
        }
    }

    if let Some(if_none_match) = req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(node) = &existing {
            if if_none_match == "*" || if_none_match == node.etag {
                return Some(
                    (StatusCode::PRECONDITION_FAILED, "If-None-Match failed").into_response(),
                );
            }
        }
    }

    None
}

fn parse_oc_mtime(req_headers: &HeaderMap) -> Option<i64> {
    req_headers
        .get(headers::X_OC_MTIME)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<i64>().ok())
}

fn parent_of(rel_path: &str) -> String {
    match rel_path.trim_end_matches('/').rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(idx) => rel_path[..idx].to_string(),
    }
}

fn parse_byte_range(header_val: &str, total_len: usize) -> Option<(usize, usize)> {
    if total_len == 0 {
        return None;
    }
    let spec = header_val.strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start_str, end_str) = spec.split_once('-')?;
    if start_str.is_empty() {
        let suffix: usize = end_str.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total_len.saturating_sub(suffix);
        return Some((start, total_len - 1));
    }
    let start: usize = start_str.parse().ok()?;
    if start >= total_len {
        return None;
    }
    let end = if end_str.is_empty() {
        total_len - 1
    } else {
        let e: usize = end_str.parse().ok()?;
        if e < start {
            return None;
        }
        e.min(total_len - 1)
    };
    Some((start, end))
}

fn split_dav_mount(uri_path: &str) -> (String, String) {
    if let Some(rest) = uri_path.strip_prefix("/remote.php/dav/files/") {
        if let Some((user, tail)) = rest.split_once('/') {
            return (format!("/remote.php/dav/files/{user}"), format!("/{tail}"));
        }
        return (format!("/remote.php/dav/files/{rest}"), "/".to_string());
    }
    if let Some(rest) = uri_path.strip_prefix("/dav") {
        let rel = if rest.is_empty() { "/" } else { rest };
        return ("/dav".to_string(), rel.to_string());
    }
    ("/dav".to_string(), uri_path.to_string())
}

/// Extracts the decoded mount-relative path from a `Destination` header
/// (absolute URL or absolute path, percent-encoded). `None` if it does not
/// decode to a valid path.
fn parse_destination(raw_dest: &str, mount_prefix: &str) -> Option<String> {
    let path_part = if let Some(idx) = raw_dest.find("://") {
        let after_scheme = &raw_dest[idx + 3..];
        match after_scheme.find('/') {
            Some(slash) => &after_scheme[slash..],
            None => "/",
        }
    } else {
        raw_dest
    };

    let raw_rel = if let Some(stripped) = path_part.strip_prefix(mount_prefix) {
        if stripped.is_empty() {
            "/".to_string()
        } else {
            stripped.to_string()
        }
    } else {
        let (_, rel) = split_dav_mount(path_part);
        rel
    };
    dav_path::decode_path(&raw_rel)
        .ok()
        .filter(|p| !crate::storage::normalize_path(p).is_ok_and(|n| crate::storage::is_trash_path(&n)))
}

fn build_multistatus_xml(mount_prefix: &str, nodes: &[NodeMetadata]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<D:multistatus xmlns:D=\"DAV:\" xmlns:oc=\"http://owncloud.org/ns\">\n",
    );
    for node in nodes {
        // `mount_prefix` comes from the request URI and is already encoded.
        let encoded_path = dav_path::encode_path(&node.path);
        let href = if node.path == "/" {
            format!("{mount_prefix}/")
        } else if node.kind == NodeKind::Directory {
            format!("{mount_prefix}{encoded_path}/")
        } else {
            format!("{mount_prefix}{encoded_path}")
        };
        let escaped_href = escape(&href);
        let escaped_id = escape(&node.id);
        let escaped_etag = escape(&node.etag);
        let escaped_ctype = escape(&node.content_type);

        xml.push_str("  <D:response>\n");
        xml.push_str(&format!("    <D:href>{escaped_href}</D:href>\n"));
        xml.push_str("    <D:propstat>\n      <D:prop>\n");
        if node.kind == NodeKind::Directory {
            xml.push_str("        <D:resourcetype><D:collection/></D:resourcetype>\n");
        } else {
            xml.push_str("        <D:resourcetype/>\n");
            xml.push_str(&format!("        <D:getcontentlength>{}</D:getcontentlength>\n", node.size));
            xml.push_str(&format!("        <D:getcontenttype>{escaped_ctype}</D:getcontenttype>\n"));
        }
        xml.push_str(&format!("        <D:getetag>{escaped_etag}</D:getetag>\n"));
        xml.push_str(&format!("        <oc:id>{escaped_id}</oc:id>\n"));
        xml.push_str(&format!("        <oc:mtime>{}</oc:mtime>\n", node.updated_at));
        xml.push_str("      </D:prop>\n      <D:status>HTTP/1.1 200 OK</D:status>\n    </D:propstat>\n");
        xml.push_str("  </D:response>\n");
    }
    xml.push_str("</D:multistatus>\n");
    xml
}

fn apply_node_headers(headers_map: &mut HeaderMap, node: &NodeMetadata) {
    if let Ok(etag) = HeaderValue::from_str(&node.etag) {
        headers_map.insert(header::ETAG, etag.clone());
        headers_map.insert(headers::OC_ETAG, etag);
    }
    if let Ok(id) = HeaderValue::from_str(&node.id) {
        headers_map.insert(headers::OC_FILEID, id);
    }
    if let Ok(mtime) = HeaderValue::from_str(&node.updated_at.to_string()) {
        headers_map.insert(headers::X_OC_MTIME, mtime);
    }
}

pub fn map_storage_error(err: StorageError) -> Response {
    match err {
        StorageError::InvalidPath(msg) => (StatusCode::BAD_REQUEST, msg).into_response(),
        StorageError::NotFound(msg) => (StatusCode::NOT_FOUND, msg).into_response(),
        StorageError::AlreadyExists(msg) => (StatusCode::CONFLICT, msg).into_response(),
        StorageError::Conflict(msg) => (StatusCode::CONFLICT, msg).into_response(),
        StorageError::PreconditionFailed(msg) => {
            (StatusCode::PRECONDITION_FAILED, msg).into_response()
        }
        StorageError::Io(e) => {
            (StatusCode::INTERNAL_SERVER_ERROR, format!("io error: {e}")).into_response()
        }
        StorageError::Db(e) => {
            (StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")).into_response()
        }
    }
}
