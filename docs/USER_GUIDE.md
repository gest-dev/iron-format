# IronFormat — Guia do usuário

*Converta sem limites.* O IronFormat converte e edita vídeo, áudio, imagens,
PDF/documentos e arquivos compactados **no seu computador**, sem internet,
sem cadastro e sem enviar arquivos para lugar nenhum.

## Começando

1. Abra o IronFormat pelo menu de aplicativos.
2. Na tela **Início**, arraste arquivos ou pastas para a área indicada (ou
   clique em **Abrir arquivos**, `Ctrl+O`).
3. Escolha um objetivo em linguagem comum — por exemplo *Vídeo para WhatsApp*,
   *Reduzir tamanho de vídeo*, *Extrair MP3 de vídeo*, *Juntar PDFs*,
   *Documento para PDF*, *Reconhecer texto (OCR)*, *Compactar ou extrair*.
4. Confira o resumo e clique em **Converter agora** ou **Adicionar à fila**
   (`Ctrl+Enter`).

Você não precisa entender de codecs: as opções básicas já vêm ajustadas. Os
parâmetros técnicos ficam em **Configurações avançadas**, com o botão
**Restaurar padrões**.

### Pastas

Ao soltar uma pasta, o IronFormat pergunta antes de incluir subpastas ou
arquivos ocultos. Arquivos incompatíveis com a operação são ignorados e a
interface explica o motivo.

## Onde os arquivos são salvos

Em **Configurações** você escolhe entre *mesma pasta do original* ou uma
*pasta padrão*. O IronFormat:

- **nunca altera nem sobrescreve o arquivo original**;
- por padrão **não sobrescreve** nada: acrescenta um sufixo como `video (2).mp4`;
- grava primeiro num arquivo temporário e só o move para o destino depois de
  conferir que o resultado é válido.

## Módulos

| Módulo | O que faz |
|---|---|
| **Vídeo** | converter (MP4, MKV, WebM, MOV, AVI, MPEG, TS, 3GP, FLV, WMV, OGV…), comprimir até um tamanho em MB, cortar, dividir, unir, extrair/remover/substituir áudio, legendas (embutir, queimar, extrair), girar/espelhar/recortar, marca d'água, desfocar região, ajustes de cor, velocidade, **transcrever a fala para texto ou legenda**, GIF, quadros, miniaturas, HLS, remux e tentativa de reparo |
| **Áudio** | converter (MP3, AAC/M4A, WAV, FLAC, OGG, Opus, WMA, AIFF, AC3, ALAC, MP2…), cortar, dividir, unir, normalizar volume (LUFS), efeitos, etiquetas e capa, **transcrever para texto** |
| **Imagens** | converter (JPG, PNG, WebP, GIF, BMP, TIFF, ICO, AVIF, HEIC…), redimensionar, comprimir, girar, recortar, marca d'água, metadados/GPS, favicon, montagem, PDF a partir de imagens |
| **Documentos/PDF** | juntar, dividir, extrair/excluir/girar páginas, PDF→imagens/texto/HTML, extrair imagens, OCR (português e inglês), comprimir, proteger/remover senha, numeração, marca d'água, documentos de escritório ↔ PDF; em **Converter documento** um PDF vira DOCX/ODT/XLSX/ODS/CSV (aproximado), TXT, HTML, PNG ou JPG |
| **Compactados** | ver conteúdo, extrair (com proteção contra arquivos maliciosos), criar ZIP/7z/TAR, testar integridade |
| **Discos** | extrair faixas de CD de áudio próprio; converter títulos de DVD/Blu-ray **não criptografados** |
| **Gravação** | gravar tela (Wayland via portal do sistema, com sua autorização; X11) e áudio |
| **Downloads** | baixar mídia **que você tem permissão para baixar** (opcional, precisa ser ativado) |
| **Informações de mídia** | detalhes técnicos de qualquer arquivo; exportar em JSON/TXT |

### Transcrever para texto

Em **Vídeo** ou **Áudio**, escolha **Transcrever para texto**, o idioma falado, o
modelo e os arquivos desejados: TXT (texto corrido), SRT ou VTT (legendas). Na
primeira vez o modelo de voz é baixado sozinho; depois funciona sem internet.

| Modelo | Download | Quando usar |
|---|---|---|
| Rápido (base) | ~150 MB | rascunho rápido, erra mais |
| **Equilibrado (small)** | ~490 MB | padrão |
| Preciso compacto (large-v3-turbo q5) | ~570 MB | mais precisão, mais lento |
| Mais preciso (large-v3-turbo) | ~1,6 GB | melhor qualidade, mais memória |

Os modelos ficam em `~/.local/share/ironformat/models` e podem ser apagados.
O SRT gerado pode ser usado em **Adicionar legenda**. Se o recurso aparecer
como ausente, instale com `sudo apt install whisper.cpp`.

### Resultados aproximados

PDF→DOCX/XLSX é **conversão de melhor esforço**: o texto e tabelas simples são
recuperados, mas o layout pode mudar. Compressão por tamanho-alvo é uma
estimativa: o IronFormat confere o tamanho final e avisa se ficou acima.

## Fila e histórico

- Todas as tarefas entram numa fila única. Você pode pausar a fila (nenhuma
  tarefa nova começa), cancelar, tentar novamente, clonar e reordenar.
- Se o computador desligar no meio de uma tarefa, ela aparece como
  **interrompida** na próxima abertura; use **Tentar novamente**.
- O IronFormat precisa ficar aberto enquanto a fila trabalha.
- No **Histórico** você pesquisa tarefas antigas, abre a pasta do resultado e
  repete conversões. Apagar um registro nunca apaga arquivos.

## Atalhos

| Atalho | Ação |
|---|---|
| `Ctrl+O` | abrir arquivos |
| `Ctrl+Enter` | iniciar / adicionar à fila |
| `Ctrl+,` | configurações |
| `Ctrl+1` … `Ctrl+9` | Início, Vídeo, Áudio, Imagens, Documentos, Compactados, Fila, Histórico, Configurações |
| `Esc` | fechar diálogo |

## Quando algo falha

Cada erro mostra a causa provável e uma sugestão. O botão **Copiar
diagnóstico** copia um relatório sem senhas e com caminhos pessoais ocultados.
Em **Configurações → Dependências** você vê quais motores estão instalados.

No terminal, `ironformat --diagnose` mostra o mesmo diagnóstico.

## Privacidade

Seus arquivos não são enviados para a internet. Não há telemetria. A rede só é usada quando
**você** inicia um download ou, uma única vez por modelo, para baixar o modelo
de voz da transcrição. Senhas de PDF/arquivos compactados não são
gravadas em histórico, presets, logs ou banco de dados.

## Uso responsável

Use as funções de disco, gravação e download apenas com conteúdo próprio ou
autorizado. O IronFormat não contorna DRM, criptografia de discos, paywalls ou
autenticação, e só grava a tela com o seu consentimento visível.
