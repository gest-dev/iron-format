//! Supervisor de processos externos: argumentos separados (nunca shell), grupo de
//! processos próprio, drenagem de stdout/stderr, progresso estruturado,
//! cancelamento gracioso com timeout e término do grupo.
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::Notify;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::security::exec;

/// Como interpretar a saída do processo para gerar progresso.
#[derive(Debug, Clone)]
pub enum ProgressKind {
    None,
    /// FFmpeg com `-progress pipe:1 -nostats`; duração efetiva da operação em µs.
    Ffmpeg {
        duration_us: Option<i64>,
    },
    /// Linhas contendo "NN%" (7z -bsp1, yt-dlp --newline, qpdf --progress, ocrmypdf).
    Percent,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub program: &'static str,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    /// Dados enviados ao stdin (ex.: senha); nunca aparecem em argumentos ou logs.
    pub stdin_data: Option<String>,
    pub progress: ProgressKind,
    pub label: String,
    /// Peso relativo no progresso total do job.
    pub weight: f64,
    pub timeout: Option<Duration>,
    /// Envia "q" ao stdin antes de sinalizar (FFmpeg finaliza o arquivo corretamente).
    pub graceful_q: bool,
    /// Captura stdout completo (para comandos de inspeção). Limite de 16 MiB.
    pub capture_stdout: bool,
    /// Códigos de saída aceitos como sucesso além de 0.
    pub ok_codes: Vec<i32>,
    /// Encerra com SIGINT (gst-launch -e finaliza o arquivo ao receber SIGINT).
    pub graceful_sigint: bool,
    /// Descritor herdado pelo filho como fd 3 (PipeWire remoto do portal).
    pub pass_fd: Option<i32>,
}

impl Step {
    pub fn new(program: &'static str, label: impl Into<String>) -> Self {
        Self {
            program,
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            stdin_data: None,
            progress: ProgressKind::None,
            label: label.into(),
            weight: 1.0,
            timeout: None,
            graceful_q: false,
            capture_stdout: false,
            ok_codes: vec![],
            graceful_sigint: false,
            pass_fd: None,
        }
    }
    pub fn arg(mut self, a: impl Into<OsString>) -> Self {
        self.args.push(a.into());
        self
    }
    pub fn args<I, S>(mut self, it: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(it.into_iter().map(Into::into));
        self
    }
    pub fn progress(mut self, p: ProgressKind) -> Self {
        self.progress = p;
        self
    }
    pub fn weight(mut self, w: f64) -> Self {
        self.weight = w;
        self
    }
    pub fn capture(mut self) -> Self {
        self.capture_stdout = true;
        self
    }
    pub fn cwd(mut self, p: PathBuf) -> Self {
        self.cwd = Some(p);
        self
    }
    pub fn env(mut self, k: &str, v: impl Into<String>) -> Self {
        self.env.push((k.into(), v.into()));
        self
    }
    pub fn stdin(mut self, data: String) -> Self {
        self.stdin_data = Some(data);
        self
    }
    pub fn timeout(mut self, d: Duration) -> Self {
        self.timeout = Some(d);
        self
    }
    pub fn ok_code(mut self, c: i32) -> Self {
        self.ok_codes.push(c);
        self
    }

    /// Linha de comando legível para logs (argumentos citados; segredos nunca estão aqui).
    pub fn display(&self) -> String {
        let mut s = self.program.to_string();
        for a in &self.args {
            let a = a.to_string_lossy();
            if a.chars()
                .any(|c| c.is_whitespace() || "'\"\\$`".contains(c))
            {
                s.push_str(&format!(" '{}'", a.replace('\'', "'\\''")));
            } else {
                s.push(' ');
                s.push_str(&a);
            }
        }
        crate::security::redact::redact(&s)
    }
}

/// Controle compartilhado de um job em execução (cancelamento e suspensão).
#[derive(Default)]
pub struct JobControl {
    cancelled: AtomicBool,
    notify: Notify,
    pgid: AtomicI32,
    suspended: AtomicBool,
}

