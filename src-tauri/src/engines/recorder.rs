//! Gravador de tela e áudio.
//! - X11: FFmpeg x11grab (+ PulseAudio/PipeWire-Pulse para áudio).
//! - Wayland: portal xdg-desktop-portal ScreenCast (consentimento do usuário) →
//!   PipeWire → GStreamer (pipewiresrc). Não assumimos entrada PipeWire no FFmpeg.
//!
//! Pausa/retomada por segmentos MKV unidos ao final (sem recompressão).
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use super::ffmpeg;
use super::process::{run_step, JobControl, Step, StepOutput};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::ops::Rect;
use crate::platform::system;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordOptions {
    /// "screen" ou "region" (X11). No Wayland a escolha é feita no diálogo do sistema.
    pub source: String,
    pub region: Option<Rect>,
    pub fps: u32,
    pub quality: u8,
    pub mic: Option<String>,
    pub system_audio: bool,
    /// Saída cujo som será gravado: None/"all" = todas as saídas (padrão), ou o
    /// nome de um monitor (".monitor"). Navegadores costumam ficar presos a uma
    /// saída (ex.: headset) diferente da saída padrão do sistema.
    pub system_source: Option<String>,
    /// "mkv" (tolerante a interrupções) ou "mp4" (remux ao finalizar)
    pub container: String,
    pub max_seconds: Option<u64>,
    pub output_dir: Option<String>,
    pub show_cursor: bool,
}

impl Default for RecordOptions {
    fn default() -> Self {
        Self {
            source: "screen".into(),
            region: None,
            fps: 30,
            quality: 70,
            mic: None,
            system_audio: false,
            system_source: None,
            container: "mkv".into(),
            max_seconds: None,
            output_dir: None,
            show_cursor: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct RecorderStatus {
    /// idle, recording, paused, finishing
    pub state: String,
    pub elapsed: f64,
    pub segments: usize,
    pub backend: Option<String>,
    pub free_bytes: Option<u64>,
    pub limit_reached: bool,
    pub last_output: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioSource {
    pub name: String,
    pub description: String,
    pub monitor: bool,
}

struct Running {
    ctl: Arc<JobControl>,
    handle: JoinHandle<AppResult<StepOutput>>,
    started: Instant,
}

struct Portal {
    fd: OwnedFd,
    node: u32,
    _proxy: ashpd::desktop::screencast::Screencast,
    session: ashpd::desktop::Session<ashpd::desktop::screencast::Screencast>,
}

struct Session {
    opts: RecordOptions,
    final_dir: PathBuf,
    work: PathBuf,
    segments: Vec<PathBuf>,
    current: Option<Running>,
    accumulated: Duration,
    backend: String,
    portal: Option<Portal>,
    limit_reached: bool,
    x264: bool,
}

#[derive(Default)]
pub struct Recorder {
    session: Mutex<Option<Session>>,
    last_output: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
}

fn quote_gst(v: &str) -> String {
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
}

fn pulse_name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.len() < 256
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-:@".contains(c))
}

pub async fn audio_sources() -> Vec<AudioSource> {
    let ctl = JobControl::new();
    let s = Step::new("pactl", "pactl")
        .args(["-f", "json", "list", "sources"])
        .capture()
        .timeout(Duration::from_secs(10));
    let Ok(o) = run_step(&s, &ctl, |_| {}, |_| {}).await else {
        return vec![];
    };
    let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap_or_default();
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let name = x["name"].as_str()?.to_string();
            Some(AudioSource {
                description: x["description"].as_str().unwrap_or(&name).to_string(),
                monitor: name.ends_with(".monitor"),
                name,
            })
        })
        .collect()
}

/// Monitores a gravar como "som do computador".
async fn system_monitors(choice: Option<&str>) -> Vec<String> {
    if let Some(name) = choice.filter(|c| *c != "all" && !c.is_empty()) {
        return if pulse_name_ok(name) && name.ends_with(".monitor") {
            vec![name.to_string()]
        } else {
            vec![]
        };
    }
    let mut v: Vec<String> = audio_sources()
        .await
        .into_iter()
        .filter(|a| a.monitor && pulse_name_ok(&a.name))
        .map(|a| a.name)
        .collect();
    if v.is_empty() {
        v.extend(default_monitor().await);
    }
    v.truncate(MAX_MONITORS);
    v
}

/// Limite de saídas mixadas ao mesmo tempo (cada uma é um fluxo de captura).
const MAX_MONITORS: usize = 12;

async fn default_monitor() -> Option<String> {
    let ctl = JobControl::new();
    let s = Step::new("pactl", "pactl")
        .arg("get-default-sink")
        .capture()
        .timeout(Duration::from_secs(5));
    let o = run_step(&s, &ctl, |_| {}, |_| {}).await.ok()?;
    let sink = o.stdout.trim().to_string();
    pulse_name_ok(&sink).then(|| format!("{sink}.monitor"))
}

/// Nível real de áudio de uma fonte (captura curta com volumedetect).
pub async fn audio_level(source: &str) -> AppResult<(f64, f64)> {
    if !pulse_name_ok(source) {
        return Err(AppError::invalid("Fonte de áudio inválida."));
    }
    let ctl = JobControl::new();
    let s = Step::new("ffmpeg", "nível")
        .args([
            "-hide_banner",
            "-nostdin",
            "-f",
            "pulse",
            "-i",
            source,
            "-t",
            "0.4",
            "-af",
            "volumedetect",
            "-f",
            "null",
            "-",
        ])
        .timeout(Duration::from_secs(5));
    let o = run_step(&s, &ctl, |_| {}, |_| {}).await?;
    let get = |k: &str| {
        o.stderr_tail
            .lines()
            .find_map(|l| {
                l.split(k)
                    .nth(1)
                    .and_then(|r| r.trim().trim_end_matches(" dB").trim().parse::<f64>().ok())
            })
            .unwrap_or(-91.0)
    };
    Ok((get("mean_volume:"), get("max_volume:")))
}

impl Recorder {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub async fn status(&self) -> RecorderStatus {
        let g = self.session.lock().await;
        let mut st = RecorderStatus {
            state: "idle".into(),
            last_output: self.last_output.lock().await.clone(),
            error: self.last_error.lock().await.clone(),
            ..Default::default()
        };
        if let Some(s) = g.as_ref() {
            let live = s
                .current
                .as_ref()
                .map(|r| r.started.elapsed())
                .unwrap_or_default();
            st.state = if s.current.is_some() {
                "recording".into()
            } else {
                "paused".into()
            };
            st.elapsed = (s.accumulated + live).as_secs_f64();
            st.segments = s.segments.len();
            st.backend = Some(s.backend.clone());
            st.free_bytes = system::free_space(&s.final_dir);
            st.limit_reached = s.limit_reached;
        }
        st
    }

