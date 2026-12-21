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
| **vision** *(optional, profile `ai`)* | `services/vision` (ONNX Runtime CPU) | `8083` (internal) | Optional local multilingual SigLIP2 embedding service for visual image search & similar photos (`small` / `base` presets). |
| **drip** | `mokkabarista-drip` | Desktop CLI | Standalone bidirectional desktop sync client (not part of `compose.yaml`). |

## Persistent Volumes

- **`boiler_data`** (`/var/lib/mokkabarista/boiler` in `boiler`): SQLite database (`metadata.db`), Drive blobs (`blobs/`), TUS/chunk uploads, user avatars, and Notes Markdown/asset files (`notes/`).
- **`ristretto_cache`** (`/var/cache/mokkabarista/ristretto` in `ristretto`): Cached thumbnails and persistent cache/error stats (`stats.sqlite`). Can be safely cleared and regenerated.
- **`cupping_index`** (`/var/lib/mokkabarista/cupping` in `cupping`): Tantivy index, SQLite extraction cache, and `f16` visual embeddings (`jobs.sqlite`). Automatically rebuilt if cleared.
- **`vision_models`** *(optional, profile `ai`)* (`/var/lib/mokkabarista/vision` in `vision`): Cached ONNX model weights downloaded once on first start.

## Next Steps

- [Installation](/operator/installation)
- [Configuration Reference](/operator/configuration)
- [Reverse Proxy & HTTPS](/operator/reverse-proxy)
