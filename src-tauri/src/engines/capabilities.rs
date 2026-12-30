//! Detecção de capacidades em tempo de execução: ferramentas, versões, codecs,
//! muxers, filtros, aceleração de hardware (confirmada por teste real), delegates
//! de imagem, idiomas de OCR, unidades ópticas, sessão gráfica e plugins GStreamer.
use std::collections::BTreeSet;
use std::time::Duration;

use serde::Serialize;

use super::formats::{self, CONTAINERS};
use super::process::{run_step, JobControl, Step};
use crate::platform::system;
use crate::security::exec;

#[derive(Debug, Clone, Serialize)]
pub struct ToolInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub path: Option<String>,
    pub version: Option<String>,
    pub available: bool,
    /// "essential" ou "optional"
    pub level: &'static str,
    pub package: &'static str,
    pub modules: &'static [&'static str],
    pub purpose: &'static str,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct FfmpegCaps {
    pub version: String,
    pub encoders: BTreeSet<String>,
    pub decoders: BTreeSet<String>,
    pub muxers: BTreeSet<String>,
    pub demuxers: BTreeSet<String>,
    pub filters: BTreeSet<String>,
    pub hwaccels: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HwBackend {
    pub id: &'static str,
    pub label: &'static str,
    /// Encoders anunciados pelo FFmpeg.
    pub advertised: Vec<String>,
    /// Encoders que passaram num teste real de codificação.
    pub verified: Vec<String>,
    pub device: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FormatSupport {
    pub id: String,
    pub label: String,
    pub writable: bool,
    pub reason: Option<String>,
    pub note: Option<String>,
    pub lossless: bool,
    pub codecs: Vec<CodecSupport>,
    pub audio_codecs: Vec<CodecSupport>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodecSupport {
    pub id: String,
    pub label: String,
    pub available: bool,
    pub encoder: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImageFormatSupport {
    pub id: &'static str,
    pub label: &'static str,
    pub read: bool,
    pub write: bool,
    pub alpha: bool,
    pub animation: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct RecorderCaps {
    pub x11_capture: bool,
    pub portal_screencast: bool,
    pub gst_pipewiresrc: bool,
    pub gst_encoders: Vec<String>,
    pub pulse_audio: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Capabilities {
    /// false enquanto a detecção inicial não terminou.
    pub ready: bool,
    pub app_version: &'static str,
    pub os: system::OsInfo,
    pub session: system::SessionInfo,
    pub tools: Vec<ToolInfo>,
    pub ffmpeg: Option<FfmpegCaps>,
    pub hw: Vec<HwBackend>,
    pub video_containers: Vec<FormatSupport>,
    pub audio_formats: Vec<FormatSupport>,
    pub image_formats: Vec<ImageFormatSupport>,
    pub tesseract_languages: Vec<String>,
    pub office_available: bool,
    pub optical_drives: Vec<String>,
    pub recorder: RecorderCaps,
    pub essential_ok: bool,
    pub problems: Vec<String>,
}

struct ToolDef {
    id: &'static str,
    name: &'static str,
    candidates: &'static [&'static str],
    version_args: &'static [&'static str],
    level: &'static str,
    modules: &'static [&'static str],
    purpose: &'static str,
}

const TOOL_DEFS: &[ToolDef] = &[
    ToolDef {
        id: "ffmpeg",
        name: "FFmpeg",
        candidates: &["ffmpeg"],
        version_args: &["-hide_banner", "-version"],
        level: "essential",
        modules: &["video", "audio", "recorder", "discs"],
        purpose: "Conversão e edição de vídeo e áudio",
    },
    ToolDef {
        id: "ffprobe",
        name: "FFprobe",
        candidates: &["ffprobe"],
        version_args: &["-hide_banner", "-version"],
        level: "essential",
        modules: &["video", "audio", "inspector"],
        purpose: "Leitura de metadados de mídia",
    },
    ToolDef {
        id: "magick",
        name: "ImageMagick",
        candidates: &["magick", "convert"],
        version_args: &["-version"],
        level: "optional",
        modules: &["images", "documents"],
        purpose: "Conversão e edição de imagens",
    },
    ToolDef {
        id: "heif",
        name: "libheif",
        candidates: &["heif-convert"],
        version_args: &["--version"],
        level: "optional",
        modules: &["images"],
        purpose: "Leitura de HEIC/HEIF",
    },
    ToolDef {
        id: "exiftool",
        name: "ExifTool",
        candidates: &["exiftool"],
        version_args: &["-ver"],
        level: "optional",
        modules: &["images", "inspector"],
        purpose: "Leitura e remoção de metadados",
    },
    ToolDef {
        id: "poppler",
        name: "Poppler",
        candidates: &["pdftoppm"],
        version_args: &["-v"],
        level: "optional",
        modules: &["documents"],
        purpose: "Renderizar e extrair texto/imagens de PDF",
    },
    ToolDef {
        id: "qpdf",
        name: "QPDF",
        candidates: &["qpdf"],
        version_args: &["--version"],
        level: "optional",
        modules: &["documents"],
        purpose: "Mesclar, dividir, girar e proteger PDF",
    },
    ToolDef {
        id: "gs",
        name: "Ghostscript",
        candidates: &["gs"],
        version_args: &["--version"],
        level: "optional",
        modules: &["documents"],
        purpose: "Compressão de PDF",
    },
    ToolDef {
        id: "tesseract",
        name: "Tesseract OCR",
        candidates: &["tesseract"],
        version_args: &["--version"],
        level: "optional",
        modules: &["documents"],
        purpose: "Reconhecimento de texto (OCR)",
    },
    ToolDef {
        id: "libreoffice",
        name: "LibreOffice",
        candidates: &["soffice", "libreoffice"],
        version_args: &["--version"],
        level: "optional",
        modules: &["documents"],
        purpose: "Conversão de documentos de escritório",
    },
    ToolDef {
        id: "7z",
        name: "7-Zip",
        candidates: &["7z", "7zz", "7za"],
        version_args: &["i"],
        level: "optional",
        modules: &["archives"],
        purpose: "ZIP, 7z, RAR (leitura), ISO",
    },
    ToolDef {
        id: "bsdtar",
        name: "bsdtar (libarchive)",
        candidates: &["bsdtar"],
        version_args: &["--version"],
        level: "optional",
        modules: &["archives"],
        purpose: "TAR e variantes",
    },
    ToolDef {
        id: "tar",
        name: "GNU tar",
        candidates: &["tar"],
        version_args: &["--version"],
        level: "optional",
        modules: &["archives"],
        purpose: "TAR e variantes",
    },
    ToolDef {
        id: "cdparanoia",
        name: "cdparanoia",
        candidates: &["cdparanoia"],
        version_args: &["-V"],
        level: "optional",
        modules: &["discs"],
        purpose: "Extração de CD de áudio",
    },
    ToolDef {
        id: "gstreamer",
        name: "GStreamer",
        candidates: &["gst-launch-1.0"],
        version_args: &["--version"],
        level: "optional",
        modules: &["recorder"],
        purpose: "Captura de tela no Wayland (PipeWire)",
    },
    ToolDef {
        id: "ytdlp",
        name: "yt-dlp",
        candidates: &["yt-dlp"],
        version_args: &["--version"],
        level: "optional",
        modules: &["downloads"],
        purpose: "Download de conteúdo autorizado",
    },
    ToolDef {
        id: "whisper",
        name: "whisper.cpp",
        candidates: &["whisper-cli"],
        // Sem opção de versão: a detecção confirma só a presença.
        version_args: &[],
        level: "optional",
        modules: &["video", "audio"],
        purpose: "Transcrever fala em texto",
    },
];

async fn run_capture(program: &'static str, args: &[&str], secs: u64) -> Option<String> {
    let ctl = JobControl::new();
    let mut s = Step::new(program, program)
        .args(args.iter().copied())
        .capture()
        .timeout(Duration::from_secs(secs));
    s.ok_codes = vec![1];
    // Algumas ferramentas (pdftoppm -v, cdparanoia -V) escrevem a versão no stderr.
    run_step(&s, &ctl, |_| {}, |_| {}).await.ok().map(|o| {
        if o.stdout.trim().is_empty() {
            o.stderr_tail
        } else {
            o.stdout
        }
    })
}

/// Executa e devolve true se o código de saída for 0.
async fn run_ok(program: &'static str, args: Vec<String>, secs: u64) -> Result<(), String> {
    let ctl = JobControl::new();
    let s = Step::new(program, program)
        .args(args)
        .timeout(Duration::from_secs(secs));
    run_step(&s, &ctl, |_| {}, |_| {})
        .await
        .map(|_| ())
        .map_err(|e| {
            let h = e.hint.unwrap_or_default();
            format!("{} {}", e.message, h.lines().last().unwrap_or(""))
        })
}

fn first_line(s: &str) -> String {
    s.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .chars()
        .take(120)
        .collect()
}

/// Lista de nomes da segunda coluna de `ffmpeg -encoders/-muxers/...` após o separador.
fn parse_ffmpeg_list(out: &str, col: usize) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let mut started = false;
    for line in out.lines() {
        if line.trim_start().starts_with("--") || line.trim() == "-" {
            started = true;
            continue;
        }
        if !started {
            continue;
        }
        let mut it = line.split_whitespace();
        if let Some(name) = it.nth(col) {
            for n in name.split(',') {
                set.insert(n.to_string());
            }
        }
    }
    set
}

/// Lista de `ffmpeg -muxers/-demuxers`: as flags ocupam colunas fixas com espaços
/// (" D d x11grab" no FFmpeg 7/8, " DE mp4" no 4.x), então o nome começa na 5ª coluna.
/// Separar por espaços pegava a flag "d" de dispositivo no lugar do nome.
fn parse_ffmpeg_formats(out: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let mut started = false;
    for line in out.lines() {
        if line.trim_start().starts_with("--") {
            started = true;
            continue;
        }
        if !started {
            continue;
        }
        if let Some(name) = line.get(4..).and_then(|r| r.split_whitespace().next()) {
            for n in name.split(',') {
                set.insert(n.to_string());
            }
        }
    }
    set
}

pub async fn detect_ffmpeg() -> Option<FfmpegCaps> {
    exec::resolve("ffmpeg")?;
    let version = run_capture("ffmpeg", &["-hide_banner", "-version"], 30)
        .await
        .map(|s| first_line(&s))?;
    let enc = run_capture("ffmpeg", &["-hide_banner", "-encoders"], 30)
        .await
        .unwrap_or_default();
    let dec = run_capture("ffmpeg", &["-hide_banner", "-decoders"], 30)
        .await
        .unwrap_or_default();
    let mux = run_capture("ffmpeg", &["-hide_banner", "-muxers"], 30)
        .await
        .unwrap_or_default();
    let demux = run_capture("ffmpeg", &["-hide_banner", "-demuxers"], 30)
        .await
        .unwrap_or_default();
    let filt = run_capture("ffmpeg", &["-hide_banner", "-filters"], 30)
        .await
        .unwrap_or_default();
    let hw = run_capture("ffmpeg", &["-hide_banner", "-hwaccels"], 30)
        .await
        .unwrap_or_default();
    // -filters não usa a linha "---"; o nome é a 2ª coluna após as flags.
    let filters = filt
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let flags = it.next()?;
            if flags.len() <= 3 && flags.chars().all(|c| "TSC.|".contains(c)) {
                it.next().map(|s| s.to_string())
            } else {
                None
            }
        })
        .collect();
    Some(FfmpegCaps {
        version,
        encoders: parse_ffmpeg_list(&enc, 1),
        decoders: parse_ffmpeg_list(&dec, 1),
        muxers: parse_ffmpeg_formats(&mux),
        demuxers: parse_ffmpeg_formats(&demux),
        filters,
        hwaccels: hw
            .lines()
            .skip(1)
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
    })
}

