# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

@AGENTS.md

The rules in `AGENTS.md` (imported above) apply: crate boundaries, one shared workspace version + `CHANGELOG.md` entry on every version bump, OpenCloud protocol compatibility. `ARCHITECTURE.md` (ADRs), `PLAN.md` (roadmap) and `CHANGELOG.md` are written in **German** — keep new entries there in German and follow the existing Keep-a-Changelog style (`## [<version>] - <date>`, items prefixed with the bold component name).

## Commands

`cargo` is not installed on the host (`which cargo` fails). Run Cargo through Docker (Rust 2024 edition, `rust:1-bookworm`):

```bash
docker run --rm -v "$(pwd):/app" -w /app rust:1-bookworm cargo test --workspace
docker run --rm -v "$(pwd):/app" -w /app rust:1-bookworm cargo test -p mokkabarista-boiler
docker run --rm -v "$(pwd):/app" -w /app rust:1-bookworm cargo test -p mokkabarista-boiler --test webdav_tus <test_name>
docker run --rm -v "$(pwd):/app" -w /app rust:1-bookworm sh -c "rustup component add clippy && cargo clippy --workspace --all-targets"
```

Stack: `docker compose up --build`, validate with `docker compose config --quiet`, smoke-test a running stack with `./scripts/smoke_compose.sh`. Web UI on `:3001`, boiler on `:8080`, Collabora on `:9980`; default login `admin`/`admin`.

## Architecture

### Service topology and data flow

