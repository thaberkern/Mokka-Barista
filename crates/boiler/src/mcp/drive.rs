use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use mokkabarista_core::{
    events::JobEvent,
    model::{ExtractedContent, NodeKind},
};
use serde_json::{Value, json};

use crate::{
    image_meta::read_image_meta,
    mcp::registry::{McpAppProvider, McpContent, McpContext, McpError, McpToolDef, McpToolResult, ToolAccess},
    storage::TRASH_ROOT,
};

const DEFAULT_MAX_BYTES: usize = 128 * 1024;
const HARD_MAX_BYTES: usize = 512 * 1024;

pub struct DriveMcpProvider;

impl McpAppProvider for DriveMcpProvider {
    fn app_id(&self) -> &'static str {
        "drive"
    }

    fn tools(&self) -> Vec<McpToolDef> {
        vec![
            McpToolDef {
                name: "drive_list",
                description: "List files and folders under a Drive path (default '/') or list accessible Spaces.",
                access: ToolAccess::Read,
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Directory path, e.g. '/' or '/Documents'" },
                        "spaces": { "type": "boolean", "description": "If true, list accessible Spaces instead of directory entries" }
                    }
                }),
            },
            McpToolDef {
                name: "drive_search",
                description: "Full-text search across Drive files (names, content, OCR, photo EXIF) filtered to accessible files.",
                access: ToolAccess::Read,
                input_schema: json!({
                    "type": "object",
                    "required": ["q"],
                    "properties": {
                        "q": { "type": "string", "description": "Search query" },
                        "scope": { "type": "string", "enum": ["all", "name", "content", "ocr"], "default": "all" },
                        "limit": { "type": "integer", "minimum": 1, "maximum": 50, "default": 20 }
                    }
                }),
            },
            McpToolDef {
                name: "drive_get_metadata",
                description: "Get metadata for a file or folder (size, content_type, etag, timestamps, and EXIF/GPS for images).",
                access: ToolAccess::Read,
                input_schema: json!({
                    "type": "object",
                    "required": ["path"],
                    "properties": {
                        "path": { "type": "string" }
                    }
                }),
            },
            McpToolDef {
                name: "drive_read_file",
                description: "Read text content of a file (UTF-8 text directly, or extracted text/OCR for PDF, Office, and images via cupping).",
                access: ToolAccess::Read,
                input_schema: json!({
                    "type": "object",
                    "required": ["path"],
                    "properties": {
                        "path": { "type": "string" },
                        "max_bytes": { "type": "integer", "minimum": 1024, "maximum": 524288, "default": 131072 }
                    }
                }),
            },
            McpToolDef {
                name: "drive_read_image",
                description: "Return a scaled image preview (max 1024px) as MCP image content for multimodal models.",
                access: ToolAccess::Read,
                input_schema: json!({
                    "type": "object",
                    "required": ["path"],
                    "properties": {
                        "path": { "type": "string" },
                        "max_size": { "type": "integer", "minimum": 128, "maximum": 1024, "default": 1024 }
                    }
                }),
            },
            McpToolDef {
                name: "drive_write_file",
                description: "Create or overwrite a UTF-8 text file at path.",
                access: ToolAccess::Write,
                input_schema: json!({
                    "type": "object",
                    "required": ["path", "content"],
                    "properties": {
                        "path": { "type": "string" },
                        "content": { "type": "string" },
                        "content_type": { "type": "string", "default": "text/plain; charset=utf-8" },
                        "overwrite": { "type": "boolean", "default": true },
                        "if_match": { "type": "string", "description": "Optional ETag precondition" }
                    }
                }),
            },
            McpToolDef {
                name: "drive_mkdir",
                description: "Create a directory (including missing parent directories).",
                access: ToolAccess::Write,
                input_schema: json!({
                    "type": "object",
                    "required": ["path"],
                    "properties": {
                        "path": { "type": "string" }
                    }
                }),
            },
            McpToolDef {
                name: "drive_move",
                description: "Move or rename a file or directory (requires write access to source and destination).",
                access: ToolAccess::Write,
                input_schema: json!({
                    "type": "object",
                    "required": ["src", "dst"],
                    "properties": {
                        "src": { "type": "string" },
                        "dst": { "type": "string" },
                        "overwrite": { "type": "boolean", "default": false }
                    }
                }),
            },
            McpToolDef {
                name: "drive_trash",
                description: "Safely move a file or folder into the Trash (30-day recovery; no permanent purge).",
                access: ToolAccess::Write,
                input_schema: json!({
                    "type": "object",
                    "required": ["path"],
                    "properties": {
                        "path": { "type": "string" }
                    }
                }),
            },
        ]
    }

    fn call_tool<'a>(
        &'a self,
        ctx: &'a McpContext,
        tool_name: &'a str,
        args: Value,
    ) -> Pin<Box<dyn Future<Output = Result<McpToolResult, McpError>> + Send + 'a>> {
        Box::pin(async move {
            match tool_name {
                "drive_list" => tool_list(ctx, args),
                "drive_search" => tool_search(ctx, args).await,
                "drive_get_metadata" => tool_get_metadata(ctx, args),
                "drive_read_file" => tool_read_file(ctx, args).await,
                "drive_read_image" => tool_read_image(ctx, args).await,
                "drive_write_file" => tool_write_file(ctx, args),
                "drive_mkdir" => tool_mkdir(ctx, args),
                "drive_move" => tool_move(ctx, args),
                "drive_trash" => tool_trash(ctx, args),
                _ => Err(McpError::new(format!("Unknown drive tool: {tool_name}"))),
            }
        })
    }
}