pub fn render_nodes() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir("/dev/dri")
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
                .filter(|n| n.starts_with("renderD"))
                .map(|n| format!("/dev/dri/{n}"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Argumentos de teste curto para confirmar um encoder de hardware.
pub fn hw_test_args(backend: &str, encoder: &str, device: Option<&str>) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "-hide_banner".into(),
        "-nostdin".into(),
        "-v".into(),
        "error".into(),
    ];
    match backend {
        "vaapi" => {
            a.extend([
                "-vaapi_device".into(),
                device.unwrap_or("/dev/dri/renderD128").into(),
            ]);
            a.extend(
                [
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=256x144:rate=10:duration=0.5",
                ]
                .map(String::from),
            );
            a.extend(["-vf", "format=nv12,hwupload"].map(String::from));
        }
        "qsv" => {
            a.extend(["-init_hw_device", "qsv=hw", "-filter_hw_device", "hw"].map(String::from));
            a.extend(
                [
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=256x144:rate=10:duration=0.5",
                ]
                .map(String::from),
            );
            a.extend(["-vf", "format=nv12,hwupload=extra_hw_frames=64"].map(String::from));
        }
        _ => {
            a.extend(
                [
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=256x144:rate=10:duration=0.5",
                ]
                .map(String::from),
            );
            a.extend(["-pix_fmt", "yuv420p"].map(String::from));
        }
    }
    a.extend([
        "-c:v".into(),
        encoder.into(),
        "-f".into(),
        "null".into(),
        "-".into(),
    ]);
    a
}