- **`boiler` is the only stateful source of truth.** It owns the SQLite DB and blob storage under `DATA_DIR` (`storage.rs` holds the full schema — nodes, users, groups, group_members, shares, spaces, favorites, tus_uploads, wopi_locks). Schema migrations are ad-hoc `ALTER TABLE ... ADD COLUMN` calls in `Storage::open` whose errors are ignored; add new columns the same way.
- **`crema` has no storage of its own.** It is a server-rendered UI (HTML/CSS/JS built as Rust strings in `ui.rs`, translations in `i18n.rs` for `en`/`de`; static files such as the Geist fonts in `crates/crema/assets/` are embedded with `include_bytes!` and routed in `lib.rs`). All pages go through `shell_page` and share the single `THEME_CSS` constant, which uses the "Harbor Mint" tokens from the user's StockHarbor project (`--background`, `--surface`, `--accent`, `--side`, …; `--oc-*` are legacy aliases) — use those tokens, never hard-coded colors, and set both light and `[data-mode="dark"]` values that talks to `boiler` over HTTP: WebDAV `PROPFIND` (parsed in `dav_client.rs`) for listings and the `/api/*` JSON endpoints for everything else. Login stores the user's Basic-auth credentials base64-encoded in the `mokka_auth` cookie and forwards them as `Authorization: Basic` on every boiler call.
- **Events flow one way, boiler → workers.** `boiler::events::EventDispatcher` fire-and-forget POSTs `mokkabarista_core::events::JobEvent` JSON to `{RISTRETTO_URL,CUPPING_URL}/events`. On startup boiler re-emits `FileUpserted` for every file so the search index/thumb cache rebuild. Any storage mutation that should be searchable/thumbnailed must emit an event.
- **crema `PUBLIC_BOILER_URL`** is boiler's address as users see it (default `http://localhost:8080`); the settings page shows it and the derived WebDAV URL for desktop/WebDAV clients. `BOILER_URL` is the internal compose address.
- **Profile actions report back via `?status=<key>`** (`redirect_with_status` in `lib.rs`, messages in `ui::status_alert`); add new keys in both places plus `i18n.rs`.
- **`cupping` and `ristretto` do not enforce per-user access.** They fetch content from boiler with the service token (`BOILER_AUTH_TOKEN`) and serve whatever is asked. Authorization happens in `crema` *before* proxying: `GET /api/access/{node_id}` for thumbnails and `POST /api/access/filter` to filter search hits. Keep this in mind when adding new endpoints that expose worker data.
- **`ristretto` → `imagor`:** ristretto builds HMAC-signed imagor URLs (`signer.rs`, `IMAGOR_SECRET`) that point back at its own `/internal/source` (`RISTRETTO_SELF_URL`), which streams the file from boiler; results are cached on disk keyed by node id + size + format + etag.
- **WOPI/Collabora:** `crema` requests a session via `POST /api/wopi/session/{file_id}`; boiler issues a short-lived HMAC token (`WOPI_SECRET`) and serves `/wopi/files/*`, which bypass the normal auth middleware and validate the `access_token` themselves. The editor URL is the discovery `urlsrc` plus `WOPISrc={WOPI_SRC_URL}/wopi/files/{id}` (boiler's address *as Collabora sees it*); Collabora's own browser-facing address comes from `server_name` in `compose.yaml`. The session endpoint applies `check_node_access` like WebDAV; the signed token carries user id, display name, `can_write` and the embedding page's origin, and `PutFile`/lock operations require `can_write`. New office files are created empty — Collabora turns a 0-byte file into a blank document of the extension's type.

- **File browser** lives in `crates/crema/src/ui/browser.rs` (a child module of `ui`, so it uses `ui`'s private helpers) with its stylesheet `browser.css` (injected next to `THEME_CSS`) and script `browser.js` (`include_str!`). Texts are the `(key, en, de)` table `BROWSER_TEXTS` in `i18n.rs`, also sent to the page as JSON (`window.MB.texts`). The script works on the `#file-area` element and refreshes it by fetching the current URL and swapping that element, so actions do not reload the page. Uploads go browser → crema `/tus` (proxy with the user's cookie credentials) → boiler `/tus`; crema's JSON helpers for the browser are under `/api/fs/*`, `/api/children`, `/api/zip`, `/api/usage`.
- **Trash:** deleting from the web UI calls boiler `POST /api/trash`, which moves the node to `/.trash/{uuid}` and records it in the `trash` table. `storage::is_trash_path` hides it from listings, WebDAV (404), search events, favorites and shares; restore/purge/empty go through `/api/trash/*`, and `main.rs` purges entries older than 30 days. WebDAV `DELETE` still deletes for good (sync clients expect that).
- **Admin area:** crema's `/admin` reads everything from one call, `GET /api/admin/overview` (`core::model::AdminOverview`), and renders tabs via `?tab=users|groups|spaces`; actions redirect to `/admin?tab=…&status=…` (`admin_outcome` maps boiler answers). boiler refuses admin self-lockout with `409` and the body `cannot_lock_out_self` or `last_admin`, which crema turns into messages.

### boiler auth model

`auth::require_auth` (axum middleware over the whole router) accepts, in order: the static `Bearer AUTH_TOKEN` (service-to-service, maps to the `admin` user), Basic auth against the `users` table (Argon2id), or the env `AUTH_USER`/`AUTH_PASS` fallback. Handlers read the resulting `AuthContext` from request extensions and must call `Storage::check_node_access` for permission checks. For anything that creates or replaces a path (PUT, MKCOL, MOVE/COPY destination, MCP writes, exports) use `Storage::can_write_target`, which checks the existing node or, for a new one, its parent. Exempt paths: `/healthz`, `/status.php`, `/wopi/*`.

### Paths and Spaces

All nodes live in one path namespace. Personal files are at the root; Spaces are nodes under `/spaces/{space_id}` (hidden from the personal listing in crema). WebDAV is mounted at both `/dav/...` and the OpenCloud path `/remote.php/dav/files/{user}/...`; chunked OpenCloud v1 uploads go to `/remote.php/dav/uploads/...`, TUS to `/tus`. `storage::normalize_path` is the gatekeeper for path validation. For "everything below a folder" queries use `storage::below()` (`substr(path, …) = ?`), never `LIKE 'prefix/%'`: `_` and `%` in file names are wildcards there.

### Testing conventions

Integration tests live in `crates/*/tests/` and run without network or Docker:
- Each test builds its own `Config` literal with a fresh `std::env::temp_dir()/<uuid>` data dir. **Adding a field to a `Config` struct requires updating these literals**: `boiler::config::Config` in `boiler/tests` and `drip/tests`, `crema::config::Config` in `crema/tests/web_ui.rs`.
- boiler/crema/cupping/ristretto tests drive the router in-process via `tower::ServiceExt::oneshot`. Use `EventDispatcher::new(None, None).with_test_sink(tx)` to assert on emitted `JobEvent`s.
- `drip` tests start a real boiler (`mokkabarista-boiler` is a dev-dependency) on `127.0.0.1:0` and run `sync_once` against it.
