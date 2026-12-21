use std::future::Future;
use std::pin::Pin;

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::Response,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};

use crate::{
    auth::AuthContext,
    mcp::registry::{McpAppProvider, McpContext, McpError, McpToolDef, McpToolResult, ToolAccess},
    notes::{CreateNoteRequest, ListNotesQuery, UpdateNoteRequest},
};

pub struct NotesMcpProvider;

impl McpAppProvider for NotesMcpProvider {
    fn app_id(&self) -> &'static str {
        "notes"
    }

    fn tools(&self) -> Vec<McpToolDef> {
        vec![
            McpToolDef {
                name: "notes_list",
                description: "List note folders and notes (summaries, filterable by view, folder_id, or tag).",
                access: ToolAccess::Read,
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "view": { "type": "string", "enum": ["all", "pinned", "shared", "trash"], "default": "all" },
                        "folder_id": { "type": "string" },
                        "tag": { "type": "string" }
                    }
                }),
            },
            McpToolDef {
                name: "notes_search",
                description: "Full-text search across accessible notes (title, Markdown content, tags) via SQLite FTS5.",
                access: ToolAccess::Read,
                input_schema: json!({
                    "type": "object",
                    "required": ["q"],
                    "properties": {
                        "q": { "type": "string" },
                        "folder_id": { "type": "string" },
                        "tag": { "type": "string" }
                    }
                }),
            },
            McpToolDef {
                name: "notes_read",
                description: "Read the full Markdown content and metadata of a note by note_id.",
                access: ToolAccess::Read,
                input_schema: json!({
                    "type": "object",
                    "required": ["note_id"],
                    "properties": {
                        "note_id": { "type": "string" }
                    }
                }),
            },
            McpToolDef {
                name: "notes_create",
                description: "Create a new Markdown note (optionally in a folder, pinned, with manual tags).",
                access: ToolAccess::Write,
                input_schema: json!({
                    "type": "object",
                    "required": ["content"],
                    "properties": {
                        "content": { "type": "string" },
                        "folder_id": { "type": "string" },
                        "pinned": { "type": "boolean", "default": false },
                        "tags": { "type": "array", "items": { "type": "string" } }
                    }
                }),
            },
            McpToolDef {
                name: "notes_update",
                description: "Update a note's Markdown content, folder, pin status, or tags (supports expected_version optimistic locking).",
                access: ToolAccess::Write,
                input_schema: json!({
                    "type": "object",
                    "required": ["note_id"],
                    "properties": {
                        "note_id": { "type": "string" },
                        "content": { "type": "string" },
                        "folder_id": { "type": ["string", "null"] },
                        "pinned": { "type": "boolean" },
                        "tags": { "type": "array", "items": { "type": "string" } },
                        "expected_version": { "type": "integer" }
                    }
                }),
            },
            McpToolDef {
                name: "notes_trash",
                description: "Safely move a note to Recently Deleted (30-day recovery; no permanent purge via MCP).",
                access: ToolAccess::Write,
                input_schema: json!({
                    "type": "object",
                    "required": ["note_id"],
                    "properties": {
                        "note_id": { "type": "string" }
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
            let auth = AuthContext {
                user_id: ctx.user.id.clone(),
                username: ctx.user.username.clone(),
                role: ctx.user.role,
                lang: ctx.user.lang.clone(),
            };
            match tool_name {
                "notes_list" => {
                    let q: ListNotesQuery = serde_json::from_value(args)
                        .map_err(|e| McpError::new(format!("Invalid arguments: {e}")))?;
                    let target = q.folder_id.clone().or_else(|| q.view.clone()).unwrap_or_else(|| "all".to_string());
                    let f_resp = crate::notes::get_folders(State(ctx.state.clone()), Extension(auth.clone())).await;
                    let n_resp = crate::notes::list_notes(State(ctx.state.clone()), Extension(auth), Query(q)).await;
                    let f_bytes = f_resp.into_body().collect().await.map(|b| b.to_bytes()).unwrap_or_default();
                    let n_bytes = n_resp.into_body().collect().await.map(|b| b.to_bytes()).unwrap_or_default();
                    let folders: Value = serde_json::from_slice(&f_bytes).unwrap_or(json!({}));
                    let notes: Value = serde_json::from_slice(&n_bytes).unwrap_or(json!([]));
                    Ok(McpToolResult::json_pretty(&json!({ "overview": folders, "notes": notes }), target))
                }
                "notes_search" => {
                    let q: ListNotesQuery = serde_json::from_value(args)
                        .map_err(|e| McpError::new(format!("Invalid arguments: {e}")))?;
                    let target = q.q.clone().unwrap_or_default();
                    let resp = crate::notes::list_notes(State(ctx.state.clone()), Extension(auth), Query(q)).await;
                    response_to_mcp(resp, &target).await
                }
                "notes_read" => {
                    let note_id = args
                        .get("note_id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| McpError::new("Missing required parameter 'note_id'"))?
                        .to_string();
                    let resp = crate::notes::get_note(State(ctx.state.clone()), Extension(auth), Path(note_id.clone())).await;
                    response_to_mcp(resp, &note_id).await
                }
                "notes_create" => {
                    let req: CreateNoteRequest = serde_json::from_value(args)
                        .map_err(|e| McpError::new(format!("Invalid arguments: {e}")))?;
                    let resp = crate::notes::create_note(State(ctx.state.clone()), Extension(auth), Json(req)).await;
                    response_to_mcp(resp, "create").await
                }
                "notes_update" => {
                    let note_id = args
                        .get("note_id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| McpError::new("Missing required parameter 'note_id'"))?
                        .to_string();
                    let req: UpdateNoteRequest = serde_json::from_value(args)
                        .map_err(|e| McpError::with_target(format!("Invalid arguments: {e}"), &note_id))?;
                    let resp = crate::notes::update_note(
                        State(ctx.state.clone()),
                        Extension(auth),
                        Path(note_id.clone()),
                        Json(req),
                    )
                    .await;
                    response_to_mcp(resp, &note_id).await
                }
                "notes_trash" => {
                    let note_id = args
                        .get("note_id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| McpError::new("Missing required parameter 'note_id'"))?
                        .to_string();
                    let resp = crate::notes::trash_note(State(ctx.state.clone()), Extension(auth), Path(note_id.clone())).await;
                    if resp.status() == StatusCode::NO_CONTENT {
                        return Ok(McpToolResult::json_pretty(&json!({ "trashed": true, "note_id": note_id }), &note_id));
                    }
                    response_to_mcp(resp, &note_id).await
                }
                _ => Err(McpError::new(format!("Unknown notes tool: {tool_name}"))),
            }
        })
    }
}

async fn response_to_mcp(resp: Response, target: &str) -> Result<McpToolResult, McpError> {
    let status = resp.status();
    let bytes = resp.into_body().collect().await.map(|b| b.to_bytes()).unwrap_or_default();
    if status.is_success() {
        if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
            return Ok(McpToolResult::json_pretty(&val, target));
        }
        return Ok(McpToolResult::text(String::from_utf8_lossy(&bytes).into_owned(), target));
    }
    let msg = String::from_utf8_lossy(&bytes).trim().to_string();
    Err(McpError::with_target(
        if msg.is_empty() { format!("HTTP {status}") } else { format!("HTTP {status}: {msg}") },
        target,
    ))
}