pub async fn detect_hw(ff: &FfmpegCaps) -> Vec<HwBackend> {
    let nodes = render_nodes();
    let mut out = Vec::new();
    for (id, label) in [
        ("vaapi", "VA-API (Intel/AMD)"),
        ("nvenc", "NVIDIA NVENC"),
        ("qsv", "Intel Quick Sync"),
    ] {
        let advertised: Vec<String> = formats::HW_ENCODERS
            .iter()
            .filter(|(_, b, e)| *b == id && ff.encoders.contains(*e))
            .map(|(_, _, e)| e.to_string())
            .collect();
        let mut hb = HwBackend {
            id,
            label,
            advertised: advertised.clone(),
            verified: vec![],
            device: None,
            reason: None,
        };
        if advertised.is_empty() {
            hb.reason = Some("O FFmpeg instalado não oferece encoders para este backend.".into());
            out.push(hb);
            continue;
        }
        let devices: Vec<Option<String>> = match id {
            "vaapi" if nodes.is_empty() => {
                hb.reason = Some("Nenhum dispositivo /dev/dri/renderD* encontrado.".into());
                out.push(hb);
                continue;
            }
            "vaapi" => nodes.iter().cloned().map(Some).collect(),
            _ => vec![None],
        };
        let mut last_err = None;
        'dev: for dev in devices {
            for enc in &advertised {
                match run_ok("ffmpeg", hw_test_args(id, enc, dev.as_deref()), 20).await {
                    Ok(()) => {
                        hb.verified.push(enc.clone());
                        hb.device = dev.clone();
                    }
                    Err(e) => last_err = Some(e),
                }
            }
            if !hb.verified.is_empty() {
                break 'dev;
            }
        }
        if hb.verified.is_empty() {
            hb.reason = Some(format!(
                "Teste de codificação falhou (driver ou dispositivo indisponível): {}",
                last_err
                    .unwrap_or_default()
                    .chars()
                    .take(200)
                    .collect::<String>()
            ));
        }
        out.push(hb);
    }
    out
}

