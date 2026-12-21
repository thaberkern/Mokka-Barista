# Clients, Sync & MCP for AI Agents

## WebDAV Clients

Find your WebDAV URL under **Settings → Connect clients** (typically `https://files.example.com/dav/`). Authenticate with your Mokka Barista username and password.

- **macOS Finder:** Press `⌘K` (*Connect to Server*) and enter your WebDAV URL.
- **Windows Explorer:** *Map network drive* → enter your WebDAV URL.
- **Linux (GNOME Files / Dolphin):** Connect using `davs://files.example.com/dav/`.
- **iOS / Android:** Compatible with standard WebDAV and OpenCloud/ownCloud mobile apps.

## Desktop Sync (`drip`)

`mokkabarista-drip` is a standalone Rust CLI/daemon that keeps a local directory in two-way sync with `boiler` using the OpenCloud-compatible WebDAV/TUS protocol, complete with conflict handling.

## AI Agents via MCP & Personal Access Tokens

If MCP access is enabled for your account, open **Settings → MCP & API Tokens**:

1. Click **Create new token**, enter a descriptive name (e.g. `OpenCode Laptop`), choose an expiration, and select the minimal **app scopes** you need:
   - `drive:read`, `drive:write`
   - `tasks:read`, `tasks:write`
   - `notes:read`, `notes:write`
2. Copy the plaintext token (`mb_pat_…`) or the ready-to-use **MCP client JSON snippet** — the secret is shown only once.
3. Paste the snippet into your MCP-compatible AI client (OpenCode, Claude, Cursor) connecting over Streamable HTTP to `<PUBLIC_BOILER_URL>/mcp`.
4. Review your **Recent MCP Activity** table under Settings at any time, or click **Revoke** to immediately invalidate a token.
