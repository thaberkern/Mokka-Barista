# Architecture Overview

Mokka Barista is a modular Rust workspace operated as a Docker Compose stack. Each concern lives in its own service with clear boundaries and persistent volumes.

## Services & Ports

| Service | Crate / Image | Default Port | Responsibility |
|---|---|---|---|
| **boiler** | `mokkabarista-boiler` | `8080` | Stateful core backend: SQLite metadata, blob storage, WebDAV, TUS, OCS/LibreGraph, WOPI host, Tasks, Notes, Photo Stream API, and MCP server (`POST /mcp`). |
| **crema** | `mokkabarista-crema` | `3001` | Server-rendered Web UI (Files, Photo Stream, Tasks, Notes, Search, Settings, Admin) and authenticated proxy for browser API calls. |
| **ristretto** | `mokkabarista-ristretto` | `8081` (internal) | Thumbnail facade and disk cache backed by `imagor`. |
| **imagor** | `shumc/imagor` | `8000` (internal) | Fast image resizing and HEIC/JPEG/WebP rendering. |
| **cupping** | `mokkabarista-cupping` | `8082` (internal) | Tantivy full-text search index with async extraction queue (Office, PDF, EXIF, offline reverse-geocoding, Tesseract OCR). |
| **collabora** | `collabora/code` | `9980` | Collabora Online office suite connected via WOPI. |
| **drip** | `mokkabarista-drip` | Desktop CLI | Standalone bidirectional desktop sync client (not part of `compose.yaml`). |

## Persistent Volumes

- **`boiler_data`** (`/data` in `boiler`): SQLite database (`metadata.db`), Drive blobs (`blobs/`), TUS/chunk uploads, user avatars, and Notes Markdown/asset files (`notes/`).
- **`ristretto_cache`** (`/cache` in `ristretto`): Cached thumbnails. Can be safely cleared and regenerated.
- **`cupping_index`** (`/index` in `cupping`): Tantivy index and SQLite extraction cache. Automatically rebuilt if cleared.

## Next Steps

- [Installation](/operator/installation)
- [Configuration Reference](/operator/configuration)
- [Reverse Proxy & HTTPS](/operator/reverse-proxy)
