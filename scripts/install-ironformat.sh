#!/bin/sh
# IronFormat — instalador auxiliar para Ubuntu.
# Instala o pacote .deb do release usando o APT (que resolve todas as
# dependências do perfil completo). Não baixa nada além do que o APT
# baixa dos repositórios já configurados, não altera sources.list,
# não remove locks e não executa upgrade do sistema.
#
# Códigos de saída:
#   0 sucesso | 1 erro genérico | 2 uso inválido | 3 sistema incompatível
#   4 pacote inválido/hash incorreto | 5 cancelado pelo usuário
#   6 APT ocupado (lock) | 7 falha do APT | 8 verificação pós-instalação falhou
set -eu

PKG=ironformat
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
FILE=""
YES=0
DRY=0
ALLOW_DOWNGRADE=0

msg()  { printf '%s\n' "$*"; }
step() { printf '\n==> %s\n' "$*"; }
err()  { printf 'ERRO: %s\n' "$*" >&2; }

usage() {
  cat <<EOF
Uso: $0 [opções]

Instala o IronFormat (perfil completo) a partir do pacote .deb deste release.

Opções:
  --file CAMINHO       Usa este arquivo .deb em vez de procurá-lo no release
  --yes                Não pergunta confirmação (modo não interativo)
  --dry-run            Mostra o que seria feito, sem instalar nada
  --allow-downgrade    Permite instalar versão mais antiga que a instalada
  -h, --help           Mostra esta ajuda

Depois de instalar, abra o IronFormat pelo menu de aplicativos do Ubuntu.
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --file) [ $# -ge 2 ] || { err "--file exige um caminho"; exit 2; }; FILE=$2; shift 2 ;;
    --file=*) FILE=${1#--file=}; shift ;;
    --yes|-y) YES=1; shift ;;
    --dry-run) DRY=1; shift ;;
    --allow-downgrade) ALLOW_DOWNGRADE=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) err "opção desconhecida: $1"; usage >&2; exit 2 ;;
  esac
done

if [ "$(id -u)" -eq 0 ]; then
  err "Execute este instalador com seu usuário normal (sem sudo). Ele pedirá a senha só para o APT."
  exit 2
fi

step "1/7 Verificando o sistema"
if [ ! -r /etc/os-release ]; then err "Não foi possível identificar o sistema (/etc/os-release ausente)."; exit 3; fi
# shellcheck disable=SC1091
. /etc/os-release
if [ "${ID:-}" != "ubuntu" ] && ! printf '%s' "${ID_LIKE:-}" | grep -qw ubuntu; then
  err "Este instalador é para Ubuntu (detectado: ${PRETTY_NAME:-desconhecido})."
  exit 3
fi
ARCH=$(dpkg --print-architecture)
msg "Sistema: ${PRETTY_NAME:-Ubuntu} — arquitetura: $ARCH"

step "2/7 Localizando o pacote"
MANIFEST="$SCRIPT_DIR/release-manifest.json"
if [ -z "$FILE" ]; then
  # Procura primeiro a pasta da versão Ubuntu, depois qualquer .deb da arquitetura.
  for cand in "$SCRIPT_DIR/ubuntu-${VERSION_ID:-}/$ARCH"/${PKG}_*_"$ARCH".deb "$SCRIPT_DIR"/${PKG}_*_"$ARCH".deb; do
    [ -f "$cand" ] && { FILE=$cand; break; }
  done
fi
if [ -z "$FILE" ] || [ ! -f "$FILE" ]; then
  err "Nenhum pacote ${PKG}_*_${ARCH}.deb encontrado para Ubuntu ${VERSION_ID:-?}."
  msg "Use --file /caminho/para/${PKG}_<versão>_${ARCH}.deb ou baixe o release correto para seu sistema."
  exit 3
fi
FILE=$(CDPATH= cd -- "$(dirname -- "$FILE")" && pwd)/$(basename -- "$FILE")
msg "Pacote: $FILE"

step "3/7 Conferindo o pacote"
if ! dpkg-deb --info "$FILE" >/dev/null 2>&1; then err "O arquivo não é um pacote .deb válido."; exit 4; fi
P_NAME=$(dpkg-deb -f "$FILE" Package)
P_VER=$(dpkg-deb -f "$FILE" Version)
P_ARCH=$(dpkg-deb -f "$FILE" Architecture)
if [ "$P_NAME" != "$PKG" ]; then err "Pacote inesperado: $P_NAME (esperado: $PKG)."; exit 4; fi
if [ "$P_ARCH" != "$ARCH" ] && [ "$P_ARCH" != "all" ]; then
  err "Arquitetura errada: o pacote é $P_ARCH e este computador é $ARCH."
  exit 3
fi
SUMS="$(dirname -- "$FILE")/SHA256SUMS"
[ -f "$SUMS" ] || SUMS="$SCRIPT_DIR/SHA256SUMS"
if [ -f "$SUMS" ]; then
  BASE=$(basename -- "$FILE")
  EXPECTED=$(awk -v f="$BASE" '{n=$2; sub(/^\*/,"",n); k=split(n,a,"/"); if (a[k]==f) {print $1; exit}}' "$SUMS")
  if [ -z "$EXPECTED" ]; then err "O pacote não consta em $SUMS."; exit 4; fi
  ACTUAL=$(sha256sum "$FILE" | awk '{print $1}')
  if [ "$EXPECTED" != "$ACTUAL" ]; then err "Hash SHA-256 não confere — o arquivo pode estar corrompido ou alterado."; exit 4; fi
  msg "SHA-256 conferido."