fn check_not_trash(path: &str) -> Result<(), McpError> {
    if path == TRASH_ROOT || path.starts_with(&format!("{TRASH_ROOT}/")) {
        return Err(McpError::with_target("Access to trash is not permitted via MCP", path));
    }
    Ok(())
}

fn tool_list(ctx: &McpContext, args: Value) -> Result<McpToolResult, McpError> {
    if args.get("spaces").and_then(|v| v.as_bool()).unwrap_or(false) {
        let spaces = ctx
            .state
            .storage
            .list_spaces_for_user(&ctx.user.id, ctx.user.role)
            .map_err(|e| McpError::with_target(format!("storage error: {e:?}"), "/spaces"))?;
        return Ok(McpToolResult::json_pretty(&json!({ "spaces": spaces }), "/spaces"));
    }
    let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("/");
    check_not_trash(path)?;
    if path != "/" {
        let node = ctx
            .state
            .storage
            .get_node(path)
            .map_err(|_| McpError::with_target(format!("Path not found: {path}"), path))?;
        if !ctx
            .state
            .storage
            .check_node_access(&node.id, &ctx.user.id, ctx.user.role, false)
            .unwrap_or(false)
        {
            return Err(McpError::with_target("Access denied", path));
        }
    }
    let children = ctx
        .state
        .storage
        .list_children(path)
        .map_err(|e| McpError::with_target(format!("Cannot list '{path}': {e:?}"), path))?;
    let mut visible = Vec::new();
    for ch in children {
        if ch.path == TRASH_ROOT || ch.path.starts_with(&format!("{TRASH_ROOT}/")) {
            continue;
        }
        if ctx
            .state
            .storage
            .check_node_access(&ch.id, &ctx.user.id, ctx.user.role, false)
            .unwrap_or(false)
        {
            visible.push(json!({
                "id": ch.id,
                "name": ch.name,
                "path": ch.path,
                "kind": ch.kind,
                "size": ch.size,
                "content_type": ch.content_type,
                "updated_at": ch.updated_at,
            }));
        }
    }
    Ok(McpToolResult::json_pretty(
        &json!({ "path": path, "entries": visible }),
        path,
    ))
}

async fn tool_search(ctx: &McpContext, args: Value) -> Result<McpToolResult, McpError> {
    let q = args
        .get("q")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| McpError::new("Missing required parameter 'q'"))?;
    let scope = args.get("scope").and_then(|v| v.as_str()).unwrap_or("all");
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(20)
        .clamp(1, 50);

    let Some(ref cupping_url) = ctx.state.config.cupping_url else {
        return Ok(McpToolResult::error(
            "Search service (cupping) is not configured",
            q,
        ));
    };
    let url = format!("{}/search", cupping_url.trim_end_matches('/'));
    let resp = ctx
        .client
        .get(&url)
        .query(&[
            ("q", q.to_string()),
            ("scope", scope.to_string()),
            ("limit", (limit * 2).to_string()),
        ])
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| McpError::with_target(format!("Search service unreachable: {e}"), q))?;
    if !resp.status().is_success() {
        return Ok(McpToolResult::error(
            format!("Search service returned HTTP {}", resp.status()),
            q,
        ));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| McpError::with_target(format!("Invalid search response: {e}"), q))?;
    let mut allowed_hits = Vec::new();
    if let Some(hits) = body.get("hits").and_then(|v| v.as_array()) {
        for h in hits {
            let Some(nid) = h.get("node_id").and_then(|v| v.as_str()) else {
                continue;
            };
            if ctx
                .state
                .storage
                .check_node_access(nid, &ctx.user.id, ctx.user.role, false)
                .unwrap_or(false)
            {
                allowed_hits.push(h.clone());
                if allowed_hits.len() >= limit as usize {
                    break;
                }
            }
        }
    }
    Ok(McpToolResult::json_pretty(
        &json!({ "query": q, "scope": scope, "hits": allowed_hits }),
        q,
    ))
}

