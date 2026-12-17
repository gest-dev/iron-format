//! Motor FFmpeg: utilitários comuns, validação de saídas e despacho das operações.
pub mod audio;
pub mod encoders;
pub mod probe;
pub mod video;

use std::ffi::OsString;
use std::path::Path;

use crate::domain::error::{AppError, AppResult};
use crate::engines::context::ExecContext;
use crate::engines::process::{ProgressKind, Step};
use crate::security::paths::arg_path;
use probe::MediaInfo;

/// Argumentos globais: sem stdin interativo, nunca sobrescreve (-n), progresso estruturado.
pub fn base_args() -> Vec<OsString> {
    [
        "-hide_banner",
        "-nostdin",
        "-n",
        "-v",
        "warning",
        "-progress",
        "pipe:1",
        "-nostats",
    ]
    .iter()
    .map(OsString::from)
    .collect()
}

/// Entrada local: protocolos de rede bloqueados.
pub fn input_args(p: &Path) -> Vec<OsString> {
    vec![
        "-protocol_whitelist".into(),
        "file,pipe".into(),
        "-i".into(),
        arg_path(p).into(),
    ]
}

pub fn ff_step(label: impl Into<String>, args: Vec<OsString>, duration_secs: Option<f64>) -> Step {
    let mut s = Step::new("ffmpeg", label).progress(ProgressKind::Ffmpeg {
        duration_us: duration_secs.map(|d| (d * 1e6) as i64),
    });
    s.args = args;
    s
}

pub fn os(v: &[&str]) -> Vec<OsString> {
    v.iter().map(OsString::from).collect()
}

/// Cadeia de atempo (cada estágio aceita 0.5–2.0).
pub fn atempo_chain(speed: f64) -> Vec<String> {
    let mut out = Vec::new();
    let mut s = speed.clamp(0.0625, 16.0);
    while s > 2.0 {
        out.push("atempo=2.0".to_string());
        s /= 2.0;
    }
    while s < 0.5 {
        out.push("atempo=0.5".to_string());
        s /= 0.5;
    }
    if (s - 1.0).abs() > 1e-6 {
        out.push(format!("atempo={s:.6}"));
    }
    out
}

/// Confere a saída com FFprobe: legível, streams esperados e duração plausível.
pub async fn validate_media(
    ctx: &ExecContext,
    path: &Path,
    expect_video: bool,
    expect_audio: bool,
    expected_duration: Option<f64>,
) -> AppResult<MediaInfo> {
    let (info, _) = probe::probe(path).await.map_err(|e| {
        AppError::engine("O arquivo gerado não pôde ser lido (saída inválida).")
            .with_hint(e.hint.unwrap_or(e.message))
    })?;
    if expect_video && info.video().is_none() {
        return Err(AppError::engine("A saída não contém vídeo."));
    }
    if expect_audio && info.audio().is_none() {
        return Err(AppError::engine("A saída não contém áudio."));
    }
    if let (Some(exp), Some(got)) = (expected_duration, info.duration) {
        if exp > 2.0 && got < exp * 0.85 {
            ctx.note(format!("Duração da saída ({got:.1}s) menor que a esperada ({exp:.1}s): verifique a entrada."));
        }
    }
    Ok(info)
}

pub fn file_stem(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "saida".into())
}

pub fn ext_of(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn atempo() {
        assert_eq!(super::atempo_chain(1.0), Vec::<String>::new());
        let c = super::atempo_chain(4.0);
        assert_eq!(c.len(), 2);
        let prod: f64 = c
            .iter()
            .map(|x| x.trim_start_matches("atempo=").parse::<f64>().unwrap())
            .product();
        assert!((prod - 4.0).abs() < 1e-6);
        assert_eq!(super::atempo_chain(0.25).len(), 2);
    }
}
