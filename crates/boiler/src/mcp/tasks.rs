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
    tasks::{CreateTaskRequest, ListTasksQuery, UpdateTaskRequest},
};

pub struct TasksMcpProvider;

impl McpAppProvider for TasksMcpProvider {
    fn app_id(&self) -> &'static str {
        "tasks"
    }

    fn tools(&self) -> Vec<McpToolDef> {
        vec![
            McpToolDef {
                name: "tasks_list_lists",
                description: "List all own and shared task lists with effective permissions and smart-view counts.",
                access: ToolAccess::Read,
                input_schema: json!({
                    "type": "object",
                    "properties": {}
                }),
            },
            McpToolDef {
                name: "tasks_search",
                description: "List or filter tasks by smart view (today, upcoming, overdue, assigned, all, completed), list_id, query, tag, priority, or assignee.",
                access: ToolAccess::Read,
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "view": { "type": "string", "enum": ["today", "upcoming", "overdue", "assigned", "all", "completed"] },
                        "list_id": { "type": "string" },
                        "q": { "type": "string" },
                        "tag": { "type": "string" },
                        "priority": { "type": "string", "enum": ["none", "low", "medium", "high"] },
                        "assignee": { "type": "string" },
                        "completed": { "type": "string", "enum": ["false", "true", "all"] },
                        "sort": { "type": "string", "enum": ["due", "priority", "created", "title"] }
                    }
                }),
            },
            McpToolDef {
                name: "tasks_create",
                description: "Create a new task in a writable task list.",
                access: ToolAccess::Write,
                input_schema: json!({
                    "type": "object",
                    "required": ["list_id", "title"],
                    "properties": {
                        "list_id": { "type": "string" },
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "priority": { "type": "string", "enum": ["none", "low", "medium", "high"], "default": "none" },
                        "due_date": { "type": "string", "description": "ISO date YYYY-MM-DD" },
                        "assignee_id": { "type": "string" },
                        "tags": { "type": "array", "items": { "type": "string" } }
                    }
                }),
            },
            McpToolDef {
                name: "tasks_update",
                description: "Update a task (fields, completed status, or move to another writable list).",
                access: ToolAccess::Write,
                input_schema: json!({
                    "type": "object",
                    "required": ["task_id"],
                    "properties": {
                        "task_id": { "type": "string" },
                        "list_id": { "type": "string" },
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "priority": { "type": "string", "enum": ["none", "low", "medium", "high"] },
                        "due_date": { "type": ["string", "null"], "description": "ISO date YYYY-MM-DD or null to clear" },
                        "completed": { "type": "boolean" },
                        "assignee_id": { "type": ["string", "null"] },
                        "tags": { "type": "array", "items": { "type": "string" } }
                    }
                }),
            },
            McpToolDef {
                name: "tasks_delete",
                description: "Delete a task (requires owner or write permission on its list).",
                access: ToolAccess::Write,
                input_schema: json!({
                    "type": "object",
                    "required": ["task_id"],
                    "properties": {
                        "task_id": { "type": "string" }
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
                "tasks_list_lists" => {
                    let resp = crate::tasks::get_lists(State(ctx.state.clone()), Extension(auth)).await;
                    response_to_mcp(resp, "lists").await
                }
                "tasks_search" => {
                    let q: ListTasksQuery = serde_json::from_value(args)
                        .map_err(|e| McpError::new(format!("Invalid arguments: {e}")))?;
                    let target = q
                        .list_id
                        .clone()
                        .or_else(|| q.view.clone())
                        .unwrap_or_else(|| "all".to_string());
                    let resp = crate::tasks::list_tasks(
                        State(ctx.state.clone()),
                        Extension(auth),
                        Query(q),
                    )
                    .await;
                    response_to_mcp(resp, &target).await
                }
                "tasks_create" => {
                    let req: CreateTaskRequest = serde_json::from_value(args)
                        .map_err(|e| McpError::new(format!("Invalid arguments: {e}")))?;
                    let target = format!("list:{}", req.list_id);
                    let resp = crate::tasks::create_task(
                        State(ctx.state.clone()),
                        Extension(auth),
                        Json(req),
                    )
                    .await;
                    response_to_mcp(resp, &target).await
                }
                "tasks_update" => {
                    let task_id = args
                        .get("task_id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| McpError::new("Missing required parameter 'task_id'"))?
                        .to_string();
                    let req: UpdateTaskRequest = serde_json::from_value(args)
                        .map_err(|e| McpError::with_target(format!("Invalid arguments: {e}"), &task_id))?;
                    let resp = crate::tasks::update_task(
                        State(ctx.state.clone()),
                        Extension(auth),
                        Path(task_id.clone()),
                        Json(req),
                    )
                    .await;
                    response_to_mcp(resp, &task_id).await
                }
                "tasks_delete" => {
                    let task_id = args
                        .get("task_id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| McpError::new("Missing required parameter 'task_id'"))?
                        .to_string();
                    let resp = crate::tasks::delete_task(
                        State(ctx.state.clone()),
                        Extension(auth),
                        Path(task_id.clone()),
                    )
                    .await;
                    if resp.status() == StatusCode::NO_CONTENT {
                        return Ok(McpToolResult::json_pretty(
                            &json!({ "deleted": true, "task_id": task_id }),
                            &task_id,
                        ));
                    }
                    response_to_mcp(resp, &task_id).await
                }
                _ => Err(McpError::new(format!("Unknown tasks tool: {tool_name}"))),
            }
        })
    }
}

async fn response_to_mcp(resp: Response, target: &str) -> Result<McpToolResult, McpError> {
    let status = resp.status();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .map(|b| b.to_bytes())
        .unwrap_or_default();
    if status.is_success() {
        if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
            return Ok(McpToolResult::json_pretty(&val, target));
        }
        return Ok(McpToolResult::text(
            String::from_utf8_lossy(&bytes).into_owned(),
            target,
        ));
    }
    let msg = String::from_utf8_lossy(&bytes).trim().to_string();
    let err = if msg.is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {status}: {msg}")
    };
    Err(McpError::with_target(err, target))
}
