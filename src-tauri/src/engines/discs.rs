//! Discos: CD de áudio (cdparanoia) e DVD-Video não criptografado (pasta VIDEO_TS).
//! Nenhuma ferramenta de contorno de DRM/CSS/AACS é usada ou instalada.
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use super::context::ExecContext;
use super::ffmpeg::{self, audio, video};
use super::process::{run_step, JobControl, Step};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::ops::*;
use crate::security::paths::arg_path;

#[derive(Debug, Clone, Serialize)]
pub struct DriveInfo {
    pub device: String,
    pub readable: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct CdTrack {
    pub number: u32,
    pub seconds: f64,
}

pub fn drives() -> Vec<DriveInfo> {
    crate::engines::capabilities::optical_drives()
        .into_iter()
        .map(|d| {
            let r = std::fs::File::open(&d);
            let (readable, reason) = match r {
                Ok(_) => (true, None),
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                    (false, Some("Sem permissão para ler a unidade (o usuário precisa pertencer ao grupo 'cdrom').".into()))
                }
                Err(e) if e.raw_os_error() == Some(libc::ENOMEDIUM) => (false, Some("Nenhum disco na unidade.".into())),
                Err(e) => (false, Some(e.to_string())),
            };
            DriveInfo { device: d, readable, reason }
        })
        .collect()
}

/// Analisa o TOC do `cdparanoia -Q` (stderr): "  1.    16503 [03:40.03]  ..."
pub fn parse_toc(text: &str) -> Vec<CdTrack> {
    text.lines()
        .filter_map(|l| {
            let t = l.trim_start();
            let (num, rest) = t.split_once('.')?;
            let number: u32 = num.trim().parse().ok()?;
            let sectors: u64 = rest.split_whitespace().next()?.parse().ok()?;
            Some(CdTrack {
                number,
                seconds: sectors as f64 / 75.0,
            })
        })
        .collect()
}

fn validate_device(dev: &str) -> AppResult<String> {
    let ok =
        dev.starts_with("/dev/sr") && dev[7..].chars().all(|c| c.is_ascii_digit()) && dev.len() > 7;
    if !ok {
        return Err(AppError::invalid("Unidade óptica inválida."));
    }
    if !Path::new(dev).exists() {
        return Err(AppError::new(
            ErrorCode::NotFound,
            "Unidade óptica não encontrada.",
        ));
    }
    Ok(dev.to_string())
}

pub async fn cd_toc(dev: &str) -> AppResult<Vec<CdTrack>> {
    let dev = validate_device(dev)?;
    let ctl = JobControl::new();
    let mut s = Step::new("cdparanoia", "TOC")
        .args(["-Q", "-d"])
        .arg(&dev)
        .timeout(Duration::from_secs(60));
    s.ok_codes = vec![1];
    let o = run_step(&s, &ctl, |_| {}, |_| {}).await?;
    let tracks = parse_toc(&o.stderr_tail);
    if tracks.is_empty() {
        return Err(AppError::invalid(
            "Nenhuma faixa de áudio encontrada (disco ausente, de dados ou protegido).",
        ));
    }
    Ok(tracks)
}

pub async fn cd_rip(ctx: &ExecContext, r: &CdRip) -> AppResult<()> {
    let dev = validate_device(&r.device)?;
    let toc = cd_toc(&dev).await?;
    let tracks: Vec<u32> = if r.tracks.is_empty() {
        toc.iter().map(|t| t.number).collect()
    } else {
        r.tracks.clone()
    };
    let dir = ctx.final_dir_for(None, "audio")?;
    let album = r
        .album
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "CD de áudio".into());
    let Some(out) = ctx.reserve_output(&dir, &album, "", true)? else {
        return Ok(());
    };
    let scratch = ctx.scratch_dir()?;
    ctx.set_total_weight(tracks.len() as f64 * 2.0);
    let ac = AudioConvert {
        format: r.format.clone(),
        bitrate_kbps: r.bitrate_kbps,
        ..Default::default()
    };
    let fmt = crate::engines::formats::audio_format(&r.format)
        .ok_or_else(|| AppError::unsupported("Formato inválido"))?;
    for n in tracks {
        if !toc.iter().any(|t| t.number == n) {
            return Err(AppError::invalid(format!("Faixa {n} não existe no disco.")));
        }
        let wav = scratch.join(format!("track{n:02}.wav"));
        ctx.run(
            Step::new("cdparanoia", format!("Lendo faixa {n}"))
                .arg("-d")
                .arg(&dev)
                .arg("-w")
                .arg(n.to_string())
                .arg(&wav)
                .timeout(Duration::from_secs(3600)),
        )
        .await?;
        let dest = out.temp.join(format!(
            "{n:02} - Faixa {n}.{}",
            if fmt.ext == "alac" { "m4a" } else { fmt.ext }
        ));
        let mut a = ffmpeg::base_args();
        a.extend(ffmpeg::input_args(&wav));
        a.extend(audio::codec_args(ctx, fmt, &ac)?);
        a.extend(ffmpeg::os(&[
            "-metadata",
            &format!("track={n}"),
            "-metadata",
            &format!("album={album}"),
        ]));
        if let Some(ar) = r.artist.as_deref().filter(|s| !s.is_empty()) {
            a.extend(ffmpeg::os(&["-metadata", &format!("artist={ar}")]));
        }
        a.extend(ffmpeg::os(&["-f", fmt.muxer]));
        a.push(arg_path(&dest).into());
        ctx.run(ffmpeg::ff_step(
            format!("Codificando faixa {n}"),
            a,
            toc.iter().find(|t| t.number == n).map(|t| t.seconds),
        ))
        .await?;
        let _ = std::fs::remove_file(&wav);
    }
    ctx.note(
        "Extração com correção de erros do cdparanoia. Use somente discos próprios ou autorizados.",
    );
    Ok(())
}

