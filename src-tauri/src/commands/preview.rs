//! Miniaturas, quadros, forma de onda e prévias antes/depois (sob demanda, com cache limitado).
use std::hash::{Hash, Hasher};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use serde::Serialize;

use crate::domain::error::AppResult;
use crate::domain::ops::{OperationSpec, OutputPolicy, VideoConvert};
use crate::engines::context::{ExecContext, OutputLocks};
use crate::engines::ffmpeg::{self, probe};
use crate::engines::formats::category_of;
use crate::engines::process::{run_step, JobControl, Step};
use crate::platform::xdg;
use crate::security::paths::{arg_path, validate_input_file};

fn cache_key(p: &Path, extra: &str) -> String {
    let m = std::fs::metadata(p).ok();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    p.hash(&mut h);
    m.as_ref().map(|m| (m.mtime(), m.size())).hash(&mut h);
    extra.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn data_url(p: &Path, mime: &str) -> AppResult<String> {
    let b = std::fs::read(p)?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(b)
    ))
}

async fn quick(step: Step) -> AppResult<()> {
    let ctl = JobControl::new();
    run_step(&step.timeout(Duration::from_secs(60)), &ctl, |_| {}, |_| {})
        .await
        .map(|_| ())
}

/// Remove miniaturas antigas acima do limite configurado.
pub fn prune_cache(dir: &Path, max_bytes: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| {
                (
                    m.modified().unwrap_or(std::time::UNIX_EPOCH),
                    m.len(),
                    e.path(),
                )
            })
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, p) in files {
        if total <= max_bytes {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= len;
        }
    }
}

pub async fn thumbnail(path: &str, size: u32, cache_mb: u32) -> AppResult<Option<String>> {
    let p = validate_input_file(path)?;
    let size = size.clamp(32, 640);
    let dir = xdg::thumbnails_dir();
    xdg::ensure_private_dir(&dir)?;
    let out = dir.join(format!("{}.jpg", cache_key(&p, &size.to_string())));
    if out.exists() {
        return data_url(&out, "image/jpeg").map(Some);
    }
    let tmp = dir.join(format!("{}.tmp.jpg", uuid::Uuid::new_v4()));
    let r = match category_of(&p) {
        "video" => {
            let dur = probe::probe(&p)
                .await
                .ok()
                .and_then(|(i, _)| i.duration)
                .unwrap_or(0.0);
            let t = if dur > 4.0 { dur * 0.1 } else { 0.0 };
            let mut a = ffmpeg::os(&[
                "-hide_banner",
                "-nostdin",
                "-v",
                "error",
                "-ss",
                &format!("{t:.2}"),
            ]);
            a.extend(ffmpeg::input_args(&p));
            a.extend(ffmpeg::os(&[
                "-map",
                "0:V:0",
                "-frames:v",
                "1",
                "-vf",
                &format!("scale={size}:-2"),
                "-q:v",
                "4",
                "-f",
                "image2",
            ]));
            a.push(tmp.clone().into());
            let mut s = Step::new("ffmpeg", "miniatura");
            s.args = a;
            quick(s).await
        }
        "image" => {
            let scratch = xdg::cache_dir().join("work").join("thumbs");
            xdg::ensure_private_dir(&scratch)?;
            let src =
                crate::engines::images::safe_input(&scratch, &p, std::process::id() as usize)?;
            let mut s = crate::engines::images::im_step("miniatura", &scratch)?;
            s.args = vec![
                format!("{}[0]", src.to_string_lossy()).into(),
                "-auto-orient".into(),
                "-thumbnail".into(),
                format!("{size}x{size}>").into(),
                "-background".into(),
                "#1E293B".into(),
                "-alpha".into(),
                "remove".into(),
                format!("JPEG:{}", tmp.to_string_lossy()).into(),
            ];
            let r = quick(s).await;
            let _ = std::fs::remove_file(&src);
            r
        }
        "pdf" => {
            let base = tmp.with_extension("");
            let r = quick(
                Step::new("pdftoppm", "miniatura")
                    .args([
                        "-f",
                        "1",
                        "-l",
                        "1",
                        "-singlefile",
                        "-jpeg",
                        "-scale-to",
                        &size.to_string(),
                    ])
                    .arg(arg_path(&p))
                    .arg(arg_path(&base)),
            )
            .await;
            if r.is_ok() {
                let _ = std::fs::rename(base.with_extension("jpg"), &tmp);
            }
            r
        }
        "audio" => {
            let mut s = Step::new("ffmpeg", "onda");
            s.args = crate::engines::ffmpeg::audio::waveform_args(
                &p,
                &tmp.with_extension("png"),
                size * 2,
                size / 2,
            );
            let r = quick(s).await;
            if r.is_ok() {
                let png = tmp.with_extension("png");
                let d = data_url(&png, "image/png");
                let _ = std::fs::rename(&png, out.with_extension("png"));
                return d.map(Some);
            }
            r
        }
        _ => return Ok(None),
    };
    if r.is_err() || !tmp.exists() {
        let _ = std::fs::remove_file(&tmp);
        return Ok(None);
    }
    std::fs::rename(&tmp, &out)?;
    prune_cache(&dir, cache_mb as u64 * 1024 * 1024);
    data_url(&out, "image/jpeg").map(Some)
}