else
  if [ "$YES" -eq 1 ]; then err "SHA256SUMS ausente: não instalo sem validação no modo --yes."; exit 4; fi
  msg "AVISO: SHA256SUMS não encontrado; não foi possível conferir a integridade."
fi
[ -f "$MANIFEST" ] && msg "Manifesto do release encontrado: $(basename "$MANIFEST")"
msg "IronFormat $P_VER ($P_ARCH)"

INSTALLED=$(dpkg-query -W -f='${Status} ${Version}' "$PKG" 2>/dev/null || true)
CUR_VER=""
case "$INSTALLED" in
  "install ok installed "*) CUR_VER=${INSTALLED##* } ;;
  "") ;;
  *) msg "Instalação anterior incompleta detectada ($INSTALLED); o APT tentará corrigi-la." ;;
esac
ACTION="instalar"
if [ -n "$CUR_VER" ]; then
  if dpkg --compare-versions "$P_VER" eq "$CUR_VER"; then
    ACTION="reinstalar"
  elif dpkg --compare-versions "$P_VER" gt "$CUR_VER"; then
    ACTION="atualizar de $CUR_VER para"
  else
    if [ "$ALLOW_DOWNGRADE" -ne 1 ]; then
      err "Já existe a versão $CUR_VER instalada, mais nova que $P_VER. Use --allow-downgrade se realmente quiser voltar."
      exit 5
    fi
    ACTION="voltar (downgrade) de $CUR_VER para"
  fi
fi

step "4/7 Verificando requisitos"
FREE_KB=$(df -Pk /usr | awk 'NR==2{print $4}')
if [ "${FREE_KB:-0}" -lt 1500000 ]; then
  err "Pouco espaço livre em /usr (precisa de ~1,5 GB para o perfil completo com LibreOffice)."
  exit 1
fi
if command -v fuser >/dev/null 2>&1 && fuser /var/lib/dpkg/lock-frontend >/dev/null 2>&1; then
  err "O gerenciador de pacotes está em uso (outra instalação ou atualização em andamento)."
  msg "Aguarde a outra instalação terminar e tente de novo. Não remova arquivos de lock manualmente."
  exit 6
fi
if ! grep -Rhqs '^[^#].*universe' /etc/apt/sources.list /etc/apt/sources.list.d/ 2>/dev/null \
   && ! grep -Rqs '^Components:.*universe' /etc/apt/sources.list.d/ 2>/dev/null; then
  msg "AVISO: o repositório 'universe' do Ubuntu parece desativado. Alguns motores (ex.: yt-dlp, cdparanoia)"
  msg "vêm dele. Para ativar: Programas e Atualizações → marque 'Software mantido pela comunidade (universe)'."
  msg "Este instalador NÃO altera seus repositórios."
fi

step "5/7 Resumo"
msg "Ação: $ACTION IronFormat $P_VER"
msg "O APT instalará também os motores do perfil completo (FFmpeg, ImageMagick, Poppler, QPDF,"
msg "Ghostscript, Tesseract pt/en, LibreOffice sem interface, 7-Zip, libarchive, cdparanoia,"
msg "GStreamer/PipeWire, portal de captura, yt-dlp e ExifTool), se ainda não estiverem instalados."
msg "Comando: sudo apt-get install $( [ "$ALLOW_DOWNGRADE" -eq 1 ] && printf -- '--allow-downgrades ' )$FILE"

if [ "$DRY" -eq 1 ]; then
  msg ""
  msg "[--dry-run] Simulação do APT (nenhuma alteração será feita):"
  apt-get -s install "$FILE" 2>&1 | grep -E '^(Inst|Conf|E:|W:)' | head -60 || true
  exit 0
fi

if [ "$YES" -ne 1 ]; then
  if [ ! -t 0 ]; then err "Sem terminal interativo: use --yes para confirmar."; exit 5; fi
  printf 'Continuar? [s/N] '
  read -r ans
  case "$ans" in s|S|sim|SIM|y|Y|yes) ;; *) msg "Cancelado."; exit 5 ;; esac
fi

step "6/7 Instalando (a senha de administrador será pedida pelo sudo)"
set +e
if [ "$ALLOW_DOWNGRADE" -eq 1 ]; then
  sudo apt-get install -y --allow-downgrades "$FILE"
else
  sudo apt-get install -y "$FILE"
fi
RC=$?
set -e
if [ $RC -ne 0 ]; then
  err "O APT falhou (código $RC)."
  msg "Causas comuns: sem internet para baixar dependências, repositório 'universe' desativado,"
  msg "senha incorreta ou outra instalação em andamento. Corrija e execute este instalador de novo:"
  msg "ele é seguro para repetir."
  exit 7
fi

step "7/7 Verificando a instalação"
STATUS=$(dpkg-query -W -f='${Status} ${Version}' "$PKG" 2>/dev/null || true)
case "$STATUS" in
  "install ok installed $P_VER") msg "Pacote instalado: $PKG $P_VER" ;;
  *) err "Estado inesperado do pacote: $STATUS"; exit 8 ;;
esac
if ! command -v ironformat >/dev/null 2>&1; then err "Executável 'ironformat' não encontrado no PATH."; exit 8; fi
set +e
ironformat --diagnose
DIAG=$?
set -e
if [ $DIAG -ne 0 ]; then
  err "O diagnóstico encontrou ferramentas essenciais ausentes (código $DIAG)."
  exit 8
fi
msg ""
msg "Pronto! Abra o IronFormat pelo menu de aplicativos (procure por \"IronFormat\")."
exit 0