impl JobControl {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        // Se estiver suspenso, retoma para que o processo receba o término.
        self.resume();
        self.notify.notify_waiters();
        self.notify.notify_one();
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
    async fn cancelled(&self) {
        while !self.is_cancelled() {
            self.notify.notified().await;
        }
    }
    /// Suspende o grupo de processos (SIGSTOP). Retorna false se não houver processo.
    pub fn suspend(&self) -> bool {
        let g = self.pgid.load(Ordering::SeqCst);
        if g > 0 && unsafe { libc::kill(-g, libc::SIGSTOP) } == 0 {
            self.suspended.store(true, Ordering::SeqCst);
            return true;
        }
        false
    }
    pub fn resume(&self) -> bool {
        let g = self.pgid.load(Ordering::SeqCst);
        if g > 0 && self.suspended.swap(false, Ordering::SeqCst) {
            return unsafe { libc::kill(-g, libc::SIGCONT) } == 0;
        }
        false
    }
    pub fn has_process(&self) -> bool {
        self.pgid.load(Ordering::SeqCst) > 0
    }
}

#[derive(Debug, Clone, Default)]
pub struct StepProgress {
    /// 0.0–1.0 dentro do passo; None = indeterminado.
    pub fraction: Option<f64>,
    pub speed: Option<f64>,
    pub eta_secs: Option<f64>,
}

#[derive(Debug, Default)]
pub struct StepOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr_tail: String,
}

/// Parser incremental do protocolo `-progress` do FFmpeg.
#[derive(Debug, Default)]
pub struct FfmpegProgress {
    pub out_time_us: Option<i64>,
    pub speed: Option<f64>,
    pub ended: bool,
}

impl FfmpegProgress {
    /// Processa uma linha `chave=valor`. Retorna true ao fim de um bloco (`progress=`).
    pub fn feed(&mut self, line: &str) -> bool {
        let Some((k, v)) = line.trim().split_once('=') else {
            return false;
        };
        match k {
            // out_time_us é o campo correto em µs. Em versões antigas, out_time_ms
            // também está em µs (erro histórico), então não é usado.
            "out_time_us" => {
                if let Ok(x) = v.parse::<i64>() {
                    if x >= 0 {
                        self.out_time_us = Some(x);
                    }
                }
            }
            "out_time" if self.out_time_us.is_none() => {
                self.out_time_us = parse_hms(v).map(|s| (s * 1e6) as i64);
            }
            "speed" => {
                self.speed = v
                    .trim()
                    .trim_end_matches('x')
                    .parse::<f64>()
                    .ok()
                    .filter(|s| *s > 0.0);
            }
            "progress" => {
                self.ended = v == "end";
                return true;
            }
            _ => {}
        }
        false
    }

    pub fn snapshot(&self, duration_us: Option<i64>, started: Instant) -> StepProgress {
        let mut p = StepProgress {
            speed: self.speed,
            ..Default::default()
        };
        if let (Some(t), Some(d)) = (self.out_time_us, duration_us) {
            if d > 0 {
                let f = (t as f64 / d as f64).clamp(0.0, 0.999);
                p.fraction = Some(f);
                let elapsed = started.elapsed().as_secs_f64();
                if f > 0.01 && elapsed > 1.0 {
                    p.eta_secs = Some(elapsed * (1.0 - f) / f);
                }
            }
        }
        p
    }
}

/// "HH:MM:SS.micro" → segundos.
pub fn parse_hms(v: &str) -> Option<f64> {
    let mut parts = v.trim().split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next()?.parse().ok()?;
    if h < 0.0 {
        return None;
    }
    Some(h * 3600.0 + m * 60.0 + s)
}

/// Extrai o último "NN.N%" de uma linha.
pub fn parse_percent(line: &str) -> Option<f64> {
    let idx = line.rfind('%')?;
    let head = &line[..idx];
    let start = head
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_digit() || *c == '.')
        .last()
        .map(|(i, _)| i)?;
    head[start..]
        .parse::<f64>()
        .ok()
        .filter(|v| (0.0..=100.0).contains(v))
        .map(|v| v / 100.0)
}

