# MCP & AI Agents

Mokka Barista includes a built-in **Model Context Protocol (MCP)** server over Streamable HTTP (`POST /mcp`) so AI agents such as **OpenCode**, **Claude**, or **Cursor** can safely search, read, and work with your files, tasks, and notes.

## Creating a Personal Access Token (PAT)

If MCP access is enabled for your account (controlled per group by your administrator), open **Settings → MCP & API Tokens**:

1. Enter a descriptive **Token name** (e.g. `OpenCode Laptop`).
2. Pick an **Expiration** (`30 d`, `90 d`, `1 y`, or unlimited).
3. Select only the **Scopes** the agent needs:
   - `drive:read` / `drive:write`
   - `tasks:read` / `tasks:write`
   - `notes:read` / `notes:write`
4. Click **Create token**.
5. Copy the plaintext token (`mb_pat_…`) or the pre-filled **MCP client JSON snippet** immediately — the secret is hashed with SHA-256 and cannot be shown again.

## Client Configuration Example

Paste the generated JSON snippet from Settings into your MCP client configuration:

```json
{
  "mcpServers": {
    "mokka-barista": {
      "url": "https://files.example.com/mcp",
      "headers": {
        "Authorization": "Bearer mb_pat_your_token_here"
      }
    }
  }
}
```

## Available MCP Tools

`tools/list` dynamically exposes **only** the tools allowed by both your account's app permissions and the token's scopes:

### Drive (`drive:read` / `drive:write`)

| Tool | Scope | Description |
|---|---|---|
| `drive_list` | `drive:read` | List files and folders under a path or list accessible Spaces. |
| `drive_search` | `drive:read` | Full-text search via `cupping` (filenames, Office/PDF, OCR, photo EXIF), filtered to accessible files. |
| `drive_get_metadata` | `drive:read` | File/folder metadata including image EXIF & GPS. |
| `drive_read_file` | `drive:read` | Read UTF-8 text directly (up to 128 KB default) or extracted text/OCR for PDF, Office, and images from `cupping`. |
| `drive_read_image` | `drive:read` | Scaled image preview (max 1024 px via `ristretto`) as MCP image content for multimodal models. |
| `drive_write_file` | `drive:write` | Create or update a text file (supports `overwrite` and `if_match` ETag checks). |
| `drive_mkdir` | `drive:write` | Create directories. |
| `drive_move` | `drive:write` | Move or rename files and folders. |
| `drive_trash` | `drive:write` | Safely move a file or folder into the 30-day Trash. |

### Tasks (`tasks:read` / `tasks:write`)

| Tool | Scope | Description |
|---|---|---|
| `tasks_list_lists` | `tasks:read` | List own and shared task lists with permissions and smart-view counts. |
| `tasks_search` | `tasks:read` | Filter tasks by view, list, query, tag, priority, or assignee. |
| `tasks_create` | `tasks:write` | Create a task in a writable list. |
| `tasks_update` | `tasks:write` | Edit fields, toggle completion, or move between writable lists. |
| `tasks_delete` | `tasks:write` | Delete a task in a writable list. |

### Notes (`notes:read` / `notes:write`)

| Tool | Scope | Description |
|---|---|---|
| `notes_list` | `notes:read` | List note folders and note summaries by view, folder, or tag. |
| `notes_search` | `notes:read` | Full-text FTS5 search across accessible notes. |
| `notes_read` | `notes:read` | Read full Markdown content and metadata of a note. |
| `notes_create` | `notes:write` | Create a new Markdown note. |
| `notes_update` | `notes:write` | Update content, folder, pin status, or tags (supports `expected_version`). |
| `notes_trash` | `notes:write` | Safely move a note into 30-day Recently Deleted. |

## Safety Guardrails & Audit Log

- **No permanent deletion:** `drive_trash` and `notes_trash` always use the 30-day Trash; permanent purge, trash emptying, share changes, and admin actions are never exposed over MCP.
- **Double authorization:** Revoking a token, disabling an app for a group, or disabling MCP for a group takes effect immediately.
- **Audit transparency:** Every tool call is logged (timestamp, token name, tool, compact target, success/error, duration — never file contents or secrets). Review your own calls under **Settings → Recent MCP activity** and revoke tokens anytime.
