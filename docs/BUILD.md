# Build e release

## Requisitos de desenvolvimento (Ubuntu)

```bash
scripts/install-dependencies-ubuntu.sh --dry-run   # mostra o que será instalado
scripts/install-dependencies-ubuntu.sh             # instala via APT (pede sudo)
```

Rust estável via [rustup](https://rustup.rs) (testado com 1.100.1) e Node LTS
(testado com 24.21). Versões travadas por `package-lock.json` e
`src-tauri/Cargo.lock`.

## Comandos

| Comando | O quê |
|---|---|
| `npm ci` | dependências do frontend |
| `npm run tauri dev` | app com recarga automática |
| `npm run typecheck` / `lint` / `test` | TypeScript strict, ESLint, Vitest |
| `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` | em `src-tauri/` |
| `npm run tauri build -- --bundles deb` | pacote `.deb` |
| `scripts/build-release.sh` | testes + `.deb` + verificação + `dist/` com manifesto e SHA256SUMS |
| `scripts/verify-package.sh <deb>` | metadados, Depends do perfil completo, `.desktop`, ícones, ausência de setuid/systemd/segredos, lintian |
| `scripts/smoke-test.sh` | pós-instalação, sem GUI: diagnóstico + conversões reais |

Se `src-tauri/target` não for gravável (por exemplo, criado por root), use
`export CARGO_TARGET_DIR=$HOME/.cache/ironformat-target`.

## Compatibilidade binária

O `.deb` é ligado à glibc/WebKitGTK da distro em que foi compilado. Para
22.04 e 24.04 é preciso compilar **em cada versão** (máquina, VM ou container
da versão-alvo). Um build do 26.04 não deve ser anunciado para versões antigas.
O workflow `.github/workflows/ci.yml` já tem a matriz preparada.

## Dependências do pacote

Declaradas em `src-tauri/tauri.conf.json → bundle.linux.deb.depends`
(perfil completo, tudo em `Depends`). Alternativas Debian cobrem diferenças
entre versões (`7zip | p7zip-full`, `libreoffice-*-nogui | libreoffice-*`).
As bibliotecas do WebKitGTK/GTK são acrescentadas automaticamente pelo bundler.
