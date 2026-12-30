//! Especificações tipadas e versionadas de operações. O frontend envia estas
//! estruturas; o backend valida tudo antes de planejar a execução.
use serde::{Deserialize, Serialize};

pub const SPEC_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OperationSpec {
    // ---- Vídeo
    VideoConvert(VideoConvert),
    VideoTrim(Trim),
    VideoSplit(SplitSpec),
    VideoMerge(Merge),
    VideoEdit(VideoEdit),
    VideoExtractAudio(AudioConvert),
    VideoRemoveAudio(Remux),
    VideoReplaceAudio(ReplaceAudio),
    VideoSubtitles(Subtitles),
    VideoExtractSubtitles(ExtractSubtitles),
    VideoToGif(Gif),
    VideoFrames(Frames),
    VideoRemux(Remux),
    VideoRepair(Remux),
    VideoHls(Hls),
    ImagesToVideo(ImagesToVideo),
    // ---- Áudio
    AudioConvert(AudioConvert),
    AudioTrim(Trim),
    AudioSplit(SplitSpec),
    AudioMerge(Merge),
    AudioTags(AudioTags),
    // ---- Fala em texto (vídeo ou áudio)
    Transcribe(Transcribe),
    // ---- Imagens
    ImageConvert(ImageConvert),
    ImageIcon(ImageIcon),
    ImageMontage(ImageMontage),
    ImagesToPdf(ImagesToPdf),
    // ---- PDF e documentos
    PdfMerge(Empty),
    PdfSplit(PdfPages),
    PdfExtractPages(PdfPages),
    PdfDeletePages(PdfPages),
    PdfRotate(PdfRotate),
    PdfToImages(PdfToImages),
    PdfToText(Empty),
    PdfToHtml(Empty),
    PdfExtractImages(Empty),
    PdfToOffice(PdfToOffice),
    PdfCompress(PdfCompress),
    PdfProtect(SecretRef),
    PdfUnlock(SecretRef),
    PdfWatermark(PdfWatermark),
    PdfPageNumbers(PdfPageNumbers),
    PdfMetadata(PdfMetadata),
    Ocr(Ocr),
    OfficeConvert(OfficeConvert),
    // ---- Compactados
    ArchiveCreate(ArchiveCreate),
    ArchiveExtract(ArchiveExtract),
    ArchiveTest(Empty),
    // ---- Discos
    CdRip(CdRip),
    DvdConvert(DvdConvert),
    // ---- Download autorizado
    Download(Download),
    // ---- Gravação (criada pelo gravador; não aparece no formulário genérico)
    ScreenRecord(ScreenRecord),
}

