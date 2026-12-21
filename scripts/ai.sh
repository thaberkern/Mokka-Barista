#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT_DIR}"

ENV_FILE="${ROOT_DIR}/.env"

detect_cpu_cores() {
  if command -v nproc >/dev/null 2>&1; then
    nproc
  elif command -v sysctl >/dev/null 2>&1; then
    sysctl -n hw.ncpu 2>/dev/null || echo 0
  else
    echo 0
  fi
}

detect_ram_mb() {
  if [[ -r /proc/meminfo ]]; then
    awk '/^MemTotal:/ { printf "%d", $2 / 1024 }' /proc/meminfo
  elif command -v sysctl >/dev/null 2>&1; then
    local bytes
    bytes="$(sysctl -n hw.memsize 2>/dev/null || echo 0)"
    echo $(( bytes / 1024 / 1024 ))
  else
    echo 0
  fi
}

get_env_val() {
  local key="$1"
  if [[ -f "${ENV_FILE}" ]]; then
    grep -E "^${key}=" "${ENV_FILE}" | tail -n 1 | cut -d= -f2- | tr -d '"' | tr -d "'" || true
  fi
}

set_env_val() {
  local key="$1"
  local val="$2"
  touch "${ENV_FILE}"
  if grep -qE "^${key}=" "${ENV_FILE}"; then
    local tmp
    tmp="$(mktemp)"
    awk -v k="${key}" -v v="${val}" 'BEGIN{FS=OFS="="} $1==k {$0=k "=" v} {print}' "${ENV_FILE}" > "${tmp}"
    mv "${tmp}" "${ENV_FILE}"
  else
    printf '%s=%s\n' "${key}" "${val}" >> "${ENV_FILE}"
  fi
  chmod 600 "${ENV_FILE}" 2>/dev/null || true
}

add_compose_profile() {
  local prof="$1"
  local cur
  cur="$(get_env_val COMPOSE_PROFILES)"
  if [[ -z "${cur}" ]]; then
    set_env_val COMPOSE_PROFILES "${prof}"
    return
  fi
  if [[ ",${cur}," == *",${prof},"* ]]; then
    return
  fi
  set_env_val COMPOSE_PROFILES "${cur},${prof}"
}

remove_compose_profile() {
  local prof="$1"
  local cur
  cur="$(get_env_val COMPOSE_PROFILES)"
  [[ -z "${cur}" ]] && return
  local updated
  updated="$(echo "${cur}" | tr ',' '\n' | grep -vx "${prof}" | paste -sd ',' - || true)"
  set_env_val COMPOSE_PROFILES "${updated}"
}

print_hardware_and_models() {
  local cores ram_mb ram_gb
  cores="$(detect_cpu_cores)"
  ram_mb="$(detect_ram_mb)"
  ram_gb="$(awk -v m="${ram_mb}" 'BEGIN { printf "%.1f", m / 1024 }')"

  echo "Erkannte Server-Hardware: ${cores} CPU-Kerne, ${ram_gb} GB RAM"
  echo
  echo "Verfügbare KI-Modelle (100 % lokal auf CPU, Deutsch & Englisch):"
  echo "  1) small  [Empfohlen] — SigLIP2 INT8 kompakt"
  echo "       Minimalanforderungen: mind. 4 GB Server-RAM (~500–700 MB Container), 2 CPU-Kerne, ~500 MB Disk"
  echo "       Geschwindigkeit:      ca. 0,3–1,0 s pro Foto"
  echo "  2) base   — SigLIP2 höherauflösend (384 px, feinere Detailerkennung)"
  echo "       Minimalanforderungen: mind. 6–8 GB Server-RAM (~1,2–1,8 GB Container), 4 CPU-Kerne, ~1,5 GB Disk"
  echo "       Geschwindigkeit:      ca. 1,0–2,5 s pro Foto"
  echo

  if (( ram_mb > 0 && ram_mb < 3800 )); then
    echo "HINWEIS: Dieser Server hat weniger als 4 GB RAM. Empfehlung: Bildinhaltssuche deaktiviert lassen."
  elif (( ram_mb >= 3800 && ram_mb < 6000 )); then
    echo "Empfehlung für diesen Server: Option 1 (small)."
  elif (( ram_mb >= 6000 && cores >= 4 )); then
    echo "Empfehlung für diesen Server: Beide Modelle (small oder base) sind gut geeignet."
  elif (( ram_mb >= 6000 )); then
    echo "Empfehlung für diesen Server: Option 1 (small) für zügige Indexierung, Option 2 (base) ebenfalls möglich."
  fi
}

print_status() {
  local profiles visual model
  profiles="$(get_env_val COMPOSE_PROFILES)"
  visual="$(get_env_val EXTRACT_VISUAL)"
  model="$(get_env_val GRADER_MODEL)"
  echo "=== KI-Bildinhaltssuche Status (grader) ==="
  echo "  EXTRACT_VISUAL:   ${visual:-false}"
  echo "  COMPOSE_PROFILES: ${profiles:-<leer>}"
  echo "  GRADER_MODEL:     ${model:-small}"
  echo
  print_hardware_and_models
  if command -v docker >/dev/null 2>&1; then
    echo
    docker compose --profile ai ps grader 2>/dev/null || true
  fi
}

