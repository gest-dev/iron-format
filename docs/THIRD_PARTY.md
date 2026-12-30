# Inventário de terceiros

O pacote `.deb` **não redistribui** binários de terceiros: os motores são
dependências APT dos repositórios oficiais do Ubuntu. Avisos completos:
[THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt) (também instalado em
`/usr/share/doc/ironformat/`).

| Motor | Executáveis | Pacote Ubuntu 26.04 | Versão validada | Licença | Uso |
|---|---|---|---|---|---|
| FFmpeg | ffmpeg, ffprobe | ffmpeg | 8.0.1 | LGPL-2.1+ (build com partes GPL) | vídeo, áudio, prévias |
| ImageMagick | magick | imagemagick | 7.1.2-18 | ImageMagick | imagens |
| libheif | (delegate) | libheif-plugin-* | 1.21.2 | LGPL-3 | HEIC/AVIF |
| Poppler | pdfinfo, pdftotext, pdftoppm, pdfimages | poppler-utils | 26.01.0 | GPL-2/3 | PDF |
| QPDF | qpdf | qpdf | 12.3.2 | Apache-2.0 | PDF |
| Ghostscript | gs | ghostscript | 10.06.0 | AGPL-3+ | compressão de PDF |
| Tesseract | tesseract | tesseract-ocr, -por, -eng | 5.5.0 | Apache-2.0 | OCR |
| LibreOffice | soffice | libreoffice-*-nogui | 26.2 (APT) / 26.8 (TDF em /opt) | MPL-2.0 | documentos |
| 7-Zip | 7z | 7zip (p7zip-full no 22.04) | 26.00 | LGPL-2.1+ / unRAR | compactados |
| libarchive | bsdtar | libarchive-tools | 3.8.5 | BSD-2 | TAR, listagem |
| cdparanoia | cdparanoia | cdparanoia | 10.2 | GPL-2+ | CD de áudio |
| GStreamer | gst-launch-1.0 | gstreamer1.0-tools, -plugins-base/good, -pipewire | 1.28.2 | LGPL-2+ | gravação Wayland |
| xdg-desktop-portal | (D-Bus) | xdg-desktop-portal | 1.21.1 | LGPL-2.1+ | consentimento de captura |
| yt-dlp | yt-dlp | yt-dlp | 2026.03.17 | Unlicense | downloads autorizados |
| whisper.cpp | whisper-cli | whisper.cpp | 1.8.3 | MIT | transcrição (modelos Whisper, MIT, baixados no primeiro uso) |
| curl | curl | curl | — | curl (estilo MIT) | download dos modelos de voz |
| ExifTool | exiftool | libimage-exiftool-perl | 13.50 | Artistic/GPL | metadados |

Bibliotecas incorporadas: 451 crates Rust (ver `cargo metadata` em
`src-tauri/`) e pacotes npm do `package-lock.json` (React MIT, Lucide ISC,
Tailwind MIT, Tauri MIT/Apache-2.0).

**AppImage:** não produzido. Se for feito, os motores continuarão externos
(o AppImage não substituirá o `.deb`); empacotar FFmpeg/Ghostscript exigiria
cumprir GPL/AGPL (oferta de código-fonte).
