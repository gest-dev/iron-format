#!/bin/sh
# Dependências de DESENVOLVIMENTO do IronFormat (não é para usuários finais:
# eles instalam o .deb, que já puxa os motores pelo APT).
# Uso: install-dependencies-ubuntu.sh [--check | --dry-run | --yes]
set -eu
MODE=install
YES=""
case "${1:-}" in
  --check) MODE=check ;;
  --dry-run) MODE=dry ;;
  --yes) YES="-y" ;;
  -h|--help) sed -n '2,5p' "$0"; exit 0 ;;
  "") ;;
  *) echo "opção desconhecida: $1" >&2; exit 2 ;;
esac
. /etc/os-release
echo "Ubuntu ${VERSION_ID:-?} ($(dpkg --print-architecture))"

BUILD="build-essential pkg-config curl wget file libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev"
ENGINES="ffmpeg imagemagick poppler-utils qpdf ghostscript tesseract-ocr tesseract-ocr-por tesseract-ocr-eng libreoffice-writer-nogui libreoffice-calc-nogui libreoffice-impress-nogui libarchive-tools cdparanoia gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-pipewire pulseaudio-utils xdg-desktop-portal yt-dlp libimage-exiftool-perl"
TOOLS="lintian desktop-file-utils dpkg-dev"
# 7-Zip: Ubuntu 22.04 usa p7zip-full; 24.04+ tem o pacote 7zip.
if apt-cache show 7zip >/dev/null 2>&1; then ENGINES="$ENGINES 7zip"; else ENGINES="$ENGINES p7zip-full"; fi

# Transcrição: whisper.cpp só existe nas versões mais novas do Ubuntu.
if apt-cache show whisper.cpp >/dev/null 2>&1; then ENGINES="$ENGINES whisper.cpp"; fi

MISSING=""
for p in $BUILD $ENGINES $TOOLS; do
  dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q "install ok installed" || MISSING="$MISSING $p"
done
command -v cargo >/dev/null 2>&1 && echo "Rust: $(cargo --version)" || echo "Rust: ausente (instale com rustup: https://rustup.rs)"
command -v node >/dev/null 2>&1 && echo "Node: $(node --version)" || echo "Node: ausente (use Node LTS ≥ 20)"

if [ -z "$MISSING" ]; then echo "Pacotes APT: todos presentes."; exit 0; fi
echo "Pacotes ausentes:$MISSING"
[ "$MODE" = check ] && exit 3
if [ "$MODE" = dry ]; then echo "Executaria: sudo apt-get install$MISSING"; exit 0; fi
sudo apt-get install $YES $MISSING
