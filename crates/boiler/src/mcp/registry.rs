use std::future::Future;
use std::pin::Pin;

use mokkabarista_core::model::{ApiTokenInfo, UserAccount};
use serde::Serialize;
use serde_json::{Value, json};

use crate::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolAccess {
    Read,
    Write,
}

impl ToolAccess {
    pub fn scope_suffix(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }
}

#[derive(Debug, Clone)]
pub struct McpToolDef {
    pub name: &'static str,
    pub description: &'static str,
    pub access: ToolAccess,
    pub input_schema: Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum McpContent {
    Text { text: String },
    Image { data: String, #[serde(rename = "mimeType")] mime_type: String },
}

#[derive(Debug, Clone)]
pub struct McpToolResult {
    pub content: Vec<McpContent>,
    pub target: String,
    pub is_error: bool,
}

impl McpToolResult {
    pub fn text(text: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            content: vec![McpContent::Text { text: text.into() }],
            target: target.into(),
            is_error: false,
        }
    }

    pub fn json_pretty(val: &Value, target: impl Into<String>) -> Self {
        let text = serde_json::to_string_pretty(val).unwrap_or_else(|_| val.to_string());
        Self::text(text, target)
    }

    pub fn error(msg: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            content: vec![McpContent::Text { text: msg.into() }],
            target: target.into(),
            is_error: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct McpError {
    pub message: String,
    pub target: String,
}

impl McpError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
            target: String::new(),
        }
    }

    pub fn with_target(msg: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
            target: target.into(),
        }
    }
}

pub struct McpContext {
    pub state: AppState,
    pub user: UserAccount,
    pub token: ApiTokenInfo,
    pub client: reqwest::Client,
}

pub trait McpAppProvider: Send + Sync {
    fn app_id(&self) -> &'static str;
    fn tools(&self) -> Vec<McpToolDef>;
    fn call_tool<'a>(
        &'a self,
        ctx: &'a McpContext,
        tool_name: &'a str,
        args: Value,
    ) -> Pin<Box<dyn Future<Output = Result<McpToolResult, McpError>> + Send + 'a>>;
}

pub struct McpRegistry {
    providers: Vec<Box<dyn McpAppProvider>>,
}

impl McpRegistry {
    pub fn default_registry() -> Self {
        Self {
            providers: vec![
                Box::new(super::drive::DriveMcpProvider),
                Box::new(super::tasks::TasksMcpProvider),
                Box::new(super::notes::NotesMcpProvider),
            ],
        }
    }

    pub fn available_scopes_for_user(&self, state: &AppState, user: &UserAccount) -> Vec<String> {
        let mut scopes = Vec::new();
        for p in &self.providers {
            let app_id = p.app_id();
            if state
                .storage
                .user_has_app(&user.id, user.role, app_id)
                .unwrap_or(false)
            {
                scopes.push(format!("{app_id}:read"));
                scopes.push(format!("{app_id}:write"));
            }
        }
        scopes
    }

    pub fn list_tools(&self, ctx: &McpContext) -> Vec<Value> {
        let mut out = Vec::new();
        for p in &self.providers {
            let app_id = p.app_id();
            if !ctx
                .state
                .storage
                .user_has_app(&ctx.user.id, ctx.user.role, app_id)
                .unwrap_or(false)
            {
                continue;
            }
            for t in p.tools() {
                let needed_scope = format!("{app_id}:{}", t.access.scope_suffix());
                if ctx.token.scopes.iter().any(|s| s == &needed_scope) {
                    out.push(json!({
                        "name": t.name,
                        "description": t.description,
                        "inputSchema": t.input_schema,
                    }));
                }
            }
        }
        out
    }

    pub async fn call_tool(
        &self,
        ctx: &McpContext,
        tool_name: &str,
        args: Value,
    ) -> Result<McpToolResult, McpError> {
        for p in &self.providers {
            let app_id = p.app_id();
            if let Some(def) = p.tools().into_iter().find(|t| t.name == tool_name) {
                if !ctx
                    .state
                    .storage
                    .user_has_app(&ctx.user.id, ctx.user.role, app_id)
                    .unwrap_or(false)
                {
                    return Err(McpError::new(format!("App '{app_id}' is disabled for this user")));
                }
                let needed_scope = format!("{app_id}:{}", def.access.scope_suffix());
                if !ctx.token.scopes.iter().any(|s| s == &needed_scope) {
                    return Err(McpError::new(format!(
                        "Token lacks required scope '{needed_scope}'"
                    )));
                }
                return p.call_tool(ctx, tool_name, args).await;
            }
        }
        Err(McpError::new(format!("Unknown tool: {tool_name}")))
    }
}
