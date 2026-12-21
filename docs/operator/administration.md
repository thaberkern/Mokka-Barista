# Administration

Administrators (`role = admin`) can access the **Admin** area via the sidebar (`/admin`).

## Dashboard Overview

The top cards summarize:

- **Users** (total and active count)
- **Groups** and total memberships
- **Spaces** across the server
- **Storage** used across all users
- **Search Index** (live status from `cupping`: indexed documents, queued jobs, failed jobs, and OCR status)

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