fn pick_encoder(ff: &FfmpegCaps, cands: &[&str]) -> Option<String> {
    cands
        .iter()
        .find(|e| ff.encoders.contains(**e))
        .map(|e| e.to_string())
}

pub fn video_container_support(ff: Option<&FfmpegCaps>) -> Vec<FormatSupport> {
    CONTAINERS
        .iter()
        .map(|c| {
            let codecs: Vec<CodecSupport> = c
                .video
                .iter()
                .map(|v| {
                    let (id, label, cands) = formats::video_codec(v).unwrap();
                    let enc = ff.and_then(|f| pick_encoder(f, cands));
                    CodecSupport {
                        id: id.to_string(),
                        label: label.to_string(),
                        available: enc.is_some(),
                        encoder: enc,
                    }
                })
                .collect();
            let audio_codecs: Vec<CodecSupport> = c
                .audio
                .iter()
                .map(|a| {
                    let (id, label, cands) = formats::audio_codec(a).unwrap();
                    let enc = ff.and_then(|f| pick_encoder(f, cands));
                    CodecSupport {
                        id: id.to_string(),
                        label: label.to_string(),
                        available: enc.is_some(),
                        encoder: enc,
                    }
                })
                .collect();
            let muxer_ok = ff.is_some_and(|f| f.muxers.contains(c.muxer));
            let has_v = codecs.iter().any(|x| x.available);
            let reason = if ff.is_none() {
                Some("FFmpeg não encontrado".into())
            } else if !muxer_ok {
                Some(format!(
                    "O FFmpeg instalado não grava o contêiner {}",
                    c.muxer
                ))
            } else if !has_v {
                Some("Nenhum encoder de vídeo compatível com este contêiner está instalado".into())
            } else {
                None
            };
            FormatSupport {
                id: c.ext.into(),
                label: c.label.into(),
                writable: reason.is_none(),
                reason,
                note: Some(c.note.into()),
                lossless: false,
                codecs,
                audio_codecs,
            }
        })
        .collect()
}

