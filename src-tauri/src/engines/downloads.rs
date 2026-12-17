//! Download de conteúdo autorizado com yt-dlp instalado localmente.
//! Sem cookies do navegador, sem credenciais, sem contorno de DRM/paywall;
//! configuração do usuário ignorada (--ignore-config) para impedir --exec.
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use super::context::ExecContext;
use super::process::{run_step, JobControl, ProgressKind, Step};
use crate::domain::error::{AppError, AppResult};
use crate::domain::ops::Download;

#[derive(Debug, Clone, Serialize, Default)]
pub struct RemoteFormat {
    pub id: String,
    pub ext: String,
    pub resolution: Option<String>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub filesize: Option<u64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct RemoteInfo {
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    pub webpage_url: String,
    pub is_playlist: bool,
    pub entries: u32,
    pub formats: Vec<RemoteFormat>,
    pub subtitles: Vec<String>,
}

/// Aceita somente URLs http(s) sem credenciais, espaços ou controles.
pub fn validate_url(u: &str) -> AppResult<String> {
    let u = u.trim();
    if u.len() > 2048 || u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AppError::invalid("URL inválida."));
    }
    let rest = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
        .ok_or_else(|| AppError::invalid("Use um endereço que comece com http:// ou https://"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.contains('@') {
        return Err(AppError::invalid("URLs com usuário/senha não são aceitas."));
    }
    Ok(u.to_string())
}

fn base() -> Step {
    Step::new("yt-dlp", "yt-dlp").args([
        "--ignore-config",
        "--no-color",
        "--no-cookies",
        "--no-cookies-from-browser",
        "--no-exec",
        "--no-batch-file",
        "--no-mtime",
    ])
}

/// Data da versão do yt-dlp (AAAA.MM.DD) → número AAAAMMDD.
fn version_num(v: &str) -> Option<u32> {
    let mut it = v.trim().split(['.', '-']).map(|x| x.parse::<u32>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    Some(y * 10000 + m * 100 + d)
}

/// `--js-runtimes` existe a partir do yt-dlp 2025.11.12.
const JS_RUNTIMES_SINCE: u32 = 20251112;

async fn ytdlp_version() -> Option<u32> {
    let ctl = JobControl::new();
    let s = Step::new("yt-dlp", "yt-dlp")
        .arg("--version")
        .capture()
        .timeout(Duration::from_secs(30));
    run_step(&s, &ctl, |_| {}, |_| {})
        .await
        .ok()
        .and_then(|o| version_num(&o.stdout))
}

fn executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Interpretador JavaScript para o yt-dlp resolver os desafios do YouTube
/// (sem ele o YouTube corta o download com HTTP 403). Procura deno, node, bun e
/// quickjs no sistema, no PATH e nas instalações comuns do usuário (nvm, volta,
/// deno, bun) — um app aberto pelo menu não herda o PATH do terminal.
pub fn js_runtime() -> Option<(&'static str, PathBuf)> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute());
    let mut dirs: Vec<PathBuf> = ["/usr/bin", "/usr/local/bin", "/bin", "/snap/bin"]
        .iter()
        .map(PathBuf::from)
        .collect();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path).filter(|d| d.is_absolute()));
    }
    if let Some(h) = &home {
        for d in [".deno/bin", ".bun/bin", ".volta/bin", ".local/bin"] {
            dirs.push(h.join(d));
        }
        // nvm: a versão mais nova instalada.
        if let Ok(rd) = std::fs::read_dir(h.join(".nvm/versions/node")) {
            let mut vs: Vec<(Vec<u32>, PathBuf)> = rd
                .flatten()
                .filter_map(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    let v: Vec<u32> = n
                        .trim_start_matches('v')
                        .split('.')
                        .filter_map(|x| x.parse().ok())
                        .collect();
                    (v.len() == 3).then(|| (v, e.path().join("bin")))
                })
                .collect();
            vs.sort();
            dirs.extend(vs.into_iter().rev().map(|(_, p)| p));
        }
    }
    for (rt, bin) in [
        ("deno", "deno"),
        ("node", "node"),
        ("bun", "bun"),
        ("quickjs", "qjs"),
    ] {
        if let Some(p) = dirs.iter().map(|d| d.join(bin)).find(|p| executable(p)) {
            return Some((rt, p));
        }
    }
    None
}

