#!/bin/sh
# Verifica motores usando o MESMO detector do aplicativo (ironformat --diagnose).
# Uso: check-dependencies.sh [--json] [caminho-do-binario]
set -eu
JSON=""
[ "${1:-}" = "--json" ] && { JSON="--json"; shift; }
BIN="${1:-}"
if [ -z "$BIN" ]; then
  for c in "$(command -v ironformat 2>/dev/null || true)" \
           "${CARGO_TARGET_DIR:-$(dirname "$0")/../src-tauri/target}/release/ironformat" \
           "${CARGO_TARGET_DIR:-$(dirname "$0")/../src-tauri/target}/debug/ironformat"; do
    [ -n "$c" ] && [ -x "$c" ] && { BIN=$c; break; }
  done
fi
if [ -z "$BIN" ]; then
  echo "Binário ironformat não encontrado. Compile (npm run tauri build) ou instale o .deb." >&2
  exit 2
fi
exec "$BIN" --diagnose $JSON
