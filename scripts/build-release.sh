#!/bin/sh
# Gera o release do IronFormat para a distro/arquitetura ATUAL (build nativo):
# testes → .deb do perfil completo → verificação → dist/ com manifesto e SHA256SUMS.
# Uso: build-release.sh [--skip-tests] [--allow-fmt-diff]
#   --allow-fmt-diff  não falha se `cargo fmt --check` encontrar diferenças (registrado no manifesto)
# Variáveis: CARGO_TARGET_DIR (opcional) — diretório de build do Cargo.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"
SKIP_TESTS=0
ALLOW_FMT=0
for a in "$@"; do
  case "$a" in
    --skip-tests) SKIP_TESTS=1 ;;
    --allow-fmt-diff) ALLOW_FMT=1 ;;
    *) echo "opção desconhecida: $a" >&2; exit 2 ;;
  esac
done

die() { printf 'ERRO: %s\n' "$*" >&2; exit 1; }
step() { printf '\n==> %s\n' "$*"; }

. /etc/os-release
ARCH=$(dpkg --print-architecture)
DISTRO="ubuntu-${VERSION_ID}"
VERSION=$(node -p "require('./package.json').version")
CARGO_VER=$(sed -n 's/^version = "\(.*\)"/\1/p' src-tauri/Cargo.toml | head -1)
[ "$VERSION" = "$CARGO_VER" ] || die "versão divergente: package.json=$VERSION Cargo.toml=$CARGO_VER"
TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/src-tauri/target}
export CARGO_TARGET_DIR="$TARGET_DIR"

step "Ambiente: IronFormat $VERSION — $PRETTY_NAME ($ARCH)"
for t in node npm cargo rustc dpkg-deb sha256sum desktop-file-validate; do
  command -v "$t" >/dev/null 2>&1 || die "ferramenta ausente: $t (veja scripts/install-dependencies-ubuntu.sh)"
done
pkg-config --exists webkit2gtk-4.1 || die "libwebkit2gtk-4.1-dev ausente"
[ -d node_modules ] || npm ci

TESTS="skipped"
if [ "$SKIP_TESTS" -eq 0 ]; then
  step "Testes"
  npm run typecheck
  npm run lint
  npm test
  TESTS="passed"
  if ! (cd src-tauri && cargo fmt --check >/dev/null); then
    [ "$ALLOW_FMT" -eq 1 ] || die "cargo fmt --check encontrou diferenças (rode 'cargo fmt' ou use --allow-fmt-diff)"
    TESTS="passed (rustfmt pendente)"
  fi
  (cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test)
fi

step "Build do pacote .deb"
npm run tauri build -- --bundles deb
DEB_RAW=$(ls -t "$TARGET_DIR"/release/bundle/deb/IronFormat_"$VERSION"_"$ARCH".deb 2>/dev/null | head -1)
[ -n "$DEB_RAW" ] && [ -f "$DEB_RAW" ] || die ".deb não gerado"
step "Finalização Debian (nome, shlibdeps, doc, manual)"
DEB_SRC="$TARGET_DIR/release/bundle/deb/ironformat_${VERSION}_${ARCH}.deb"
sh packaging/deb/finalize-deb.sh "$DEB_RAW" "$DEB_SRC"

step "Verificação do pacote"
sh scripts/verify-package.sh "$DEB_SRC"

step "Montando dist/"
OUT="dist/$DISTRO/$ARCH"
mkdir -p "$OUT"
DEB_NAME="ironformat_${VERSION}_${ARCH}.deb"
cp "$DEB_SRC" "$OUT/$DEB_NAME"
cp scripts/install-ironformat.sh scripts/uninstall-ironformat.sh dist/
cp docs/INSTALL.md dist/INSTALL.md
cp docs/THIRD_PARTY_NOTICES.txt dist/THIRD_PARTY_NOTICES.txt
chmod +x dist/*.sh

DEPENDS=$(dpkg-deb -f "$OUT/$DEB_NAME" Depends)
SIZE=$(stat -c %s "$OUT/$DEB_NAME")
(cd dist && find . -type f \( -name '*.deb' -o -name '*.sh' -o -name '*.md' -o -name '*.txt' -o -name '*.AppImage' \) ! -name SHA256SUMS \
   | sed 's|^\./||' | sort | xargs sha256sum > SHA256SUMS)
DEB_SHA=$(sha256sum "$OUT/$DEB_NAME" | cut -d' ' -f1)

DEPENDS="$DEPENDS" node - "$VERSION" "$DISTRO" "$ARCH" "$OUT/$DEB_NAME" "$DEB_SHA" "$SIZE" "$TESTS" <<'EOF'
const fs = require("fs");
const [version, distro, arch, file, sha, size, tests] = process.argv.slice(2);
const path = "dist/release-manifest.json";
let m = { name: "IronFormat", package: "ironformat", version, artifacts: [] };
try { const old = JSON.parse(fs.readFileSync(path, "utf8")); if (old.version === version) m = old; } catch {}
m.generated_at = new Date().toISOString();
m.artifacts = m.artifacts.filter((a) => !(a.distro === distro && a.arch === arch && a.type === "deb"));
m.artifacts.push({
  type: "deb", profile: "full", distro, arch,
  file: file.replace(/^dist\//, ""), sha256: sha, size_bytes: Number(size),
  depends: process.env.DEPENDS.split(/,\s*/),
  tests, built_on: distro, install_validated_on_clean_vm: false,
});
fs.writeFileSync(path, JSON.stringify(m, null, 2) + "\n");
EOF
(cd dist && sha256sum release-manifest.json >> SHA256SUMS)

step "Release pronto"
ls -la "$OUT"
echo "Pacote: $ROOT/$OUT/$DEB_NAME"
echo "SHA-256: $DEB_SHA"
