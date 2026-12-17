//! Operações de áudio.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::encoders;
use super::probe::{self, MediaInfo};
use super::{atempo_chain, base_args, ext_of, ff_step, file_stem, input_args, os, validate_media};
use crate::domain::error::{AppError, AppResult};
use crate::domain::ops::*;
use crate::engines::context::ExecContext;
use crate::engines::formats::{self, AudioFormat};
use crate::security::paths::{arg_path, validate_input_file};

fn format_or_err(ctx: &ExecContext, ext: &str) -> AppResult<&'static AudioFormat> {
    let f = formats::audio_format(ext)
        .ok_or_else(|| AppError::unsupported(format!("Formato de áudio desconhecido: {ext}")))?;
    if let Some(s) = ctx.caps.audio_formats.iter().find(|x| x.id == f.ext) {
        if !s.writable {
            return Err(
                AppError::unsupported(format!("Saída {} indisponível.", f.label))
                    .with_hint(s.reason.clone().unwrap_or_default()),
            );
        }
    }
    Ok(f)
}

/// Filtros de áudio a partir das opções.
pub fn audio_filters(a: &AudioConvert, duration: Option<f64>) -> Vec<String> {
    let mut f = Vec::new();
    if a.remove_silence {
        f.push("silenceremove=start_periods=1:start_threshold=-50dB:stop_periods=-1:stop_duration=1:stop_threshold=-50dB".into());
    }
    if a.denoise {
        f.push("afftdn=nf=-25".into());
    }
    if let Some((bass, mid, treble)) = a.eq {
        if bass != 0.0 {
            f.push(format!("bass=g={:.1}", bass.clamp(-20.0, 20.0)));
        }
        if mid != 0.0 {
            f.push(format!(
                "equalizer=f=1000:t=q:w=1:g={:.1}",
                mid.clamp(-20.0, 20.0)
            ));
        }
        if treble != 0.0 {
            f.push(format!("treble=g={:.1}", treble.clamp(-20.0, 20.0)));
        }
    }
    if a.compressor {
        f.push("acompressor=threshold=-18dB:ratio=3:attack=20:release=250".into());
    }
    if let Some(db) = a.volume_db {
        f.push(format!("volume={:.2}dB", db.clamp(-60.0, 40.0)));
    }
    let speed = if a.speed > 0.0 { a.speed } else { 1.0 };
    f.extend(atempo_chain(speed));
    if a.normalize {
        f.push(format!(
            "loudnorm=I={:.1}:TP={:.1}:LRA=11",
            a.target_lufs.clamp(-70.0, -5.0),
            a.true_peak.clamp(-9.0, 0.0)
        ));
    }
    let out_dur = duration.map(|d| d / speed);
    if let Some(fi) = a.fade_in {
        f.push(format!("afade=t=in:st=0:d={fi}"));
    }
    if let (Some(fo), Some(d)) = (a.fade_out, out_dur) {
        f.push(format!("afade=t=out:st={:.3}:d={fo}", (d - fo).max(0.0)));
    }
    f
}

