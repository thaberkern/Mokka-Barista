# Backup, Restore & Updates

Operational scripts live in `scripts/` and are designed for repeatable Linux server maintenance.

## Backup (`scripts/backup.sh`)

Creates a consistent `.tar.gz` archive containing `.env` and the persistent Docker volumes (`boiler_data`, `ristretto_cache`, `cupping_index`):

```bash
./scripts/backup.sh /var/backups/mokka-barista
```

`boiler_data` contains the SQLite database (`metadata.db`), Drive blobs (`blobs/`), user avatars, and Notes Markdown/asset files (`notes/`).

## Restore (`scripts/restore.sh`)

Restores `.env` and Docker volumes from a backup archive created by `backup.sh`:

```bash
./scripts/restore.sh /var/backups/mokka-barista/mokka-barista-YYYYMMDD-HHMMSS.tar.gz
```

## Updates (`scripts/update.sh`)

Pulls the latest Git revision, updates upstream images (`imagor`, `collabora`), rebuilds the Rust services, and restarts the stack cleanly:

```bash
./scripts/update.sh
```

## Post-Update Smoke Checks (`scripts/smoke_compose.sh`)

Run the end-to-end smoke check against the running stack to verify health checks, authentication, WebDAV, and search:

```bash
./scripts/smoke_compose.sh
```