    pub async fn start(
        self: &Arc<Self>,
        opts: RecordOptions,
        default_dir: &str,
    ) -> AppResult<RecorderStatus> {
        {
            let g = self.session.lock().await;
            if g.is_some() {
                return Err(AppError::new(
                    ErrorCode::Conflict,
                    "Já existe uma gravação em andamento.",
                ));
            }
        }
        *self.last_error.lock().await = None;
        let info = system::session_info();
        let dir = opts
            .output_dir
            .clone()
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| default_dir.to_string());
        let final_dir = crate::security::paths::validate_output_dir(&dir)?;
        std::fs::create_dir_all(&final_dir)?;
        if system::free_space(&final_dir).unwrap_or(u64::MAX) < 500 * 1024 * 1024 {
            return Err(AppError::new(
                ErrorCode::NoSpace,
                "Menos de 500 MB livres no destino da gravação.",
            ));
        }
        let work = final_dir.join(format!(
            ".ironformat-rec-{}",
            &uuid::Uuid::new_v4().to_string()[..8]
        ));
        crate::platform::xdg::ensure_private_dir(&work)?;
        let (backend, portal) = if info.wayland {
            let p = open_portal(opts.show_cursor).await.inspect_err(|_e| {
                let _ = std::fs::remove_dir_all(&work);
            })?;
            ("wayland-portal".to_string(), Some(p))
        } else if info.x11_display.is_some() {
            ("x11".to_string(), None)
        } else {
            let _ = std::fs::remove_dir_all(&work);
            return Err(AppError::unsupported(
                "Nenhuma sessão gráfica disponível para captura.",
            ));
        };
        let mut s = Session {
            opts,
            final_dir,
            work,
            segments: vec![],
            current: None,
            accumulated: Duration::ZERO,
            backend,
            portal,
            limit_reached: false,
            x264: crate::engines::capabilities::gst_has("x264enc").await,
        };
        start_segment(&mut s).await?;
        *self.session.lock().await = Some(s);
        self.spawn_watchdog();
        Ok(self.status().await)
    }