/// Argumentos de codec para um formato de saída.
pub fn codec_args(
    ctx: &ExecContext,
    fmt: &AudioFormat,
    a: &AudioConvert,
) -> AppResult<Vec<OsString>> {
    let mut v: Vec<OsString> = vec![];
    let codec = match (fmt.codec, a.bit_depth) {
        ("pcm_s16le", Some(24)) => "pcm_s24le",
        ("pcm_s16le", Some(32)) => "pcm_s32le",
        ("pcm_s16be", Some(24)) => "pcm_s24be",
        (c, _) => c,
    };
    let enc = if codec.starts_with("pcm_") {
        codec.to_string()
    } else {
        encoders::audio_encoder(&ctx.caps, codec)?
    };
    v.extend(os(&["-c:a", &enc]));
    if !fmt.lossless {
        match (a.vbr_quality, fmt.codec) {
            (Some(q), "mp3") => v.extend(os(&["-q:a", &(9 - q.min(9)).to_string()])),
            (Some(q), "vorbis") => v.extend(os(&["-q:a", &q.min(10).to_string()])),
            _ => {
                let br = a
                    .bitrate_kbps
                    .or(fmt.default_bitrate)
                    .unwrap_or(192)
                    .clamp(6, 1536);
                v.extend(os(&["-b:a", &format!("{br}k")]));
            }
        }
    }
    if fmt.codec == "flac" {
        v.extend(os(&["-compression_level", "8"]));
        if a.bit_depth == Some(24) {
            v.extend(os(&["-sample_fmt", "s32"]));
        } else if a.bit_depth == Some(16) {
            v.extend(os(&["-sample_fmt", "s16"]));
        }
    }
    let rate = a.sample_rate.map(|r| r.clamp(8000, 192_000));
    if let Some(r) = rate {
        if !fmt.rates.is_empty() && !fmt.rates.contains(&r) {
            return Err(AppError::invalid(format!(
                "{} não aceita {r} Hz. Aceitas: {}",
                fmt.label,
                fmt.rates
                    .iter()
                    .map(|x| x.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        v.extend(os(&["-ar", &r.to_string()]));
    } else if fmt.ext == "amr" {
        v.extend(os(&["-ar", "8000", "-ac", "1"]));
    }
    if let Some(ch) = a.channels {
        v.extend(os(&["-ac", &ch.clamp(1, 8).to_string()]));
    }
    Ok(v)
}

async fn convert_inner(
    ctx: &ExecContext,
    input: &Path,
    info: &MediaInfo,
    a: &AudioConvert,
    label: &str,
) -> AppResult<()> {
    if info.audio().is_none() {
        return Err(AppError::invalid("Este arquivo não contém áudio."));
    }
    let fmt = format_or_err(ctx, &a.format)?;
    let out_ext = if fmt.ext == "alac" { "m4a" } else { fmt.ext };
    let Some(out) = ctx.output_for(input, "audio", out_ext)? else {
        return Ok(());
    };
    let mut args = base_args();
    args.extend(input_args(input));
    let track = a.track.unwrap_or(0);
    if info.audio_streams().count() <= track as usize {
        return Err(AppError::invalid(format!(
            "A faixa de áudio {} não existe.",
            track + 1
        )));
    }
    args.extend(os(&["-map", &format!("0:a:{track}"), "-vn", "-sn", "-dn"]));
    if a.strip_metadata {
        args.extend(os(&["-map_metadata", "-1", "-fflags", "+bitexact"]));
    }
    let af = audio_filters(a, info.duration);
    if !af.is_empty() {
        args.extend(os(&["-af", &af.join(",")]));
    }
    args.extend(codec_args(ctx, fmt, a)?);
    if fmt.ext == "mp3" {
        args.extend(os(&["-id3v2_version", "3"]));
    }
    args.extend(os(&["-f", fmt.muxer]));
    args.push(arg_path(&out.temp).into());
    let speed = if a.speed > 0.0 { a.speed } else { 1.0 };
    let dur = info.duration.map(|d| d / speed);
    ctx.set_total_weight(1.0);
    ctx.run(ff_step(label, args, dur)).await?;
    validate_media(
        ctx,
        &out.temp,
        false,
        true,
        if a.remove_silence { None } else { dur },
    )
    .await?;
    if a.normalize {
        ctx.note(format!(
            "Loudness normalizado para {:.1} LUFS (passagem única; valor final aproximado).",
            a.target_lufs
        ));
    }
    Ok(())
}

pub async fn convert(ctx: &ExecContext, input: &Path, a: &AudioConvert) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    convert_inner(ctx, input, &info, a, "Convertendo áudio").await
}

pub async fn extract_from_video(
    ctx: &ExecContext,
    input: &Path,
    a: &AudioConvert,
) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    convert_inner(ctx, input, &info, a, "Extraindo áudio").await
}

pub async fn merge(ctx: &ExecContext, inputs: &[PathBuf], m: &Merge) -> AppResult<()> {
    if inputs.len() < 2 {
        return Err(AppError::invalid(
            "Selecione pelo menos dois arquivos de áudio.",
        ));
    }
    let ext = if m.container.is_empty() || formats::container(&m.container).is_some() {
        ext_of(&inputs[0])
    } else {
        m.container.clone()
    };
    let fmt = format_or_err(ctx, &ext).or_else(|_| format_or_err(ctx, "m4a"))?;
    let mut total = 0.0;
    for i in inputs {
        let (info, _) = probe::probe(i).await?;
        if info.audio().is_none() {
            return Err(AppError::invalid(format!(
                "{} não contém áudio.",
                i.display()
            )));
        }
        total += info.duration.unwrap_or(0.0);
    }
    let dir = ctx.final_dir_for(Some(&inputs[0]), "audio")?;
    let out_ext = if fmt.ext == "alac" { "m4a" } else { fmt.ext };
    let Some(out) = ctx.reserve_output(
        &dir,
        &format!("{} (unido)", file_stem(&inputs[0])),
        out_ext,
        false,
    )?
    else {
        return Ok(());
    };
    let mut a = base_args();
    for i in inputs {
        a.extend(input_args(i));
    }
    let mut fc = String::new();
    let mut cat = String::new();
    for i in 0..inputs.len() {
        let norm = if m.normalize_loudness {
            ",loudnorm=I=-16:TP=-1.5"
        } else {
            ""
        };
        fc.push_str(&format!(
            "[{i}:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo{norm}[a{i}];"
        ));
        cat.push_str(&format!("[a{i}]"));
    }
    fc.push_str(&format!("{cat}concat=n={}:v=0:a=1[aout]", inputs.len()));
    a.extend(os(&["-filter_complex", &fc, "-map", "[aout]"]));
    a.extend(codec_args(
        ctx,
        fmt,
        &AudioConvert {
            format: fmt.ext.into(),
            ..Default::default()
        },
    )?);
    a.extend(os(&["-f", fmt.muxer]));
    a.push(arg_path(&out.temp).into());
    ctx.set_total_weight(1.0);
    ctx.run(ff_step("Unindo áudio", a, Some(total))).await?;
    validate_media(ctx, &out.temp, false, true, Some(total)).await?;
    Ok(())
}

pub async fn tags(ctx: &ExecContext, input: &Path, t: &AudioTags) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    let ext = ext_of(input);
    let fmt = formats::audio_format(&ext).ok_or_else(|| {
        AppError::unsupported("Edição de tags disponível para MP3, M4A, FLAC, OGG, Opus e WMA.")
    })?;
    let Some(out) = ctx.output_for(input, "audio", &ext)? else {
        return Ok(());
    };
    let mut a = base_args();
    a.extend(input_args(input));
    let cover = t
        .cover_path
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(validate_input_file)
        .transpose()?;
    if let Some(c) = &cover {
        a.extend(input_args(c));
    }
    a.extend(os(&["-map", "0:a"]));
    if cover.is_some() {
        if !matches!(fmt.ext, "mp3" | "m4a" | "flac") {
            return Err(AppError::unsupported(
                "Capa embutida suportada em MP3, M4A e FLAC.",
            ));
        }
        a.extend(os(&[
            "-map",
            "1:0",
            "-c:v",
            if fmt.ext == "flac" { "png" } else { "mjpeg" },
            "-disposition:v",
            "attached_pic",
            "-metadata:s:v",
            "title=Album cover",
            "-metadata:s:v",
            "comment=Cover (front)",
        ]));
    } else if !t.strip_all {
        a.extend(os(&["-map", "0:v?", "-c:v", "copy"]));
    }
    a.extend(os(&["-c:a", "copy"]));
    if t.strip_all {
        a.extend(os(&["-map_metadata", "-1"]));
    }
    for (k, v) in [
        ("title", &t.title),
        ("artist", &t.artist),
        ("album", &t.album),
        ("date", &t.year),
        ("genre", &t.genre),
        ("track", &t.track),
        ("comment", &t.comment),
    ] {
        if let Some(v) = v {
            let v: String = v.chars().filter(|c| !c.is_control()).take(500).collect();
            a.extend(os(&["-metadata", &format!("{k}={v}")]));
        }
    }
    if fmt.ext == "mp3" {
        a.extend(os(&["-id3v2_version", "3"]));
    }
    a.extend(os(&["-f", fmt.muxer]));
    a.push(arg_path(&out.temp).into());
    ctx.set_total_weight(1.0);
    ctx.run(ff_step("Gravando tags", a, info.duration)).await?;
    validate_media(ctx, &out.temp, false, true, None).await?;
    Ok(())
}

/// Imagem PNG da forma de onda real (para prévia).
pub fn waveform_args(input: &Path, out: &Path, width: u32, height: u32) -> Vec<OsString> {
    let mut a: Vec<OsString> = os(&["-hide_banner", "-nostdin", "-y", "-v", "error"]);
    a.extend(input_args(input));
    a.extend(os(&[
        "-filter_complex",
        &format!("[0:a:0]aformat=channel_layouts=mono,showwavespic=s={width}x{height}:colors=0x22D3EE:scale=sqrt"),
        "-frames:v", "1", "-f", "image2", "-c:v", "png",
    ]));
    a.push(arg_path(out).into());
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_order() {
        let a = AudioConvert {
            normalize: true,
            speed: 1.5,
            fade_out: Some(2.0),
            volume_db: Some(3.0),
            ..Default::default()
        };
        let f = audio_filters(&a, Some(30.0));
        assert!(f.iter().any(|x| x.starts_with("loudnorm=I=-16.0")));
        assert!(f.iter().any(|x| x.starts_with("atempo=1.5")));
        assert!(f.last().unwrap().contains("st=18.000"));
    }
}
