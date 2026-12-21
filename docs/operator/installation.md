# Installation

## Requirements

- Linux or macOS host with **Docker** and **Docker Compose v2** (`docker compose version`)
- At least **4 GB of RAM** available to Docker during builds and **5 GB** of free disk space
- Ports **3001** (`crema`), **8080** (`boiler`), and **9980** (`collabora`) available (or terminated behind a [Reverse Proxy](/operator/reverse-proxy))

## Guided Linux Installation (`scripts/install.sh`)

On a Linux server, use the included installer script to generate strong random secrets, create `.env`, build images, and start the stack:

```bash
git clone https://github.com/thaberkern/Mokka-Barista.git
cd Mokka-Barista
./scripts/install.sh
```

The script checks Docker/Compose, creates `.env` with generated `AUTH_TOKEN`, `IMAGOR_SECRET`, and `WOPI_SECRET` values, optionally asks whether to enable the **local visual image search** (`vision` AI profile with hardware detection & model recommendation), builds the containers sequentially, and starts the stack.

## Optional Visual Image Search (`scripts/ai.sh`)

You can enable, disable, or switch the local CPU visual image search model at any time after installation using the interactive helper script:

```bash
./scripts/ai.sh
# or non-interactively:
./scripts/ai.sh status
./scripts/ai.sh enable small   # or: base
./scripts/ai.sh disable
```

| Preset (`VISION_MODEL`) | Min. Server RAM (total) | `vision` Container RAM | Min. CPU | Disk (Weights) | Typical Speed (CPU) |
|---|---|---|---|---|---|
| **`small`** *(Recommended)* | **4 GB** | ~500–700 MB | 2 cores (x86_64 / ARM64) | ~500 MB | ~0.3–1.0 s / photo |
| **`base`** *(Higher detail, 384 px)* | **6–8 GB** | ~1.2–1.8 GB | 4 cores (x86_64 / ARM64) | ~1.5 GB | ~1.0–2.5 s / photo |

Without activation (`COMPOSE_PROFILES=ai` + `EXTRACT_VISUAL=true`), the `vision` container is neither built nor started.

## Manual Installation

1. Clone the repository and copy `.env.example` (or create `.env` using the [Configuration Reference](/operator/configuration)):

```bash
git clone https://github.com/thaberkern/Mokka-Barista.git
cd Mokka-Barista
```

2. Validate your Compose configuration:

```bash
docker compose config --quiet
```

3. Build and start the stack:

```bash
docker compose up --build -d
```

4. Verify the running services with the built-in smoke test:

```bash
./scripts/smoke_compose.sh
```

5. Open `http://localhost:3001` in your browser and sign in with your configured `AUTH_USER` / `AUTH_PASS` credentials.

> **Production deployments:** Always place Mokka Barista behind a TLS-terminating reverse proxy. See [Reverse Proxy & HTTPS](/operator/reverse-proxy).
