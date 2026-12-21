#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT_DIR}"

if ! command -v docker >/dev/null 2>&1; then
  echo "Fehler: docker ist nicht installiert." >&2
  exit 1
fi
if ! docker compose version >/dev/null 2>&1; then
  echo "Fehler: docker compose (v2) ist nicht verfügbar." >&2
  exit 1
fi

gen_secret() {
  if command -v openssl >/dev/null 2>&1; then
    openssl rand -hex 24
  else
    head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n'
  fi
}

if [[ ! -f .env ]]; then
  echo "[1/4] Erstelle .env mit zufälligen Secrets..."
  cat > .env <<EOF
AUTH_USER=admin
AUTH_PASS=admin
AUTH_TOKEN=$(gen_secret)
IMAGOR_SECRET=$(gen_secret)
WOPI_SECRET=$(gen_secret)
EOF
  chmod 600 .env
else
  echo "[1/4] .env existiert bereits, wird beibehalten."
fi

if [[ -x "${ROOT_DIR}/scripts/ai.sh" ]]; then
  "${ROOT_DIR}/scripts/ai.sh" --from-installer
fi

echo "[2/4] Validiere compose.yaml..."
docker compose config --quiet

echo "[3/4] Lade Basis-Images und baue Mokka-Barista-Services..."
docker compose pull imagor collabora || true
# Nacheinander bauen: parallele Rust-Release-Builds brauchen mehr als 4 GB RAM
for service in boiler crema ristretto cupping; do
  docker compose build "${service}"
done
if grep -qE '^COMPOSE_PROFILES=.*\bai\b' .env 2>/dev/null; then
  docker compose build vision
fi

echo "[4/4] Starte Stack im Hintergrund..."
docker compose up -d

echo "Installation abgeschlossen. Web-UI erreichbar unter http://localhost:3001"