    fn spawn_watchdog(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let Some(me) = me.upgrade() else { return };
                let mut g = me.session.lock().await;
                let Some(s) = g.as_mut() else { return };
                // Processo terminou sozinho (erro ou dispositivo removido)?
                if let Some(r) = &s.current {
                    if r.handle.is_finished() {
                        let r = s.current.take().unwrap();
                        s.accumulated += r.started.elapsed();
                        if let Ok(Err(e)) = r.handle.await {
                            *me.last_error.lock().await =
                                Some(format!("{} {}", e.message, e.hint.unwrap_or_default()));
                        }
                        continue;
                    }
                }
                if let (Some(max), Some(r)) = (s.opts.max_seconds, &s.current) {
                    if (s.accumulated + r.started.elapsed()).as_secs() >= max {
                        s.limit_reached = true;
                        let r = s.current.take().unwrap();
                        r.ctl.cancel();
                        s.accumulated += r.started.elapsed();
                        let _ = r.handle.await;
                    }
                }
            }
        });
    }

    pub async fn pause(&self) -> AppResult<RecorderStatus> {
        let mut g = self.session.lock().await;
        let s = g
            .as_mut()
            .ok_or_else(|| AppError::invalid("Nenhuma gravação ativa."))?;
        if let Some(r) = s.current.take() {
            r.ctl.cancel();
            s.accumulated += r.started.elapsed();
            let _ = r.handle.await;
        }
        drop(g);
        Ok(self.status().await)
    }

    pub async fn resume(&self) -> AppResult<RecorderStatus> {
        let mut g = self.session.lock().await;
        let s = g
            .as_mut()
            .ok_or_else(|| AppError::invalid("Nenhuma gravação ativa."))?;
        if s.current.is_none() {
            if s.limit_reached {
                return Err(AppError::invalid(
                    "A duração máxima foi atingida. Finalize a gravação.",
                ));
            }
            start_segment(s).await?;
        }
        drop(g);
        Ok(self.status().await)
    }

    /// Para, une os segmentos e salva. Retorna o caminho final.
    pub async fn stop(&self) -> AppResult<String> {
        let mut s = self
            .session
            .lock()
            .await
            .take()
            .ok_or_else(|| AppError::invalid("Nenhuma gravação ativa."))?;
        if let Some(r) = s.current.take() {
            r.ctl.cancel();
            let _ = r.handle.await;
        }
        if let Some(p) = s.portal.take() {
            let _ = p.session.close().await;
        }
        let res = finalize(&s).await;
        let _ = std::fs::remove_dir_all(&s.work);
        match res {
            Ok(p) => {
                *self.last_output.lock().await = Some(p.clone());
                Ok(p)
            }
            Err(e) => {
                *self.last_error.lock().await = Some(e.message.clone());
                Err(e)
            }
        }
    }

    pub async fn is_active(&self) -> bool {
        self.session.lock().await.is_some()
    }
}

async fn open_portal(cursor: bool) -> AppResult<Portal> {
    use ashpd::desktop::screencast::{
        CursorMode, Screencast, SelectSourcesOptions, SourceType, StartCastOptions,
    };
    use ashpd::desktop::{CreateSessionOptions, PersistMode};
    let err = |e: ashpd::Error| {
        AppError::unsupported(format!("Portal de captura indisponível ou recusado: {e}"))
            .with_hint("No Wayland é preciso xdg-desktop-portal com backend do ambiente (GNOME/KDE) e a confirmação no diálogo do sistema.")
    };
    let proxy = Screencast::new().await.map_err(err)?;
    let session = proxy
        .create_session(CreateSessionOptions::default())
        .await
        .map_err(err)?;
    proxy
        .select_sources(
            &session,
            SelectSourcesOptions::default()
                .set_cursor_mode(if cursor {
                    CursorMode::EMBEDDED
                } else {
                    CursorMode::HIDDEN
                })
                .set_sources(SourceType::MONITOR | SourceType::WINDOW)
                .set_multiple(false)
                .set_persist_mode(PersistMode::DoNot),
        )
        .await
        .map_err(err)?;
    let resp = proxy
        .start(&session, None, StartCastOptions::default())
        .await
        .map_err(err)?
        .response()
        .map_err(|e| AppError::new(ErrorCode::Cancelled, format!("Captura não autorizada: {e}")))?;
    let node = resp
        .streams()
        .first()
        .map(|s| s.pipe_wire_node_id())
        .ok_or_else(|| AppError::invalid("Nenhuma tela/janela selecionada."))?;
    let fd = proxy
        .open_pipe_wire_remote(&session, Default::default())
        .await
        .map_err(err)?;
    Ok(Portal {
        fd,
        node,
        _proxy: proxy,
        session,
    })
}

