<p align="center">
  <img src="crates/crema/assets/brand/mokka-mark.svg" alt="" width="72" height="72">
</p>

<h1 align="center">Mokka Barista</h1>

<p align="center">
  A modular, self-hosted file server written in Rust — inspired by OpenCloud, compatible with WebDAV clients, and run with Docker Compose.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-3EE6B0?style=flat-square"></a>
  <img alt="Rust 2024 edition" src="https://img.shields.io/badge/rust-2024_edition-0B2545?style=flat-square&logo=rust">
  <img alt="Docker Compose" src="https://img.shields.io/badge/deploy-docker_compose-13315C?style=flat-square&logo=docker&logoColor=white">
</p>

<p align="center">
  <a href="https://thaberkern.github.io/Mokka-Barista/"><strong>Documentation</strong></a> ·
  <a href="https://thaberkern.github.io/Mokka-Barista/user/">User Guide</a> ·
  <a href="https://thaberkern.github.io/Mokka-Barista/operator/">Operator Guide</a> ·
  <a href="https://thaberkern.github.io/Mokka-Barista/operator/reverse-proxy">Reverse Proxy (Caddy, Traefik &amp; Nginx)</a>
</p>

<p align="center">
  <img src="docs/screenshots/files-light.jpg" alt="Mokka Barista file browser" width="900">
</p>

## Features

