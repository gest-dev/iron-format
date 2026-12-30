# Situação do IronFormat 0.1.6

Atualizado em 2026-12-30. Ambiente de validação: **Ubuntu 26.04.1 LTS amd64,
sessão Wayland, GPU NVIDIA**, Rust 1.100.1, Node 24.21.0, FFmpeg 8.0.1,
ImageMagick 7.1.2, LibreOffice 26.8 (TDF, /opt).

Legenda: **implementado+testado** · **implementado** (sem teste automatizado
ponta a ponta) · **experimental** · **indisponível no ambiente** · **pendente**.
Matriz por recurso: [FEATURES.md](FEATURES.md).

## Verificações executadas nesta sessão

| Verificação | Resultado |
|---|---|
| `npm run typecheck` (TS strict) | ok |
| `npm run lint` | ok |
| `npm test` (Vitest) | 25/25 ok — formatação/tempo/caminhos/faixas, paridade pt-BR/en, renderização do App, PDF em "Converter documento" |
| `npm run build` | ok |
| `cargo build` | ok |
| `cargo clippy --all-targets` | ok, sem avisos |
| `cargo test` | 56/56 unitários ok (inclui o pipeline de gravação executado com GStreamer real); `queue_hold` 1/1 ok (fila aguardando o usuário). Pipeline 12/12 ok em 2026-12-17 (motores reais, após reinstalar o ImageMagick pelo .deb) |
| `cargo fmt --check` | ok (permissões corrigidas, código reformatado) |
| `ironformat --diagnose` / `--json` | ok — todos os motores detectados; NVENC h264/hevc confirmado por encode real |
| `scripts/smoke-test.sh` | 13/13 ok |
| `.desktop` (`desktop-file-validate`) | ok |
| `.deb` + `scripts/verify-package.sh` + lintian | aprovado; ver seção "Pacote e instalador" |

Testes de pipeline (`src-tauri/tests/pipeline.rs`), todos com arquivos
sintéticos gerados localmente: conversão MP4/WebM + remux + hash dos originais;
remux automático; NVENC + tamanho-alvo; corte/divisão/união/extração/edição;
áudio; imagens com alpha; PDF + OCR; LibreOffice + PDF→Office; ZIP/7z com
senha e path traversal; nomes especiais/conflitos/injeção; fila de 20 tarefas
com cancelamento e retry; encoder ausente informado sem sucesso falso.

## Por módulo

| Módulo | Situação |
|---|---|
| Vídeo | implementado+testado (converter, remux, tamanho-alvo, cortar, dividir, unir, áudio, edição); demais ferramentas implementadas |
| Áudio | implementado+testado |
| Imagens | implementado+testado |
| Documentos/PDF/OCR | implementado+testado |
| Compactados | implementado+testado (ZIP/7z); TAR/RAR implementados |
| GPU | NVENC implementado+testado; VAAPI/QSV implementados, **indisponíveis no ambiente** (sem hardware Intel/AMD com driver ativo) |
| Discos (CD/DVD/Blu-ray) | implementado; **indisponível no ambiente** (sem unidade óptica). Não validado com mídia real |
| Gravação de tela/áudio | implementado. Validado o pipeline real do Wayland com os dispositivos desta máquina (microfone do headset + monitor do alto-falante → uma faixa Opus estéreo + H.264); o diálogo do portal ScreenCast com consentimento real **não** foi validado nesta automação |
| Transcrição (fala em texto) | implementado (whisper.cpp 1.8.3). Validado em 2026-12-30 pela fila com vídeo de 53 s em inglês e modelo `small`: download com SHA-256, TXT/SRT/VTT; vídeo sem áudio e modelo inválido recusados. **Não** validado: fala em português, retomada do download, modelos maiores, uso da GPU |
| Downloads autorizados | implementado (yt-dlp, opcional e desativado por padrão); validação de URL testada; download real do YouTube validado em 2026-12-17 pela fila (`cargo run --example convert`), com yt-dlp 2026.12.12 + Node 24: vídeo de 5 min 29 s, AV1 + Opus |
| Interface (pt-BR/en, tema, atalhos) | implementado; i18n testado; navegação manual com leitor de tela **pendente** |
| Fila/persistência/recuperação | implementado+testado (inclui "aguardar o usuário" + Converter/Converter todas) |
| CLI `--diagnose` | implementado+testado |

