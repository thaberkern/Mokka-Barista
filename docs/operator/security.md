# Security & Hardening

## Credentials & Secrets

- Replace all default values (`AUTH_PASS`, `AUTH_TOKEN`, `WOPI_SECRET`) before exposing the server to a network.
- User passwords are stored using **Argon2id** hashes in SQLite.
- `AUTH_USER` / `AUTH_PASS` seed the initial admin account; once active, manage day-to-day users through `/admin`.

## Network Exposure

- Only `crema` (`3001`), `boiler` (`8080`), and `collabora` (`9980`) need to be reachable through your [Reverse Proxy](/operator/reverse-proxy).
- Keep `ristretto`, `imagor`, and `cupping` strictly on the internal Docker Compose network (no host port bindings).

## Personal Access Tokens & MCP

- PATs (`mb_pat_…`) are generated with 256-bit OS CSPRNG entropy and stored exclusively as **SHA-256 hashes** in SQLite.
- Every MCP request (`POST /mcp`) enforces:
  1. Origin header validation (DNS-rebinding protection)
  2. Active user + valid, non-expired PAT
  3. Group-level MCP capability (`user_has_mcp`)
  4. Intersection of user app permissions (Spec 002) and token scopes (`<app_id>:read` / `<app_id>:write`)
  5. Resource-level permissions (`check_node_access`, list/note share rights)
- Destructive administrative operations (`purge`, trash emptying, share management, user/group admin) are intentionally not exposed over MCP.

## Notes, Assets & XSS Protection

- Notes Markdown files and image assets live under `DATA_DIR/notes/` using server-generated UUID filenames, completely isolated from Drive and WebDAV.
- Note image uploads validate magic bytes (PNG, JPEG, WebP, GIF only — SVG uploads are rejected) and are served with `X-Content-Type-Options: nosniff` and `Cache-Control: private` after permission verification.
- Search snippets use neutral control markers (`\u{1}`…`\u{2}`) so `crema` HTML-escapes all content before converting markers into `<mark>` tags.

## Resource Limits

- `cupping` runs in `compose.yaml` with `1.0` CPU / `1g` memory limits, `EXTRACT_WORKERS=1`, and `nice -n 10` for `pdftotext`, `pdftoppm`, and `tesseract`.
- Office ZIP extraction enforces strict ZIP-bomb limits (≤ 100 MB archive, ≤ 50 MB decompressed, ≤ 2000 entries).
