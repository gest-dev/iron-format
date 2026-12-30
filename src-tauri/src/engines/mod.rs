//! Motores de execução. `validate` roda antes de enfileirar (erros claros, sem
//! criar jobs inválidos); `execute` roda o job com supervisão e progresso.
pub mod archives;
pub mod capabilities;
pub mod context;
pub mod discs;
pub mod documents;
pub mod downloads;
pub mod ffmpeg;
pub mod formats;
pub mod images;
pub mod pdfgen;
pub mod process;
pub mod recorder;
pub mod transcribe;

use std::path::{Path, PathBuf};

use crate::domain::error::{AppError, AppResult};
use crate::domain::ops::OperationSpec as Op;
use capabilities::Capabilities;
use context::ExecContext;

/// Ferramentas exigidas por operação: (id da ferramenta em Capabilities, pacote).
pub fn required_tools(op: &Op) -> Vec<(&'static str, &'static str)> {
    use Op::*;
    let ff = vec![("ffmpeg", "ffmpeg"), ("ffprobe", "ffmpeg")];
    match op {
        VideoConvert(_)
        | VideoTrim(_)
        | VideoSplit(_)
        | VideoMerge(_)
        | VideoEdit(_)
        | VideoExtractAudio(_)
        | VideoRemoveAudio(_)
        | VideoReplaceAudio(_)
        | VideoSubtitles(_)
        | VideoExtractSubtitles(_)
        | VideoToGif(_)
        | VideoFrames(_)
        | VideoRemux(_)
        | VideoRepair(_)
        | VideoHls(_)
        | ImagesToVideo(_)
        | AudioConvert(_)
        | AudioTrim(_)
        | AudioSplit(_)
        | AudioMerge(_)
        | AudioTags(_)
        | DvdConvert(_)
        | ScreenRecord(_) => ff,
        Transcribe(_) => vec![
            ("ffmpeg", "ffmpeg"),
            ("ffprobe", "ffmpeg"),
            ("whisper", "whisper.cpp"),
        ],
        ImageConvert(_) | ImageIcon(_) | ImageMontage(_) | ImagesToPdf(_) => {
            vec![("magick", "imagemagick")]
        }
        PdfMerge(_) | PdfSplit(_) | PdfExtractPages(_) | PdfDeletePages(_) | PdfRotate(_)
        | PdfProtect(_) | PdfUnlock(_) | PdfWatermark(_) | PdfPageNumbers(_) => {
            vec![("qpdf", "qpdf"), ("poppler", "poppler-utils")]
        }
        PdfMetadata(_) => vec![
            ("exiftool", "libimage-exiftool-perl"),
            ("qpdf", "qpdf"),
            ("poppler", "poppler-utils"),
        ],
        PdfToImages(_) | PdfToText(_) | PdfToHtml(_) | PdfExtractImages(_) => {
            vec![("poppler", "poppler-utils")]
        }
        PdfCompress(_) => vec![("qpdf", "qpdf"), ("poppler", "poppler-utils")],
        PdfToOffice(_) | OfficeConvert(_) => vec![
            ("libreoffice", "libreoffice-core"),
            ("poppler", "poppler-utils"),
        ],
        Ocr(_) => vec![
            ("tesseract", "tesseract-ocr"),
            ("poppler", "poppler-utils"),
            ("qpdf", "qpdf"),
        ],
        ArchiveCreate(_) | ArchiveExtract(_) | ArchiveTest(_) => vec![("7z", "7zip")],
        CdRip(_) => vec![("cdparanoia", "cdparanoia"), ("ffmpeg", "ffmpeg")],
        Download(_) => vec![("ytdlp", "yt-dlp"), ("ffmpeg", "ffmpeg")],
    }
}

