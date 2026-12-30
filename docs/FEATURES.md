# Matriz de cobertura

Legenda: **T** implementado e testado com motor real · **I** implementado, sem
teste automatizado ponta a ponta · **H** depende de hardware/sessão gráfica, não
validado aqui · **—** fora do escopo / não implementado.
Situação detalhada e motivos: [STATUS.md](STATUS.md).

## Vídeo (FFmpeg)
| Recurso | Estado | Teste |
|---|---|---|
| Converter MP4/H.264/AAC, WebM/VP9/Opus | T | `video_convert_mp4_webm_remux_and_inputs_untouched` |
| Remux sem recompressão; remux automático quando compatível | T | idem; `smart_auto_remuxes_compatible_video` |
| Demais contêineres (MKV, MOV, AVI, MPEG, TS, M2TS, 3GP, FLV, WMV, OGV, GIF) | I | compatibilidade contêiner×codec validada em `domain/ops.rs` |
| Compressão por tamanho-alvo (2 passagens) com verificação do tamanho | T | `gpu_nvenc_when_verified_and_target_size` |
| GPU NVENC/VAAPI/QSV com teste real e fallback CPU | T (NVENC) / H (VAAPI, QSV) | idem |
| Cortar exato/rápido, dividir, unir homogêneo/heterogêneo | T | `trim_split_merge_extract_edit` |
| Extrair/remover/substituir/mixar áudio | T/I | idem |
| Legendas: embutir, queimar, extrair | I | |
| Recortar, girar, espelhar, ajustes de cor, nitidez, desentrelaçar, ruído, fades | T (parcial) | `trim_split_merge_extract_edit` |
| Marca d'água texto/imagem, desfocar/pixelizar região | I | |
| Velocidade, GIF com paleta, quadros, folha de miniaturas | I | |
| Imagens→vídeo/slideshow, HLS VOD, reparo/reindexação | I | |
| Exportar metadados JSON/TXT | I | |

## Áudio
| Recurso | Estado | Teste |
|---|---|---|
| WAV→MP3/FLAC/Opus etc., bitrate, taxa, canais | T | `audio_conversions_and_edits` |
| Cortar, dividir, unir, volume, normalização LUFS | T | idem |
| Tags e capa | I | |
| Forma de onda real (picos via FFmpeg) | I | |

## Imagens (ImageMagick)
| Recurso | Estado | Teste |
|---|---|---|
| PNG transparente → JPG (fundo) / WebP (alpha) | T | `images_alpha_and_formats` |
| Redimensionar, comprimir, girar, recortar, ajustes, marca d'água | T (parcial) | idem |
| ICO multi-tamanho, montagem, imagens→PDF | T (parcial) | idem |
| HEIC/AVIF | I | dependem dos plugins libheif instalados |
| Política restritiva do ImageMagick | T | `engines/images.rs` |

## Transcrição (fala em texto)
| Recurso | Estado |
|---|---|
| Vídeo/áudio → TXT, SRT, VTT (whisper.cpp local) | I — opções e montagem do texto com teste unitário; transcrição real validada à mão pela fila |
| Download do modelo com progresso, retomada e SHA-256 | I — download real do `small` validado; retomada não testada |

## Documentos / PDF
| Recurso | Estado | Teste |
|---|---|---|
| Mesclar, dividir, extrair/excluir/girar páginas | T | `pdf_operations_and_ocr` |
| PDF→PNG/JPEG/TIFF, texto, imagens incorporadas | T | idem |
| OCR por+eng (texto e PDF pesquisável) | T | idem |
| Proteger/remover senha, compressão (Ghostscript) | T | idem |
| Numeração, marca d'água, metadados | T (parcial) | idem |
| DOCX/ODT/XLSX/PPTX ↔ PDF (LibreOffice) | T | `office_and_pdf_to_office` |
| PDF→DOCX/XLSX/CSV (aproximado, avisado na UI) | T | idem |

## Compactados
| Recurso | Estado | Teste |
|---|---|---|
| Criar/extrair/testar ZIP e 7z, com senha | T | `archives_create_extract_traversal_and_password` |
| Bloqueio de path traversal, links perigosos, bombas | T | idem + unitários |
| TAR(.gz/.xz/.zst), RAR (somente leitura) | I | |

## Discos, gravação, downloads
| Recurso | Estado |
|---|---|
| CD de áudio (cdparanoia) | H — implementado; sem unidade óptica para validar |
| DVD/Blu-ray não criptografado (pasta/ISO) | H — implementado; não validado com mídia real |
| Gravação de tela Wayland (portal + PipeWire + GStreamer) | H — implementado; não validado em sessão gráfica nesta automação |
| Gravação X11 (x11grab) e áudio | H |
| Download autorizado (yt-dlp) | I — validação de URL e argumentos testada; download real não executado nos testes |

## Fila, segurança, integração
| Recurso | Estado | Teste |
|---|---|---|
| Fila de 20 tarefas, paralelismo, cancelamento, retry, persistência | T | `queue_twenty_jobs_cancel_retry` |
| Nomes com espaços/acentos/aspas/hífen, conflitos, injeção | T | `special_names_conflicts_and_injection` |
| Encoder ausente informado, sem sucesso falso | T | `missing_encoder_is_reported_not_faked` |
| Originais intactos (hash antes/depois) | T | testes de vídeo |
| `ironformat --diagnose [--json]` | T | executado manualmente e por `smoke-test.sh` |
| pt-BR/en, atalhos, tema | T (i18n) / I (UI) | `i18n.test.ts`, `App.test.tsx` |
