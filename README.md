# Mokka Barista

A modular, self-hosted file server inspired by OpenCloud, written in Rust and operated with Docker Compose.

## Architecture

Mokka Barista separates core storage, web UI, thumbnailing, full-text search, office editing, and desktop sync into decoupled components inside a single Cargo workspace:

| Component | Crate / Image | Role |
|---|---|---|
| **Core** | `mokkabarista-core` | Shared domain models, events, and OpenCloud/WebDAV/TUS/WOPI protocol types |
| **Backend** | `mokkabarista-boiler` | File & SQLite metadata store, WebDAV, TUS, OCS, LibreGraph, WOPI, RBAC |
| **Web UI** | `mokkabarista-crema` | Server-rendered Rust web interface (port `3001`) |
| **Thumbnailer** | `mokkabarista-ristretto` | Signed caching facade in front of `imagor` |
| **Image Engine** | `shumc/imagor` | Open-source image & PDF thumbnail processor (internal) |
| **Search** | `mokkabarista-cupping` | Persistent `tantivy` full-text & partial-filename search index |
| **Office** | `collabora/code` | Online office editing via WOPI (port `9980`) |
| **Desktop Sync** | `mokkabarista-drip` | Standalone bidirectional desktop sync CLI/daemon |

See [`ARCHITECTURE.md`](ARCHITECTURE.md) for Architecture Decision Records (ADRs) and [`CHANGELOG.md`](CHANGELOG.md) for per-component release notes.

## Key Features

- **OpenCloud-compatible file transfer**: WebDAV (`OPTIONS`, `PROPFIND`, `GET`/`HEAD` with `Range`, `PUT` with `If-Match`/`If-None-Match` & `X-OC-Mtime`, `MKCOL`, `DELETE`, `MOVE`, `COPY`), OpenCloud Chunking v1, TUS 1.0.0 resumable uploads, `/status.php`, `/ocs/v1.php/cloud/*`, and `/graph/v1.0/me/drives`.
- **Multi-user, groups, shares & Spaces**: Argon2id password hashing, admin user/group management, per-user/per-group sharing, Favorites, and custom-colored Spaces.
- **Built-in Web UI (`crema`)**:
  - List & thumbnail Grid views, sortable columns (folders always on top), multi-select checkboxes with bulk actions.
  - Multi-file upload modal & Drag-and-Drop, `+ New` menu (Folder, File, `.txt`, `.md`, Space).
  - Collapsible right-hand Details/Metadata sidebar, inline file preview, Collabora Online integration, and built-in Text & Markdown (Syntax / WYSIWYG) editor.
  - Per-user language (`en` fallback / `de`), Light/Dark/Auto theme, profile & avatar management.
- **Full-text & filename search (`cupping`)**: Incremental indexing via asynchronous `JobEvent`s from `boiler`.

## Quick Start (Linux Server / Docker Compose)

### Prerequisites

- Docker & Docker Compose v2 (`docker compose`)

### Install & Start

```bash
git clone <your-repo-url> mokka_barista
cd mokka_barista
./scripts/install.sh
```

The install script creates `.env` with generated random secrets (if not already present), validates `compose.yaml`, builds the Rust services, and starts the stack in the background.

- **Web UI**: `http://localhost:3001`
- **Default login**: `admin` / `admin` *(change the password right after login under **Profile**)*

## Operations & Maintenance

All operational scripts live in [`scripts/`](scripts/):

| Script | Purpose |
|---|---|
| `./scripts/install.sh` | Initial setup, `.env` secret generation, build, and startup |
| `./scripts/update.sh` | Pulls repo & base images, rebuilds and restarts services |
| `./scripts/backup.sh [dir]` | Consistent backup of `boiler_data`, `cupping_index`, `ristretto_cache`, and `.env` |
| `./scripts/restore.sh <archive.tar.gz>` | Stops stack, restores volumes & `.env`, restarts stack |
| `./scripts/smoke_compose.sh` | Runs HTTP & WebDAV smoke checks against the running stack |

## Desktop Sync Client (`mokkabarista-drip`)

`mokkabarista-drip` runs natively on your desktop (outside `compose.yaml`) and synchronizes a local folder with `boiler`:

```bash
cargo run -p mokkabarista-drip -- sync \
  --local-dir ~/MokkaSync \
  --server-url http://localhost:8080 \
  --token <AUTH_TOKEN> \
  --watch --interval 5
```

## Development & Testing

Run the full workspace test suite (requires Rust 2024 edition, or run via Docker):

```bash
docker run --rm -v "$(pwd):/app" -w /app rust:1-bookworm cargo test --workspace
```

Test a single crate:

```bash
cargo test -p mokkabarista-boiler
```

## License

Currently configured as **Apache-2.0** in [`Cargo.toml`](Cargo.toml). Add a `LICENSE` file matching your chosen open-source license before publishing.