enable_visual() {
  local model="${1:-small}"
  local skip_apply="${2:-false}"
  if [[ "${model}" != "small" && "${model}" != "base" ]]; then
    echo "Ungültiges Modell: ${model} (erlaubt: small, base)" >&2
    exit 2
  fi

  local prev_model ram_mb
  prev_model="$(get_env_val GRADER_MODEL)"
  ram_mb="$(detect_ram_mb)"
  if [[ "${model}" == "base" && "${ram_mb}" -gt 0 && "${ram_mb}" -lt 5800 ]]; then
    echo "WARNUNG: Für 'base' werden mind. 6 GB Server-RAM empfohlen (erkannt: $(( ram_mb / 1024 )) GB)."
  fi

  add_compose_profile "ai"
  set_env_val "EXTRACT_VISUAL" "true"
  set_env_val "GRADER_MODEL" "${model}"
  echo "Konfiguration in .env gespeichert: COMPOSE_PROFILES=ai, EXTRACT_VISUAL=true, GRADER_MODEL=${model}"

  if [[ "${skip_apply}" == "true" ]]; then
    return 0
  fi

  if ! command -v docker >/dev/null 2>&1; then
    echo "Hinweis: docker nicht gefunden — bitte Stack manuell starten."
    return 0
  fi

  echo "Baue und starte grader, cupping und boiler..."
  docker compose build grader
  docker compose up -d grader cupping boiler

  if [[ -n "${prev_model}" && "${prev_model}" != "${model}" && -t 0 ]]; then
    echo
    read -r -p "Modell wurde von '${prev_model}' auf '${model}' gewechselt. Bestehende Bild-Embeddings jetzt neu berechnen? [j/N]: " ans
    case "${ans}" in
      j|J|ja|JA|y|Y|yes|YES)
        docker compose exec -T boiler mokkabarista-boiler repair rebuild-visual --yes || true
        ;;
    esac
  fi
}

disable_visual() {
  remove_compose_profile "ai"
  set_env_val "EXTRACT_VISUAL" "false"
  echo "Konfiguration in .env aktualisiert: KI-Bildinhaltssuche deaktiviert."

  if command -v docker >/dev/null 2>&1; then
    docker compose --profile ai stop grader 2>/dev/null || true
    docker compose --profile ai rm -f grader 2>/dev/null || true
    docker compose up -d cupping boiler 2>/dev/null || true
    if [[ -t 0 ]]; then
      echo
      read -r -p "Heruntergeladene Modellgewichte (Volume grader_models) ebenfalls löschen? [j/N]: " ans
      case "${ans}" in
        j|J|ja|JA|y|Y|yes|YES)
          docker volume rm "$(basename "${ROOT_DIR}")_grader_models" 2>/dev/null || true
          ;;
      esac
    fi
  fi
}

prompt_model_choice() {
  print_hardware_and_models
  echo
  read -r -p "Modell wählen [1=small (Empfohlen), 2=base]: " mchoice
  case "${mchoice:-1}" in
    2|base|BASE) echo "base" ;;
    *) echo "small" ;;
  esac
}

run_from_installer() {
  if [[ ! -t 0 ]]; then
    return 0
  fi
  if grep -qE "^EXTRACT_VISUAL=" "${ENV_FILE}" 2>/dev/null; then
    return 0
  fi
  echo
  echo "=== Optionale lokale Bildinhaltssuche (KI-Fotosuche auf CPU) ==="
  print_hardware_and_models
  echo
  read -r -p "Lokale Bildinhaltssuche aktivieren? [j/N]: " ans
  case "${ans}" in
    j|J|ja|JA|y|Y|yes|YES)
      read -r -p "Modell wählen [1=small (Empfohlen), 2=base]: " mchoice
      local chosen="small"
      [[ "${mchoice:-1}" == "2" || "${mchoice:-}" == "base" ]] && chosen="base"
      enable_visual "${chosen}" "true"
      ;;
    *)
      echo "Bildinhaltssuche bleibt deaktiviert (kann jederzeit später mit ./scripts/ai.sh aktiviert werden)."
      ;;
  esac
}

# Direktaufrufe
if [[ $# -gt 0 ]]; then
  case "$1" in
    --from-installer)
      run_from_installer
      exit 0
      ;;
    status)
      print_status
      exit 0
      ;;
    enable)
      enable_visual "${2:-small}" "false"
      exit 0
      ;;
    disable)
      disable_visual
      exit 0
      ;;
    -h|--help|help)
      cat <<'EOF'
Verwendung: ./scripts/ai.sh [kommando]

Ohne Parameter startet das interaktive Menü.

Kommandos:
  status               Aktuellen KI-Status und Hardware-Eignung anzeigen
  enable [small|base]  KI-Bildsuche aktivieren und Modell setzen (Standard: small)
  disable              KI-Bildsuche deaktivieren und grader-Container stoppen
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
  echo "  Mokka Barista — KI-Bildinhaltssuche (Spec 008)"
  echo "============================================="
  echo "  1) KI-Bildsuche aktivieren / Modell wechseln (small / base)"
  echo "  2) KI-Bildsuche deaktivieren"
  echo "  3) Aktuellen Status & Hardware-Eignung anzeigen"
  echo "  0) Beenden"
  echo "---------------------------------------------"
  read -r -p "Auswahl [0-3]: " choice
  echo

  case "${choice}" in
    1)
      model="$(prompt_model_choice)"
      enable_visual "${model}" "false" || true
      ;;
    2)
      disable_visual || true
      ;;
    3)
      print_status || true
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
