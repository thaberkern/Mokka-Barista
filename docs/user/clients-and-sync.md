# Clients, Sync & MCP for AI Agents

## WebDAV Clients

Find your WebDAV URL under **Settings → Connect clients** (typically `https://files.example.com/dav/`). Authenticate with your Mokka Barista username and password.

- **macOS Finder:** Press `⌘K` (*Connect to Server*) and enter your WebDAV URL.
- **Windows Explorer:** *Map network drive* → enter your WebDAV URL.
- **Linux (GNOME Files / Dolphin):** Connect using `davs://files.example.com/dav/`.
- **iOS / Android:** Compatible with standard WebDAV and OpenCloud/ownCloud mobile apps.

## Desktop Sync (`drip`)

`mokkabarista-drip` is a standalone Rust CLI/daemon that keeps a local directory in two-way sync with `boiler` using the OpenCloud-compatible WebDAV/TUS protocol, complete with conflict handling.

## AI Agents via MCP

Connect AI agents (OpenCode, Claude, Cursor) safely over Streamable HTTP (`POST /mcp`) using scoped Personal Access Tokens. See the full [MCP & AI Agents](/user/mcp-ai-agents) guide for token setup, client configuration, and the complete Drive, Tasks, and Notes tool catalog.
