#!/usr/bin/env bash
# Zero-dependency health check for local reBrowser daemon (127.0.0.1:9200)
set -euo pipefail

BASE_URL="${REBROWSER_URL:-http://127.0.0.1:9200}"

echo "==> Checking reBrowser daemon at ${BASE_URL}"
if ! health="$(curl -fsS --max-time 3 "${BASE_URL}/health")"; then
  echo "ERROR: Could not reach ${BASE_URL}/health. Make sure /Applications/reBrowser.app is running." >&2
  exit 1
fi
echo "Health: ${health}"

if status="$(curl -fsS --max-time 3 "${BASE_URL}/api/v1/status")"; then
  echo "Status: ${status}"
fi

if [[ -d "/Applications/reBrowser.app" ]] && command -v spctl >/dev/null 2>&1; then
  echo "==> Checking macOS Gatekeeper / Notarization"
  spctl -a -vv /Applications/reBrowser.app 2>&1 || true
fi

echo "==> Done."
