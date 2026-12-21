#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT_DIR}"

if ! command -v docker >/dev/null 2>&1; then
  echo "Fehler: docker ist nicht installiert." >&2
  exit 2
fi

run_boiler() {
  if [[ -t 0 && -t 1 ]]; then
    docker compose exec boiler mokkabarista-boiler "$@"
  else
    docker compose exec -T boiler mokkabarista-boiler "$@"
  fi
}

confirm_rebuild() {
  echo
  echo "ACHTUNG: Der gesamte Volltext-Index wird geleert und alle Dateien werden im Hintergrund neu indexiert."
  read -r -p "Wirklich fortfahren? [j/N]: " answer
  case "${answer}" in
    j|J|ja|JA|y|Y|yes|YES)
      run_boiler repair rebuild-index --yes
      ;;
    *)
      echo "Abgebrochen."
      ;;
  esac
}

confirm_rebuild_visual() {
  echo
  echo "ACHTUNG: Alle gespeicherten Bild-Embeddings werden geleert und im Hintergrund neu berechnet (der Textindex bleibt erhalten)."
  read -r -p "Wirklich fortfahren? [j/N]: " answer
  case "${answer}" in
    j|J|ja|JA|y|Y|yes|YES)
      run_boiler repair rebuild-visual --yes
      ;;
    *)
      echo "Abgebrochen."
      ;;
  esac
}

# Direktaufruf mit Parameter (ohne Menü)
if [[ $# -gt 0 ]]; then
  case "$1" in
    status|health)
      shift
      run_boiler health "$@"
      exit $?
      ;;
    json)
      run_boiler health --json
      exit $?
      ;;
    ps)
      docker compose ps
      exit $?
      ;;
    retry-index)
      run_boiler repair retry-index
      exit $?
      ;;
    cleanup-uploads)
      run_boiler repair cleanup-uploads
      exit $?
      ;;
    rebuild-index)
      shift
      if [[ "${1:-}" == "--yes" || "${1:-}" == "-y" ]]; then
        run_boiler repair rebuild-index --yes
      else
        confirm_rebuild
      fi
      exit $?
      ;;
    rebuild-visual)
      shift
      if [[ "${1:-}" == "--yes" || "${1:-}" == "-y" ]]; then
        run_boiler repair rebuild-visual --yes
      else
        confirm_rebuild_visual
      fi
      exit $?
      ;;
    ai)
      shift
      exec "${ROOT_DIR}/scripts/ai.sh" "$@"
      ;;
    -h|--help|help)
      cat <<'EOF'
Verwendung: ./scripts/health.sh [kommando]

Ohne Parameter startet das interaktive Menü.

Kommandos:
  status [--json]        Systemzustand anzeigen
  json                   Systemzustand als JSON ausgeben
  ps                     Docker-Compose-Container-Status anzeigen
  retry-index            Fehlgeschlagene Index-Jobs erneut einreihen
  cleanup-uploads        Verwaiste TUS-Uploads (> 24h) bereinigen
  rebuild-index [--yes]  Volltext-Index komplett neu aufbauen
  rebuild-visual [--yes] Bild-Embeddings komplett neu berechnen
  ai [...]               KI-Bildinhaltssuche konfigurieren (scripts/ai.sh)
EOF
      exit 0
      ;;
    *)
      echo "Unbekanntes Kommando: $1 (siehe --help)" >&2
      exit 2
      ;;
  esac
fi

# Interaktives Menü
while true; do
  echo
  echo "============================================="
  echo "  Mokka Barista — Systemzustand & Wartung"
  echo "============================================="
  echo "  1) Systemzustand anzeigen (health)"
  echo "  2) Systemzustand als JSON anzeigen"
  echo "  3) Container-Status (docker compose ps)"
  echo "  4) Fehlgeschlagene Index-Jobs erneut prüfen"
  echo "  5) Verwaiste TUS-Uploads (> 24h) bereinigen"
  echo "  6) Volltext-Index komplett neu aufbauen"
  echo "  7) Bild-Embeddings neu berechnen (KI-Bildsuche)"
  echo "  8) KI-Bildsuche konfigurieren (scripts/ai.sh)"
  echo "  0) Beenden"
  echo "---------------------------------------------"
  read -r -p "Auswahl [0-8]: " choice
  echo

  case "${choice}" in
    1)
      run_boiler health || true
      ;;
    2)
      run_boiler health --json || true
      ;;
    3)
      docker compose ps || true
      ;;
    4)
      run_boiler repair retry-index || true
      ;;
    5)
      run_boiler repair cleanup-uploads || true
      ;;
    6)
      confirm_rebuild || true
      ;;
    7)
      confirm_rebuild_visual || true
      ;;
    8)
      "${ROOT_DIR}/scripts/ai.sh" || true
      ;;
    0|q|Q)
      echo "Beendet."
      exit 0
      ;;
    *)
      echo "Ungültige Auswahl: ${choice}"
      ;;
  esac
done