pub fn audio_format_support(ff: Option<&FfmpegCaps>) -> Vec<FormatSupport> {
    formats::AUDIO_FORMATS
        .iter()
        .map(|a| {
            let (_, label, cands) = formats::audio_codec(a.codec).unwrap();
            let enc = ff.and_then(|f| pick_encoder(f, cands));
            let muxer_ok = ff.is_some_and(|f| f.muxers.contains(a.muxer));
            let reason = if ff.is_none() {
                Some("FFmpeg não encontrado".into())
            } else if enc.is_none() {
                Some(format!(
                    "Encoder {label} ausente nesta instalação do FFmpeg (a leitura pode funcionar)"
                ))
            } else if !muxer_ok {
                Some(format!("Muxer {} ausente", a.muxer))
            } else {
                None
            };
            FormatSupport {
                id: a.ext.into(),
                label: a.label.into(),
                writable: reason.is_none(),
                reason,
                note: None,
                lossless: a.lossless,
                codecs: vec![],
                audio_codecs: vec![CodecSupport {
                    id: a.codec.into(),
                    label: (*label).into(),
                    available: enc.is_some(),
                    encoder: enc,
                }],
            }
        })
        .collect()
}

/// Formatos de imagem a partir de `magick -list format` (modos r/w).
pub async fn detect_image_formats() -> Vec<ImageFormatSupport> {
    let prog: &'static str = if exec::resolve("magick").is_some() {
        "magick"
    } else {
        "convert"
    };
    let list = if exec::resolve(prog).is_some() {
        run_capture(prog, &["-list", "format"], 15)
            .await
            .unwrap_or_default()
    } else {
        String::new()
    };
    let mode_of = |name: &str| -> String {
        list.lines()
            .find_map(|l| {
                let mut it = l.split_whitespace();
                let n = it.next()?.trim_end_matches('*');
                if n.eq_ignore_ascii_case(name) {
                    it.nth(1).map(|m| m.to_string())
                } else {
                    None
                }
            })
            .unwrap_or_default()
    };
    formats::IMAGE_FORMATS
        .iter()
        .map(|(id, im, label, alpha, anim)| {
            let mode = mode_of(im);
            let mut read = mode.contains('r');
            let mut write = mode.contains('w');
            // PDF depende do Ghostscript e da política de segurança; tratamos via motor de documentos.
            if *id == "pdf" {
                read = exec::resolve("pdftoppm").is_some();
                write = exec::resolve("magick").is_some() || exec::resolve("convert").is_some();
            }
            if *id == "heic" && !read && exec::resolve("heif-convert").is_some() {
                read = true;
            }
            ImageFormatSupport {
                id,
                label,
                read,
                write,
                alpha: *alpha,
                animation: *anim,
            }
        })
        .collect()
}

async fn tesseract_langs() -> Vec<String> {
    if exec::resolve("tesseract").is_none() {
        return vec![];
    }
    let mut s = Step::new("tesseract", "tesseract")
        .arg("--list-langs")
        .capture()
        .timeout(Duration::from_secs(10));
    s.ok_codes = vec![1];
    let ctl = JobControl::new();
    let out = run_step(&s, &ctl, |_| {}, |_| {})
        .await
        .map(|o| o.stdout)
        .unwrap_or_default();
    out.lines()
        .skip(1)
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && l != "osd")
        .collect()
}

