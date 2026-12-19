#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT_DIR}"

BACKUP_DIR="${1:-${ROOT_DIR}/backups}"
TS="$(date +%Y%m%d-%H%M%S)"
ARCHIVE="${BACKUP_DIR}/mokkabarista-backup-${TS}.tar.gz"
TMP_DIR="$(mktemp -d)"

mkdir -p "${BACKUP_DIR}"

PROJECT_NAME="$(docker compose config --format json | sed -n 's/.*"name": *"\([^"]*\)".*/\1/p' | head -n1)"
PROJECT_NAME="${PROJECT_NAME:-$(basename "${ROOT_DIR}")}"

cleanup() {
  rm -rf "${TMP_DIR}"
}
trap cleanup EXIT

WAS_RUNNING=0
if docker compose ps --status running --services | grep -qE '^(boiler|cupping)$'; then
  WAS_RUNNING=1
  echo "[1/3] Stoppe boiler und cupping für konsistenten Snapshot..."
  docker compose stop boiler cupping
fi

restart_services() {
  if [[ "${WAS_RUNNING}" -eq 1 ]]; then
    echo "Starte boiler und cupping wieder..."
    docker compose start boiler cupping || true
  fi
}
trap 'restart_services; cleanup' EXIT

echo "[2/3] Sichere Volumes (boiler_data, cupping_index, ristretto_cache)..."
for vol in boiler_data cupping_index ristretto_cache; do
  FULL_VOL="${PROJECT_NAME}_${vol}"
  if docker volume inspect "${FULL_VOL}" >/dev/null 2>&1; then
    docker run --rm \
      -v "${FULL_VOL}:/src:ro" \
      -v "${TMP_DIR}:/out" \
      alpine:3.20 \
      tar -czf "/out/${vol}.tar.gz" -C /src .
  fi
done

if [[ -f .env ]]; then
  cp .env "${TMP_DIR}/.env"
fi

echo "[3/3] Erstelle Gesamtarchiv ${ARCHIVE}..."
tar -czf "${ARCHIVE}" -C "${TMP_DIR}" .

echo "Backup erfolgreich erstellt: ${ARCHIVE}"
