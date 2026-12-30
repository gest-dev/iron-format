# Segurança e privacidade

## Execução de processos
- Nunca `sh -c`/`bash -c`; sempre `Command` com argumentos separados.
- Somente executáveis de uma lista aprovada, resolvidos em diretórios do
  sistema (`/usr/bin`, `/bin`, `/usr/local/bin`, `/usr/sbin`, `/sbin` e `/opt/libreoffice*/program`
  para o LibreOffice oficial); depois, só entradas **absolutas** do `PATH`.
  O diretório de trabalho e entradas relativas do `PATH` nunca são usados.
- Exceção: o `yt-dlp` é procurado primeiro em `~/.local/bin/yt-dlp`, que é
  instalado pelo próprio usuário (pipx). Ele roda com os mesmos privilégios do app
  e é necessário porque o pacote do apt fica desatualizado e os sites recusam
  versões antigas. O yt-dlp recebe `--js-runtimes` com um interpretador
  JavaScript do usuário (Node/Deno/Bun/QuickJS), usado só para os desafios dos
  sites. Continuam valendo `--ignore-config`, `--no-exec`, `--no-cookies` e
  `--no-batch-file`.
- Caminhos iniciados por `-` são passados como `./-arquivo` ou após `--`,
  para não serem lidos como opções (há teste para isso).
- Escape específico da linguagem de filtros do FFmpeg (`security/escape.rs`)
  para textos de marca d'água, caminhos de legenda e listas do concat.
  Protocolos de rede são bloqueados em entradas locais (`-protocol_whitelist`
  restrito a `file,pipe` quando aplicável).
- LibreOffice roda headless com perfil temporário isolado por tarefa
  (`-env:UserInstallation`), `--norestore --nolockcheck`; o IronFormat não
  habilita macros (vale a segurança de macros padrão do LibreOffice).
- Senha de proteção de PDF vai ao QPDF num arquivo de job JSON temporário
  (permissão 0600, em pasta privada 0700 do job, apagado logo após o uso),
  para não aparecer na lista de processos; o desbloqueio usa
  `--password-file=-` (stdin).
- ImageMagick roda com uma política restritiva própria (limites de memória,
  pixels e disco; coders perigosos como MVG/MSL/URL/EPHEMERAL desativados).

## Arquivos compactados
Antes de extrair, a listagem é auditada: caminhos absolutos, `..`, links
simbólicos/hardlinks para fora do destino, tamanho expandido acima do limite e
taxa de compressão suspeita ("bomba") são recusados. A extração vai para uma
pasta temporária e é verificada antes de ser promovida.

## Senhas
Senhas de ZIP/7z e de desbloqueio de PDF são enviadas por stdin; a de proteção
de PDF usa arquivo temporário 0600 (veja acima). Elas nunca
aparecem em argumentos exibidos, logs, histórico, presets ou banco de dados.

## Rede e dispositivos
Nenhuma telemetria. A rede é usada em dois casos. O primeiro é a transcrição,
que baixa o modelo de voz do Hugging Face (`ggerganov/whisper.cpp`) uma única
vez, só por HTTPS, com SHA-256 fixado no código; o áudio e o texto nunca são
enviados, e o texto não é gravado nos logs. O segundo é o módulo de downloads, desativado por
padrão e acionado pelo usuário (apenas URLs http/https, sem cookies do
navegador, sem opções arbitrárias do yt-dlp). Gravação de tela no Wayland
passa pelo portal `ScreenCast` com consentimento do usuário. Nenhuma
ferramenta de contorno de DRM/CSS/AACS é usada ou instalada.

## Tauri
Capabilities mínimas, CSP restritiva, asset protocol limitado ao cache de
prévias. O app recusa executar como root.

## Pacote
Sem setuid/setgid, sem serviço systemd, sem autostart, sem scripts de
mantenedor, sem alteração de repositórios. Verificado por
`scripts/verify-package.sh`.

## Relatar problemas
Canal de contato do mantenedor: **pendente de definição** pelo proprietário.