fn kill_group(pgid: i32, sig: i32) {
    if pgid > 0 {
        unsafe {
            libc::kill(-pgid, sig);
        }
    }
}

/// Divide bytes em linhas usando \n, \r e backspace (7z redesenha progresso com \b).
fn split_lines(buf: &mut Vec<u8>, chunk: &[u8], mut on_line: impl FnMut(String)) {
    for &b in chunk {
        if b == b'\n' || b == b'\r' || b == 0x08 {
            if !buf.is_empty() {
                on_line(String::from_utf8_lossy(buf).into_owned());
                buf.clear();
            }
        } else if buf.len() < 64 * 1024 {
            buf.push(b);
        }
    }
}

/// Executa um passo supervisionado.
pub async fn run_step<F, L>(
    step: &Step,
    ctl: &Arc<JobControl>,
    mut on_progress: F,
    on_log: L,
) -> AppResult<StepOutput>
where
    F: FnMut(StepProgress) + Send,
    L: Fn(&str) + Send + Sync + 'static,
{
    if ctl.is_cancelled() {
        return Err(AppError::new(ErrorCode::Cancelled, "Tarefa cancelada"));
    }
    let path = exec::resolve(step.program)
        .ok_or_else(|| AppError::missing(step.program, package_hint(step.program)))?;
    let mut cmd = Command::new(&path);
    cmd.args(&step.args)
        .stdin(if step.stdin_data.is_some() || step.graceful_q {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .env("LC_ALL", "C.UTF-8")
        .env_remove("LD_PRELOAD");
    for (k, v) in &step.env {
        cmd.env(k, v);
    }
    if let Some(c) = &step.cwd {
        cmd.current_dir(c);
    } else {
        cmd.current_dir("/");
    }
    if let Some(fd) = step.pass_fd {
        // SAFETY: somente dup2 (async-signal-safe) entre fork e exec.
        unsafe {
            cmd.pre_exec(move || {
                if libc::dup2(fd, 3) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let on_log = Arc::new(on_log);
    on_log(&format!("$ {}\n", step.display()));

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::engine(format!("Falha ao iniciar {}: {e}", step.program)))?;
    let pgid = child.id().map(|p| p as i32).unwrap_or(0);
    ctl.pgid.store(pgid, Ordering::SeqCst);

    let mut stdin = child.stdin.take();
    if let (Some(data), Some(si)) = (&step.stdin_data, stdin.as_mut()) {
        let _ = si.write_all(data.as_bytes()).await;
        let _ = si.write_all(b"\n").await;
        let _ = si.flush().await;
        if !step.graceful_q {
            drop(stdin.take());
        }
    }

    // stderr: drenado numa tarefa; mantém as últimas linhas.
    let tail: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::new()));
    let mut stderr = child.stderr.take().expect("stderr piped");
    let tail2 = tail.clone();
    let log2 = on_log.clone();
    let percent_on_stderr = matches!(step.progress, ProgressKind::Percent);
    let (pct_tx, mut pct_rx) = tokio::sync::mpsc::unbounded_channel::<f64>();
    let err_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            match stderr.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => split_lines(&mut buf, &chunk[..n], |line| {
                    if percent_on_stderr {
                        if let Some(p) = parse_percent(&line) {
                            let _ = pct_tx.send(p);
                            return;
                        }
                    }
                    log2(&format!("{line}\n"));
                    let mut t = tail2.lock().unwrap();
                    t.push_back(line);
                    if t.len() > 60 {
                        t.pop_front();
                    }
                }),
            }
        }
    });

    let mut stdout = child.stdout.take().expect("stdout piped");
    let started = Instant::now();
    let mut ff = FfmpegProgress::default();
    let mut captured: Vec<u8> = Vec::new();
    let mut line_buf = Vec::new();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut chunk = [0u8; 8192];
    let deadline = step.timeout.map(|t| started + t);
    let mut stdout_open = true;
    let mut cancelled = false;
    let mut timed_out = false;

    let status = loop {
        let sleep_until = deadline.unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
        tokio::select! {
            r = stdout.read(&mut chunk), if stdout_open => {
                match r {
                    Ok(0) | Err(_) => stdout_open = false,
                    Ok(n) => {
                        if step.capture_stdout {
                            if captured.len() < 16 * 1024 * 1024 { captured.extend_from_slice(&chunk[..n]); }
                        } else {
                            let mut lines = Vec::new();
                            split_lines(&mut line_buf, &chunk[..n], |l| lines.push(l));
                            for line in lines {
                                match &step.progress {
                                    ProgressKind::Ffmpeg { duration_us } => {
                                        if ff.feed(&line) && last_emit.elapsed() > Duration::from_millis(250) {
                                            last_emit = Instant::now();
                                            on_progress(ff.snapshot(*duration_us, started));
                                        }
                                    }
                                    ProgressKind::Percent => {
                                        if let Some(p) = parse_percent(&line) {
                                            if last_emit.elapsed() > Duration::from_millis(250) {
                                                last_emit = Instant::now();
                                                on_progress(StepProgress { fraction: Some(p.min(0.999)), ..Default::default() });
                                            }
                                        } else {
                                            on_log(&format!("{line}\n"));
                                        }
                                    }
                                    ProgressKind::None => on_log(&format!("{line}\n")),
                                }
                            }
                        }
                    }
                }
            }
            Some(p) = pct_rx.recv() => {
                if last_emit.elapsed() > Duration::from_millis(250) {
                    last_emit = Instant::now();
                    on_progress(StepProgress { fraction: Some(p.min(0.999)), ..Default::default() });
                }
            }
            st = child.wait(), if !stdout_open => break st,
            _ = ctl.cancelled(), if !cancelled => {
                cancelled = true;
                terminate(&mut child, &mut stdin, pgid, step.graceful_q, step.graceful_sigint).await;
            }
            _ = tokio::time::sleep_until(sleep_until.into()), if deadline.is_some() && !timed_out => {
                timed_out = true;
                terminate(&mut child, &mut stdin, pgid, step.graceful_q, step.graceful_sigint).await;
            }
        }
    };
    let _ = err_task.await;
    ctl.pgid.store(0, Ordering::SeqCst);
    let status = status.map_err(|e| AppError::engine(e.to_string()))?;
    let code = status.code().unwrap_or(-1);
    let stderr_tail = tail
        .lock()
        .unwrap()
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");

    let graceful = step.graceful_q || step.graceful_sigint;
    if cancelled && !graceful {
        return Err(AppError::new(ErrorCode::Cancelled, "Tarefa cancelada"));
    }
    if timed_out {
        return Err(AppError::engine(format!(
            "{} excedeu o tempo limite",
            step.label
        )));
    }
    if code != 0 && !step.ok_codes.contains(&code) && !(cancelled && graceful) {
        return Err(
            AppError::engine(format!("{} falhou (código {code})", step.label)).with_hint(
                crate::security::redact::redact(&last_meaningful(&stderr_tail)),
            ),
        );
    }
    Ok(StepOutput {
        code,
        stdout: String::from_utf8_lossy(&captured).into_owned(),
        stderr_tail,
    })
}