- **Your files, your server** — personal files, shared **Spaces** with custom colors, **Favorites**, and sharing with individual users or groups.
- **Works with existing clients** — WebDAV (`PROPFIND`, ranges, `If-Match`/`If-None-Match`, `MOVE`/`COPY`, …), OpenCloud chunked uploads, TUS resumable uploads and OCS/LibreGraph endpoints, so standard WebDAV and OpenCloud-style clients can connect.
- **Modern web interface** — list and grid views with sorting and type filters, resumable uploads of files and whole folders (drag and drop, progress, conflict handling), a trash with undo, a preview overlay for images, PDFs, media, text and Markdown, bulk actions with ZIP download, keyboard shortcuts, and light/dark mode. Available in English and German.
- **Built-in editors** — edit text and Markdown files (syntax or WYSIWYG mode) in the browser; create and edit office documents (ODF, Word, Excel, PowerPoint, RTF, CSV) with **Collabora Online** via WOPI.
- **Thumbnails** for images and PDFs, rendered by [imagor](https://github.com/cshum/imagor) and cached.
- **Full-text search** across file names and text content, powered by [tantivy](https://github.com/quickwit-oss/tantivy).
- **Multi-user** — Argon2id password hashing, role-based access, and an admin area for users, groups and spaces (activity, storage use, lockout protection).
- **Desktop sync** — `drip`, a small CLI/daemon that syncs a local folder in both directions with conflict handling.

## Screenshots

| Thumbnail grid (dark mode) | Markdown editor |
|---|---|
| <img src="docs/screenshots/photos-grid-dark.jpg" alt="Photo folder in grid view, dark mode" width="440"> | <img src="docs/screenshots/markdown-editor.jpg" alt="Markdown editor with syntax highlighting" width="440"> |
| **Settings** | **Sign-in** |
| <img src="docs/screenshots/settings.jpg" alt="Settings page with theme, language and client addresses" width="440"> | <img src="docs/screenshots/login-dark.jpg" alt="Sign-in page, dark mode" width="440"> |

## Installation

### Requirements

- Linux or macOS with **Docker** and **Docker Compose v2** (`docker compose version`)
- At least **4 GB of RAM** available to Docker during the build (the Rust services are compiled one after another) and about 5 GB of disk space for images
- Free ports **3001** (web UI), **8080** (file API / WebDAV) and **9980** (Collabora)

### Quick start

```bash
git clone https://github.com/thaberkern/mokka-barista.git
cd mokka-barista
./scripts/install.sh
```

The install script:

1. creates a `.env` file with random secrets (only if none exists yet),
2. validates `compose.yaml`,
3. pulls `imagor` and Collabora and builds the four Rust services, one at a time,
4. starts the stack in the background.

The first build takes several minutes. Afterwards, open **http://localhost:3001** and sign in with **`admin` / `admin`**.

> [!IMPORTANT]
> Set your own `AUTH_USER` / `AUTH_PASS` in `.env` before exposing the server, then run `docker compose up -d`. The backend creates that account on start if it does not exist yet, **and always accepts these credentials as a fallback login** — so changing the password under **Profile → Security** alone does not retire `admin` / `admin`.

### Manual installation

If you prefer to run the steps yourself:

```bash
cp /dev/null .env && chmod 600 .env
cat >> .env <<EOF
AUTH_USER=admin
AUTH_PASS=change-me
AUTH_TOKEN=$(openssl rand -hex 24)
IMAGOR_SECRET=$(openssl rand -hex 24)
WOPI_SECRET=$(openssl rand -hex 24)
PUBLIC_BOILER_URL=http://localhost:8080
EOF

for service in boiler crema ristretto cupping; do docker compose build "$service"; done
docker compose up -d
docker compose ps
```

### Configuration

All settings are read from `.env` next to `compose.yaml`:

| Variable | Default | Purpose |
|---|---|---|
| `AUTH_USER` / `AUTH_PASS` | `admin` / `admin` | Admin account: created on start if missing, and always accepted as a fallback login |
| `AUTH_TOKEN` | `dev-token` | Shared service token between the backend and the web UI, thumbnailer and search |
| `IMAGOR_SECRET` | `dev-secret` | Signs thumbnail URLs between `ristretto` and `imagor` |
| `WOPI_SECRET` | `dev-wopi-secret` | Signs Collabora (WOPI) access tokens |
| `PUBLIC_BOILER_URL` | `http://localhost:8080` | Address of the file API as users see it; shown on the settings page for WebDAV and sync clients |
| `COLLABORA_SERVER_NAME` | `localhost:9980` | Host (and port) of Collabora as users' browsers reach it |
| `COLLABORA_FRAME_ANCESTORS` | `localhost:3001` | Host of the web UI as users see it; Collabora only allows being embedded there |
| `COLLABORA_SSL_TERMINATION` | `false` | Set to `true` when a reverse proxy serves Collabora via HTTPS |

> [!WARNING]
> The defaults are meant for local testing only. Always use the generated secrets for anything reachable from other machines, and put the stack behind a reverse proxy with TLS (for example Caddy, Traefik or nginx) — the services themselves speak plain HTTP.

### Ports

| Port | Service | Description |
|---|---|---|
| `3001` | `crema` | Web interface |
| `8080` | `boiler` | File API, WebDAV, TUS, OCS |
| `9980` | `collabora` | Collabora Online (office editing) |

`ristretto`, `imagor` and `cupping` are only reachable inside the Compose network.

## Connecting clients

**WebDAV** — use the address shown under **Settings → Connect clients**, e.g.

```
http://localhost:8080/remote.php/dav/files/<username>/
```

with your Mokka Barista username and password.

**Desktop sync (`drip`)** — runs natively on your computer, outside Docker, and requires a [Rust toolchain](https://rustup.rs):

```bash
cargo run --release -p mokkabarista-drip -- sync \
  --local-dir ~/MokkaSync \
  --server-url http://localhost:8080 \
  --token <AUTH_TOKEN from .env> \
  --watch --interval 5
```

`drip status --local-dir ~/MokkaSync` shows the local sync state.

## Operations

| Command | Purpose |
|---|---|
| `./scripts/update.sh` | Pull the repository and base images, rebuild and restart |
| `./scripts/backup.sh [dir]` | Consistent backup of all volumes and `.env` as `.tar.gz` |
| `./scripts/restore.sh <archive.tar.gz>` | Stop the stack, restore volumes and `.env`, start again |
| `./scripts/smoke_compose.sh` | HTTP and WebDAV smoke test against the running stack |
| `docker compose logs -f <service>` | Follow the logs of one service |
| `docker compose down` | Stop the stack (data stays in the Docker volumes) |

Data lives in the volumes `boiler_data` (files and SQLite database), `cupping_index` (search index) and `ristretto_cache` (thumbnails).

## Architecture

```mermaid
flowchart LR
  Browser -->|:3001| crema[crema<br/>Web UI]
  Clients[WebDAV / OpenCloud<br/>clients, drip] -->|:8080| boiler
  crema --> boiler[boiler<br/>Files, WebDAV, API]
  crema --> ristretto[ristretto<br/>Thumbnails]
  crema --> cupping[cupping<br/>Search]
  ristretto --> imagor[(imagor)]
  boiler -- events --> ristretto
  boiler -- events --> cupping
  boiler <-->|WOPI| collabora[(Collabora)]
```

| Component | Crate / image | Role |
|---|---|---|
| **boiler** | `mokkabarista-boiler` | Backend: file storage, SQLite metadata, WebDAV, TUS, OCS, LibreGraph, WOPI, users and permissions |
| **crema** | `mokkabarista-crema` | Server-rendered web interface |
| **ristretto** | `mokkabarista-ristretto` | Signed, caching thumbnail service in front of `imagor` |
| **cupping** | `mokkabarista-cupping` | Full-text and file name search index |
| **drip** | `mokkabarista-drip` | Desktop sync client (not part of Compose) |
| **core** | `mokkabarista-core` | Shared models and protocol types |
| imagor | `shumc/imagor` | Image and PDF processing |
| Collabora | `collabora/code` | Office editing via WOPI |

Design decisions are documented in [ARCHITECTURE.md](ARCHITECTURE.md), the roadmap in [PLAN.md](PLAN.md) and the per-component release history in [CHANGELOG.md](CHANGELOG.md) (all in German).

## Development

All Rust components live in one Cargo workspace under `crates/`. Without a local Rust toolchain, run Cargo in Docker:

```bash
docker run --rm -v "$(pwd):/app" -w /app rust:1-bookworm cargo test --workspace
```

Test a single crate:

```bash
cargo test -p mokkabarista-boiler
```

After changing a service, rebuild and restart only that one:

```bash
docker compose build crema && docker compose up -d crema
```

All components share one version, set in the root `Cargo.toml` (`[workspace.package]`). When you bump it, add an entry to `CHANGELOG.md`; releases are tagged `v<version>`.

## License

Mokka Barista is licensed under the [Apache License 2.0](LICENSE).

The bundled [Geist](https://github.com/vercel/geist-font) fonts are licensed under the SIL Open Font License 1.1 (see [`crates/crema/assets/fonts/NOTICE.md`](crates/crema/assets/fonts/NOTICE.md)). imagor and Collabora Online run as separate containers under their own licenses.