fn tool_get_metadata(ctx: &McpContext, args: Value) -> Result<McpToolResult, McpError> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| McpError::new("Missing required parameter 'path'"))?;
    check_not_trash(path)?;
    let node = ctx
        .state
        .storage
        .get_node(path)
        .map_err(|_| McpError::with_target(format!("Not found: {path}"), path))?;
    if !ctx
        .state
        .storage
        .check_node_access(&node.id, &ctx.user.id, ctx.user.role, false)
        .unwrap_or(false)
    {
        return Err(McpError::with_target("Access denied", path));
    }
    let mut meta = json!({
        "id": node.id,
        "name": node.name,
        "path": node.path,
        "kind": node.kind,
        "size": node.size,
        "content_type": node.content_type,
        "etag": node.etag,
        "created_at": node.created_at,
        "updated_at": node.updated_at,
    });
    if node.kind == NodeKind::File && node.content_type.starts_with("image/") {
        let blob = ctx.state.storage.blob_path(&node.id);
        let im = read_image_meta(&blob);
        meta["image_meta"] = json!(im);
    }
    Ok(McpToolResult::json_pretty(&meta, path))
}

fn is_direct_text_type(ct: &str, path: &str) -> bool {
    let ct_l = ct.to_ascii_lowercase();
    if ct_l.starts_with("text/")
        || ct_l.contains("json")
        || ct_l.contains("xml")
        || ct_l.contains("yaml")
        || ct_l.contains("toml")
        || ct_l.contains("javascript")
    {
        return true;
    }
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "txt" | "md" | "markdown" | "json" | "yaml" | "yml" | "toml" | "csv" | "log" | "rs"
            | "py" | "js" | "ts" | "html" | "css" | "sql" | "sh" | "xml" | "ini" | "conf"
    )
}

fn truncate_utf8(s: &str, max_bytes: usize) -> (String, bool) {
    if s.len() <= max_bytes {
        return (s.to_string(), false);
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    (s[..end].to_string(), true)
}

async fn tool_read_file(ctx: &McpContext, args: Value) -> Result<McpToolResult, McpError> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| McpError::new("Missing required parameter 'path'"))?;
    check_not_trash(path)?;
    let max_bytes = args
        .get("max_bytes")
        .and_then(|v| v.as_u64())
        .map(|v| (v as usize).clamp(1024, HARD_MAX_BYTES))
        .unwrap_or(DEFAULT_MAX_BYTES);

    let node = ctx
        .state
        .storage
        .get_node(path)
        .map_err(|_| McpError::with_target(format!("File not found: {path}"), path))?;
    if node.kind != NodeKind::File {
        return Err(McpError::with_target("Path is a directory, not a file", path));
    }
    if !ctx
        .state
        .storage
        .check_node_access(&node.id, &ctx.user.id, ctx.user.role, false)
        .unwrap_or(false)
    {
        return Err(McpError::with_target("Access denied", path));
    }

    if is_direct_text_type(&node.content_type, &node.path) {
        let (_, bytes) = ctx
            .state
            .storage
            .read_file(path)
            .map_err(|e| McpError::with_target(format!("Read error: {e:?}"), path))?;
        let text = String::from_utf8_lossy(&bytes);
        let (mut slice, truncated) = truncate_utf8(&text, max_bytes);
        if truncated {
            slice.push_str(&format!(
                "\n\n[Truncated at {max_bytes} bytes; total file size: {} bytes]",
                bytes.len()
            ));
        }
        return Ok(McpToolResult::text(slice, path));
    }

    // For PDF, Office, images, etc.: fetch extracted text from cupping
    let Some(ref cupping_url) = ctx.state.config.cupping_url else {
        return Ok(McpToolResult::error(
            "Binary/document text extraction requires the search service (cupping), which is not configured",
            path,
        ));
    };
    let url = format!(
        "{}/extracted/{}",
        cupping_url.trim_end_matches('/'),
        node.id
    );
    let resp = ctx
        .client
        .get(&url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| McpError::with_target(format!("cupping unreachable: {e}"), path))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(McpToolResult::error(
            "No extracted text available for this file yet",
            path,
        ));
    }
    if !resp.status().is_success() {
        return Ok(McpToolResult::error(
            format!("cupping returned HTTP {}", resp.status()),
            path,
        ));
    }
    let ext: ExtractedContent = resp
        .json()
        .await
        .map_err(|e| McpError::with_target(format!("Invalid cupping response: {e}"), path))?;
    let mut combined = String::new();
    if !ext.body.trim().is_empty() {
        combined.push_str(ext.body.trim());
    }
    if !ext.ocr_text.trim().is_empty() {
        if !combined.is_empty() {
            combined.push_str("\n\n--- OCR ---\n");
        }
        combined.push_str(ext.ocr_text.trim());
    }
    if !ext.photo_text.trim().is_empty() {
        if !combined.is_empty() {
            combined.push_str("\n\n--- Photo Metadata ---\n");
        }
        combined.push_str(ext.photo_text.trim());
    }
    if combined.is_empty() {
        return Ok(McpToolResult::error(
            ext.error.unwrap_or_else(|| "No text could be extracted from this file".to_string()),
            path,
        ));
    }
    let (mut slice, truncated) = truncate_utf8(&combined, max_bytes);
    if truncated {
        slice.push_str(&format!("\n\n[Truncated at {max_bytes} bytes]"));
    }
    Ok(McpToolResult::text(slice, path))
}

