#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT_DIR}"

if [[ -d .git ]] && command -v git >/dev/null 2>&1; then
  echo "[1/4] Aktualisiere Git-Repository..."
  git pull --ff-only
else
  echo "[1/4] Kein Git-Repo oder git nicht verfügbar, überspringe git pull."
fi

echo "[2/4] Lade aktuelle Images (imagor, collabora)..."
docker compose pull imagor collabora || true

echo "[3/4] Baue und starte Services neu..."
# Nacheinander bauen: parallele Rust-Release-Builds brauchen mehr als 4 GB RAM
for service in boiler crema ristretto cupping; do
  docker compose build "${service}"
done
docker compose up -d --remove-orphans

echo "[4/4] Bereinige ungenutzte Images..."
docker image prune -f >/dev/null 2>&1 || true

echo "Update abgeschlossen."
docker compose ps