/// Lista os VOBs de um title set numa pasta VIDEO_TS (ou na pasta pai).
pub fn vobs(folder: &Path, title_set: u32) -> AppResult<Vec<PathBuf>> {
    let vts = if folder.join("VIDEO_TS").is_dir() {
        folder.join("VIDEO_TS")
    } else {
        folder.to_path_buf()
    };
    let prefix = format!("VTS_{title_set:02}_");
    let mut v: Vec<PathBuf> = std::fs::read_dir(&vts)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                let u = n.to_uppercase();
                u.starts_with(&prefix) && u.ends_with(".VOB") && !u.ends_with("_0.VOB")
            })
        })
        .collect();
    v.sort();
    if v.is_empty() {
        return Err(AppError::invalid(format!(
            "Nenhum VOB do título {title_set} encontrado na pasta VIDEO_TS."
        )));
    }
    Ok(v)
}

/// Title sets disponíveis (número, tamanho total).
pub fn title_sets(folder: &Path) -> Vec<(u32, u64)> {
    (1..=99)
        .filter_map(|n| {
            vobs(folder, n).ok().map(|v| {
                (
                    n,
                    v.iter()
                        .filter_map(|p| std::fs::metadata(p).ok())
                        .map(|m| m.len())
                        .sum(),
                )
            })
        })
        .collect()
}

pub async fn dvd_convert(ctx: &ExecContext, folder: &Path, d: &DvdConvert) -> AppResult<()> {
    let files = vobs(folder, d.title_set.max(1))?;
    let scratch = ctx.scratch_dir()?;
    let list = scratch.join("dvd.txt");
    let mut body = String::from("ffconcat version 1.0\n");
    for f in &files {
        body.push_str(&crate::security::escape::concat_line(f));
    }
    std::fs::write(&list, body)?;
    let (mut info, _) = ffmpeg::probe::probe(&files[0]).await?;
    let mut total = 0.0;
    for f in &files {
        if let Ok((i, _)) = ffmpeg::probe::probe(f).await {
            total += i.duration.unwrap_or(0.0);
        }
    }
    if total > 0.0 {
        info.duration = Some(total);
    }
    let name = folder
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "DVD".into());
    let c = crate::engines::formats::container(&d.convert.container)
        .ok_or_else(|| AppError::unsupported("Contêiner inválido"))?;
    let dir = ctx.final_dir_for(Some(folder), "video")?;
    let Some(out) = ctx.reserve_output(
        &dir,
        &format!("{name} - título {}", d.title_set),
        c.ext,
        false,
    )?
    else {
        return Ok(());
    };
    let mut inputs: Vec<std::ffi::OsString> = ffmpeg::os(&[
        "-f",
        "concat",
        "-safe",
        "0",
        "-protocol_whitelist",
        "file,pipe",
        "-i",
    ]);
    inputs.push(arg_path(&list).into());
    let mut spec = d.convert.clone();
    if spec.video_codec == "auto" && spec.quality.is_none() {
        spec.quality = Some(70);
    }
    video::convert_with_inputs(ctx, inputs, &info, &spec, &out.temp).await?;
    ffmpeg::validate_media(ctx, &out.temp, true, false, None).await?;
    ctx.note("DVD não criptografado convertido a partir da pasta VIDEO_TS. Discos com CSS não são suportados.");
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn toc() {
        let t = "Table of contents (audio tracks only):\ntrack        length               begin        copy pre ch\n===========================================================\n  1.    16503 [03:40.03]        0 [00:00.00]    no   no  2\n  2.    20000 [04:26.50]    16503 [03:40.03]    no   no  2\nTOTAL   36503 [08:06.53]    (audio only)\n";
        let v = super::parse_toc(t);
        assert_eq!(v.len(), 2);
        assert!((v[0].seconds - 220.04).abs() < 0.01);
    }
    #[test]
    fn device_validation() {
        assert!(super::validate_device("/dev/sda").is_err());
        assert!(super::validate_device("/dev/sr0;rm").is_err());
    }
}
