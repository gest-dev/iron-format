#!/bin/sh
# IronFormat — remoção. Delega a remoção do programa ao APT.
# Seus arquivos convertidos e originais NUNCA são apagados.
# Dados pessoais do IronFormat (fila, histórico, presets, cache) só são
# apagados com --purge-user-data, com prévia e confirmação, sem root.
set -eu

PKG=ironformat
YES=0
DRY=0
PURGE_DATA=0

usage() {
  cat <<EOF
Uso: $0 [opções]

  --yes               Não pede confirmação
  --dry-run           Só mostra o que seria feito
  --purge-user-data   Também apaga os dados pessoais do IronFormat do SEU usuário
                      (configurações, banco de fila/histórico/presets e cache).
                      Arquivos convertidos e originais nunca são apagados.
  -h, --help          Ajuda

Observação: dependências compartilhadas (FFmpeg, LibreOffice...) não são removidas,
pois outros programas podem usá-las. Revise 'sudo apt autoremove' por conta própria.
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --yes|-y) YES=1 ;;
    --dry-run) DRY=1 ;;
    --purge-user-data) PURGE_DATA=1 ;;
    -h|--help) usage; exit 0 ;;
    *) printf 'opção desconhecida: %s\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

if [ "$(id -u)" -eq 0 ]; then
  echo "Execute com seu usuário normal (sem sudo)." >&2
  exit 2
fi

confirm() {
  [ "$YES" -eq 1 ] && return 0
  [ -t 0 ] || { echo "Sem terminal interativo: use --yes." >&2; exit 5; }
  printf '%s [s/N] ' "$1"
  read -r a
  case "$a" in s|S|sim|y|Y|yes) return 0 ;; *) return 1 ;; esac
}

STATUS=$(dpkg-query -W -f='${Status}' "$PKG" 2>/dev/null || true)
if [ "$STATUS" = "install ok installed" ]; then
  echo "Será removido o pacote: $PKG $(dpkg-query -W -f='${Version}' "$PKG")"
  if [ "$DRY" -eq 1 ]; then
    apt-get -s remove "$PKG" 2>&1 | grep -E '^(Remv|E:)' || true
  elif confirm "Remover o IronFormat?"; then
    sudo apt-get remove -y "$PKG"
    echo "IronFormat removido."
  else
    echo "Cancelado."; exit 5
  fi
else
  echo "O pacote $PKG não está instalado."
fi

if [ "$PURGE_DATA" -eq 1 ]; then
  CFG="${XDG_CONFIG_HOME:-$HOME/.config}/ironformat"
  DATA="${XDG_DATA_HOME:-$HOME/.local/share}/ironformat"
  CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/ironformat"
  echo ""
  echo "Dados pessoais do IronFormat encontrados:"
  FOUND=0
  for d in "$CFG" "$DATA" "$CACHE"; do
    # Só apaga diretórios chamados exatamente 'ironformat', reais (não links), dentro do HOME.
    case "$d" in "$HOME"/*/ironformat) ;; *) echo "  ignorado (fora do padrão): $d"; continue ;; esac
    if [ -d "$d" ] && [ ! -L "$d" ]; then
      echo "  $d ($(du -sh "$d" 2>/dev/null | cut -f1))"
      FOUND=1
    fi
  done
  if [ "$FOUND" -eq 0 ]; then echo "  nenhum"; exit 0; fi
  if [ "$DRY" -eq 1 ]; then echo "[--dry-run] nada foi apagado."; exit 0; fi
  if confirm "Apagar esses dados (fila, histórico, presets, configurações e cache)?"; then
    for d in "$CFG" "$DATA" "$CACHE"; do
      case "$d" in "$HOME"/*/ironformat) ;; *) continue ;; esac
      [ -d "$d" ] && [ ! -L "$d" ] && rm -rf -- "$d"
    done
    echo "Dados pessoais removidos. Seus arquivos convertidos foram mantidos."
  fi
fi
