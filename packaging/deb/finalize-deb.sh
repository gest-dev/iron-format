#!/bin/sh
# Finaliza o .deb gerado pelo bundler do Tauri para seguir a política Debian:
#  - nome do pacote "ironformat" (o bundler gera "iron-format");
#  - dependências de bibliotecas calculadas com dpkg-shlibdeps;
#  - remove dependência de pacote essencial (tar);
#  - changelog/copyright em /usr/share/doc/ironformat, página de manual;
#  - .desktop com o identificador do app; descrição quebrada em 80 colunas.
# Uso: finalize-deb.sh entrada.deb saida.deb
# Variável opcional: IRONFORMAT_MAINTAINER="Nome <email>" (padrão: pendente)
set -eu
IN=${1:?entrada.deb}; OUT=${2:?saida.deb}
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
MAINT=${IRONFORMAT_MAINTAINER:-"GestDev <maintainer-pendente@invalid>"}
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
R="$W/root"
dpkg-deb -R "$IN" "$R"

# Documentação no diretório do nome real do pacote.
mkdir -p "$R/usr/share/doc/ironformat"
[ -d "$R/usr/share/doc/IronFormat" ] && rm -rf "$R/usr/share/doc/IronFormat"
gzip -9n -c "$HERE/changelog" > "$R/usr/share/doc/ironformat/changelog.gz"
cp "$HERE/copyright" "$R/usr/share/doc/ironformat/copyright"
mkdir -p "$R/usr/share/man/man1"
gzip -9n -c "$HERE/ironformat.1" > "$R/usr/share/man/man1/ironformat.1.gz"

# .desktop com o identificador (casa com o app_id da janela no Wayland).
D=$(find "$R/usr/share/applications" -name '*.desktop' | head -1)
[ -n "$D" ] && [ "$(basename "$D")" != br.com.gestdev.ironformat.desktop ] && \
  mv "$D" "$R/usr/share/applications/br.com.gestdev.ironformat.desktop"

# Dependências de bibliotecas reais dos binários ELF.
mkdir -p "$W/shl/debian"
printf 'Source: ironformat\n\nPackage: ironformat\nArchitecture: any\n' > "$W/shl/debian/control"
ELFS=$(find "$R/usr" -type f \( -name '*.so' -o -perm -u+x \) -exec sh -c 'head -c4 "$1" | grep -q ELF && echo "$1"' _ {} \;)
SHLIBS=$(cd "$W/shl" && dpkg-shlibdeps -O --ignore-missing-info $ELFS 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
[ -n "$SHLIBS" ] || { echo "dpkg-shlibdeps não retornou dependências" >&2; exit 1; }

C="$R/DEBIAN/control"
OLD_DEPS=$(sed -n 's/^Depends: //p' "$C")
# Remove 'tar' (essencial) e as libs genéricas do bundler (substituídas pelo shlibdeps).
ENGINE_DEPS=$(printf '%s' "$OLD_DEPS" | tr ',' '\n' | sed 's/^ *//;s/ *$//' \
  | grep -v -E '^(tar|libwebkit2gtk-4\.1-0|libgtk-3-0)$' | paste -sd, - | sed 's/,/, /g')
SIZE=$(du -sk --exclude=DEBIAN "$R" | cut -f1)
DESC_SHORT=$(sed -n 's/^Description: //p' "$C")

{
  echo "Package: ironformat"
  sed -n 's/^\(Version: .*\)/\1/p' "$C"
  sed -n 's/^\(Architecture: .*\)/\1/p' "$C"
  echo "Maintainer: $MAINT"
  echo "Installed-Size: $SIZE"
  echo "Depends: $SHLIBS, $ENGINE_DEPS"
  sed -n 's/^\(Recommends: .*\)/\1/p' "$C"
  echo "Section: video"
  echo "Priority: optional"
  echo "Description: $DESC_SHORT"
  echo " IronFormat converte, edita e processa vídeo, áudio, imagens,"
  echo " documentos/PDF (com OCR) e arquivos compactados localmente, sem nuvem"
  echo " e sem telemetria. Também extrai CDs de áudio e títulos de DVD/Blu-ray"
  echo " sem criptografia, grava a tela com consentimento do usuário e baixa"
  echo " mídia autorizada (opcional)."
  echo " ."
  echo " Este pacote instala o perfil completo: todos os motores necessários"
  echo " (FFmpeg, ImageMagick, Poppler, QPDF, Ghostscript, Tesseract,"
  echo " LibreOffice, 7-Zip, GStreamer/PipeWire, yt-dlp) vêm como dependências."
} > "$W/control.new"
mv "$W/control.new" "$C"

# Recalcula md5sums.
(cd "$R" && find . -path ./DEBIAN -prune -o -type f -print | sed 's|^\./||' | LC_ALL=C sort | xargs md5sum > DEBIAN/md5sums)
find "$R" -type d -exec chmod 0755 {} +
# Arquivos comuns 0644; executáveis (ELF/scripts com +x) 0755.
find "$R/usr" -type f ! -perm -u+x -exec chmod 0644 {} +
find "$R/usr" -type f -perm -u+x -exec chmod 0755 {} +
chmod 0644 "$R/DEBIAN/control" "$R/DEBIAN/md5sums"
dpkg-deb --root-owner-group -Zxz --build "$R" "$OUT" >/dev/null
echo "$OUT"
