<p align="center"><img src="public/ironformat.svg" width="128" alt="Logo do IronFormat"></p>

# IronFormat

**Converta sem limites.** Conversor e editor multimídia local para Ubuntu — GestDev.

Vídeo, áudio, imagens, PDF/documentos com OCR, arquivos compactados, discos
(sem DRM), gravação de tela e downloads autorizados, numa fila única e
persistente. Tudo roda no computador do usuário: sem nuvem, sem telemetria.

- **Usuários finais:** veja [docs/INSTALL.md](docs/INSTALL.md) e [docs/USER_GUIDE.md](docs/USER_GUIDE.md).
- **Situação de cada recurso:** [docs/STATUS.md](docs/STATUS.md).

## Para desenvolvedores

Stack: Tauri 2 + Rust (Tokio, rusqlite) no backend; React 19 + TypeScript
strict + Vite + Tailwind CSS 4 + Lucide no frontend. Motores externos
(FFmpeg, ImageMagick, Poppler, QPDF, Ghostscript, Tesseract, LibreOffice,
7-Zip, libarchive, cdparanoia, GStreamer/PipeWire, yt-dlp) são executados como
processos supervisionados, nunca via shell.

```bash
scripts/install-dependencies-ubuntu.sh --check   # o que falta no sistema
npm ci                                           # dependências do frontend
npm run tauri dev                                # app em modo desenvolvimento
npm run typecheck && npm run lint && npm test    # verificações do frontend
(cd src-tauri && cargo fmt --check && cargo clippy --all-targets && cargo test)
scripts/build-release.sh                         # .deb completo + verificação + dist/
```

Documentação técnica: [ARCHITECTURE](docs/ARCHITECTURE.md) ·
[BUILD](docs/BUILD.md) · [SECURITY](docs/SECURITY.md) ·
[FEATURES](docs/FEATURES.md) · [THIRD_PARTY](docs/THIRD_PARTY.md).

Licença do projeto: **não definida** — decisão pendente do proprietário.