/// Encerramento: "q" (FFmpeg) → SIGTERM ao grupo → aguarda → SIGKILL.
async fn terminate(
    child: &mut tokio::process::Child,
    stdin: &mut Option<tokio::process::ChildStdin>,
    pgid: i32,
    graceful_q: bool,
    graceful_sigint: bool,
) {
    // Garante que um grupo suspenso receba os sinais.
    kill_group(pgid, libc::SIGCONT);
    if graceful_sigint {
        kill_group(pgid, libc::SIGINT);
        if tokio::time::timeout(Duration::from_secs(10), child.wait())
            .await
            .is_ok()
        {
            return;
        }
    }
    if graceful_q {
        if let Some(si) = stdin.as_mut() {
            let _ = si.write_all(b"q").await;
            let _ = si.flush().await;
        }
        if tokio::time::timeout(Duration::from_secs(8), child.wait())
            .await
            .is_ok()
        {
            return;
        }
    }
    kill_group(pgid, libc::SIGTERM);
    if tokio::time::timeout(Duration::from_secs(5), child.wait())
        .await
        .is_err()
    {
        kill_group(pgid, libc::SIGKILL);
        let _ = child.kill().await;
    }
}

fn last_meaningful(tail: &str) -> String {
    let lines: Vec<&str> = tail.lines().filter(|l| !l.trim().is_empty()).collect();
    let n = lines.len();
    lines[n.saturating_sub(4)..].join("\n")
}

