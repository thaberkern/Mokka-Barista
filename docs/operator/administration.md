# Administration

Administrators (`role = admin`) can access the **Admin** area via the sidebar (`/admin`).

## Dashboard & Service Health Monitoring

The top cards on `/admin` provide a live operational snapshot:

- **Users** (total and active count)
- **Groups** and total memberships
- **Spaces** across the server
- **Storage** used across all users
- **Search Index Health** (queried live from `cupping`'s `GET /status` with a 2-second timeout so `/admin` stays responsive even if `cupping` is restarting): shows **indexed** document count, **queued** extraction jobs, **failed** jobs, and whether **OCR** is active (`on`/`off`).

### Service Health Endpoints

All backend services expose lightweight health endpoints wired into `compose.yaml` Docker `healthcheck` directives:

- `boiler`: `GET http://boiler:8080/healthz` and `GET /status.php`
- `crema`: `GET http://crema:3001/healthz`
- `ristretto`: `GET http://ristretto:8081/healthz`
- `cupping`: `GET http://cupping:8082/healthz` and `GET /status` (JSON queue & extractor status)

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
