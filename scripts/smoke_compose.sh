#!/usr/bin/env bash
set -euo pipefail

BOILER_URL="${BOILER_URL:-http://127.0.0.1:8080}"
CREMA_URL="${CREMA_URL:-http://127.0.0.1:3001}"
AUTH_TOKEN="${AUTH_TOKEN:-dev-token}"

echo "[1/4] Validating compose.yaml..."
docker compose config --quiet

echo "[2/4] Checking /healthz on boiler and crema..."
curl -fsS "${BOILER_URL}/healthz" >/dev/null
curl -fsS "${CREMA_URL}/healthz" >/dev/null

echo "[3/4] Running WebDAV MKCOL -> PUT -> PROPFIND -> GET -> DELETE smoke flow..."
curl -fsS -X MKCOL -H "Authorization: Bearer ${AUTH_TOKEN}" "${BOILER_URL}/dav/smoke" >/dev/null
curl -fsS -X PUT -H "Authorization: Bearer ${AUTH_TOKEN}" -d "smoke-ok" "${BOILER_URL}/dav/smoke/test.txt" >/dev/null
curl -fsS -X PROPFIND -H "Authorization: Bearer ${AUTH_TOKEN}" -H "Depth: 1" "${BOILER_URL}/dav/smoke" | grep -q "test.txt"
BODY="$(curl -fsS -H "Authorization: Bearer ${AUTH_TOKEN}" "${BOILER_URL}/dav/smoke/test.txt")"
test "${BODY}" = "smoke-ok"
curl -fsS -X DELETE -H "Authorization: Bearer ${AUTH_TOKEN}" "${BOILER_URL}/dav/smoke" >/dev/null

echo "[4/4] Checking crema SSR root..."
curl -fsSL "${CREMA_URL}/" | grep "Mokka Barista" >/dev/null

echo "All smoke checks passed."
