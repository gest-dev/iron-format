# Arquitetura

```
┌──────────── WebView (React/TS) ────────────┐     ┌───────────── Rust (Tauri 2) ─────────────┐
│ src/app, components, features, i18n        │     │ commands/   comandos tipados (≈50)       │
│ src/lib/api.ts  ← única porta para o Rust  │◄───►│ domain/     Job, OperationSpec, Settings │
│ eventos: job:updated, queue:updated,       │ IPC │ jobs/       fila única, paralelismo,     │
│          capabilities:updated              │     │             locks de saída, estados      │
└────────────────────────────────────────────┘     │ engines/    ffmpeg, images, documents,   │
                                                   │             archives, discs, recorder,   │
                                                   │             downloads, capabilities      │
                                                   │ persistence/ SQLite + migrações          │
                                                   │ security/   exec, paths, escape, redact  │
                                                   │ platform/   XDG, sistema                 │
                                                   └───────────────┬──────────────────────────┘
                                                                   │ Command + args separados,
                                                                   ▼ grupo de processo próprio
                                              ffmpeg · magick · qpdf · gs · tesseract · soffice
                                              7z · bsdtar · cdparanoia · gst-launch · yt-dlp
```

## Princípios

- **Frontend sem poderes**: não há shell, nem acesso livre ao sistema de
  arquivos. Capabilities Tauri mínimas (`src-tauri/capabilities/default.json`):
  `core:default`, diálogos e notificações. CSP restritiva; o asset protocol só
  serve `$CACHE/ironformat/previews/**`.
- **Backend é a autoridade**: toda operação chega como `OperationSpec`
  (enum Serde tipado e versionado, `domain/ops.rs`), é validada contra as
  capacidades detectadas e vira um plano de execução.
- **Fila única** (`jobs/mod.rs`) para todos os módulos. Estados:
  `pending, running, pausing, paused, cancelling, completed, failed,
  cancelled, interrupted, blocked`, só com transições válidas
  (`domain/job.rs`). Ao abrir, jobs que estavam em execução viram
  `interrupted`. Pausar a fila impede novos inícios; suspender um job em
  execução usa SIGSTOP/SIGCONT no grupo do processo e não persiste após
  reinício.
- **Saída segura** (`engines/context.rs`, `security/paths.rs`): arquivo
  temporário privado no mesmo sistema de arquivos do destino → validação →
  promoção atômica. Recusa saída igual à entrada (inclusive via symlink/hardlink),
  política de conflito (pular/sufixo/sobrescrever com autorização), lock por
  destino para dois jobs nunca escreverem no mesmo arquivo.
- **Processos** (`engines/process.rs`): `tokio::process::Command` com
  argumentos separados, executáveis resolvidos só em diretórios do sistema
  (`security/exec.rs`), `process_group(0)`, stdout/stderr drenados com limite,
  cancelamento `q` → SIGTERM ao grupo → SIGKILL. Progresso do FFmpeg via
  `-progress pipe:1 -nostats` usando `out_time_us`; sem duração conhecida o
  progresso é indeterminado.
- **Capacidades** (`engines/capabilities.rs`): versões, encoders, muxers,
  filtros, hwaccels, formatos do ImageMagick, idiomas do Tesseract, drives
  ópticos e sessão gráfica, detectados em tempo de execução. Encoders de GPU
  só são oferecidos depois de um encode de teste real.
- **Persistência** (`persistence/db.rs`): SQLite em `XDG_DATA_HOME/ironformat`,
  WAL, migrações versionadas transacionais com backup `VACUUM INTO` antes de
  migrar e recusa de banco de versão mais nova (sem downgrade silencioso).
  Senhas nunca são gravadas: viajam só em memória (`secrets`).

## Diretórios (XDG)

| Uso | Caminho |
|---|---|
| configuração | `~/.config/ironformat` |
| banco, logs por tarefa | `~/.local/share/ironformat` |
| miniaturas, prévias | `~/.cache/ironformat` |
| saída padrão | `~/IronFormat` |

## CLI

`ironformat [arquivos…]` abre a interface com arquivos;
`ironformat --diagnose [--json]` usa o mesmo motor de capacidades sem GUI
(código 0 = pronto, 3 = essenciais ausentes). O app recusa rodar como root.