async fn tool_read_image(ctx: &McpContext, args: Value) -> Result<McpToolResult, McpError> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| McpError::new("Missing required parameter 'path'"))?;
    check_not_trash(path)?;
    let max_size = args
        .get("max_size")
        .and_then(|v| v.as_u64())
        .unwrap_or(1024)
        .clamp(128, 1024);

    let node = ctx
        .state
        .storage
        .get_node(path)
        .map_err(|_| McpError::with_target(format!("File not found: {path}"), path))?;
    if node.kind != NodeKind::File || !node.content_type.starts_with("image/") {
        return Err(McpError::with_target("Path is not an image file", path));
    }
    if !ctx
        .state
        .storage
        .check_node_access(&node.id, &ctx.user.id, ctx.user.role, false)
        .unwrap_or(false)
    {
        return Err(McpError::with_target("Access denied", path));
    }
    let Some(ref ristretto_url) = ctx.state.config.ristretto_url else {
        return Ok(McpToolResult::error(
            "Image preview service (ristretto) is not configured",
            path,
        ));
    };
    let url = format!(
        "{}/thumbnails/{}",
        ristretto_url.trim_end_matches('/'),
        node.id
    );
    let resp = ctx
        .client
        .get(&url)
        .query(&[
            ("path", node.path.clone()),
            ("etag", node.etag.clone()),
            ("w", max_size.to_string()),
            ("h", max_size.to_string()),
            ("format", "jpeg".to_string()),
        ])
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| McpError::with_target(format!("ristretto unreachable: {e}"), path))?;
    if !resp.status().is_success() {
        return Ok(McpToolResult::error(
            format!("ristretto returned HTTP {}", resp.status()),
            path,
        ));
    }
    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_string();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| McpError::with_target(format!("Image download failed: {e}"), path))?;
    Ok(McpToolResult {
        content: vec![McpContent::Image {
            data: STANDARD.encode(&bytes),
            mime_type: mime,
        }],
        target: path.to_string(),
        is_error: false,
    })
}

fn tool_write_file(ctx: &McpContext, args: Value) -> Result<McpToolResult, McpError> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| McpError::new("Missing required parameter 'path'"))?;
    check_not_trash(path)?;
    let content = args
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| McpError::with_target("Missing required parameter 'content'", path))?;
    let content_type = args
        .get("content_type")
        .and_then(|v| v.as_str())
        .unwrap_or("text/plain; charset=utf-8");
    let overwrite = args.get("overwrite").and_then(|v| v.as_bool()).unwrap_or(true);
    let if_match = args.get("if_match").and_then(|v| v.as_str());

    if let Ok(existing) = ctx.state.storage.get_node(path) {
        if !ctx
            .state
            .storage
            .check_node_access(&existing.id, &ctx.user.id, ctx.user.role, true)
            .unwrap_or(false)
        {
            return Err(McpError::with_target("Write access denied", path));
        }
        if !overwrite {
            return Err(McpError::with_target("File already exists and overwrite=false", path));
        }
        if let Some(expected) = if_match {
            if existing.etag != expected {
                return Err(McpError::with_target("ETag mismatch (if_match failed)", path));
            }
        }
    } else if let Some(parent) = path.rsplit_once('/').map(|(p, _)| if p.is_empty() { "/" } else { p }) {
        if parent != "/" {
            if let Ok(pnode) = ctx.state.storage.get_node(parent) {
                if !ctx
                    .state
                    .storage
                    .check_node_access(&pnode.id, &ctx.user.id, ctx.user.role, true)
                    .unwrap_or(false)
                {
                    return Err(McpError::with_target("Write access denied on parent directory", path));
                }
            }
        }
    }

    let (node, created) = ctx
        .state
        .storage
        .put_file_owned(path, content.as_bytes(), Some(content_type), None, &ctx.user.id)
        .map_err(|e| McpError::with_target(format!("Write failed: {e:?}"), path))?;
    ctx.state.events.emit(JobEvent::FileUpserted {
        node_id: node.id.clone(),
        path: node.path.clone(),
        content_type: node.content_type.clone(),
        size: node.size,
        etag: node.etag.clone(),
    });
    Ok(McpToolResult::json_pretty(
        &json!({
            "id": node.id,
            "path": node.path,
            "size": node.size,
            "etag": node.etag,
            "created": created,
        }),
        path,
    ))
}

