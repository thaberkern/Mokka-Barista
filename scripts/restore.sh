#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Verwendung: $0 <pfad-zum-backup.tar.gz>" >&2
  exit 1
fi

ARCHIVE="$1"
if [[ ! -f "${ARCHIVE}" ]]; then
  echo "Fehler: Backup-Datei '${ARCHIVE}' nicht gefunden." >&2
  exit 1
fi

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT_DIR}"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

PROJECT_NAME="$(docker compose config --format json | sed -n 's/.*"name": *"\([^"]*\)".*/\1/p' | head -n1)"
PROJECT_NAME="${PROJECT_NAME:-$(basename "${ROOT_DIR}")}"

echo "[1/4] Entpacke Backup-Archiv..."
tar -xzf "${ARCHIVE}" -C "${TMP_DIR}"

echo "[2/4] Stoppe laufende Container..."
docker compose down

if [[ -f "${TMP_DIR}/.env" ]]; then
  cp "${TMP_DIR}/.env" .env
  chmod 600 .env
fi

echo "[3/4] Stelle Volumes wieder her..."
for vol in boiler_data cupping_index ristretto_cache; do
  if [[ -f "${TMP_DIR}/${vol}.tar.gz" ]]; then
    FULL_VOL="${PROJECT_NAME}_${vol}"
    docker volume create "${FULL_VOL}" >/dev/null
    docker run --rm \
      -v "${FULL_VOL}:/dst" \
      -v "${TMP_DIR}:/src:ro" \
      alpine:3.20 \
      sh -c "rm -rf /dst/* /dst/.[!.]* 2>/dev/null || true; tar -xzf /src/${vol}.tar.gz -C /dst"
  fi
done

echo "[4/4] Starte Stack wieder..."
docker compose up -d

echo "Restore abgeschlossen."
