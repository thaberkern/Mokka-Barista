# Configuration Reference

All services are configured via environment variables in `.env` (loaded automatically by `compose.yaml`).

## `boiler` (Core Backend)

| Variable | Default | Description |
|---|---|---|
| `BIND_ADDR` | `0.0.0.0:8080` | Internal listen address. |
| `DATA_DIR` | `/data` | Persistent storage root (`metadata.db`, `blobs/`, `notes/`). |
| `AUTH_USER` | `admin` | Seed admin username. |
| `AUTH_PASS` | `secret` | Seed admin password (change immediately in production). |
| `AUTH_TOKEN` | `dev-token` | Internal service bearer token used by `ristretto` and `cupping`. |
| `TUS_MAX_SIZE` | `1073741824` | Max TUS resumable upload size in bytes (1 GiB default). |
| `RISTRETTO_URL` | `http://ristretto:8081` | Internal thumbnailer URL. |
| `CUPPING_URL` | `http://cupping:8082` | Internal search service URL. |
| `COLLABORA_URL` | `http://collabora:9980` | Internal Collabora Online URL for WOPI discovery. |
| `WOPI_SECRET` | — | HMAC secret for signing WOPI access tokens. |
| `WOPI_SRC_URL` | `http://boiler:8080` | Base URL that Collabora uses to reach `boiler`'s `/wopi/files/*` endpoints. |
| `MCP_AUDIT_RETENTION_DAYS` | `90` | Days to keep entries in `mcp_audit_log` before automatic cleanup. |
| `TRUST_PROXY_HEADERS` | `false` | Take the client address for the login rate limit from `X-Forwarded-For` (right-most entry) or `X-Real-IP`. Enable **only** if `boiler` is reachable solely through your reverse proxy; otherwise clients can forge these headers. In `compose.yaml`: `BOILER_TRUST_PROXY_HEADERS`. See [Reverse Proxy](./reverse-proxy.md#client-addresses-and-the-login-rate-limit). |

## `crema` (Web UI)

| Variable | Default | Description |
|---|---|---|
| `BIND_ADDR` | `0.0.0.0:3001` | Internal listen address. |
| `BOILER_URL` | `http://boiler:8080` | Internal `boiler` URL. |
| `PUBLIC_BOILER_URL` | `http://localhost:8080` | Public `boiler` URL shown in Settings (WebDAV, `drip`, and MCP client snippet). |
| `BOILER_AUTH_TOKEN` | `dev-token` | Service token matching `boiler`'s `AUTH_TOKEN`. |
| `RISTRETTO_URL` | `http://ristretto:8081` | Internal thumbnailer URL. |
| `CUPPING_URL` | `http://cupping:8082` | Internal search service URL. |
| `DOCS_URL` | `https://thaberkern.github.io/Mokka-Barista/` | External documentation link shown in Settings and the profile menu. Set to an empty string (`DOCS_URL=`) to hide the link. |
| `TRUST_PROXY_HEADERS` | `false` | Same as for `boiler`, for browser logins through the web UI: `crema` passes the browser's address to `boiler`, authenticated with `BOILER_AUTH_TOKEN`. Enable when `crema` sits behind your reverse proxy. In `compose.yaml`: `CREMA_TRUST_PROXY_HEADERS`. |

## `cupping` (Full-Text Search & Content Indexing)

| Variable | Default | Description |
|---|---|---|
| `INDEX_DIR` | `/index` | Tantivy index and SQLite job queue / extraction cache directory. |
| `BOILER_URL` | `http://boiler:8080` | Internal `boiler` URL to download files and EXIF metadata. |
| `BOILER_AUTH_TOKEN` | `dev-token` | Service token matching `boiler`'s `AUTH_TOKEN`. |
| `RISTRETTO_URL` | `http://ristretto:8081` | Used to downscale large images and convert HEIC/HEIF before OCR. |
| `EXTRACT_WORKERS` | `1` | Number of concurrent background extraction workers (`nice -n 10`). |
| `EXTRACT_PDF` | `true` | Enable PDF text extraction (`pdftotext`). |
| `EXTRACT_OFFICE` | `true` | Enable pure-Rust Office extraction (`.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp`). |
| `EXTRACT_OCR` | `true` | Enable Tesseract OCR for images and scanned PDFs. |
| `EXTRACT_PHOTO_META` | `true` | Index camera EXIF, month/date, and offline reverse-geocoded city names. |
| `OCR_LANGUAGES` | `deu+eng+spa` | Tesseract language packs (`-l`). |
| `OCR_MIN_CONFIDENCE` | `60` | Minimum TSV word confidence (0–100) for OCR tokens. |
| `OCR_PDF_MAX_PAGES` | `10` | Maximum pages rendered with `pdftoppm` for scanned PDFs. |
| `GEOCODE_DATA_PATH` | *(unset)* | Optional path to a GeoNames `cities15000.txt` file (falls back to built-in city table). |
| `EXTRACT_VISUAL` | `false` | Enable optional local visual image search embeddings via `grader` (also set `COMPOSE_PROFILES=ai`). |
| `GRADER_URL` | `http://grader:8083` | Internal URL of the optional `grader` container. |
| `GRADER_MIN_SCORE` | `0.22` | Minimum cosine similarity score for visual text-to-image search hits. |
| `GRADER_SIMILAR_MIN_SCORE` | `0.70` | Minimum cosine similarity score for `GET /similar/{node_id}`. |
| `GRADER_TIMEOUT_SECS` | `30` | Timeout in seconds for `grader` embedding requests. |

## `grader` (Optional Local Visual Image Search, Profile `ai`)

Enabled only when `COMPOSE_PROFILES=ai` and `EXTRACT_VISUAL=true` are set (or via `./scripts/ai.sh`):

| Variable | Default | Description |
|---|---|---|
| `COMPOSE_PROFILES` | *(unset)* | Set to `ai` to include the `grader` container in `docker compose`. |
| `GRADER_MODEL` | `small` | Model preset: `small` (SigLIP2 224px INT8, ~500–700 MB RAM) or `base` (SigLIP2 384px INT8, ~1.2–1.8 GB RAM). |
| `GRADER_THREADS` | `1` | `OMP_NUM_THREADS` for ONNX Runtime CPU inference. |
| `GRADER_HF_REPO` | *(preset default)* | Optional override for the Hugging Face ONNX repository. |

## `collabora` (Collabora Online)

| Variable | Description |
|---|---|
| `COLLABORA_SERVER_NAME` | Public hostname of your Collabora instance (e.g. `office.example.com`). |
| `COLLABORA_SSL_TERMINATION` | Set to `true` when terminating TLS at Caddy/Nginx. |
| `COLLABORA_FRAME_ANCESTORS` | Public origin(s) of `crema` allowed to embed the editor iframe (e.g. `https://cloud.example.com`). |