/// Argumentos do gst-launch para a captura no Wayland.
/// - Sem `h264parse` (fica no plugins-bad, nem sempre instalado): o x264enc negocia
///   direto com o matroskamux.
/// - Microfone e áudio do sistema são MIXADOS numa única faixa (audiomixer): duas
///   faixas separadas faziam a maioria dos players tocar só a primeira.
fn gst_pipeline(
    video_src: &[String],
    x264: bool,
    crf: i64,
    fps: u32,
    out: &str,
    audio: &[&String],
) -> Vec<String> {
    let mut a: Vec<String> = vec!["-e".into()];
    a.extend(video_src.iter().cloned());
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    a.extend(s(&["!", "videorate", "!"]));
    a.push(format!("video/x-raw,framerate={fps}/1"));
    a.extend(s(&["!", "videoconvert", "!", "queue", "!"]));
    if x264 {
        a.extend(s(&["x264enc", "tune=zerolatency", "speed-preset=veryfast"]));
        a.push(format!("quantizer={crf}"));
        a.extend(s(&["pass=quant", "!", "video/x-h264,profile=high"]));
    } else {
        a.extend(s(&["vp8enc", "deadline=1"]));
    }
    a.extend(s(&[
        "!",
        "queue",
        "!",
        "matroskamux",
        "name=mux",
        "!",
        "filesink",
    ]));
    a.push(format!("location={}", quote_gst(out)));
    if !audio.is_empty() {
        a.extend(s(&[
            "audiomixer",
            "name=amix",
            "latency=100000000",
            "!",
            "audioconvert",
            "!",
            "audioresample",
            "!",
            "audio/x-raw,rate=48000,channels=2",
            "!",
            "opusenc",
            "bitrate=128000",
            "!",
            "queue",
            "!",
            "mux.",
        ]));
        for src in audio {
            a.push("pulsesrc".into());
            a.push(format!("device={}", quote_gst(src)));
            a.extend(s(&[
                "!",
                "audioconvert",
                "!",
                "audioresample",
                "!",
                "audio/x-raw,rate=48000,channels=2",
                "!",
                "queue",
                "!",
                "amix.",
            ]));
        }
    }
    a
}

