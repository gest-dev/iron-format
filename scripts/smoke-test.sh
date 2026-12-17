#!/bin/sh
# Smoke test pós-instalação, sem GUI: diagnóstico + conversões reais pelos
# motores que o IronFormat usa, com arquivos sintéticos. Uso: smoke-test.sh [binario]
set -eu
BIN=${1:-ironformat}
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
pass=0; fail=0
t() { name=$1; shift; if "$@" >"$T/log" 2>&1; then echo "  [ok] $name"; pass=$((pass+1)); else echo "  [FALHA] $name"; tail -3 "$T/log" | sed 's/^/      /'; fail=$((fail+1)); fi; }
echo "== Diagnóstico"; t "ironformat --diagnose" "$BIN" --diagnose
t "diagnóstico JSON válido" sh -c "'$BIN' --diagnose --json | python3 -c 'import json,sys; d=json.load(sys.stdin); assert d[\"essential_ok\"]'"
echo "== Motores"
t "vídeo sintético → MP4/H.264" ffmpeg -nostdin -v error -f lavfi -i testsrc2=s=320x240:d=2 -f lavfi -i sine=d=2 -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest "$T/a.mp4"
t "MP4 → WebM" ffmpeg -nostdin -v error -i "$T/a.mp4" -c:v libvpx-vp9 -b:v 0 -crf 40 -c:a libopus "$T/a.webm"
t "áudio → MP3/FLAC" sh -c "ffmpeg -nostdin -v error -i '$T/a.mp4' -vn '$T/a.mp3' && ffmpeg -nostdin -v error -i '$T/a.mp4' -vn '$T/a.flac'"
t "imagem PNG → WebP/JPG" sh -c "magick -size 64x64 xc:none -fill red -draw 'circle 32,32 32,10' '$T/i.png' && magick '$T/i.png' '$T/i.webp' && magick '$T/i.png' -background white -flatten '$T/i.jpg'"
t "PDF (imagem→PDF, mesclar, texto)" sh -c "magick '$T/i.png' '$T/p.pdf' && qpdf --empty --pages '$T/p.pdf' '$T/p.pdf' -- '$T/m.pdf' && pdfinfo '$T/m.pdf' | grep -q 'Pages: *2'"
t "OCR (tesseract por+eng)" sh -c "magick -size 600x120 xc:white -fill black -pointsize 48 -annotate +20+80 'IRONFORMAT' '$T/o.png' && tesseract '$T/o.png' - -l por+eng 2>/dev/null | grep -qi ironformat"
t "ZIP/7z criar e testar" sh -c "cd '$T' && 7z a -bd z.zip i.png >/dev/null && 7z t z.zip >/dev/null && 7z a -bd z.7z i.png >/dev/null && bsdtar -tf z.7z | grep -q i.png"
SOFFICE=$(command -v soffice 2>/dev/null || ls /opt/libreoffice*/program/soffice 2>/dev/null | head -1 || true)
t "LibreOffice headless" sh -c "printf 'ola\n' > '$T/d.txt' && HOME='$T' '${SOFFICE:-soffice}' --headless --convert-to pdf --outdir '$T' '$T/d.txt' >/dev/null && test -s '$T/d.pdf'"
t "cdparanoia presente" cdparanoia --version
t "GStreamer pipewiresrc" gst-inspect-1.0 pipewiresrc
t "yt-dlp presente" yt-dlp --version
echo ""; echo "Resultado: $pass ok, $fail falhas"; [ $fail -eq 0 ]