fn ext(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Validação antes de enfileirar. Retorna as entradas canônicas.
pub fn validate(op: &Op, inputs: &[String], caps: &Capabilities) -> AppResult<Vec<PathBuf>> {
    use Op::*;
    for (tool, pkg) in required_tools(op) {
        // Arquivos tar dispensam 7z quando há bsdtar/tar.
        if tool == "7z" && (caps.tool("bsdtar") || caps.tool("tar")) && !caps.tool("7z") {
            let all_tar = inputs
                .iter()
                .all(|i| i.contains(".tar") || i.ends_with(".tgz"));
            let creating_tar = matches!(op, ArchiveCreate(a) if a.format.starts_with("tar"));
            if all_tar || creating_tar {
                continue;
            }
        }
        if !caps.tool(tool) {
            let name = caps
                .tools
                .iter()
                .find(|t| t.id == tool)
                .map(|t| t.name)
                .unwrap_or(tool);
            return Err(AppError::missing(name, pkg));
        }
    }
    if op.needs_no_inputs() {
        return Ok(vec![]);
    }
    if inputs.is_empty() {
        return Err(AppError::invalid("Selecione ao menos um arquivo."));
    }
    if inputs.len() > 10_000 {
        return Err(AppError::invalid(
            "Arquivos demais num único lote (máximo 10.000).",
        ));
    }
    let mut out = Vec::new();
    for raw in inputs {
        let p = if matches!(op, ArchiveCreate(_) | DvdConvert(_)) {
            crate::security::paths::validate_input(raw)?
        } else {
            crate::security::paths::validate_input_file(raw)?
        };
        let e = ext(&p);
        let bad = |what: &str| {
            AppError::unsupported(format!(
                "{} não é {what}.",
                p.file_name().unwrap_or_default().to_string_lossy()
            ))
        };
        match op {
            PdfMerge(_) | PdfSplit(_) | PdfExtractPages(_) | PdfDeletePages(_) | PdfRotate(_)
            | PdfToImages(_) | PdfToText(_) | PdfToHtml(_) | PdfExtractImages(_)
            | PdfToOffice(_) | PdfCompress(_) | PdfProtect(_) | PdfUnlock(_) | PdfWatermark(_)
            | PdfPageNumbers(_) | PdfMetadata(_)
                if e != "pdf" =>
            {
                return Err(bad("um PDF"))
            }
            OfficeConvert(_) if documents::office_family(&e).is_none() => {
                return Err(bad("um documento de escritório suportado"))
            }
            OfficeConvert(o) => {
                let fam = documents::office_family(&e).unwrap_or("");
                if !documents::office_targets(fam).contains(&o.format.as_str()) || o.format == e {
                    return Err(AppError::unsupported(format!(
                        "Não é possível converter .{e} em .{}. Opções: {}",
                        o.format,
                        documents::office_targets(fam)
                            .iter()
                            .filter(|t| **t != e)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    )));
                }
            }
            ArchiveExtract(_) | ArchiveTest(_) if !formats::ARCHIVE_EXT.contains(&e.as_str()) => {
                return Err(bad("um arquivo compactado reconhecido"))
            }
            ImageConvert(_) | ImageIcon(_) | ImageMontage(_) | ImagesToPdf(_)
            | ImagesToVideo(_)
                if !formats::IMAGE_EXT.contains(&e.as_str()) =>
            {
                return Err(bad("uma imagem"))
            }
            Transcribe(_) if !matches!(formats::category_of(&p), "video" | "audio") => {
                return Err(bad("um vídeo ou áudio"))
            }
            DvdConvert(_) if !p.is_dir() => {
                return Err(AppError::invalid(
                    "Selecione a pasta do DVD (VIDEO_TS ou a pasta que a contém).",
                ))
            }
            Ocr(_) if e != "pdf" && !formats::IMAGE_EXT.contains(&e.as_str()) => {
                return Err(bad("um PDF ou imagem"))
            }
            _ => {}
        }
        out.push(p);
    }
    if let VideoMerge(_) | AudioMerge(_) | PdfMerge(_) = op {
        if out.len() < 2 {
            return Err(AppError::invalid(
                "Selecione pelo menos dois arquivos para unir.",
            ));
        }
    }
    if let Transcribe(t) = op {
        transcribe::validate(t)?;
    }
    if let Download(d) = op {
        downloads::validate_url(&d.url)?;
    }
    Ok(out)
}

/// Executa o job.
pub async fn execute(ctx: &ExecContext) -> AppResult<()> {
    use Op::*;
    let op = ctx.job.operation.clone();
    let inputs: Vec<PathBuf> = ctx.job.inputs.iter().map(PathBuf::from).collect();
    let first = || {
        inputs
            .first()
            .cloned()
            .ok_or_else(|| AppError::invalid("Entrada ausente."))
    };
    match &op {
        VideoConvert(s) => ffmpeg::video::convert(ctx, &first()?, s).await,
        VideoTrim(t) => ffmpeg::video::trim(ctx, &first()?, t, false).await,
        VideoSplit(s) => ffmpeg::video::split(ctx, &first()?, s, false).await,
        VideoMerge(m) => ffmpeg::video::merge(ctx, &inputs, m).await,
        VideoEdit(e) => ffmpeg::video::edit(ctx, &first()?, e).await,
        VideoExtractAudio(a) => ffmpeg::audio::extract_from_video(ctx, &first()?, a).await,
        VideoRemoveAudio(r) => ffmpeg::video::remove_audio(ctx, &first()?, r).await,
        VideoReplaceAudio(r) => ffmpeg::video::replace_audio(ctx, &first()?, r).await,
        VideoSubtitles(s) => ffmpeg::video::subtitles(ctx, &first()?, s).await,
        VideoExtractSubtitles(s) => ffmpeg::video::extract_subtitles(ctx, &first()?, s).await,
        VideoToGif(g) => ffmpeg::video::to_gif(ctx, &first()?, g).await,
        VideoFrames(f) => ffmpeg::video::frames(ctx, &first()?, f).await,
        VideoRemux(r) => ffmpeg::video::remux(ctx, &first()?, r, false).await,
        VideoRepair(r) => ffmpeg::video::remux(ctx, &first()?, r, true).await,
        VideoHls(h) => ffmpeg::video::hls(ctx, &first()?, h).await,
        ImagesToVideo(s) => ffmpeg::video::images_to_video(ctx, &inputs, s).await,
        AudioConvert(a) => ffmpeg::audio::convert(ctx, &first()?, a).await,
        AudioTrim(t) => ffmpeg::video::trim(ctx, &first()?, t, true).await,
        AudioSplit(s) => ffmpeg::video::split(ctx, &first()?, s, true).await,
        AudioMerge(m) => ffmpeg::audio::merge(ctx, &inputs, m).await,
        AudioTags(t) => ffmpeg::audio::tags(ctx, &first()?, t).await,
        Transcribe(t) => transcribe::transcribe(ctx, &first()?, t).await,
        ImageConvert(s) => images::convert(ctx, &first()?, s).await,
        ImageIcon(s) => images::icon(ctx, &inputs, s).await,
        ImageMontage(m) => images::montage(ctx, &inputs, m).await,
        ImagesToPdf(s) => images::images_to_pdf(ctx, &inputs, s).await,
        PdfMerge(_) => documents::merge(ctx, &inputs).await,
        PdfSplit(p) => documents::split(ctx, &first()?, p).await,
        PdfExtractPages(p) => documents::select_pages(ctx, &first()?, p, false).await,
        PdfDeletePages(p) => documents::select_pages(ctx, &first()?, p, true).await,
        PdfRotate(r) => documents::rotate(ctx, &first()?, r).await,
        PdfToImages(p) => documents::to_images(ctx, &first()?, p).await,
        PdfToText(_) => documents::to_text(ctx, &first()?).await,
        PdfToHtml(_) => documents::to_html(ctx, &first()?).await,
        PdfExtractImages(_) => documents::extract_images(ctx, &first()?).await,
        PdfToOffice(p) => documents::pdf_to_office(ctx, &first()?, p).await,
        PdfCompress(c) => documents::compress(ctx, &first()?, c).await,
        PdfProtect(_) => documents::protect(ctx, &first()?).await,
        PdfUnlock(_) => documents::unlock(ctx, &first()?).await,
        PdfWatermark(w) => documents::watermark(ctx, &first()?, w).await,
        PdfPageNumbers(p) => documents::page_numbers(ctx, &first()?, p).await,
        PdfMetadata(m) => documents::metadata(ctx, &first()?, m).await,
        Ocr(o) => documents::ocr(ctx, &first()?, o).await,
        OfficeConvert(o) => documents::office_convert(ctx, &first()?, o).await,
        ArchiveCreate(c) => archives::create(ctx, &inputs, c).await,
        ArchiveExtract(x) => archives::extract(ctx, &first()?, x).await,
        ArchiveTest(_) => archives::test(ctx, &first()?).await,
        CdRip(r) => discs::cd_rip(ctx, r).await,
        DvdConvert(d) => discs::dvd_convert(ctx, &first()?, d).await,
        Download(d) => downloads::download(ctx, d).await,
        ScreenRecord(_) => Err(AppError::invalid("Gravações são criadas pelo gravador.")),
    }
}
