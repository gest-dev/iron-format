# Changelog

## 0.1.6 — 2026-12-30
- **Novo: Transcrever para texto** (Vídeo e Áudio). Passa a fala para TXT (texto
  corrido), SRT e VTT com o whisper.cpp, no próprio computador e sem custo.
  - Quatro modelos à escolha, com o tamanho na tela: base (~150 MB), small
    (~490 MB, padrão), large-v3-turbo q5 (~570 MB) e large-v3-turbo (~1,6 GB).
  - O modelo é baixado sozinho na primeira transcrição (com progresso, retomada
    e conferência SHA-256) e depois funciona sem internet.
- Pacote: `whisper.cpp` em Recommends e `curl` em Depends.

## 0.1.5 — 2026-12-17
- **Correção:** downloads do YouTube falhavam com "HTTP Error 403". O yt-dlp do
  Ubuntu (2026.03.17) era cortado pelo YouTube depois de uns 30 MB, e nenhum
  interpretador JavaScript era passado a ele. Agora o IronFormat:
  - usa primeiro um yt-dlp instalado no seu usuário (`~/.local/bin/yt-dlp`, via
    `pipx install "yt-dlp[default]"`), mais atual que o do sistema;
  - encontra Node.js/Deno/Bun/QuickJS (inclusive instalados por nvm, volta, deno
    ou bun) e passa com `--js-runtimes`;
  - explica o erro 403 em português, com o comando para atualizar;
  - avisa na tela de Downloads quando o yt-dlp tem mais de 60 dias.
- Pacote: `nodejs` em Recommends.

## 0.1.4 — 2026-12-17
- **Correção:** o som do computador (ex.: vídeo do YouTube) não entrava na
  gravação quando o navegador tocava numa saída diferente da padrão. Era o caso
  aqui: o navegador estava no headset e a saída padrão era o alto-falante.
  Agora a gravação mixa **todas as saídas de som** por padrão, ou a saída que você
  escolher em "Saída de som a gravar".
- No X11, a mixagem do FFmpeg (`amix`) não divide mais o volume pelo número de fontes.

## 0.1.3 — 2026-12-17
- **Correção:** "Gravar o som do computador" ficava desativado ("Requer pactl").
  O FFmpeg 8 acrescentou uma coluna de flag de dispositivo em `-demuxers` (`D d pulse`),
  e a detecção lia a flag no lugar do nome. Isso também escondia o `x11grab`
  (captura no X11).

## 0.1.2 — 2026-12-17
- **Fila sob seu controle:** "Adicionar à fila" não converte mais na hora. As
  tarefas ficam "Aguardando você" até você clicar em ▶ (Converter) numa tarefa
  ou em "Converter todas". O estado é guardado no banco e sobrevive ao reinício.
  O botão "Converter agora" continua começando na hora.
- **Gravação de tela (Wayland):** a captura não começava quando faltava o
  `h264parse` (do pacote plugins-bad). O pipeline não depende mais dele.
- **Áudio da gravação:** microfone e som do computador agora são mixados numa
  única faixa estéreo. Antes eram gravados como duas faixas separadas, e a
  maioria dos players tocava só a primeira.
- A lista de microfones e o áudio do sistema dependem do `pactl`: o pacote
  `pulseaudio-utils` passou a ser dependência obrigatória.

## 0.1.1 — 2026-12-17
- Novo logotipo original no ícone do sistema, barra lateral, assistente e "Sobre".
- **Correção:** "Converter documento" recusava PDF. Agora aceita e oferece DOCX, ODT,
  XLSX, ODS, CSV (aproximados), TXT, HTML, PNG e JPG.
- Ferramenta de desenvolvimento `cargo run --example convert` para reproduzir
  conversões pela fila real, sem interface.

## 0.1.0 — 2026-12-16 (desenvolvimento)
- Primeira versão: vídeo, áudio, imagens, PDF/documentos com OCR,
  compactados, discos, gravação de tela e downloads autorizados.
- Fila persistente única com paralelismo, cancelamento real e recuperação
  de tarefas interrompidas.
- Detecção de capacidades em tempo de execução, incluindo encode de teste de GPU.
- Pacote `.deb` de perfil completo (Ubuntu 26.04 amd64), instalador e
  desinstalador auxiliares, `ironformat --diagnose`.
