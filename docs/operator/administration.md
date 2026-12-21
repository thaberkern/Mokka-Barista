# Administration

Administrators (`role = admin`) can access the **Admin** area via the sidebar (`/admin`).

## Dashboard & Service Health Monitoring

The top cards on `/admin` provide a live operational snapshot:

- **Users** (total and active count)
- **Groups** and total memberships
- **Spaces** across the server
- **Storage** used across all users
- **Search Index Health** (queried live from `cupping`'s `GET /status` with a 2-second timeout so `/admin` stays responsive even if `cupping` is restarting): shows **indexed** document count, **queued** extraction jobs, **failed** jobs, and whether **OCR** is active (`on`/`off`).

### System Health Tab (`/admin?tab=health`) & Server Console

Mokka Barista provides a unified aggregated health report (`GET /api/admin/health`) available both in the **System Health** admin tab (`/admin?tab=health`) and on the server console:

- **Overall status (`ok` / `degraded` / `down`)** with per-service latency, version, and uptime (`boiler`, `crema`, `cupping`, `ristretto`, `imagor`, `collabora`, plus `vision` when `EXTRACT_VISUAL=true`).
- **Indexing & OCR (`cupping`):** indexed count, queue breakdown (`due` vs. retry `backoff`), failed count with recent error details, worker/DB stats, and active extractors.
- **Visual Image Search (`vision`, when active):** model/preset, readiness, RSS memory usage, embedded/pending/failed photo counts, and text query counters.
- **Storage & Uploads (`boiler`):** volume disk usage (`DATA_DIR` with warnings at 85% / 95%), SQLite DB sizes, file/folder/trash/share counts, and active vs. stale TUS uploads (> 24 h).
- **Thumbnails & Events (`ristretto`):** persistent SQLite cache hits/misses, disk usage, `imagor` errors, and persistent internal event delivery failures.
- **Operational Security Warnings:** detects active default secrets (`AUTH_TOKEN`, `WOPI_SECRET`) and checks against SQLite whether the `admin` account still uses the default seed password `"admin"`.

#### Interactive Console Menu (`scripts/health.sh`) & CLI

Run the interactive menu on the server:

```bash
./scripts/health.sh
```

Or invoke individual health and repair commands directly (exit codes: `0` = ok, `1` = degraded, `2` = down):

```bash
./scripts/health.sh status              # human-readable system health report
./scripts/health.sh json                # machine-readable JSON for monitoring/cron
./scripts/health.sh retry-index         # re-queue failed cupping indexing jobs
./scripts/health.sh cleanup-uploads     # remove stale TUS uploads (> 24 h)
./scripts/health.sh rebuild-index --yes # rebuild full-text search index
./scripts/health.sh rebuild-visual --yes # recompute visual image embeddings
./scripts/health.sh ai                  # open interactive AI config (scripts/ai.sh)
```

Under the hood, `scripts/health.sh` executes `docker compose exec boiler mokkabarista-boiler health` / `repair ...`.

### Service Health Endpoints

All backend services expose lightweight internal health/status endpoints wired into `compose.yaml`:

- `boiler`: `GET /healthz`, `GET /status.php`, `GET /api/admin/health` (admin-only)
- `crema`: `GET /healthz`
- `ristretto`: `GET /healthz`, `GET /status` (persistent cache & `imagor` stats)
- `cupping`: `GET /healthz`, `GET /status` (queue, extractors, recent failures, visual stats)
- `vision` *(optional)*: `GET /healthz`, `GET /status` (model readiness, RSS, embedding counters)

Run `./scripts/smoke_compose.sh` to verify all health checks and core workflows end to end.

## Users Tab

- Create accounts with display name, email, role (`user` or `admin`), language (`de`/`en`), and password generator.
- Edit profiles, reset passwords, deactivate accounts, or delete users.
- **Lockout protection:** `boiler` prevents demoting, deactivating, or deleting yourself or the last active admin. Deleting a user transfers their Drive files to the deleting admin and cleans up personal tokens, favorites, and shares.

## Groups Tab

- Create, rename, and delete user groups and manage memberships.
- **Per-group App & MCP permissions:** Each group card lists all apps (`Files`, `Tasks`, `Notes`, and any external links) plus **MCP access (AI Agents)**:
  - **Opt-out default:** Apps and MCP are enabled by default for users without groups and for new groups.
  - **OR semantics:** If a user belongs to multiple groups, an app or MCP is enabled as long as at least one group permits it.
  - **Admin bypass:** Users with role `admin` always retain access to all apps and MCP.
  - **Core app:** `Files` (`drive`) is always enabled.

## Spaces Tab

Inspect all shared Spaces, their owners, direct/group members, permissions (`read`/`write`), and storage usage.

## Apps Tab

- View all built-in apps (`Files`, `Tasks`, `Notes`).
- Create, edit, and delete **external app links** shown in the 3×3 header app switcher (URLs must use `http://` or `https://` and open in a new tab with `noopener noreferrer`).

## MCP-Audit Tab

Review the global audit log of all MCP tool invocations across all users (timestamp, username, token name, tool name, compact target, success/error status, and duration in milliseconds).