/// Quadro aproximado em um instante (para seleção de recorte e marcadores de corte).
pub async fn frame_at(path: &str, time: f64, width: u32) -> AppResult<String> {
    let p = validate_input_file(path)?;
    let dir = xdg::previews_dir();
    xdg::ensure_private_dir(&dir)?;
    let out = dir.join(format!("frame-{}.jpg", uuid::Uuid::new_v4()));
    let mut a = ffmpeg::os(&[
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-ss",
        &format!("{:.3}", time.max(0.0)),
    ]);
    a.extend(ffmpeg::input_args(&p));
    a.extend(ffmpeg::os(&[
        "-map",
        "0:V:0",
        "-frames:v",
        "1",
        "-vf",
        &format!("scale={}:-2", width.clamp(64, 1920)),
        "-q:v",
        "3",
        "-f",
        "image2",
    ]));
    a.push(out.clone().into());
    let mut s = Step::new("ffmpeg", "quadro");
    s.args = a;
    quick(s).await?;
    let d = data_url(&out, "image/jpeg");
    let _ = std::fs::remove_file(&out);
    d
}

pub async fn waveform(path: &str, width: u32, height: u32) -> AppResult<String> {
    let p = validate_input_file(path)?;
    let dir = xdg::previews_dir();
    xdg::ensure_private_dir(&dir)?;
    let out = dir.join(format!(
        "wave-{}.png",
        cache_key(&p, &format!("{width}x{height}"))
    ));
    if !out.exists() {
        let mut s = Step::new("ffmpeg", "onda");
        s.args = crate::engines::ffmpeg::audio::waveform_args(
            &p,
            &out,
            width.clamp(200, 4000),
            height.clamp(40, 600),
        );
        quick(s).await?;
    }
    data_url(&out, "image/png")
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewResult {
    /// Caminho reproduzível no cache de prévias (servido pelo protocolo asset restrito).
    pub path: String,
    pub seconds: f64,
    /// Bytes reais da amostra codificada com as configurações escolhidas (prévia "depois").
    pub sample_bytes: Option<u64>,
    /// Estimativa linear do tamanho final (aproximada).
    pub estimated_total_bytes: Option<u64>,
    pub representative: bool,
    pub note: Option<String>,
}

/// Prévia curta reproduzível. Com `convert`, codifica a amostra com as mesmas opções
/// da conversão real e mede o tamanho resultante (antes/depois).
pub async fn prepare_preview(
    path: &str,
    start: f64,
    seconds: f64,
    convert: Option<VideoConvert>,
    caps: Arc<crate::engines::capabilities::Capabilities>,
    settings: crate::domain::settings::Settings,
) -> AppResult<PreviewResult> {
    let p = validate_input_file(path)?;
    let (info, _) = probe::probe(&p).await?;
    let total = info.duration.unwrap_or(0.0);
    let seconds = seconds
        .clamp(1.0, 30.0)
        .min(if total > 0.0 { total } else { 30.0 });
    let start = if total > 0.0 {
        start.clamp(0.0, (total - seconds).max(0.0))
    } else {
        0.0
    };
    let dir = xdg::previews_dir();
    xdg::ensure_private_dir(&dir)?;
    prune_cache(&dir, 500 * 1024 * 1024);
    let id = uuid::Uuid::new_v4().to_string();
    let mut sample_bytes = None;
    let mut source = p.clone();
    let mut src_start = start;
    let mut note = None;
    if let Some(spec) = convert {
        // Codifica a amostra com as opções reais (encoder, qualidade, escala).
        let ext = crate::engines::formats::container(&spec.container)
            .map(|c| c.ext)
            .unwrap_or("mp4");
        let sample = dir.join(format!("after-{id}.{ext}"));
        let job = crate::persistence::db::new_job(
            OperationSpec::VideoConvert(spec.clone()),
            vec![],
            OutputPolicy::default(),
            "preview".into(),
            0,
            None,
        );
        let ctx = ExecContext::new(
            job,
            caps,
            settings,
            JobControl::new(),
            None,
            Arc::new(OutputLocks::default()),
            Arc::new(|_| {}),
            Arc::new(|_| {}),
        );
        let mut inputs = ffmpeg::os(&[
            "-ss",
            &format!("{start:.3}"),
            "-t",
            &format!("{seconds:.3}"),
        ]);
        inputs.extend(ffmpeg::input_args(&p));
        let mut sinfo = info.clone();
        sinfo.duration = Some(seconds);
        let mut spec2 = spec.clone();
        spec2.two_pass = false;
        ffmpeg::video::convert_with_inputs(&ctx, inputs, &sinfo, &spec2, &sample).await?;
        sample_bytes = std::fs::metadata(&sample).ok().map(|m| m.len());
        source = sample;
        src_start = 0.0;
        if spec.target_size_mb.is_some() {
            note = Some(
                "No modo tamanho alvo, a amostra usa o bitrate calculado para o arquivo inteiro."
                    .into(),
            );
        }
    }
    // Versão reproduzível no WebKit (H.264/AAC em MP4, até 720p).
    let play = dir.join(format!("play-{id}.mp4"));
    let mut a = ffmpeg::os(&[
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-ss",
        &format!("{src_start:.3}"),
        "-t",
        &format!("{seconds:.3}"),
    ]);
    a.extend(ffmpeg::input_args(&source));
    a.extend(ffmpeg::os(&[
        "-map",
        "0:V:0?",
        "-map",
        "0:a:0?",
        "-vf",
        "scale='min(1280,iw)':-2,format=yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-crf",
        "18",
        "-c:a",
        "aac",
        "-b:a",
        "160k",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
    ]));
    a.push(play.clone().into());
    let mut s = Step::new("ffmpeg", "prévia");
    s.args = a;
    quick(s).await?;
    let representative = total <= 0.0 || seconds >= total * 0.5;
    let estimated_total_bytes =
        sample_bytes.and_then(|b| (total > 0.0).then(|| (b as f64 * total / seconds) as u64));
    if !representative && note.is_none() {
        note = Some(format!("Amostra de {seconds:.0} s de {total:.0} s: cenas diferentes podem variar em qualidade e tamanho."));
    }
    Ok(PreviewResult {
        path: play.to_string_lossy().to_string(),
        seconds,
        sample_bytes,
        estimated_total_bytes,
        representative,
        note,
    })
}

pub fn cache_size() -> u64 {
    crate::jobs::dir_size(&xdg::cache_dir())
}

/// Limpa somente o cache do IronFormat (miniaturas, prévias, trabalho). Nunca originais.
pub fn clear_cache() -> AppResult<u64> {
    let before = cache_size();
    for d in [
        xdg::thumbnails_dir(),
        xdg::previews_dir(),
        xdg::cache_dir().join("work"),
    ] {
        if d.starts_with(xdg::cache_dir()) && d.exists() {
            std::fs::remove_dir_all(&d)?;
        }
    }
    Ok(before.saturating_sub(cache_size()))
}