fn tool_mkdir(ctx: &McpContext, args: Value) -> Result<McpToolResult, McpError> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| McpError::new("Missing required parameter 'path'"))?;
    check_not_trash(path)?;
    let node = ctx
        .state
        .storage
        .create_dir_owned(path, &ctx.user.id)
        .map_err(|e| McpError::with_target(format!("mkdir failed: {e:?}"), path))?;
    Ok(McpToolResult::json_pretty(
        &json!({ "id": node.id, "path": node.path }),
        path,
    ))
}

fn tool_move(ctx: &McpContext, args: Value) -> Result<McpToolResult, McpError> {
    let src = args
        .get("src")
        .and_then(|v| v.as_str())
        .ok_or_else(|| McpError::new("Missing required parameter 'src'"))?;
    let dst = args
        .get("dst")
        .and_then(|v| v.as_str())
        .ok_or_else(|| McpError::with_target("Missing required parameter 'dst'", src))?;
    check_not_trash(src)?;
    check_not_trash(dst)?;
    let overwrite = args.get("overwrite").and_then(|v| v.as_bool()).unwrap_or(false);

    let src_node = ctx
        .state
        .storage
        .get_node(src)
        .map_err(|_| McpError::with_target(format!("Source not found: {src}"), src))?;
    if !ctx
        .state
        .storage
        .check_node_access(&src_node.id, &ctx.user.id, ctx.user.role, true)
        .unwrap_or(false)
    {
        return Err(McpError::with_target("Write access denied on source", src));
    }
    if let Ok(dst_node) = ctx.state.storage.get_node(dst) {
        if !ctx
            .state
            .storage
            .check_node_access(&dst_node.id, &ctx.user.id, ctx.user.role, true)
            .unwrap_or(false)
        {
            return Err(McpError::with_target("Write access denied on destination", dst));
        }
    }

    let (moved, _) = ctx
        .state
        .storage
        .move_node(src, dst, overwrite)
        .map_err(|e| McpError::with_target(format!("Move failed: {e:?}"), format!("{src} -> {dst}")))?;
    if moved.kind == NodeKind::File {
        ctx.state.events.emit(JobEvent::NodeMoved {
            node_id: moved.id.clone(),
            old_path: src.to_string(),
            new_path: moved.path.clone(),
        });
    }
    Ok(McpToolResult::json_pretty(
        &json!({ "id": moved.id, "old_path": src, "new_path": moved.path }),
        format!("{src} -> {dst}"),
    ))
}

fn tool_trash(ctx: &McpContext, args: Value) -> Result<McpToolResult, McpError> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| McpError::new("Missing required parameter 'path'"))?;
    check_not_trash(path)?;
    let node = ctx
        .state
        .storage
        .get_node(path)
        .map_err(|_| McpError::with_target(format!("Not found: {path}"), path))?;
    if !ctx
        .state
        .storage
        .check_node_access(&node.id, &ctx.user.id, ctx.user.role, true)
        .unwrap_or(false)
    {
        return Err(McpError::with_target("Write access denied", path));
    }
    let (entry, removed_files) = ctx
        .state
        .storage
        .trash_node(path, &ctx.user.id)
        .map_err(|e| McpError::with_target(format!("Trash failed: {e:?}"), path))?;
    for f in removed_files {
        ctx.state.events.emit(JobEvent::FileDeleted {
            node_id: f.id,
            path: f.path,
        });
    }
    Ok(McpToolResult::json_pretty(
        &json!({ "trashed": true, "trash_id": entry.id, "original_path": entry.original_path }),
        path,
    ))
}