## Correção em 0.1.5

- Downloads do YouTube davam HTTP 403. Reproduzido: com o yt-dlp do apt
  (2026.03.17), com ou sem Node, o cliente "android vr" é cortado depois de uns
  30 MB, e os outros clientes exigem o script EJS, que o pacote do Ubuntu não traz.
  Com o yt-dlp 2026.12.12 (`yt-dlp[default]`, inclui `yt-dlp-ejs`) **e** Node, o
  download completa. Sem Node, mesmo a versão nova dá 403.
- O app agora procura primeiro `~/.local/bin/yt-dlp` (só o yt-dlp; os demais
  motores continuam restritos aos diretórios do sistema) e passa
  `--js-runtimes` com o interpretador encontrado.
- Neste computador, o yt-dlp atual foi instalado no usuário com
  `python3 -m venv ~/.local/share/yt-dlp-venv` + `pip install "yt-dlp[default]"`
  e um link em `~/.local/bin/yt-dlp`. Para atualizar:
  `~/.local/share/yt-dlp-venv/bin/pip install -U "yt-dlp[default]"`.

## Correção em 0.1.4

- O áudio do YouTube não entrava na gravação. O Brave e o Chrome estavam presos
  (WirePlumber) ao headset, e a gravação ouvia só o monitor da saída padrão
  (alto-falante). Agora, por padrão, mixa os monitores de **todas** as saídas
  (até 12) com `audiomixer`, ou só a saída escolhida. Validado aqui: tom tocado no
  headset, com 6 monitores + microfone mixados → −18 dB na gravação (nível original).
- Medido também: o monitor do PipeWire grava **antes** do volume da saída. A
  observação da 0.1.2 sobre volume baixo estava errada e foi removida.

## Correção em 0.1.3

- "Gravar o som do computador" aparecia desativado. A detecção lia a lista de
  `ffmpeg -demuxers` separando por espaços, e no FFmpeg 8 a flag de dispositivo
  (`D d pulse`) era lida como nome. Agora o nome é lido pela coluna fixa. Há teste
  com os formatos do FFmpeg 4 e do 8, e `--diagnose` mostra `pulse_audio: true`.

## Mudanças em 0.1.2

- **Fila:** `create_jobs` recebe `start_now` (padrão `false`). As tarefas ficam com
  `held = 1` (coluna nova, migração `0002_hold.sql`) e o escalonador as ignora até
  `start_job` (▶ na tarefa) ou `start_all_jobs` ("Converter todas"). "Converter
  agora" envia `start_now: true`. Repetir/clonar uma tarefa inicia na hora.
- **Gravação (Wayland):** sem `h264parse` (ele vem do plugins-bad, que não estava
  instalado, e a captura falhava ao iniciar). Microfone e monitor são mixados com
  `audiomixer` numa única faixa estéreo. Antes eram duas faixas, e os players
  tocavam só a primeira.
- **Microfones:** a lista vem do `pactl`, que não estava instalado
  (`pulseaudio-utils`). Agora ele é `Depends` do pacote.

## Correções em 0.1.1

- "Converter documento" recusava PDF (a ação só aceitava formatos de escritório).
  Agora aceita PDF e encaminha: DOCX/ODT/XLSX/ODS/CSV → `pdf_to_office`, TXT →
  `pdf_to_text`, HTML → `pdf_to_html`, PNG/JPG → `pdf_to_images`. Validado com um
  PDF real de 17 páginas: as 9 conversões concluíram com conteúdo (texto, tabelas
  em CSV, 17 imagens por formato), via `cargo run --example convert`.
- Logotipo original aplicado ao ícone e à interface.

## Pacote e instalador