pub fn optical_drives() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir("/dev")
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str().map(String::from))
                .filter(|n| n.starts_with("sr") && n[2..].chars().all(|c| c.is_ascii_digit()))
                .map(|n| format!("/dev/{n}"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

pub async fn gst_has(element: &str) -> bool {
    if exec::resolve("gst-inspect-1.0").is_none() {
        return false;
    }
    let ctl = JobControl::new();
    let s = Step::new("gst-inspect-1.0", "gst-inspect")
        .arg(element)
        .capture()
        .timeout(Duration::from_secs(10));
    run_step(&s, &ctl, |_| {}, |_| {}).await.is_ok()
}

async fn detect_recorder(ff: Option<&FfmpegCaps>, session: &system::SessionInfo) -> RecorderCaps {
    let mut r = RecorderCaps {
        x11_capture: !session.wayland
            && session.x11_display.is_some()
            && ff.is_some_and(|f| f.demuxers.contains("x11grab")),
        pulse_audio: ff.is_some_and(|f| f.demuxers.contains("pulse")),
        ..Default::default()
    };
    r.gst_pipewiresrc = gst_has("pipewiresrc").await;
    for e in ["x264enc", "vp8enc", "vp9enc", "openh264enc"] {
        if gst_has(e).await {
            r.gst_encoders.push(e.to_string());
        }
    }
    r.portal_screencast = session.wayland && r.gst_pipewiresrc && !r.gst_encoders.is_empty();
    if session.wayland && !r.portal_screencast {
        r.reason = Some(
            "No Wayland a captura exige o portal ScreenCast, o plugin GStreamer pipewiresrc (gstreamer1.0-pipewire) e um encoder (gstreamer1.0-plugins-ugly/good).".into(),
        );
    } else if !session.wayland && !r.x11_capture {
        r.reason = Some("Nenhuma sessão gráfica X11 disponível ou FFmpeg sem x11grab.".into());
    }
    r
}

pub async fn detect_all() -> Capabilities {
    let mut tools = Vec::new();
    for d in TOOL_DEFS {
        let found = d
            .candidates
            .iter()
            .find_map(|c| exec::resolve(c).map(|p| (*c, p)));
        let (path, version) = match found {
            Some((_, p)) if d.version_args.is_empty() => {
                (Some(p.to_string_lossy().to_string()), None)
            }
            Some((prog, p)) => {
                let prog: &'static str = exec::ALLOWED
                    .iter()
                    .find(|a| **a == prog)
                    .copied()
                    .unwrap_or("ffmpeg");
                let v = run_capture(prog, d.version_args, 15).await.map(|s| {
                    // pdftoppm -v e cdparanoia -V escrevem no stderr; versão fica vazia nesses casos.
                    first_line(&s)
                });
                (
                    Some(p.to_string_lossy().to_string()),
                    v.filter(|s| !s.is_empty()),
                )
            }
            None => (None, None),
        };
        tools.push(ToolInfo {
            id: d.id,
            name: d.name,
            available: path.is_some(),
            path,
            version,
            level: d.level,
            package: super::process::package_hint(d.candidates[0]),
            modules: d.modules,
            purpose: d.purpose,
        });
    }
    let ffmpeg = detect_ffmpeg().await;
    let hw = match &ffmpeg {
        Some(f) => detect_hw(f).await,
        None => vec![],
    };
    let session = system::session_info();
    let recorder = detect_recorder(ffmpeg.as_ref(), &session).await;
    let image_formats = detect_image_formats().await;
    let tesseract_languages = tesseract_langs().await;
    let mut problems = Vec::new();
    for t in tools.iter().filter(|t| !t.available) {
        problems.push(format!(
            "{} ausente — instale o pacote '{}' ({}).",
            t.name, t.package, t.purpose
        ));
    }
    if !tesseract_languages.is_empty() && !tesseract_languages.iter().any(|l| l == "por") {
        problems.push("Idioma português do OCR ausente — instale 'tesseract-ocr-por'.".into());
    }
    let essential_ok = tools
        .iter()
        .filter(|t| t.level == "essential")
        .all(|t| t.available);
    Capabilities {
        ready: true,
        app_version: env!("CARGO_PKG_VERSION"),
        os: system::os_info(),
        video_containers: video_container_support(ffmpeg.as_ref()),
        audio_formats: audio_format_support(ffmpeg.as_ref()),
        image_formats,
        office_available: exec::resolve("soffice").is_some(),
        optical_drives: optical_drives(),
        tesseract_languages,
        recorder,
        session,
        tools,
        ffmpeg,
        hw,
        essential_ok,
        problems,
    }
}

impl Capabilities {
    /// Placeholder exibido enquanto a detecção roda em segundo plano.
    pub fn pending() -> Self {
        Capabilities {
            ready: false,
            app_version: env!("CARGO_PKG_VERSION"),
            os: system::os_info(),
            session: system::session_info(),
            tools: vec![],
            ffmpeg: None,
            hw: vec![],
            video_containers: vec![],
            audio_formats: vec![],
            image_formats: vec![],
            tesseract_languages: vec![],
            office_available: false,
            optical_drives: vec![],
            recorder: RecorderCaps::default(),
            essential_ok: false,
            problems: vec![],
        }
    }
    pub fn has_encoder(&self, enc: &str) -> bool {
        self.ffmpeg
            .as_ref()
            .is_some_and(|f| f.encoders.contains(enc))
    }
    pub fn has_filter(&self, f: &str) -> bool {
        self.ffmpeg.as_ref().is_some_and(|x| x.filters.contains(f))
    }
    pub fn tool(&self, id: &str) -> bool {
        self.tools.iter().any(|t| t.id == id && t.available)
    }
    /// Escolhe o encoder de CPU disponível para um codec lógico.
    pub fn cpu_encoder(&self, codec: &str) -> Option<String> {
        let (_, _, cands) = formats::video_codec(codec).or_else(|| formats::audio_codec(codec))?;
        cands
            .iter()
            .find(|e| self.has_encoder(e))
            .map(|e| e.to_string())
    }
    /// Encoder de hardware verificado para o codec e backend pedidos.
    pub fn hw_encoder(&self, codec: &str, backend: &str) -> Option<(String, Option<String>)> {
        let enc = formats::HW_ENCODERS
            .iter()
            .find(|(c, b, _)| *c == codec && *b == backend)?
            .2;
        let hb = self.hw.iter().find(|h| h.id == backend)?;
        hb.verified
            .iter()
            .any(|v| v == enc)
            .then(|| (enc.to_string(), hb.device.clone()))
    }
    /// Versão sem caminhos absolutos para exportação.
    pub fn redacted_json(&self) -> String {
        crate::security::redact::redact(&serde_json::to_string_pretty(self).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ffmpeg_formats_with_device_flag() {
        let v8 = " D.. = Demuxing supported\n ..d = Is a device\n ---\n D   matroska,webm   Matroska / WebM\n D d pulse           Pulse audio input\n D d x11grab         X11 screen capture\n  Ed pulse           Pulse audio output\n";
        let f = super::parse_ffmpeg_formats(v8);
        for n in ["matroska", "webm", "pulse", "x11grab"] {
            assert!(f.contains(n), "{n}");
        }
        assert!(!f.contains("d"));
        let v4 = " D. = Demuxing supported\n --\n D  x11grab         X11 screen capture\n DE mp4             MP4\n";
        let f = super::parse_ffmpeg_formats(v4);
        assert!(f.contains("x11grab") && f.contains("mp4"));
    }

    use super::*;
    #[test]
    fn parses_encoder_list() {
        let out = "Encoders:\n V..... = Video\n ------\n V....D libx264  libx264 H.264\n A....D aac  AAC\n";
        let s = parse_ffmpeg_list(out, 1);
        assert!(s.contains("libx264") && s.contains("aac"));
    }
    #[tokio::test]
    async fn detects_real_ffmpeg() {
        if exec::resolve("ffmpeg").is_none() {
            return;
        }
        let ff = detect_ffmpeg().await.unwrap();
        assert!(ff.encoders.contains("aac"));
        assert!(ff.muxers.contains("mp4"));
        assert!(ff.filters.contains("scale"));
        let v = video_container_support(Some(&ff));
        assert!(v.iter().find(|c| c.id == "mp4").unwrap().writable);
    }
}