impl OperationSpec {
    pub fn kind(&self) -> &'static str {
        use OperationSpec::*;
        match self {
            VideoConvert(_) => "video_convert",
            VideoTrim(_) => "video_trim",
            VideoSplit(_) => "video_split",
            VideoMerge(_) => "video_merge",
            VideoEdit(_) => "video_edit",
            VideoExtractAudio(_) => "video_extract_audio",
            VideoRemoveAudio(_) => "video_remove_audio",
            VideoReplaceAudio(_) => "video_replace_audio",
            VideoSubtitles(_) => "video_subtitles",
            VideoExtractSubtitles(_) => "video_extract_subtitles",
            VideoToGif(_) => "video_to_gif",
            VideoFrames(_) => "video_frames",
            VideoRemux(_) => "video_remux",
            VideoRepair(_) => "video_repair",
            VideoHls(_) => "video_hls",
            ImagesToVideo(_) => "images_to_video",
            AudioConvert(_) => "audio_convert",
            AudioTrim(_) => "audio_trim",
            AudioSplit(_) => "audio_split",
            AudioMerge(_) => "audio_merge",
            AudioTags(_) => "audio_tags",
            Transcribe(_) => "transcribe",
            ImageConvert(_) => "image_convert",
            ImageIcon(_) => "image_icon",
            ImageMontage(_) => "image_montage",
            ImagesToPdf(_) => "images_to_pdf",
            PdfMerge(_) => "pdf_merge",
            PdfSplit(_) => "pdf_split",
            PdfExtractPages(_) => "pdf_extract_pages",
            PdfDeletePages(_) => "pdf_delete_pages",
            PdfRotate(_) => "pdf_rotate",
            PdfToImages(_) => "pdf_to_images",
            PdfToText(_) => "pdf_to_text",
            PdfToHtml(_) => "pdf_to_html",
            PdfExtractImages(_) => "pdf_extract_images",
            PdfToOffice(_) => "pdf_to_office",
            PdfCompress(_) => "pdf_compress",
            PdfProtect(_) => "pdf_protect",
            PdfUnlock(_) => "pdf_unlock",
            PdfWatermark(_) => "pdf_watermark",
            PdfPageNumbers(_) => "pdf_page_numbers",
            PdfMetadata(_) => "pdf_metadata",
            Ocr(_) => "ocr",
            OfficeConvert(_) => "office_convert",
            ArchiveCreate(_) => "archive_create",
            ArchiveExtract(_) => "archive_extract",
            ArchiveTest(_) => "archive_test",
            CdRip(_) => "cd_rip",
            DvdConvert(_) => "dvd_convert",
            Download(_) => "download",
            ScreenRecord(_) => "screen_record",
        }
    }

    /// Operações que consomem todas as entradas num único job (unir, montar, compactar).
    pub fn combines_inputs(&self) -> bool {
        use OperationSpec::*;
        matches!(
            self,
            VideoMerge(_)
                | AudioMerge(_)
                | ImagesToVideo(_)
                | ImageMontage(_)
                | ImagesToPdf(_)
                | PdfMerge(_)
                | ArchiveCreate(_)
                | ImageIcon(_)
        )
    }

    /// Operações que não recebem arquivos locais como entrada.
    pub fn needs_no_inputs(&self) -> bool {
        matches!(
            self,
            OperationSpec::Download(_) | OperationSpec::CdRip(_) | OperationSpec::ScreenRecord(_)
        )
    }

    /// Operações pesadas (CPU/GPU) contam no limite de paralelismo.
    pub fn is_heavy(&self) -> bool {
        !matches!(
            self,
            OperationSpec::PdfToText(_)
                | OperationSpec::ArchiveTest(_)
                | OperationSpec::PdfMetadata(_)
                | OperationSpec::AudioTags(_)
        )
    }

    /// Senha requerida (mantida só em memória, nunca persistida).
    pub fn needs_secret(&self) -> bool {
        match self {
            OperationSpec::PdfProtect(_) | OperationSpec::PdfUnlock(_) => true,
            OperationSpec::ArchiveCreate(a) => a.encrypt,
            OperationSpec::ArchiveExtract(a) => a.encrypted,
            _ => false,
        }
    }

    pub fn uses_network(&self) -> bool {
        matches!(self, OperationSpec::Download(_))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Empty {}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HwAccel {
    #[default]
    Auto,
    Cpu,
    Vaapi,
    Nvenc,
    Qsv,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FitMode {
    /// Cabe dentro do quadro mantendo proporção (sem barras).
    #[default]
    Fit,
    /// Cabe e completa com barras (pad).
    Pad,
    /// Preenche e recorta o excesso.
    Crop,
    /// Estica (distorce) — só quando pedido explicitamente.
    Stretch,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VideoConvert {
    /// Extensão/contêiner de saída: mp4, mkv, webm, mov, avi, ...
    pub container: String,
    /// "copy" para remux, "auto" para padrão do contêiner, ou nome do codec lógico (h264, hevc, av1, vp9, ...)
    pub video_codec: String,
    pub audio_codec: String,
    /// Altura alvo (ex.: 720). None mantém.
    pub height: Option<u32>,
    pub width: Option<u32>,
    pub fit: FitMode,
    /// "original", "16:9", "9:16", "4:3", "1:1"
    pub aspect: String,
    pub fps: Option<f64>,
    /// Qualidade 0–100 (alto = melhor). Convertida para CRF/CQ por codec.
    pub quality: Option<u8>,
    pub video_bitrate_kbps: Option<u32>,
    pub two_pass: bool,
    pub target_size_mb: Option<f64>,
    pub encoder_preset: Option<String>,
    pub pixel_format: Option<String>,
    pub keyframe_interval: Option<u32>,
    pub audio_bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    pub volume_db: Option<f64>,
    pub audio_track: Option<u32>,
    pub keep_subtitles: bool,
    pub strip_metadata: bool,
    pub keep_chapters: bool,
    pub faststart: bool,
    pub no_upscale: bool,
    pub hw: HwAccel,
    pub hw_fallback_cpu: bool,
}

impl Default for VideoConvert {
    fn default() -> Self {
        Self {
            container: "mp4".into(),
            video_codec: "auto".into(),
            audio_codec: "auto".into(),
            height: None,
            width: None,
            fit: FitMode::Fit,
            aspect: "original".into(),
            fps: None,
            quality: None,
            video_bitrate_kbps: None,
            two_pass: false,
            target_size_mb: None,
            encoder_preset: None,
            pixel_format: None,
            keyframe_interval: None,
            audio_bitrate_kbps: None,
            sample_rate: None,
            channels: None,
            volume_db: None,
            audio_track: None,
            keep_subtitles: false,
            strip_metadata: false,
            keep_chapters: true,
            faststart: true,
            no_upscale: true,
            hw: HwAccel::Auto,
            hw_fallback_cpu: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Trim {
    /// Segundos.
    pub start: f64,
    pub end: Option<f64>,
    pub duration: Option<f64>,
    /// true = corte exato (reencoda); false = rápido por keyframes (copy).
    pub exact: bool,
    pub fade_in: Option<f64>,
    pub fade_out: Option<f64>,
}

/// Divisão: modo + exatidão (exata recodifica com quadros-chave forçados).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SplitSpec {
    #[serde(flatten)]
    pub mode: Split,
    #[serde(default)]
    pub exact: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Split {
    /// Partes de N segundos.
    Duration { seconds: f64 },
    /// N partes de mesma duração.
    Parts { count: u32 },
    /// Intervalos explícitos [início, fim] em segundos.
    Ranges { ranges: Vec<(f64, f64)> },
    /// Partes de aproximadamente N MB (estimado pelo bitrate médio).
    Size { megabytes: f64 },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Merge {
    pub container: String,
    /// true = tenta concat sem recompressão (exige streams compatíveis).
    pub fast: bool,
    pub normalize_loudness: bool,
}
impl Default for Merge {
    fn default() -> Self {
        Self {
            container: "mp4".into(),
            fast: true,
            normalize_loudness: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Watermark {
    pub text: Option<String>,
    pub image_path: Option<String>,
    /// top_left, top_right, bottom_left, bottom_right, center
    pub position: String,
    pub margin: u32,
    pub opacity: f64,
    /// Escala relativa à largura do vídeo (imagem) ou tamanho da fonte em px (texto).
    pub size: f64,
    pub start: Option<f64>,
    pub end: Option<f64>,
}
impl Default for Watermark {
    fn default() -> Self {
        Self {
            text: None,
            image_path: None,
            position: "bottom_right".into(),
            margin: 24,
            opacity: 0.7,
            size: 0.0,
            start: None,
            end: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VideoEdit {
    pub container: String,
    pub rotate: u16,
    pub hflip: bool,
    pub vflip: bool,
    pub crop: Option<Rect>,
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub gamma: f64,
    pub sharpen: f64,
    pub denoise: bool,
    pub deinterlace: bool,
    pub speed: f64,
    pub fade_in: Option<f64>,
    pub fade_out: Option<f64>,
    pub watermark: Option<Watermark>,
    /// Ocultar região: blur, pixelate ou delogo.
    pub hide_region: Option<Rect>,
    pub hide_mode: String,
    pub quality: Option<u8>,
}
impl Default for VideoEdit {
    fn default() -> Self {
        Self {
            container: "mp4".into(),
            rotate: 0,
            hflip: false,
            vflip: false,
            crop: None,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            gamma: 1.0,
            sharpen: 0.0,
            denoise: false,
            deinterlace: false,
            speed: 1.0,
            fade_in: None,
            fade_out: None,
            watermark: None,
            hide_region: None,
            hide_mode: "blur".into(),
            quality: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AudioConvert {
    /// mp3, aac, m4a, wav, flac, ogg, opus, wma, aiff, ac3, alac, mp2, au, amr
    pub format: String,
    pub bitrate_kbps: Option<u32>,
    pub vbr_quality: Option<u8>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    pub bit_depth: Option<u8>,
    pub volume_db: Option<f64>,
    pub normalize: bool,
    pub target_lufs: f64,
    pub true_peak: f64,
    pub speed: f64,
    pub fade_in: Option<f64>,
    pub fade_out: Option<f64>,
    pub remove_silence: bool,
    pub denoise: bool,
    pub compressor: bool,
    /// Ganhos de equalização (graves, médios, agudos) em dB.
    pub eq: Option<(f64, f64, f64)>,
    pub track: Option<u32>,
    pub strip_metadata: bool,
}
impl Default for AudioConvert {
    fn default() -> Self {
        Self {
            format: "mp3".into(),
            bitrate_kbps: None,
            vbr_quality: None,
            sample_rate: None,
            channels: None,
            bit_depth: None,
            volume_db: None,
            normalize: false,
            target_lufs: -16.0,
            true_peak: -1.5,
            speed: 1.0,
            fade_in: None,
            fade_out: None,
            remove_silence: false,
            denoise: false,
            compressor: false,
            eq: None,
            track: None,
            strip_metadata: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[derive(Default)]
pub struct Remux {
    /// Contêiner de saída; vazio = mesmo da entrada.
    pub container: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ReplaceAudio {
    pub audio_path: String,
    /// true = mixa com o áudio original; false = substitui.
    pub mix: bool,
    pub original_volume: f64,
    pub shortest: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Subtitles {
    pub subtitle_path: String,
    /// true = queimar na imagem; false = embutir como faixa selecionável.
    pub burn: bool,
    pub font_size: u32,
    /// bottom, top
    pub position: String,
    pub language: Option<String>,
}
impl Default for Subtitles {
    fn default() -> Self {
        Self {
            subtitle_path: String::new(),
            burn: false,
            font_size: 24,
            position: "bottom".into(),
            language: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ExtractSubtitles {
    /// srt, ass, vtt
    pub format: String,
    pub stream: Option<u32>,
}
impl Default for ExtractSubtitles {
    fn default() -> Self {
        Self {
            format: "srt".into(),
            stream: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Transcribe {
    /// base, small, large-v3-turbo-q5, large-v3-turbo
    pub model: String,
    /// Código do idioma falado ou "auto".
    pub language: String,
    /// txt, srt, vtt (um arquivo por formato)
    pub formats: Vec<String>,
}
impl Default for Transcribe {
    fn default() -> Self {
        Self {
            model: "small".into(),
            language: "pt".into(),
            formats: vec!["txt".into(), "srt".into()],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Gif {
    pub fps: f64,
    pub width: u32,
    pub start: f64,
    pub duration: Option<f64>,
    /// 0 = infinito, -1 = sem repetição
    pub loop_count: i32,
    /// gif ou webp
    pub format: String,
}
impl Default for Gif {
    fn default() -> Self {
        Self {
            fps: 12.0,
            width: 480,
            start: 0.0,
            duration: None,
            loop_count: 0,
            format: "gif".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Frames {
    /// Um quadro a cada N segundos.
    Every { seconds: f64, format: String },
    /// Um único quadro no instante indicado.
    At { time: f64, format: String },
    /// Folha de miniaturas (contact sheet).
    ContactSheet { columns: u32, rows: u32, width: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Hls {
    pub segment_seconds: u32,
    /// Alturas das variantes (ex.: [360, 720]).
    pub renditions: Vec<u32>,
}
impl Default for Hls {
    fn default() -> Self {
        Self {
            segment_seconds: 6,
            renditions: vec![720],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ImagesToVideo {
    pub seconds_per_image: f64,
    pub width: u32,
    pub height: u32,
    pub audio_path: Option<String>,
    pub background: String,
    pub container: String,
    pub fps: u32,
}
impl Default for ImagesToVideo {
    fn default() -> Self {
        Self {
            seconds_per_image: 3.0,
            width: 1920,
            height: 1080,
            audio_path: None,
            background: "black".into(),
            container: "mp4".into(),
            fps: 30,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AudioTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub year: Option<String>,
    pub genre: Option<String>,
    pub track: Option<String>,
    pub comment: Option<String>,
    pub cover_path: Option<String>,
    pub strip_all: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResizeMode {
    #[default]
    None,
    Pixels,
    Percent,
    MaxSide,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ImageConvert {
    /// jpg, png, webp, gif, bmp, tiff, ico, tga, avif, heic, jp2, pdf
    pub format: String,
    pub quality: u8,
    pub resize: ResizeMode,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub percent: Option<f64>,
    pub max_side: Option<u32>,
    pub fit: FitMode,
    pub no_upscale: bool,
    pub target_size_kb: Option<u32>,
    pub crop: Option<Rect>,
    pub rotate: i32,
    pub flip: bool,
    pub flop: bool,
    pub auto_orient: bool,
    pub border: u32,
    pub border_color: String,
    pub background: String,
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub sharpen: f64,
    pub grayscale: bool,
    pub watermark_text: Option<String>,
    pub watermark_image: Option<String>,
    pub watermark_position: String,
    pub watermark_opacity: f64,
    pub strip_metadata: bool,
    pub strip_gps: bool,
    pub keep_icc: bool,
    pub preserve_animation: bool,
    /// Modelo de nome: {name}, {n}, {ext}. Vazio = nome original.
    pub rename_template: String,
}
impl Default for ImageConvert {
    fn default() -> Self {
        Self {
            format: "jpg".into(),
            quality: 85,
            resize: ResizeMode::None,
            width: None,
            height: None,
            percent: None,
            max_side: None,
            fit: FitMode::Fit,
            no_upscale: true,
            target_size_kb: None,
            crop: None,
            rotate: 0,
            flip: false,
            flop: false,
            auto_orient: true,
            border: 0,
            border_color: "#ffffff".into(),
            background: "#ffffff".into(),
            brightness: 0.0,
            contrast: 0.0,
            saturation: 100.0,
            sharpen: 0.0,
            grayscale: false,
            watermark_text: None,
            watermark_image: None,
            watermark_position: "southeast".into(),
            watermark_opacity: 0.6,
            strip_metadata: false,
            strip_gps: true,
            keep_icc: true,
            preserve_animation: true,
            rename_template: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ImageIcon {
    pub sizes: Vec<u32>,
}
impl Default for ImageIcon {
    fn default() -> Self {
        Self {
            sizes: vec![16, 32, 48, 64, 128, 256],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ImageMontage {
    pub columns: u32,
    pub tile_size: u32,
    pub spacing: u32,
    pub background: String,
    pub format: String,
}
impl Default for ImageMontage {
    fn default() -> Self {
        Self {
            columns: 4,
            tile_size: 256,
            spacing: 8,
            background: "#ffffff".into(),
            format: "jpg".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ImagesToPdf {
    /// a4, letter, fit
    pub page_size: String,
    pub margin_mm: u32,
    pub quality: u8,
}
impl Default for ImagesToPdf {
    fn default() -> Self {
        Self {
            page_size: "a4".into(),
            margin_mm: 10,
            quality: 90,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PdfPages {
    /// Intervalos no formato "1-3,5,7-z". Vazio em split = uma página por arquivo.
    pub ranges: String,
    /// Para split: páginas por arquivo (quando ranges vazio).
    pub every: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PdfRotate {
    pub angle: i32,
    pub ranges: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PdfToImages {
    /// png, jpg, tiff
    pub format: String,
    pub dpi: u32,
    pub ranges: String,
}
impl Default for PdfToImages {
    fn default() -> Self {
        Self {
            format: "png".into(),
            dpi: 150,
            ranges: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PdfToOffice {
    /// docx, odt, xlsx, ods, csv
    pub format: String,
}
impl Default for PdfToOffice {
    fn default() -> Self {
        Self {
            format: "docx".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PdfCompress {
    /// lossless, ebook, screen, printer
    pub preset: String,
}
impl Default for PdfCompress {
    fn default() -> Self {
        Self {
            preset: "ebook".into(),
        }
    }
}

/// Referência a um segredo guardado apenas em memória no backend.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SecretRef {
    /// Preenchido somente na criação; removido antes de persistir.
    #[serde(skip_serializing)]
    pub password: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PdfWatermark {
    pub text: String,
    pub font_size: u32,
    pub opacity: f64,
    pub diagonal: bool,
}
impl Default for PdfWatermark {
    fn default() -> Self {
        Self {
            text: "CONFIDENCIAL".into(),
            font_size: 48,
            opacity: 0.25,
            diagonal: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PdfPageNumbers {
    /// "{n}" ou "{n} / {total}"
    pub template: String,
    /// bottom_center, bottom_right, top_right
    pub position: String,
    pub font_size: u32,
    pub start_at: u32,
}
impl Default for PdfPageNumbers {
    fn default() -> Self {
        Self {
            template: "{n} / {total}".into(),
            position: "bottom_center".into(),
            font_size: 10,
            start_at: 1,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PdfMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub clear: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Ocr {
    /// Idiomas tesseract, ex.: "por+eng".
    pub languages: String,
    /// txt ou pdf (PDF pesquisável)
    pub output: String,
    pub dpi: u32,
}
impl Default for Ocr {
    fn default() -> Self {
        Self {
            languages: "por+eng".into(),
            output: "pdf".into(),
            dpi: 300,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OfficeConvert {
    /// pdf, docx, odt, rtf, txt, html, xlsx, ods, csv, pptx, odp
    pub format: String,
}
impl Default for OfficeConvert {
    fn default() -> Self {
        Self {
            format: "pdf".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ArchiveCreate {
    /// zip, 7z, tar, tar.gz, tar.bz2, tar.xz, tar.zst
    pub format: String,
    /// 0–9
    pub level: u8,
    pub encrypt: bool,
    #[serde(skip_serializing)]
    pub password: Option<String>,
    pub split_mb: Option<u32>,
    pub name: String,
}
impl Default for ArchiveCreate {
    fn default() -> Self {
        Self {
            format: "zip".into(),
            level: 5,
            encrypt: false,
            password: None,
            split_mb: None,
            name: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ArchiveExtract {
    /// Itens específicos (caminhos internos). Vazio = tudo.
    pub items: Vec<String>,
    pub encrypted: bool,
    #[serde(skip_serializing)]
    pub password: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CdRip {
    pub device: String,
    pub tracks: Vec<u32>,
    pub format: String,
    pub bitrate_kbps: Option<u32>,
    pub album: Option<String>,
    pub artist: Option<String>,
}
impl Default for CdRip {
    fn default() -> Self {
        Self {
            device: "/dev/sr0".into(),
            tracks: vec![],
            format: "flac".into(),
            bitrate_kbps: None,
            album: None,
            artist: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DvdConvert {
    /// Número do title set VTS_xx (pasta VIDEO_TS montada / extraída).
    pub title_set: u32,
    pub convert: VideoConvert,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Download {
    pub url: String,
    /// "best", "audio", ou format_id informado pelo yt-dlp.
    pub format: String,
    pub audio_format: Option<String>,
    pub subtitles: bool,
    pub playlist: bool,
    pub playlist_limit: Option<u32>,
    pub rate_limit_kbps: Option<u32>,
}
impl Default for Download {
    fn default() -> Self {
        Self {
            url: String::new(),
            format: "best".into(),
            audio_format: None,
            subtitles: false,
            playlist: false,
            playlist_limit: Some(20),
            rate_limit_kbps: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ScreenRecord {
    pub segments: Vec<String>,
    pub container: String,
}

/// Política de saída de um job.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OutputPolicy {
    /// None = usar a pasta padrão das configurações; Some("") = mesma pasta da origem.
    pub dir: Option<String>,
    pub same_as_source: bool,
    pub conflict: ConflictPolicy,
    /// Sufixo acrescentado ao nome base (ex.: "_convertido").
    pub suffix: String,
    pub subfolder_by_type: bool,
}
impl Default for OutputPolicy {
    fn default() -> Self {
        Self {
            dir: None,
            same_as_source: false,
            conflict: ConflictPolicy::Rename,
            suffix: String::new(),
            subfolder_by_type: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    /// Acrescenta " (1)", " (2)"...
    #[default]
    Rename,
    Skip,
    Overwrite,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_and_defaults() {
        let s: OperationSpec =
            serde_json::from_str(r#"{"kind":"video_convert","container":"webm"}"#).unwrap();
        match &s {
            OperationSpec::VideoConvert(v) => {
                assert_eq!(v.container, "webm");
                assert!(v.faststart);
            }
            _ => panic!(),
        }
        assert_eq!(s.kind(), "video_convert");
    }
    #[test]
    fn secrets_are_not_serialized() {
        let s = OperationSpec::PdfProtect(SecretRef {
            password: Some("s3cr3t".into()),
        });
        let j = serde_json::to_string(&s).unwrap();
        assert!(!j.contains("s3cr3t"));
        let a = OperationSpec::ArchiveCreate(ArchiveCreate {
            encrypt: true,
            password: Some("pw!".into()),
            ..Default::default()
        });
        assert!(!serde_json::to_string(&a).unwrap().contains("pw!"));
    }
    #[test]
    fn unknown_kind_rejected() {
        assert!(serde_json::from_str::<OperationSpec>(r#"{"kind":"rm_rf"}"#).is_err());
    }
}