/// Argumentos que dependem da versão do yt-dlp e do ambiente.
async fn env_args() -> Vec<std::ffi::OsString> {
    let mut a = vec![];
    if ytdlp_version()
        .await
        .is_some_and(|v| v >= JS_RUNTIMES_SINCE)
    {
        if let Some((rt, p)) = js_runtime() {
            let mut s = std::ffi::OsString::from(format!("{rt}:"));
            s.push(p.as_os_str());
            a.push("--js-runtimes".into());
            a.push(s);
        }
    }
    a
}

/// Mensagem útil quando o site recusa o download.
fn explain(e: AppError) -> AppError {
    let text = format!("{} {}", e.message, e.hint.clone().unwrap_or_default());
    if text.contains("403")
        || text.contains("n challenge")
        || text.contains("Requested format is not available")
    {
        let js = if js_runtime().is_none() {
            " e instale um interpretador JavaScript (sudo apt install nodejs)"
        } else {
            ""
        };
        return AppError::engine("O site recusou o download (HTTP 403).").with_hint(format!(
            "Isso costuma acontecer com o yt-dlp desatualizado do sistema. Instale a versão atual no seu usuário: pipx install \"yt-dlp[default]\"{js}. Depois reabra o IronFormat."
        ));
    }
    e
}

pub async fn info(url: &str) -> AppResult<RemoteInfo> {
    let url = validate_url(url)?;
    let ctl = JobControl::new();
    let s = base()
        .args(env_args().await)
        .args(["--flat-playlist", "-J", "--"])
        .arg(&url)
        .capture()
        .timeout(Duration::from_secs(90));
    let o = run_step(&s, &ctl, |_| {}, |_| {}).await.map_err(|e| {
        AppError::engine("Não foi possível obter informações do endereço.")
            .with_hint(format!("{} — o site pode não ser suportado, exigir login ou ter mudado. Atualize o yt-dlp pelo sistema.", e.hint.unwrap_or_default().lines().last().unwrap_or("")))
    })?;
    let v: serde_json::Value = serde_json::from_str(&o.stdout)?;
    let is_playlist = v["_type"].as_str() == Some("playlist");
    let mut info = RemoteInfo {
        title: v["title"].as_str().unwrap_or("").into(),
        uploader: v["uploader"].as_str().map(String::from),
        duration: v["duration"].as_f64(),
        webpage_url: v["webpage_url"].as_str().unwrap_or(&url).into(),
        is_playlist,
        entries: v["entries"].as_array().map(|a| a.len() as u32).unwrap_or(0),
        subtitles: v["subtitles"]
            .as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default(),
        formats: vec![],
    };
    for f in v["formats"].as_array().into_iter().flatten() {
        if f["has_drm"].as_bool() == Some(true) {
            continue;
        }
        info.formats.push(RemoteFormat {
            id: f["format_id"].as_str().unwrap_or("").into(),
            ext: f["ext"].as_str().unwrap_or("").into(),
            resolution: f["resolution"].as_str().map(String::from),
            vcodec: f["vcodec"]
                .as_str()
                .filter(|s| *s != "none")
                .map(String::from),
            acodec: f["acodec"]
                .as_str()
                .filter(|s| *s != "none")
                .map(String::from),
            filesize: f["filesize"].as_u64().or(f["filesize_approx"].as_u64()),
            note: f["format_note"].as_str().map(String::from),
        });
    }
    Ok(info)
}