async fn start_segment(s: &mut Session) -> AppResult<()> {
    let seg = s.work.join(format!("seg-{:03}.mkv", s.segments.len()));
    let mic = s.opts.mic.clone().filter(|m| pulse_name_ok(m));
    let monitors = if s.opts.system_audio {
        system_monitors(s.opts.system_source.as_deref()).await
    } else {
        vec![]
    };
    if s.opts.system_audio && monitors.is_empty() {
        return Err(AppError::engine("Nenhuma saída de som encontrada para gravar o áudio do computador.")
            .with_hint("Verifique se o PipeWire/PulseAudio está ativo e se o pactl (pulseaudio-utils) está instalado."));
    }
    let mut sources: Vec<String> = mic.into_iter().filter(|m| !monitors.contains(m)).collect();
    sources.extend(monitors);
    let fps = s.opts.fps.clamp(5, 60);
    let crf = (35.0 - s.opts.quality.min(100) as f64 * 0.17).round() as i64;
    let step = if let Some(p) = &s.portal {
        let video_src = vec![
            "pipewiresrc".to_string(),
            "fd=3".into(),
            format!("path={}", p.node),
            "do-timestamp=true".into(),
            "keepalive-time=1000".into(),
        ];
        let audio: Vec<&String> = sources.iter().collect();
        let a = gst_pipeline(&video_src, s.x264, crf, fps, &seg.to_string_lossy(), &audio);
        let mut st = Step::new("gst-launch-1.0", "Gravando (Wayland)").args(a);
        st.graceful_sigint = true;
        st.pass_fd = Some(p.fd.as_raw_fd());
        st
    } else {
        let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into());
        if !display.starts_with(':') || display.len() > 20 {
            return Err(AppError::invalid("DISPLAY inválido."));
        }
        let mut a: Vec<String> = vec![
            "-hide_banner".into(),
            "-nostdin".into(),
            "-v".into(),
            "warning".into(),
            "-thread_queue_size".into(),
            "512".into(),
            "-f".into(),
            "x11grab".into(),
            "-framerate".into(),
            fps.to_string(),
            "-draw_mouse".into(),
            if s.opts.show_cursor { "1" } else { "0" }.into(),
        ];
        let mut input = format!("{display}.0");
        if let (true, Some(r)) = (s.opts.source == "region", &s.opts.region) {
            if r.w < 16 || r.h < 16 {
                return Err(AppError::invalid("Região muito pequena."));
            }
            a.extend(["-video_size".into(), format!("{}x{}", r.w & !1, r.h & !1)]);
            input = format!("{display}.0+{},{}", r.x, r.y);
        }
        a.extend(["-i".into(), input]);
        let mut n_audio = 0;
        for src in &sources {
            a.extend([
                "-thread_queue_size".into(),
                "1024".into(),
                "-f".into(),
                "pulse".into(),
                "-i".into(),
                src.clone(),
            ]);
            n_audio += 1;
        }
        a.extend(["-map".into(), "0:v".into()]);
        if n_audio >= 2 {
            let ins: String = (1..=n_audio).map(|i| format!("[{i}:a]")).collect();
            a.extend([
                "-filter_complex".into(),
                // normalize=0: soma sem dividir pelo número de entradas (saídas ociosas são silêncio).
                format!("{ins}amix=inputs={n_audio}:duration=longest:normalize=0[a]"),
                "-map".into(),
                "[a]".into(),
            ]);
        } else if n_audio == 1 {
            a.extend(["-map".into(), "1:a".into()]);
        }
        a.extend([
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "veryfast".into(),
            "-crf".into(),
            crf.to_string(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]);
        if n_audio > 0 {
            a.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "160k".into()]);
        }
        a.extend([
            "-f".into(),
            "matroska".into(),
            seg.to_string_lossy().to_string(),
        ]);
        let mut st = Step::new("ffmpeg", "Gravando (X11)").args(a);
        st.graceful_q = true;
        st
    };
    let ctl = JobControl::new();
    let c2 = ctl.clone();
    let handle = tokio::spawn(async move { run_step(&step, &c2, |_| {}, |_| {}).await });
    // Falha imediata (ex.: X11 sem permissão) é reportada já no início.
    tokio::time::sleep(Duration::from_millis(800)).await;
    if handle.is_finished() {
        let r = handle.await.map_err(|e| AppError::engine(e.to_string()))?;
        return Err(match r {
            Err(e) => AppError::engine(format!("A captura não iniciou: {}", e.message))
                .with_hint(e.hint.unwrap_or_default()),
            Ok(_) => AppError::engine("A captura terminou inesperadamente."),
        });
    }
    s.segments.push(seg);
    s.current = Some(Running {
        ctl,
        handle,
        started: Instant::now(),
    });
    Ok(())
}

