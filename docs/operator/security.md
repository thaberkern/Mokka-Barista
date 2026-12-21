# Security & Hardening

## Credentials, Sessions & Brute-Force Protection

- Replace all default values (`AUTH_PASS`, `AUTH_TOKEN`, `WOPI_SECRET`, `IMAGOR_SECRET`) before exposing the server to a network.
- User passwords are stored using **Argon2id** hashes in SQLite (verified on blocking worker threads so async request handling is never stalled).
- `AUTH_USER` / `AUTH_PASS` only seed the initial admin account on first start — once changed in the Web UI, the old seed password is immediately rejected (no environment fallback).
- **Server-side sessions:** Browser logins via `crema` issue 256-bit random session tokens (`mb_ses_…`) stored exclusively as **SHA-256 hashes** in SQLite (`30`-day TTL). Cookies are set with `HttpOnly; SameSite=Lax` and automatically include `Secure` behind HTTPS (`X-Forwarded-Proto: https` or `PUBLIC_BOILER_URL=https://…`). Logging out or changing/resetting a password revokes sessions server-side immediately.
- **Login rate limiting:** `boiler` enforces a sliding-window limit of **10 failed login attempts per 5 minutes** per client IP + username, returning `429 Too Many Requests` with a `Retry-After` header. The client IP is the TCP peer address; `X-Forwarded-For` is only used with `TRUST_PROXY_HEADERS=true` (see [Reverse Proxy](./reverse-proxy.md#client-addresses-and-the-login-rate-limit)).
- **Write targets:** Creating, moving, copying or exporting into Drive (WebDAV, MCP tools, notes export) requires write access to the existing target or, for a new item, to its parent folder.

## Network Exposure & Containers

- Only `crema` (`3001`), `boiler` (`8080`), and `collabora` (`9980`) need to be reachable through your [Reverse Proxy](/operator/reverse-proxy).
- Keep `ristretto`, `imagor`, `cupping`, and the optional `grader` service strictly on the internal Docker Compose network (no host port bindings).
- **Non-root containers:** All Mokka Barista services (`boiler`, `crema`, `ristretto`, `cupping`, `grader`) run as an unprivileged `mokka` user (`uid 1000`, `gid 1000`) inside the container, and all Compose services configure `restart: unless-stopped`.
- **Global security headers:** `crema` sets `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin`, and `X-Frame-Options: SAMEORIGIN` by default (plus CSP sandboxing on inline file downloads).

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
