#!/bin/sh
# Verifica um .deb do IronFormat: metadados, conteúdo, .desktop, ícones,
# ausência de arquivos indevidos, lintian. Uso: verify-package.sh arquivo.deb
set -eu
DEB=${1:?uso: verify-package.sh arquivo.deb}
FAIL=0
ok()   { printf '  [ok] %s\n' "$*"; }
bad()  { printf '  [FALHA] %s\n' "$*"; FAIL=1; }
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
dpkg-deb --info "$DEB" > "$W/info" || { echo "não é um .deb válido"; exit 1; }
dpkg-deb -x "$DEB" "$W/root"
dpkg-deb -e "$DEB" "$W/ctl"
echo "== Metadados"
for f in Package Version Architecture Maintainer Section Priority Installed-Size Depends Description; do
  v=$(dpkg-deb -f "$DEB" "$f" 2>/dev/null || true)
  [ -n "$v" ] && ok "$f: $(printf '%s' "$v" | head -c 110)" || bad "campo ausente: $f"
done
[ "$(dpkg-deb -f "$DEB" Package)" = ironformat ] || bad "Package deve ser ironformat"
DEPS=$(dpkg-deb -f "$DEB" Depends)
for e in ffmpeg imagemagick poppler-utils qpdf tesseract-ocr libreoffice-writer 7zip libarchive-tools cdparanoia gstreamer1.0-pipewire xdg-desktop-portal yt-dlp; do
  printf '%s' "$DEPS" | grep -q "$e" && ok "Depends inclui $e" || bad "Depends sem $e (perfil completo)"
done
echo "== Conteúdo"
[ -x "$W/root/usr/bin/ironformat" ] && ok "/usr/bin/ironformat" || bad "executável ausente"
D="$W/root/usr/share/applications/IronFormat.desktop"
[ -f "$D" ] || D=$(find "$W/root/usr/share/applications" -name '*.desktop' | head -1)
if [ -n "$D" ] && [ -f "$D" ]; then
  desktop-file-validate "$D" && ok ".desktop válido ($(basename "$D"))" || bad ".desktop inválido"
  grep -q '^Exec=ironformat %F' "$D" && ok "Exec com %F" || bad "Exec sem %F"
else bad ".desktop ausente"; fi
find "$W/root/usr/share/icons/hicolor" -name 'ironformat.*' | grep -q . && ok "ícones hicolor" || bad "ícones ausentes"
[ -f "$W/root/usr/share/doc/ironformat/THIRD_PARTY_NOTICES.txt" ] && ok "avisos de terceiros" || bad "THIRD_PARTY_NOTICES ausente"
if find "$W/root" \( -name node_modules -o -name .git -o -name '*.env' -o -name 'id_rsa*' \) | grep -q .; then bad "arquivos indevidos no pacote"; else ok "sem node_modules/.git/segredos"; fi
if find "$W/root" -perm -4000 -o -perm -2000 | grep -q .; then bad "arquivo setuid/setgid"; else ok "sem setuid/setgid"; fi
find "$W/root" -path '*/systemd/*' | grep -q . && bad "contém unidade systemd" || ok "sem serviço systemd"
[ -d "$W/root/usr/local" ] && bad "instala em /usr/local" || ok "nada em /usr/local"
for s in preinst postinst prerm postrm; do
  [ -f "$W/ctl/$s" ] && { grep -Eq 'apt-get|apt |dpkg -i|curl|wget' "$W/ctl/$s" && bad "$s chama apt/dpkg/rede" || ok "$s presente e sem chamadas proibidas"; }
done
"$W/root/usr/bin/ironformat" --version >/dev/null 2>&1 && ok "binário executa --version" || bad "binário não executa"
echo "== lintian"
if command -v lintian >/dev/null 2>&1; then
  lintian --tag-display-limit 0 "$DEB" > "$W/lintian" 2>&1 || true
  E=$(grep -c '^E:' "$W/lintian" || true); Wn=$(grep -c '^W:' "$W/lintian" || true)
  echo "  erros: $E  avisos: $Wn"; sed 's/^/    /' "$W/lintian" | head -40
else echo "  lintian não instalado"; fi
echo ""
[ $FAIL -eq 0 ] && echo "RESULTADO: pacote aprovado nas verificações obrigatórias" || echo "RESULTADO: FALHAS encontradas"
exit $FAIL