async fn finalize(s: &Session) -> AppResult<String> {
    let segs: Vec<&PathBuf> = s
        .segments
        .iter()
        .filter(|p| {
            std::fs::metadata(p)
                .map(|m| m.len() > 1024)
                .unwrap_or(false)
        })
        .collect();
    if segs.is_empty() {
        return Err(AppError::engine("Nada foi gravado."));
    }
    let ext = if s.opts.container == "mp4" {
        "mp4"
    } else {
        "mkv"
    };
    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
    let tmp = s.work.join(format!("final.{ext}"));
    let list = s.work.join("segments.txt");
    let mut body = String::from("ffconcat version 1.0\n");
    for p in &segs {
        body.push_str(&crate::security::escape::concat_line(p));
    }
    std::fs::write(&list, body)?;
    let mut a = ffmpeg::os(&[
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-f",
        "concat",
        "-safe",
        "0",
        "-protocol_whitelist",
        "file,pipe",
        "-i",
    ]);
    a.push(list.clone().into());
    a.extend(ffmpeg::os(&["-map", "0", "-c", "copy"]));
    if ext == "mp4" {
        a.extend(ffmpeg::os(&["-movflags", "+faststart"]));
    }
    a.push(tmp.clone().into());
    let ctl = JobControl::new();
    let mut st = Step::new("ffmpeg", "Finalizando gravação");
    st.args = a;
    run_step(&st, &ctl, |_| {}, |_| {}).await?;
    let mut target = s.final_dir.join(format!("Gravação {stamp}.{ext}"));
    let mut n = 1;
    loop {
        match super::context::rename_noreplace(&tmp, &target, false) {
            Ok(()) => break,
            Err(e) if e.raw_os_error() == Some(libc::EEXIST) => {
                target = s.final_dir.join(format!("Gravação {stamp} ({n}).{ext}"));
                n += 1;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(target.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn gst_quote() {
        assert_eq!(super::quote_gst("/a b/\"x\".mkv"), "\"/a b/\\\"x\\\".mkv\"");
        assert!(!super::pulse_name_ok("a b"));
        assert!(super::pulse_name_ok(
            "alsa_output.pci-0000_00_1f.3.analog-stereo.monitor"
        ));
    }

    #[test]
    fn wayland_pipeline_mixes_audio_without_h264parse() {
        let v = vec!["videotestsrc".to_string()];
        let (m1, m2) = ("mic".to_string(), "sink.monitor".to_string());
        let a = super::gst_pipeline(&v, true, 23, 30, "/tmp/x y.mkv", &[&m1, &m2]);
        assert!(!a.iter().any(|x| x == "h264parse"));
        assert_eq!(
            a.iter().filter(|x| *x == "opusenc").count(),
            1,
            "uma única faixa de áudio"
        );
        assert_eq!(a.iter().filter(|x| *x == "amix.").count(), 2);
        assert!(a.contains(&"device=\"sink.monitor\"".to_string()));
        let none = super::gst_pipeline(&v, false, 23, 30, "/tmp/x.mkv", &[]);
        assert!(!none
            .iter()
            .any(|x| x.starts_with("audiomixer") || x == "opusenc"));
        assert!(none.contains(&"vp8enc".to_string()));
    }

    /// Executa o pipeline real (fonte de teste no lugar do PipeWire) quando o GStreamer existe.
    #[test]
    fn wayland_pipeline_runs_with_real_gstreamer() {
        let has = |e: &str| {
            std::process::Command::new("gst-inspect-1.0")
                .arg(e)
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        };
        if !has("videotestsrc") || !has("matroskamux") {
            eprintln!("AVISO: GStreamer ausente — teste ignorado");
            return;
        }
        let x264 = has("x264enc");
        let dir = std::env::temp_dir().join(format!("ironformat-rec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("seg é.mkv");
        let v = vec!["videotestsrc".to_string(), "num-buffers=45".into()];
        let a = super::gst_pipeline(&v, x264, 23, 30, &out.to_string_lossy(), &[]);
        let st = std::process::Command::new("gst-launch-1.0")
            .args(&a)
            .output()
            .unwrap();
        assert!(
            st.status.success(),
            "{}",
            String::from_utf8_lossy(&st.stderr)
        );
        assert!(std::fs::metadata(&out)
            .map(|m| m.len() > 1000)
            .unwrap_or(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn system_source_choice_is_validated() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let one = rt.block_on(super::system_monitors(Some(
            "alsa_output.usb-X.analog-stereo.monitor",
        )));
        assert_eq!(
            one,
            vec!["alsa_output.usb-X.analog-stereo.monitor".to_string()]
        );
        // Microfone ou nome inválido não vira "som do computador".
        assert!(rt
            .block_on(super::system_monitors(Some("alsa_input.usb-X.mono")))
            .is_empty());
        assert!(rt
            .block_on(super::system_monitors(Some("x; rm -rf ~.monitor")))
            .is_empty());
    }
}