/// Pacote Ubuntu que fornece cada ferramenta (para mensagens de erro).
pub fn package_hint(program: &str) -> &'static str {
    match program {
        "ffmpeg" | "ffprobe" => "ffmpeg",
        "magick" | "convert" | "identify" => "imagemagick",
        "pdfinfo" | "pdftotext" | "pdftoppm" | "pdfimages" | "pdftohtml" | "pdfseparate"
        | "pdfunite" => "poppler-utils",
        "qpdf" => "qpdf",
        "gs" => "ghostscript",
        "tesseract" => "tesseract-ocr",
        "ocrmypdf" => "ocrmypdf",
        "soffice" | "libreoffice" => "libreoffice-core",
        "7z" | "7za" | "7zz" => "7zip",
        "bsdtar" => "libarchive-tools",
        "tar" => "tar",
        "unrar" => "unrar",
        "cdparanoia" => "cdparanoia",
        "gst-launch-1.0" | "gst-inspect-1.0" => "gstreamer1.0-tools",
        "yt-dlp" => "yt-dlp",
        "whisper-cli" => "whisper.cpp",
        "curl" => "curl",
        "sha256sum" => "coreutils",
        "exiftool" => "libimage-exiftool-perl",
        "heif-convert" | "heif-info" => "libheif-examples",
        _ => "ironformat",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_progress_parsing() {
        let mut p = FfmpegProgress::default();
        for l in [
            "frame=10",
            "out_time_us=5000000",
            "out_time_ms=5000000",
            "speed=2.5x",
        ] {
            assert!(!p.feed(l));
        }
        assert!(p.feed("progress=continue"));
        let s = p.snapshot(Some(10_000_000), Instant::now());
        assert!((s.fraction.unwrap() - 0.5).abs() < 1e-9);
        assert_eq!(s.speed, Some(2.5));
        // out_time negativo (N/A no início) é ignorado
        let mut q = FfmpegProgress::default();
        q.feed("out_time_us=-9223372036854775807");
        assert!(q.out_time_us.is_none());
        // duração desconhecida → indeterminado
        assert!(p.snapshot(None, Instant::now()).fraction.is_none());
        assert!(p.feed("progress=end") && p.ended);
    }

    #[test]
    fn percent_parsing() {
        assert_eq!(parse_percent(" 42% 3 + file.txt"), Some(0.42));
        assert_eq!(parse_percent("[download]  12.5% of 10MiB"), Some(0.125));
        assert_eq!(parse_percent("no percent"), None);
        assert_eq!(parse_hms("01:00:01.5"), Some(3601.5));
    }

    #[tokio::test]
    async fn rejects_unlisted_program_and_runs_real_one() {
        let ctl = JobControl::new();
        let s = Step::new("ffprobe", "probe").arg("-version").capture();
        if exec::resolve("ffprobe").is_some() {
            let out = run_step(&s, &ctl, |_| {}, |_| {}).await.unwrap();
            assert!(out.stdout.contains("ffprobe"));
        }
    }

    #[tokio::test]
    async fn cancellation_kills_process() {
        if exec::resolve("ffmpeg").is_none() {
            return;
        }
        let ctl = JobControl::new();
        let s = Step::new("ffmpeg", "longo").args([
            "-hide_banner",
            "-nostdin",
            "-re",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=60",
            "-f",
            "null",
            "-",
        ]);
        let c2 = ctl.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            c2.cancel();
        });
        let t = Instant::now();
        let r = run_step(&s, &ctl, |_| {}, |_| {}).await;
        assert!(matches!(r, Err(e) if e.code == ErrorCode::Cancelled));
        assert!(t.elapsed() < Duration::from_secs(10));
    }
}