pub async fn download(ctx: &ExecContext, d: &Download) -> AppResult<()> {
    if !ctx.settings.downloads_enabled {
        return Err(AppError::invalid("O módulo de downloads está desativado.")
            .with_hint("Ative em Configurações → Downloads."));
    }
    let url = validate_url(&d.url)?;
    let dir = ctx.final_dir_for(None, "video")?;
    let Some(out) = ctx.reserve_output(&dir, "Downloads IronFormat", "", true)? else {
        return Ok(());
    };
    let mut s = base().args([
        "--newline",
        "--progress",
        "--restrict-filenames",
        "--windows-filenames",
        "--no-overwrites",
        "--no-part",
    ]);
    s = s.args(env_args().await);
    s = s
        .arg("--paths")
        .arg(&out.temp)
        .arg("-o")
        .arg("%(title).120B [%(id)s].%(ext)s");
    if let Some(ff) =
        crate::security::exec::resolve("ffmpeg").and_then(|p| p.parent().map(|x| x.to_path_buf()))
    {
        s = s.arg("--ffmpeg-location").arg(ff);
    }
    let fmt_ok = |f: &str| {
        !f.is_empty()
            && f.len() < 100
            && f.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-_/[]<>=.*".contains(c))
    };
    match d.format.as_str() {
        "audio" => {
            let af = d.audio_format.clone().unwrap_or_else(|| "mp3".into());
            if !["mp3", "m4a", "opus", "flac", "wav", "ogg"].contains(&af.as_str()) {
                return Err(AppError::invalid("Formato de áudio inválido."));
            }
            s = s
                .args(["-f", "bestaudio/best", "-x", "--audio-format"])
                .arg(af);
        }
        "best" => s = s.args(["-f", "bv*+ba/b"]),
        f if fmt_ok(f) => s = s.arg("-f").arg(f),
        _ => return Err(AppError::invalid("Formato inválido.")),
    }
    if d.subtitles {
        s = s.args([
            "--write-subs",
            "--sub-langs",
            "pt.*,en.*",
            "--convert-subs",
            "srt",
        ]);
    }
    if d.playlist {
        let lim = d.playlist_limit.unwrap_or(20).clamp(1, 500);
        s = s
            .arg("--yes-playlist")
            .arg("--playlist-end")
            .arg(lim.to_string());
    } else {
        s = s.arg("--no-playlist");
    }
    if let Some(r) = d.rate_limit_kbps.filter(|r| *r > 0) {
        s = s.arg("--limit-rate").arg(format!("{r}K"));
    }
    s = s
        .arg("--")
        .arg(&url)
        .progress(ProgressKind::Percent)
        .timeout(Duration::from_secs(12 * 3600));
    s.label = "Baixando".into();
    ctx.set_total_weight(1.0);
    ctx.run(s).await.map_err(explain)?;
    if std::fs::read_dir(&out.temp)?.next().is_none() {
        return Err(AppError::engine("Nada foi baixado."));
    }
    ctx.note("Download concluído. A compatibilidade com sites pode mudar a qualquer momento.");
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn ytdlp_version_and_403_hint() {
        assert_eq!(super::version_num("2026.03.17\n"), Some(20260317));
        assert_eq!(super::version_num("2025.11.12.232229"), Some(20251112));
        assert_eq!(super::version_num("nightly"), None);
        assert!(super::version_num("2026.03.17").unwrap() >= super::JS_RUNTIMES_SINCE);
        let e = super::explain(
            crate::domain::error::AppError::engine("Baixando falhou (código 1)")
                .with_hint("ERROR: unable to download video data: HTTP Error 403: Forbidden"),
        );
        assert!(e.message.contains("403") && e.hint.unwrap().contains("pipx install"));
        let other = super::explain(
            crate::domain::error::AppError::engine("x").with_hint("Unsupported URL"),
        );
        assert_eq!(other.message, "x");
    }

    use super::validate_url;
    #[test]
    fn urls() {
        assert!(validate_url("https://example.com/v?id=1").is_ok());
        assert!(validate_url("file:///etc/passwd").is_err());
        assert!(validate_url("https://user:pw@example.com/").is_err());
        assert!(validate_url("https://a.com/x --exec rm").is_err());
        assert!(validate_url("--exec").is_err());
    }
}