**Artefato gerado e verificado:** `dist/ubuntu-26.04/amd64/ironformat_0.1.6_amd64.deb`
(4,9M, SHA-256 `3a4d5e0a1ce70c454ac6ce521d5d4d8c0467170056ec6481bd5bfc8f7a7923b1`), com `install-ironformat.sh`,
`uninstall-ironformat.sh`, `INSTALL.md`, `THIRD_PARTY_NOTICES.txt`,
`release-manifest.json` e `SHA256SUMS` em `dist/`. Gerado por
`scripts/build-release.sh --skip-tests` (testes executados à parte, ver acima) (bundler do Tauri →
`packaging/deb/finalize-deb.sh` → `scripts/verify-package.sh`).

| Item | Resultado |
|---|---|
| Perfil completo em `Depends` (todos os motores) | ok |
| Bibliotecas por `dpkg-shlibdeps` (`libc6 >= 2.39`, WebKitGTK 4.1, GTK3 t64…) | ok — impede instalação indevida no 22.04 |
| `.desktop` `br.com.gestdev.ironformat.desktop`, `Exec=ironformat %F`, MimeType | ok (`desktop-file-validate`) |
| Ícones hicolor 32–512 px + SVG, manual `ironformat(1)`, changelog, copyright | ok |
| Sem setuid, systemd, scripts de mantenedor, /usr/local, segredos, node_modules | ok |
| lintian | 0 avisos; **7 erros, todos do e-mail de mantenedor pendente** (`bogus-mail-host`, no control e nas 6 entradas do changelog) |
| `apt-get -s install ./ironformat_0.1.6_amd64.deb` (simulação, este sistema) | ok — resolve 67 pacotes (principalmente LibreOffice), sem erros |
| `install-ironformat.sh --help` / `--dry-run` | ok (0) |
| Hash incorreto / pacote inválido | recusado (4) |
| Arquitetura errada (pacote arm64 em amd64) | recusado (3) |
| Opção inválida | (2) |
| `uninstall-ironformat.sh --dry-run` | ok |

**Não executado:** instalação real (`sudo apt install`), abertura pelo menu
após instalar, upgrade, reinstalação e remoção. Esses passos exigem sudo
interativo, que esta sessão não tem, e devem ser feitos numa VM limpa
(roteiro abaixo). Por isso o instalador **não** está declarado como totalmente
validado (`install_validated_on_clean_vm: false` no manifesto).

## Pendências e decisões do proprietário

1. ~~Permissões do repositório~~: resolvido em 2026-12-17.
2. **Maintainer do .deb**: contato não definido. O changelog Debian usa
   `GestDev <maintainer-pendente@invalid>`. Informe o e-mail oficial antes de
   publicar.
3. **Licença do código do IronFormat**: não definida (não foi inventada).
4. **Ubuntu 22.04 e 24.04**: não compilados nem testados. É preciso compilar
   em cada versão (matriz pronta em `.github/workflows/ci.yml`).
5. **arm64, AppImage e instalador offline**: não produzidos. Ficam pendentes.
6. **Validação em VM limpa** (critérios 14.6): instalação do zero, upgrade a
   partir de versão anterior, instalação gráfica pelo App Center e
   remoção/reinstalação não foram executados. Roteiro abaixo.
7. **Validações com hardware**: CD/DVD real, captura Wayland com o diálogo
   do portal, VAAPI/QSV.

## Roteiro de aceite em máquina limpa

```bash
# VM Ubuntu 26.04 Desktop amd64 recém-instalada, sem Node/Rust/motores:
cd dist && ./install-ironformat.sh --dry-run && ./install-ironformat.sh
ironformat --diagnose                       # deve terminar com código 0
sh smoke-test.sh                             # copie scripts/smoke-test.sh
# Abrir pelo menu → converter um vídeo, uma imagem, um PDF; criar e extrair um ZIP.
# Gravar a tela (aceitar o diálogo do portal) e conferir o arquivo.
# Instalar um .deb 0.1.5 por cima → fila/histórico/presets preservados.
sudo apt remove ironformat && ls ~/.local/share/ironformat   # dados mantidos
# Casos negativos: ./install-ironformat.sh --file pacote-corrompido.deb (código 4),
# SHA256SUMS alterado (código 4), arquitetura errada (código 3).
```

## Como continuar

```bash
cd /var/www/html/gestdev/iron-format
npm ci
npm run tauri dev                    # desenvolvimento
scripts/build-release.sh             # release completo em dist/
```
