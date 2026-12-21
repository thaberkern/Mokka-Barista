# Installation

## Requirements

- Linux or macOS host with **Docker** and **Docker Compose v2** (`docker compose version`)
- At least **4 GB of RAM** available to Docker during builds and **5 GB** of free disk space
- Ports **3001** (`crema`), **8080** (`boiler`), and **9980** (`collabora`) available (or terminated behind a [Reverse Proxy](/operator/reverse-proxy))

## Guided Linux Installation (`scripts/install.sh`)

On a Linux server, use the included installer script to generate strong random secrets, create `.env`, build images, and start the stack:

```bash
git clone https://github.com/thaberkern/mokka-barista.git
cd mokka-barista
./scripts/install.sh
```

The script checks Docker/Compose, creates `.env` with generated `AUTH_PASS`, `AUTH_TOKEN`, and `WOPI_SECRET` values, builds the containers, and runs health checks.

## Manual Installation

1. Clone the repository and copy `.env.example` (or create `.env` using the [Configuration Reference](/operator/configuration)):

```bash
git clone https://github.com/thaberkern/mokka-barista.git
cd mokka-barista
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
