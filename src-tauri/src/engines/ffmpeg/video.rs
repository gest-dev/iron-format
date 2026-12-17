//! Operações de vídeo.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::encoders::{self, VideoEncoder};
use super::probe::{self, MediaInfo};
use super::{atempo_chain, base_args, ext_of, ff_step, file_stem, input_args, os, validate_media};
use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::ops::*;
use crate::engines::context::ExecContext;
use crate::engines::formats::{self, Container};
use crate::security::escape;
use crate::security::paths::arg_path;

fn container_or_err(ext: &str) -> AppResult<&'static Container> {
    formats::container(ext)
        .ok_or_else(|| AppError::unsupported(format!("Contêiner de saída não suportado: {ext}")))
}

/// Contêiner de saída padrão para uma entrada (mesmo formato, se gravável; senão MP4).
fn same_or_mp4(ctx: &ExecContext, input: &Path) -> &'static Container {
    let e = ext_of(input);
    let e = match e.as_str() {
        "m4v" => "mp4",
        "mpeg" => "mpg",
        "mts" => "m2ts",
        other => other,
    };
    formats::container(e)
        .filter(|c| {
            ctx.caps
                .video_containers
                .iter()
                .any(|v| v.id == c.ext && v.writable)
        })
        .unwrap_or_else(|| formats::container("mp4").unwrap())
}

fn even(v: f64) -> u32 {
    let r = v.round() as u32;
    (r + r % 2).max(2)
}

/// Filtros de escala/proporção a partir das dimensões de origem.
pub fn scale_filters(info: &MediaInfo, spec: &VideoConvert) -> Vec<String> {
    let mut f = Vec::new();
    let Some((sw, sh)) = info.display_size() else {
        return f;
    };
    let (sw, sh) = (sw as f64, sh as f64);
    let aspect = match spec.aspect.as_str() {
        "16:9" => Some(16.0 / 9.0),
        "9:16" => Some(9.0 / 16.0),
        "4:3" => Some(4.0 / 3.0),
        "1:1" => Some(1.0),
        "21:9" => Some(21.0 / 9.0),
        _ => None,
    };
    // Dimensões alvo.
    let (mut tw, mut th) = match (spec.width, spec.height) {
        (Some(w), Some(h)) => (w as f64, h as f64),
        (None, Some(h)) => {
            let a = aspect.unwrap_or(sw / sh);
            (h as f64 * a, h as f64)
        }
        (Some(w), None) => {
            let a = aspect.unwrap_or(sw / sh);
            (w as f64, w as f64 / a)
        }
        (None, None) => match aspect {
            Some(a) => {
                // Mantém a maior dimensão compatível com a área original.
                if sw / sh > a {
                    (sh * a, sh)
                } else {
                    (sw, sw / a)
                }
            }
            None => return f,
        },
    };
    // Sem ampliação: reduz o quadro alvo proporcionalmente até caber na origem.
    if spec.no_upscale && (tw > sw || th > sh) {
        let k = (sw / tw).min(sh / th);
        tw *= k;
        th *= k;
    }
    let (w, h) = (even(tw), even(th));
    match spec.fit {
        FitMode::Stretch => f.push(format!("scale={w}:{h}")),
        FitMode::Crop => {
            f.push(format!(
                "scale={w}:{h}:force_original_aspect_ratio=increase"
            ));
            f.push(format!("crop={w}:{h}"));
        }
        FitMode::Pad => {
            f.push(format!(
                "scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2"
            ));
            f.push(format!("pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black"));
        }
        FitMode::Fit => {
            if aspect.is_some() {
                // Proporção diferente sem distorcer: barras.
                f.push(format!(
                    "scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2"
                ));
                f.push(format!("pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black"));
            } else {
                f.push(format!(
                    "scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2"
                ));
            }
        }
    }
    f.push("setsar=1".into());
    f
}

/// Decide se o vídeo pode ser copiado sem recompressão.
fn can_copy_video(info: &MediaInfo, c: &Container, spec: &VideoConvert) -> bool {
    let Some(v) = info.video() else { return false };
    let codec = match v.codec.as_str() {
        "mpeg2video" => "mpeg2",
        "mpeg4" => "mpeg4",
        "flv1" => "flv1",
        other => other,
    };
    let unchanged = spec.height.is_none()
        && spec.width.is_none()
        && spec.aspect == "original"
        && spec.fps.is_none()
        && spec.quality.is_none()
        && spec.video_bitrate_kbps.is_none()
        && spec.target_size_mb.is_none()
        && spec.pixel_format.is_none();
    let pix_ok = !matches!(c.ext, "mp4" | "mov")
        || v.pix_fmt
            .as_deref()
            .is_none_or(|p| p == "yuv420p" || p == "yuvj420p");
    unchanged && c.video.contains(&codec) && pix_ok
}

fn can_copy_audio(info: &MediaInfo, c: &Container, spec: &VideoConvert) -> bool {
    let Some(a) = info.audio() else { return true };
    let codec = match a.codec.as_str() {
        "pcm_s16le" | "pcm_s24le" | "pcm_s16be" => a.codec.as_str(),
        other => other,
    };
    spec.audio_bitrate_kbps.is_none()
        && spec.sample_rate.is_none()
        && spec.channels.is_none()
        && spec.volume_db.is_none()
        && spec.target_size_mb.is_none()
        && c.audio.contains(&codec)
        // Em contêineres "universais", copiar só AAC (MP3/FLAC em MP4 não tocam em todo aparelho).
        && (!matches!(c.ext, "mp4" | "mov" | "3gp" | "flv" | "ts" | "m2ts") || codec == "aac")
}

pub struct ConvertPlan {
    pub args: Vec<OsString>,
    pub pass1: Option<Vec<OsString>>,
    pub encoder: Option<VideoEncoder>,
    pub duration: Option<f64>,
}

/// Monta os argumentos de conversão. `inputs` são argumentos de entrada (já com -i).
pub fn build_convert(
    ctx: &ExecContext,
    inputs: Vec<OsString>,
    info: &MediaInfo,
    spec: &VideoConvert,
    out: &Path,
    force_cpu: bool,
    passlog: Option<&Path>,
) -> AppResult<ConvertPlan> {
    let c = container_or_err(&spec.container)?;
    let has_audio = info.audio().is_some();
    let duration = info.duration;

    // ---- vídeo
    let copy_v =
        spec.video_codec == "copy" || (spec.video_codec == "auto" && can_copy_video(info, c, spec));
    if spec.video_codec == "copy" && info.video().is_some() {
        let v = info.video().unwrap();
        let codec = if v.codec == "mpeg2video" {
            "mpeg2"
        } else {
            v.codec.as_str()
        };
        if !c.video.contains(&codec) {
            return Err(AppError::unsupported(format!(
                "O vídeo ({}) não pode ser copiado para {} sem recompressão.",
                v.codec, c.label
            ))
            .with_hint("Escolha 'Automático' para recodificar ou outro formato de saída (MKV aceita quase tudo)."));
        }
    }
    let vcodec = if spec.video_codec == "auto" || spec.video_codec == "copy" {
        c.default_video
    } else {
        spec.video_codec.as_str()
    };
    if !copy_v && !c.video.contains(&vcodec) {
        return Err(AppError::unsupported(format!(
            "O codec {} não é compatível com o contêiner {}.",
            formats::video_codec(vcodec).map(|x| x.1).unwrap_or(vcodec),
            c.label
        ))
        .with_hint(format!(
            "Codecs aceitos em {}: {}",
            c.label,
            c.video.join(", ")
        )));
    }
    let enc = if copy_v || info.video().is_none() {
        None
    } else if force_cpu {
        Some(encoders::cpu_encoder(&ctx.caps, vcodec)?)
    } else {
        Some(encoders::choose_video_encoder(&ctx.caps, vcodec, spec.hw)?)
    };

    // ---- áudio
    let copy_a =
        spec.audio_codec == "copy" || (spec.audio_codec == "auto" && can_copy_audio(info, c, spec));
    let acodec = if spec.audio_codec == "auto" || spec.audio_codec == "copy" {
        c.default_audio
    } else {
        spec.audio_codec.as_str()
    };
    if !copy_a && has_audio && !c.audio.contains(&acodec) {
        return Err(AppError::unsupported(format!(
            "O áudio {acodec} não é compatível com {}.",
            c.label
        ))
        .with_hint(format!("Aceitos: {}", c.audio.join(", "))));
    }

    // ---- bitrate alvo por tamanho
    let mut v_kbps = spec.video_bitrate_kbps;
    let a_kbps = spec
        .audio_bitrate_kbps
        .unwrap_or(if acodec == "opus" { 96 } else { 128 });
    if let Some(mb) = spec.target_size_mb {
        let d = duration.ok_or_else(|| {
            AppError::invalid("Duração desconhecida: não é possível calcular o tamanho alvo.")
        })?;
        let total_kbps = mb * 8.0 * 1024.0 / d;
        let audio_part = if has_audio { a_kbps as f64 } else { 0.0 };
        // ~3% de overhead do contêiner.
        let vk = total_kbps * 0.97 - audio_part;
        if vk < 60.0 {
            return Err(AppError::invalid(format!(
                "{mb:.1} MB é pequeno demais para {d:.0} s de vídeo (seria ~{vk:.0} kbps de vídeo)."
            ))
            .with_hint("Aumente o tamanho alvo, reduza a resolução ou corte o vídeo."));
        }
        v_kbps = Some(vk as u32);
    }

    let mut a: Vec<OsString> = base_args();
    if let Some(e) = &enc {
        a.extend(encoders::hw_input_args(e).into_iter().map(OsString::from));
    }
    a.extend(inputs.clone());

    // mapeamento
    if info.video().is_some() {
        a.extend(os(&["-map", "0:V:0"]));
    }
    if has_audio {
        match spec.audio_track {
            Some(t) => a.extend(os(&["-map", &format!("0:a:{t}")])),
            None => a.extend(os(&["-map", "0:a:0?"])),
        }
    }
    if spec.keep_subtitles {
        match c.subtitle {
            Some("copy_or_ass") => a.extend(os(&["-map", "0:s?", "-c:s", "copy"])),
            Some(sc) => {
                let text: Vec<u32> = info
                    .subtitle_streams()
                    .filter(|s| !s.bitmap_subtitle)
                    .map(|s| s.index)
                    .collect();
                for i in &text {
                    a.extend(os(&["-map", &format!("0:{i}")]));
                }
                if !text.is_empty() {
                    a.extend(os(&["-c:s", sc]));
                }
                if info.subtitle_streams().any(|s| s.bitmap_subtitle) {
                    ctx.note(format!(
                        "Legendas de imagem não são suportadas em {}; use MKV para mantê-las.",
                        c.label
                    ));
                }
            }
            None => ctx.note(format!(
                "{} não suporta legendas embutidas; legendas omitidas.",
                c.label
            )),
        }
    }

    // metadados e capítulos
    if spec.strip_metadata {
        a.extend(os(&[
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-fflags",
            "+bitexact",
        ]));
    } else if !spec.keep_chapters {
        a.extend(os(&["-map_chapters", "-1"]));
    }

    // codec de vídeo
    match &enc {
        None if info.video().is_some() => {
            a.extend(os(&["-c:v", "copy"]));
            ctx.note("Vídeo copiado sem recompressão (remux).");
        }
        None => {}
        Some(e) => {
            let mut vf = scale_filters(info, spec);
            if let Some(fps) = spec.fps {
                vf.push(format!("fps={fps}"));
            }
            let pix = spec
                .pixel_format
                .clone()
                .or_else(|| encoders::default_pix_fmt(e).map(String::from));
            if let Some(p) = &pix {
                if e.hw.is_none() {
                    vf.push(format!("format={p}"));
                }
            }
            if let Some(up) = encoders::hw_upload_filter(e) {
                vf.push(up.into());
            }
            if !vf.is_empty() {
                a.extend(os(&["-vf", &vf.join(",")]));
            }
            a.extend(os(&["-c:v", &e.encoder]));
            a.extend(
                encoders::preset_args(e, spec.encoder_preset.as_deref())
                    .into_iter()
                    .map(OsString::from),
            );
            match v_kbps {
                Some(k) => a.extend(encoders::bitrate_args(e, k).into_iter().map(OsString::from)),
                None => a.extend(
                    encoders::quality_args(e, spec.quality.unwrap_or(70))
                        .into_iter()
                        .map(OsString::from),
                ),
            }
            if let Some(g) = spec.keyframe_interval {
                a.extend(os(&["-g", &g.to_string()]));
            }
            if (e.encoder == "libx265"
                || e.encoder == "hevc_nvenc"
                || e.encoder == "hevc_vaapi"
                || e.encoder == "hevc_qsv")
                && matches!(c.ext, "mp4" | "mov")
            {
                a.extend(os(&["-tag:v", "hvc1"]));
            }
            if e.encoder == "libx265" {
                a.extend(os(&["-x265-params", "log-level=error"]));
            }
            ctx.note(format!("Codificação de vídeo: {}", e.describe()));
        }
    }

    // codec de áudio
    if has_audio {
        if copy_a {
            a.extend(os(&["-c:a", "copy"]));
        } else {
            let aenc = encoders::audio_encoder(&ctx.caps, acodec)?;
            a.extend(os(&["-c:a", &aenc]));
            if !acodec.starts_with("pcm") && acodec != "flac" && acodec != "alac" {
                a.extend(os(&["-b:a", &format!("{a_kbps}k")]));
            }
            if let Some(sr) = spec.sample_rate {
                a.extend(os(&["-ar", &sr.to_string()]));
            }
            if let Some(ch) = spec.channels {
                a.extend(os(&["-ac", &ch.to_string()]));
            }
            if let Some(db) = spec.volume_db {
                a.extend(os(&["-af", &format!("volume={db}dB")]));
            }
        }
    }

    // contêiner
    if matches!(c.ext, "mp4" | "mov" | "3gp") && spec.faststart {
        a.extend(os(&["-movflags", "+faststart"]));
    }
    if c.ext == "m2ts" {
        a.extend(os(&["-mpegts_m2ts_mode", "1"]));
    }
    a.extend(os(&["-f", c.muxer]));

    // duas passagens (somente encoders de CPU com suporte)
    let two_pass = spec.two_pass
        && v_kbps.is_some()
        && enc
            .as_ref()
            .is_some_and(|e| matches!(e.encoder.as_str(), "libx264" | "libvpx-vp9" | "libvpx"));
    let mut pass1 = None;
    if two_pass {
        let log = passlog
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut p1: Vec<OsString> = a.clone();
        // primeira passagem: sem áudio, saída nula
        p1.retain(|x| x != "-n");
        p1.extend(os(&[
            "-pass",
            "1",
            "-passlogfile",
            &log,
            "-an",
            "-f",
            "null",
            "-y",
            "/dev/null",
        ]));
        // remove "-f muxer" do pass 1 (o último -f null prevalece)
        pass1 = Some(p1);
        a.extend(os(&["-pass", "2", "-passlogfile", &log]));
    }
    a.push(arg_path(out).into());
    Ok(ConvertPlan {
        args: a,
        pass1,
        encoder: enc,
        duration,
    })
}

/// Executa a conversão com fallback de GPU para CPU quando permitido.
pub async fn convert_with_inputs(
    ctx: &ExecContext,
    inputs: Vec<OsString>,
    info: &MediaInfo,
    spec: &VideoConvert,
    out: &Path,
) -> AppResult<()> {
    let passlog = ctx.scratch_dir()?.join("pass");
    let plan = build_convert(ctx, inputs.clone(), info, spec, out, false, Some(&passlog))?;
    let weights = if plan.pass1.is_some() { 2.0 } else { 1.0 };
    ctx.set_total_weight(weights + 0.05);
    let run = |plan: ConvertPlan| async move {
        if let Some(p1) = plan.pass1 {
            ctx.run(ff_step("Análise (1ª passagem)", p1, plan.duration))
                .await?;
        }
        ctx.run(ff_step("Codificando", plan.args, plan.duration))
            .await
    };
    let used_hw = plan.encoder.as_ref().is_some_and(|e| e.hw.is_some());
    match run(plan).await {
        Ok(_) => Ok(()),
        Err(e) if used_hw && spec.hw_fallback_cpu && e.code != ErrorCode::Cancelled => {
            ctx.note(format!("A GPU falhou ({}); repetindo com CPU.", e.message));
            let _ = std::fs::remove_file(out);
            let cpu = build_convert(ctx, inputs, info, spec, out, true, Some(&passlog))?;
            ctx.set_total_weight(weights + 0.05);
            run(cpu).await.map(|_| ())
        }
        Err(e) => Err(e),
    }
}

pub async fn convert(ctx: &ExecContext, input: &Path, spec: &VideoConvert) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    let c = container_or_err(&spec.container)?;
    let Some(out) = ctx.output_for(input, "video", c.ext)? else {
        return Ok(());
    };
    convert_with_inputs(ctx, input_args(input), &info, spec, &out.temp).await?;
    ctx.stage("Verificando");
    let res = validate_media(ctx, &out.temp, info.video().is_some(), false, info.duration).await?;
    if let Some(target) = spec.target_size_mb {
        let got = std::fs::metadata(&out.temp)
            .map(|m| m.len() as f64 / 1_048_576.0)
            .unwrap_or(0.0);
        if got > target * 1.05 {
            ctx.note(format!("Tamanho final {got:.1} MB ficou acima do alvo de {target:.1} MB. Tente um alvo menor ou resolução menor."));
        } else {
            ctx.note(format!("Tamanho final: {got:.1} MB (alvo {target:.1} MB)."));
        }
    }
    let _ = res;
    Ok(())
}

pub async fn trim(ctx: &ExecContext, input: &Path, t: &Trim, audio_only: bool) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    let total = info.duration.unwrap_or(0.0);
    let start = t.start.max(0.0);
    let end = t.end.or(t.duration.map(|d| start + d)).unwrap_or(total);
    if end <= start {
        return Err(AppError::invalid(
            "O fim do corte precisa ser maior que o início.",
        ));
    }
    if total > 0.0 && start >= total {
        return Err(AppError::invalid(format!(
            "O início ({start:.1}s) está após o fim do arquivo ({total:.1}s)."
        )));
    }
    let dur = end - start;
    let (cat, ext) = if audio_only {
        let e = ext_of(input);
        let e = if formats::audio_format(&e).is_some_and(|f| {
            ctx.caps
                .audio_formats
                .iter()
                .any(|x| x.id == f.ext && x.writable)
        }) {
            e
        } else {
            "m4a".into()
        };
        ("audio", e)
    } else {
        ("video", same_or_mp4(ctx, input).ext.to_string())
    };
    let Some(out) = ctx.output_for(input, cat, &ext)? else {
        return Ok(());
    };
    let mut a = base_args();
    a.extend(os(&["-ss", &format!("{start:.3}")]));
    a.extend(input_args(input));
    a.extend(os(&["-t", &format!("{dur:.3}")]));
    let has_fade = t.fade_in.is_some() || t.fade_out.is_some();
    if t.exact || has_fade {
        let mut vf = Vec::new();
        let mut af = Vec::new();
        if let Some(fi) = t.fade_in {
            vf.push(format!("fade=t=in:st=0:d={fi}"));
            af.push(format!("afade=t=in:st=0:d={fi}"));
        }
        if let Some(fo) = t.fade_out {
            let st = (dur - fo).max(0.0);
            vf.push(format!("fade=t=out:st={st:.3}:d={fo}"));
            af.push(format!("afade=t=out:st={st:.3}:d={fo}"));
        }
        if audio_only {
            a.extend(os(&["-vn", "-map", "0:a:0"]));
            if !af.is_empty() {
                a.extend(os(&["-af", &af.join(",")]));
            }
            let fmt = formats::audio_format(&ext).unwrap();
            a.extend(os(&[
                "-c:a",
                &encoders::audio_encoder(&ctx.caps, fmt.codec)?,
            ]));
            a.extend(os(&["-f", fmt.muxer]));
        } else {
            let c = formats::container(&ext).unwrap();
            let enc = encoders::choose_video_encoder(&ctx.caps, c.default_video, ctx.settings.hw)?;
            a.extend(
                encoders::hw_input_args(&enc)
                    .into_iter()
                    .map(OsString::from),
            );
            a.extend(os(&["-map", "0:V:0", "-map", "0:a:0?"]));
            if let Some(up) = encoders::hw_upload_filter(&enc) {
                vf.push(up.into());
            } else if let Some(p) = encoders::default_pix_fmt(&enc) {
                vf.push(format!("format={p}"));
            }
            if !vf.is_empty() {
                a.extend(os(&["-vf", &vf.join(",")]));
            }
            if !af.is_empty() && info.audio().is_some() {
                a.extend(os(&["-af", &af.join(",")]));
            }
            a.extend(os(&["-c:v", &enc.encoder]));
            a.extend(
                encoders::quality_args(&enc, 75)
                    .into_iter()
                    .map(OsString::from),
            );
            a.extend(os(&[
                "-c:a",
                &encoders::audio_encoder(&ctx.caps, c.default_audio)?,
            ]));
            if c.ext == "mp4" {
                a.extend(os(&["-movflags", "+faststart"]));
            }
            a.extend(os(&["-f", c.muxer]));
        }
        ctx.note("Corte exato (com recodificação).");
    } else {
        if audio_only {
            a.extend(os(&["-vn", "-map", "0:a:0"]));
        } else {
            a.extend(os(&["-map", "0:V:0?", "-map", "0:a?"]));
        }
        a.extend(os(&["-c", "copy", "-avoid_negative_ts", "make_zero"]));
        ctx.note("Corte rápido sem recodificação: o início pode se ajustar ao quadro-chave mais próximo.");
    }
    a.push(arg_path(&out.temp).into());
    ctx.set_total_weight(1.0);
    ctx.run(ff_step("Cortando", a, Some(dur))).await?;
    validate_media(
        ctx,
        &out.temp,
        !audio_only && info.video().is_some(),
        audio_only,
        Some(dur),
    )
    .await?;
    Ok(())
}

/// Divide em partes (segment muxer; cortes em quadros-chave).
pub async fn split(
    ctx: &ExecContext,
    input: &Path,
    spec: &SplitSpec,
    audio_only: bool,
) -> AppResult<()> {
    let s = &spec.mode;
    let exact = spec.exact;
    let (info, _) = probe::probe(input).await?;
    let total = info
        .duration
        .ok_or_else(|| AppError::invalid("Duração desconhecida: não é possível dividir."))?;
    let ext = if audio_only {
        ext_of(input)
    } else {
        same_or_mp4(ctx, input).ext.to_string()
    };
    let Some(out) = ctx.output_dir_for(
        input,
        if audio_only { "audio" } else { "video" },
        " (partes)",
    )?
    else {
        return Ok(());
    };
    let stem = escape_pattern(&file_stem(input));
    match s {
        Split::Ranges { ranges } => {
            if ranges.is_empty() {
                return Err(AppError::invalid("Informe ao menos um intervalo."));
            }
            ctx.set_total_weight(ranges.len() as f64);
            for (i, (a0, b0)) in ranges.iter().enumerate() {
                if b0 <= a0 {
                    return Err(AppError::invalid(format!("Intervalo {} inválido.", i + 1)));
                }
                let mut a = base_args();
                a.extend(os(&["-ss", &format!("{a0:.3}")]));
                a.extend(input_args(input));
                a.extend(os(&[
                    "-t",
                    &format!("{:.3}", b0 - a0),
                    "-map",
                    "0:V:0?",
                    "-map",
                    "0:a?",
                ]));
                if exact && !audio_only {
                    a.extend(split_encode_args(ctx, &ext)?);
                } else {
                    a.extend(os(&["-c", "copy", "-avoid_negative_ts", "make_zero"]));
                }
                a.push(
                    arg_path(&out.temp.join(format!(
                        "{} - parte {:03}.{ext}",
                        file_stem(input),
                        i + 1
                    )))
                    .into(),
                );
                ctx.run(ff_step(format!("Parte {}", i + 1), a, Some(b0 - a0)))
                    .await?;
            }
        }
        _ => {
            let seg = match s {
                Split::Duration { seconds } => *seconds,
                Split::Parts { count } => total / (*count).max(1) as f64,
                Split::Size { megabytes } => {
                    let br = info.bit_rate.unwrap_or(0) as f64;
                    if br <= 0.0 {
                        return Err(AppError::invalid(
                            "Bitrate desconhecido: use divisão por duração.",
                        ));
                    }
                    megabytes * 8.0 * 1_048_576.0 / br
                }
                Split::Ranges { .. } => unreachable!(),
            };
            if seg < 1.0 {
                return Err(AppError::invalid(
                    "Partes menores que 1 segundo não são permitidas.",
                ));
            }
            let mut a = base_args();
            a.extend(input_args(input));
            if audio_only {
                a.extend(os(&["-map", "0:a:0"]));
            } else {
                a.extend(os(&["-map", "0:V:0?", "-map", "0:a?"]));
            }
            if exact && !audio_only {
                a.extend(split_encode_args(ctx, &ext)?);
                a.extend(os(&[
                    "-force_key_frames",
                    &format!("expr:gte(t,n_forced*{seg:.3})"),
                ]));
            } else {
                a.extend(os(&["-c", "copy"]));
            }
            a.extend(os(&[
                "-f",
                "segment",
                "-segment_time",
                &format!("{seg:.3}"),
                "-reset_timestamps",
                "1",
            ]));
            a.push(arg_path(&out.temp.join(format!("{stem} - parte %03d.{ext}"))).into());
            ctx.set_total_weight(1.0);
            ctx.run(ff_step("Dividindo", a, Some(total))).await?;
            let expected = (total / seg).ceil() as usize;
            let got = std::fs::read_dir(&out.temp)?.count();
            if exact || audio_only {
                ctx.note("Divisão exata nos tempos indicados.");
            } else if got < expected {
                ctx.note(format!(
                    "Foram geradas {got} parte(s) em vez de {expected}: o vídeo tem poucos quadros-chave. Use 'Divisão exata' para cortes precisos (recodifica)."
                ));
            } else {
                ctx.note(
                    "As partes são cortadas em quadros-chave: tamanhos e durações são aproximados.",
                );
            }
        }
    }
    let n = std::fs::read_dir(&out.temp)?.count();
    if n == 0 {
        return Err(AppError::engine("Nenhuma parte foi gerada."));
    }
    ctx.note(format!("{n} parte(s) gerada(s)."));
    Ok(())
}

/// Codificação usada na divisão/corte exatos (codecs padrão do contêiner).
fn split_encode_args(ctx: &ExecContext, ext: &str) -> AppResult<Vec<OsString>> {
    let c = container_or_err(ext)?;
    let enc = encoders::cpu_encoder(&ctx.caps, c.default_video)?;
    let mut a = os(&["-c:v", &enc.encoder]);
    a.extend(
        encoders::quality_args(&enc, 75)
            .into_iter()
            .map(OsString::from),
    );
    if let Some(p) = encoders::default_pix_fmt(&enc) {
        a.extend(os(&["-pix_fmt", p]));
    }
    a.extend(os(&[
        "-c:a",
        &encoders::audio_encoder(&ctx.caps, c.default_audio)?,
    ]));
    Ok(a)
}

/// '%' é especial em padrões do segment muxer.
fn escape_pattern(s: &str) -> String {
    s.replace('%', "%%")
}

/// Une vídeos: concat sem recompressão se compatíveis; senão normaliza.
pub async fn merge(ctx: &ExecContext, inputs: &[PathBuf], m: &Merge) -> AppResult<()> {
    if inputs.len() < 2 {
        return Err(AppError::invalid(
            "Selecione pelo menos dois arquivos para unir.",
        ));
    }
    let mut infos = Vec::new();
    for i in inputs {
        infos.push(probe::probe(i).await?.0);
    }
    let c = container_or_err(&m.container)?;
    let dir = ctx.final_dir_for(Some(&inputs[0]), "video")?;
    let Some(out) = ctx.reserve_output(
        &dir,
        &format!("{} (unido)", file_stem(&inputs[0])),
        c.ext,
        false,
    )?
    else {
        return Ok(());
    };
    let total: f64 = infos.iter().filter_map(|i| i.duration).sum();
    let sig = |i: &MediaInfo| {
        let v = i.video();
        let a = i.audio();
        (
            v.map(|v| {
                (
                    v.codec.clone(),
                    v.width,
                    v.height,
                    v.pix_fmt.clone(),
                    v.fps.map(|f| (f * 100.0).round() as i64),
                )
            }),
            a.map(|a| (a.codec.clone(), a.sample_rate, a.channels)),
        )
    };
    let compatible = infos.iter().all(|i| sig(i) == sig(&infos[0]));
    let first_v = infos[0].video().map(|v| {
        if v.codec == "mpeg2video" {
            "mpeg2".to_string()
        } else {
            v.codec.clone()
        }
    });
    let copy_ok = compatible && first_v.as_deref().is_some_and(|v| c.video.contains(&v));
    ctx.set_total_weight(1.0);
    if m.fast && copy_ok {
        let list = ctx.scratch_dir()?.join("concat.txt");
        let mut body = String::from("ffconcat version 1.0\n");
        for i in inputs {
            body.push_str(&escape::concat_line(i));
        }
        std::fs::write(&list, body)?;
        let mut a = base_args();
        a.extend(os(&[
            "-f",
            "concat",
            "-safe",
            "0",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
        ]));
        a.push(arg_path(&list).into());
        a.extend(os(&["-map", "0:V?", "-map", "0:a?", "-c", "copy"]));
        if c.ext == "mp4" {
            a.extend(os(&["-movflags", "+faststart"]));
        }
        a.extend(os(&["-f", c.muxer]));
        a.push(arg_path(&out.temp).into());
        ctx.run(ff_step("Unindo sem recompressão", a, Some(total)))
            .await?;
        ctx.note("Arquivos compatíveis: unidos sem recompressão.");
    } else {
        // Normalização: resolução/FPS do primeiro vídeo, áudio estéreo 48 kHz.
        let (w, h) = infos[0].display_size().unwrap_or((1280, 720));
        let (w, h) = (even(w as f64), even(h as f64));
        let fps = infos[0]
            .video()
            .and_then(|v| v.fps)
            .unwrap_or(30.0)
            .min(60.0);
        let mut a = base_args();
        let enc = encoders::choose_video_encoder(&ctx.caps, c.default_video, ctx.settings.hw)?;
        a.extend(
            encoders::hw_input_args(&enc)
                .into_iter()
                .map(OsString::from),
        );
        for i in inputs {
            a.extend(input_args(i));
        }
        let mut fc = String::new();
        let mut extra = inputs.len();
        let mut concat_in = String::new();
        for (idx, info) in infos.iter().enumerate() {
            fc.push_str(&format!(
                "[{idx}:V:0]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={fps:.3},format=yuv420p[v{idx}];"
            ));
            if info.audio().is_some() {
                let norm = if m.normalize_loudness {
                    ",loudnorm=I=-16:TP=-1.5"
                } else {
                    ""
                };
                fc.push_str(&format!("[{idx}:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo{norm}[a{idx}];"));
            } else {
                // Entrada sem áudio: silêncio com a mesma duração.
                let d = info.duration.unwrap_or(1.0);
                fc.push_str(&format!(
                    "anullsrc=r=48000:cl=stereo,atrim=duration={d:.3}[a{idx}];"
                ));
                let _ = &mut extra;
            }
            concat_in.push_str(&format!("[v{idx}][a{idx}]"));
        }
        fc.push_str(&format!(
            "{concat_in}concat=n={}:v=1:a=1[vc][ac]",
            inputs.len()
        ));
        if let Some(up) = encoders::hw_upload_filter(&enc) {
            fc.push_str(&format!(";[vc]{up}[vout]"));
        } else {
            fc.push_str(";[vc]null[vout]");
        }
        a.extend(os(&[
            "-filter_complex",
            &fc,
            "-map",
            "[vout]",
            "-map",
            "[ac]",
            "-c:v",
            &enc.encoder,
        ]));
        a.extend(
            encoders::quality_args(&enc, 72)
                .into_iter()
                .map(OsString::from),
        );
        a.extend(os(&[
            "-c:a",
            &encoders::audio_encoder(&ctx.caps, c.default_audio)?,
        ]));
        if c.ext == "mp4" {
            a.extend(os(&["-movflags", "+faststart"]));
        }
        a.extend(os(&["-f", c.muxer]));
        a.push(arg_path(&out.temp).into());
        ctx.run(ff_step("Normalizando e unindo", a, Some(total)))
            .await?;
        ctx.note(format!(
            "Arquivos diferentes: normalizados para {w}×{h} @ {fps:.2} fps antes de unir ({}).",
            enc.describe()
        ));
    }
    validate_media(ctx, &out.temp, true, false, Some(total)).await?;
    Ok(())
}

fn position_xy(pos: &str, margin: u32, w: &str, h: &str) -> (String, String) {
    let m = margin;
    match pos {
        "top_left" => (format!("{m}"), format!("{m}")),
        "top_right" => (format!("W-{w}-{m}"), format!("{m}")),
        "bottom_left" => (format!("{m}"), format!("H-{h}-{m}")),
        "center" => (format!("(W-{w})/2"), format!("(H-{h})/2")),
        _ => (format!("W-{w}-{m}"), format!("H-{h}-{m}")),
    }
}

/// Edição: girar, espelhar, recortar, ajustes, velocidade, fades, marca d'água, ocultar região.
pub async fn edit(ctx: &ExecContext, input: &Path, e: &VideoEdit) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    let c = container_or_err(&e.container)?;
    let Some(out) = ctx.output_for(input, "video", c.ext)? else {
        return Ok(());
    };
    let dur_in = info.duration.unwrap_or(0.0);
    let speed = if e.speed > 0.0 {
        e.speed.clamp(0.0625, 16.0)
    } else {
        1.0
    };
    let dur_out = dur_in / speed;
    let enc = encoders::choose_video_encoder(&ctx.caps, c.default_video, ctx.settings.hw)?;

    let mut chain: Vec<String> = Vec::new();
    if e.deinterlace {
        chain.push("bwdif".into());
    }
    if let Some(r) = &e.crop {
        if r.w < 2 || r.h < 2 {
            return Err(AppError::invalid("Área de recorte muito pequena."));
        }
        chain.push(format!("crop={}:{}:{}:{}", r.w, r.h, r.x, r.y));
    }
    match e.rotate % 360 {
        90 => chain.push("transpose=clock".into()),
        180 => chain.push("hflip,vflip".into()),
        270 => chain.push("transpose=cclock".into()),
        0 => {}
        _ => return Err(AppError::invalid("Rotação deve ser 90, 180 ou 270 graus.")),
    }
    if e.hflip {
        chain.push("hflip".into());
    }
    if e.vflip {
        chain.push("vflip".into());
    }
    if e.brightness != 0.0 || e.contrast != 1.0 || e.saturation != 1.0 || e.gamma != 1.0 {
        chain.push(format!(
            "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}:gamma={:.3}",
            e.brightness.clamp(-1.0, 1.0),
            e.contrast.clamp(0.0, 3.0),
            e.saturation.clamp(0.0, 3.0),
            e.gamma.clamp(0.1, 10.0)
        ));
    }
    if e.sharpen > 0.0 {
        chain.push(format!("unsharp=5:5:{:.2}", e.sharpen.clamp(0.0, 3.0)));
    }
    if e.denoise {
        chain.push("hqdn3d".into());
    }
    if (speed - 1.0).abs() > 1e-6 {
        chain.push(format!("setpts=PTS/{speed}"));
    }
    if let Some(fi) = e.fade_in {
        chain.push(format!("fade=t=in:st=0:d={fi}"));
    }
    if let Some(fo) = e.fade_out {
        chain.push(format!(
            "fade=t=out:st={:.3}:d={fo}",
            (dur_out - fo).max(0.0)
        ));
    }
    let mut fc = format!(
        "[0:V:0]{}[base]",
        if chain.is_empty() {
            "null".into()
        } else {
            chain.join(",")
        }
    );
    let mut last = "base".to_string();
    let mut extra_inputs: Vec<OsString> = vec![];

    if let Some(r) = &e.hide_region {
        let (x, y, w, h) = (r.x, r.y, r.w.max(4), r.h.max(4));
        match e.hide_mode.as_str() {
            "delogo" => fc.push_str(&format!(";[{last}]delogo=x={x}:y={y}:w={w}:h={h}[hid]")),
            "pixelate" => fc.push_str(&format!(
                ";[{last}]split[m][r];[r]crop={w}:{h}:{x}:{y},scale={}:-2,scale={w}:{h}:flags=neighbor[p];[m][p]overlay={x}:{y}[hid]",
                (w / 16).max(2)
            )),
            _ => fc.push_str(&format!(";[{last}]split[m][r];[r]crop={w}:{h}:{x}:{y},boxblur=20:2[p];[m][p]overlay={x}:{y}[hid]")),
        }
        last = "hid".into();
        ctx.note("A região foi ocultada na cópia; o conteúdo original não pode ser recuperado a partir da saída.");
    }

    if let Some(wm) = &e.watermark {
        let enable = match (wm.start, wm.end) {
            (Some(s), Some(t)) => format!(":enable='between(t,{s},{t})'"),
            (Some(s), None) => format!(":enable='gte(t,{s})'"),
            (None, Some(t)) => format!(":enable='lte(t,{t})'"),
            _ => String::new(),
        };
        if let Some(img) = wm.image_path.as_deref().filter(|s| !s.is_empty()) {
            let img = crate::security::paths::validate_input_file(img)?;
            extra_inputs.extend(input_args(&img));
            let vw = info.display_size().map(|d| d.0).unwrap_or(1280) as f64;
            let ww = even(
                vw * if wm.size > 0.0 {
                    wm.size.clamp(0.02, 1.0)
                } else {
                    0.2
                },
            );
            let (x, y) = position_xy(&wm.position, wm.margin, "w", "h");
            fc.push_str(&format!(
                ";[1:v]scale={ww}:-1,format=rgba,colorchannelmixer=aa={:.2}[wm];[{last}][wm]overlay={x}:{y}{enable}[wmo]",
                wm.opacity.clamp(0.0, 1.0)
            ));
            last = "wmo".into();
        } else if let Some(text) = wm.text.as_deref().filter(|s| !s.is_empty()) {
            // Texto via arquivo + expansion=none: o texto do usuário nunca entra na sintaxe do filtro.
            let tf = ctx.scratch_dir()?.join("watermark.txt");
            let clean: String = text.chars().filter(|c| !c.is_control()).take(300).collect();
            std::fs::write(&tf, clean)?;
            let size = if wm.size > 0.0 {
                wm.size.clamp(8.0, 400.0)
            } else {
                36.0
            };
            let (x, y) = position_xy(&wm.position, wm.margin, "tw", "th");
            fc.push_str(&format!(
                ";[{last}]drawtext=textfile={}:expansion=none:fontsize={size}:fontcolor=white@{:.2}:shadowcolor=black@0.5:shadowx=2:shadowy=2:x={x}:y={y}{enable}[wmo]",
                escape::filter_path(&tf),
                wm.opacity.clamp(0.0, 1.0)
            ));
            last = "wmo".into();
        }
    }
    let pix = encoders::default_pix_fmt(&enc)
        .map(|p| format!("format={p}"))
        .unwrap_or_else(|| "null".into());
    let up = encoders::hw_upload_filter(&enc)
        .map(|u| format!(",{u}"))
        .unwrap_or_default();
    fc.push_str(&format!(";[{last}]{pix}{up}[vout]"));

    let has_audio = info.audio().is_some();
    if has_audio {
        let mut af = atempo_chain(speed);
        if let Some(fi) = e.fade_in {
            af.push(format!("afade=t=in:st=0:d={fi}"));
        }
        if let Some(fo) = e.fade_out {
            af.push(format!(
                "afade=t=out:st={:.3}:d={fo}",
                (dur_out - fo).max(0.0)
            ));
        }
        fc.push_str(&format!(
            ";[0:a:0]{}[aout]",
            if af.is_empty() {
                "anull".into()
            } else {
                af.join(",")
            }
        ));
    }

    let mut a = base_args();
    a.extend(
        encoders::hw_input_args(&enc)
            .into_iter()
            .map(OsString::from),
    );
    a.extend(input_args(input));
    a.extend(extra_inputs);
    a.extend(os(&["-filter_complex", &fc, "-map", "[vout]"]));
    if has_audio {
        a.extend(os(&[
            "-map",
            "[aout]",
            "-c:a",
            &encoders::audio_encoder(&ctx.caps, c.default_audio)?,
        ]));
    }
    a.extend(os(&["-c:v", &enc.encoder]));
    a.extend(
        encoders::quality_args(&enc, e.quality.unwrap_or(72))
            .into_iter()
            .map(OsString::from),
    );
    if matches!(c.ext, "mp4" | "mov") {
        a.extend(os(&["-movflags", "+faststart"]));
    }
    a.extend(os(&["-f", c.muxer]));
    a.push(arg_path(&out.temp).into());
    ctx.set_total_weight(1.0);
    ctx.run(ff_step("Aplicando edições", a, Some(dur_out)))
        .await?;
    validate_media(ctx, &out.temp, true, false, Some(dur_out)).await?;
    ctx.note(format!("Codificação: {}", enc.describe()));
    Ok(())
}

pub async fn remove_audio(ctx: &ExecContext, input: &Path, r: &Remux) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    let c = if r.container.is_empty() {
        same_or_mp4(ctx, input)
    } else {
        container_or_err(&r.container)?
    };
    let Some(out) = ctx.output_for(input, "video", c.ext)? else {
        return Ok(());
    };
    let mut a = base_args();
    a.extend(input_args(input));
    a.extend(os(&["-map", "0:V:0", "-an", "-c:v", "copy", "-f", c.muxer]));
    a.push(arg_path(&out.temp).into());
    ctx.set_total_weight(1.0);
    ctx.run(ff_step("Removendo áudio", a, info.duration))
        .await?;
    validate_media(ctx, &out.temp, true, false, info.duration).await?;
    Ok(())
}

pub async fn replace_audio(ctx: &ExecContext, input: &Path, r: &ReplaceAudio) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    let audio = crate::security::paths::validate_input_file(&r.audio_path)?;
    let c = same_or_mp4(ctx, input);
    let Some(out) = ctx.output_for(input, "video", c.ext)? else {
        return Ok(());
    };
    let mut a = base_args();
    a.extend(input_args(input));
    a.extend(input_args(&audio));
    let aenc = encoders::audio_encoder(&ctx.caps, c.default_audio)?;
    if r.mix && info.audio().is_some() {
        let ov = if r.original_volume > 0.0 {
            r.original_volume
        } else {
            1.0
        };
        a.extend(os(&[
            "-filter_complex",
            &format!("[0:a:0]volume={ov:.2}[a0];[a0][1:a:0]amix=inputs=2:duration=first:dropout_transition=0[aout]"),
            "-map", "0:V:0", "-map", "[aout]",
        ]));
    } else {
        a.extend(os(&["-map", "0:V:0", "-map", "1:a:0"]));
    }
    a.extend(os(&["-c:v", "copy", "-c:a", &aenc]));
    if r.shortest || !r.mix {
        a.push("-shortest".into());
    }
    a.extend(os(&["-f", c.muxer]));
    a.push(arg_path(&out.temp).into());
    ctx.set_total_weight(1.0);
    ctx.run(ff_step(
        if r.mix {
            "Mixando áudio"
        } else {
            "Substituindo áudio"
        },
        a,
        info.duration,
    ))
    .await?;
    validate_media(ctx, &out.temp, true, true, None).await?;
    Ok(())
}

pub async fn subtitles(ctx: &ExecContext, input: &Path, s: &Subtitles) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    let sub = crate::security::paths::validate_input_file(&s.subtitle_path)?;
    let sub_ext = ext_of(&sub);
    if !["srt", "ass", "ssa", "vtt"].contains(&sub_ext.as_str()) {
        return Err(AppError::unsupported(
            "Legendas aceitas: SRT, ASS/SSA e VTT.",
        ));
    }
    ctx.set_total_weight(1.0);
    if s.burn {
        if !ctx.caps.has_filter("subtitles") {
            return Err(AppError::unsupported(
                "O FFmpeg instalado não tem o filtro 'subtitles' (libass).",
            ));
        }
        let c = same_or_mp4(ctx, input);
        let enc = encoders::choose_video_encoder(&ctx.caps, c.default_video, ctx.settings.hw)?;
        let Some(out) = ctx.output_for(input, "video", c.ext)? else {
            return Ok(());
        };
        let align = if s.position == "top" { 6 } else { 2 };
        let style = format!(
            "Fontsize={},Alignment={align},Outline=2",
            s.font_size.clamp(8, 120)
        );
        let mut vf = format!(
            "subtitles=filename={}:force_style={}",
            escape::filter_path(&sub),
            escape::filter_value(&style)
        );
        if let Some(p) = encoders::default_pix_fmt(&enc) {
            vf.push_str(&format!(",format={p}"));
        }
        if let Some(up) = encoders::hw_upload_filter(&enc) {
            vf.push_str(&format!(",{up}"));
        }
        let mut a = base_args();
        a.extend(
            encoders::hw_input_args(&enc)
                .into_iter()
                .map(OsString::from),
        );
        a.extend(input_args(input));
        a.extend(os(&[
            "-map",
            "0:V:0",
            "-map",
            "0:a?",
            "-vf",
            &vf,
            "-c:v",
            &enc.encoder,
        ]));
        a.extend(
            encoders::quality_args(&enc, 72)
                .into_iter()
                .map(OsString::from),
        );
        a.extend(os(&["-c:a", "copy", "-f", c.muxer]));
        a.push(arg_path(&out.temp).into());
        ctx.run(ff_step("Queimando legenda", a, info.duration))
            .await?;
        validate_media(ctx, &out.temp, true, false, info.duration).await?;
    } else {
        let c = match ext_of(input).as_str() {
            "mkv" => formats::container("mkv").unwrap(),
            "webm" => formats::container("webm").unwrap(),
            "mov" => formats::container("mov").unwrap(),
            _ => formats::container("mp4").unwrap(),
        };
        let scodec = match c.ext {
            "mkv" => {
                if sub_ext == "srt" {
                    "srt"
                } else {
                    "ass"
                }
            }
            "webm" => "webvtt",
            _ => "mov_text",
        };
        let Some(out) = ctx.output_for(input, "video", c.ext)? else {
            return Ok(());
        };
        let mut a = base_args();
        a.extend(input_args(input));
        a.extend(input_args(&sub));
        a.extend(os(&[
            "-map", "0", "-map", "-0:s", "-map", "1:0", "-c", "copy", "-c:s", scodec,
        ]));
        if let Some(lang) = s
            .language
            .as_deref()
            .filter(|l| l.len() <= 8 && l.chars().all(|c| c.is_ascii_alphabetic()))
        {
            a.extend(os(&["-metadata:s:s:0", &format!("language={lang}")]));
        }
        a.extend(os(&["-disposition:s:0", "default", "-f", c.muxer]));
        a.push(arg_path(&out.temp).into());
        ctx.run(ff_step("Embutindo legenda", a, info.duration))
            .await?;
        let res = validate_media(ctx, &out.temp, true, false, None).await?;
        if res.subtitle_streams().next().is_none() {
            return Err(AppError::engine("A legenda não foi incluída na saída."));
        }
    }
    Ok(())
}

pub async fn extract_subtitles(
    ctx: &ExecContext,
    input: &Path,
    s: &ExtractSubtitles,
) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    let streams: Vec<_> = info
        .subtitle_streams()
        .enumerate()
        .filter(|(i, _)| s.stream.is_none_or(|w| w as usize == *i))
        .map(|(i, st)| (i, st.clone()))
        .collect();
    if streams.is_empty() {
        return Err(AppError::invalid("Este arquivo não contém legendas."));
    }
    let Some(out) = ctx.output_dir_for(input, "video", " (legendas)")? else {
        return Ok(());
    };
    ctx.set_total_weight(streams.len() as f64);
    for (i, st) in streams {
        let lang = st.language.clone().unwrap_or_else(|| "und".into());
        let mut a = base_args();
        a.extend(input_args(input));
        a.extend(os(&["-map", &format!("0:s:{i}")]));
        let name = if st.bitmap_subtitle {
            a.extend(os(&["-c:s", "copy", "-f", "matroska"]));
            ctx.note(format!("Faixa {i} é legenda de imagem ({}): extraída em .mks; converter para texto exige OCR separado.", st.codec));
            format!("{} - {i:02} {lang}.mks", file_stem(input))
        } else {
            let (codec, fmt, ext) = match s.format.as_str() {
                "ass" => ("ass", "ass", "ass"),
                "vtt" => ("webvtt", "webvtt", "vtt"),
                _ => ("srt", "srt", "srt"),
            };
            a.extend(os(&["-c:s", codec, "-f", fmt]));
            format!("{} - {i:02} {lang}.{ext}", file_stem(input))
        };
        a.push(
            arg_path(
                &out.temp
                    .join(crate::security::paths::sanitize_file_name(&name)),
            )
            .into(),
        );
        ctx.run(ff_step(format!("Legenda {i}"), a, info.duration))
            .await?;
    }
    Ok(())
}

pub async fn to_gif(ctx: &ExecContext, input: &Path, g: &Gif) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    let fps = g.fps.clamp(1.0, 50.0);
    let width = g.width.clamp(16, 3840);
    let webp = g.format == "webp";
    let Some(out) = ctx.output_for(input, "image", if webp { "webp" } else { "gif" })? else {
        return Ok(());
    };
    let mut a = base_args();
    if g.start > 0.0 {
        a.extend(os(&["-ss", &format!("{:.3}", g.start)]));
    }
    a.extend(input_args(input));
    let dur = g.duration.or(info.duration.map(|d| (d - g.start).max(0.1)));
    if let Some(d) = g.duration {
        a.extend(os(&["-t", &format!("{d:.3}")]));
    }
    if webp {
        a.extend(os(&[
            "-vf",
            &format!("fps={fps},scale={width}:-2:flags=lanczos"),
            "-c:v",
            "libwebp_anim",
            "-q:v",
            "75",
            "-loop",
            &g.loop_count.max(0).to_string(),
            "-f",
            "webp",
        ]));
    } else {
        a.extend(os(&[
            "-filter_complex",
            &format!("[0:V:0]fps={fps},scale={width}:-1:flags=lanczos,split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle"),
            "-loop", &g.loop_count.to_string(), "-f", "gif",
        ]));
    }
    a.push(arg_path(&out.temp).into());
    if dur.unwrap_or(0.0) > 60.0 && g.duration.is_none() {
        ctx.note("GIFs longos ficam muito grandes; considere definir uma duração.");
    }
    ctx.set_total_weight(1.0);
    ctx.run(ff_step("Gerando animação", a, dur)).await?;
    Ok(())
}

pub async fn frames(ctx: &ExecContext, input: &Path, f: &Frames) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    ctx.set_total_weight(1.0);
    match f {
        Frames::At { time, format } => {
            let ext = if format == "png" { "png" } else { "jpg" };
            let Some(out) = ctx.output_for(input, "image", ext)? else {
                return Ok(());
            };
            let mut a = base_args();
            a.extend(os(&["-ss", &format!("{time:.3}")]));
            a.extend(input_args(input));
            a.extend(os(&[
                "-map",
                "0:V:0",
                "-frames:v",
                "1",
                "-q:v",
                "2",
                "-update",
                "1",
            ]));
            a.push(arg_path(&out.temp).into());
            ctx.run(ff_step("Extraindo quadro", a, None)).await?;
        }
        Frames::Every { seconds, format } => {
            let ext = if format == "png" { "png" } else { "jpg" };
            let Some(out) = ctx.output_dir_for(input, "image", " (quadros)")? else {
                return Ok(());
            };
            let mut a = base_args();
            a.extend(input_args(input));
            a.extend(os(&[
                "-map",
                "0:V:0",
                "-vf",
                &format!("fps=1/{:.3}", seconds.max(0.04)),
                "-q:v",
                "2",
            ]));
            a.push(arg_path(&out.temp.join(format!("quadro_%05d.{ext}"))).into());
            ctx.run(ff_step("Extraindo quadros", a, info.duration))
                .await?;
        }
        Frames::ContactSheet {
            columns,
            rows,
            width,
        } => {
            let (cols, rows) = ((*columns).clamp(1, 20), (*rows).clamp(1, 20));
            let n = (cols * rows) as f64;
            let d = info
                .duration
                .ok_or_else(|| AppError::invalid("Duração desconhecida."))?;
            let tile_w = (*width).clamp(320, 8000) / cols;
            let Some(out) = ctx.output_for(input, "image", "jpg")? else {
                return Ok(());
            };
            let mut a = base_args();
            a.extend(input_args(input));
            a.extend(os(&[
                "-map", "0:V:0",
                "-vf", &format!("fps={:.6},scale={tile_w}:-2,tile={cols}x{rows}:padding=4:margin=4:color=0x111827", n / d),
                "-frames:v", "1", "-q:v", "3", "-update", "1",
            ]));
            a.push(arg_path(&out.temp).into());
            ctx.run(ff_step("Gerando folha de miniaturas", a, info.duration))
                .await?;
        }
    }
    Ok(())
}

pub async fn remux(ctx: &ExecContext, input: &Path, r: &Remux, repair: bool) -> AppResult<()> {
    let (info, _) = if repair {
        probe::probe(input).await.unwrap_or_default_media()
    } else {
        probe::probe(input).await?
    };
    let c = if repair {
        formats::container("mkv").unwrap()
    } else if r.container.is_empty() {
        same_or_mp4(ctx, input)
    } else {
        container_or_err(&r.container)?
    };
    let Some(out) = ctx.output_for(input, "video", c.ext)? else {
        return Ok(());
    };
    let mut a = base_args();
    if repair {
        a.extend(os(&[
            "-err_detect",
            "ignore_err",
            "-fflags",
            "+genpts+discardcorrupt+igndts",
        ]));
    }
    a.extend(input_args(input));
    a.extend(os(&["-map", "0:V?", "-map", "0:a?"]));
    if c.ext == "mkv" {
        a.extend(os(&["-map", "0:s?"]));
    }
    a.extend(os(&["-c", "copy", "-ignore_unknown"]));
    if c.ext == "mp4" {
        a.extend(os(&["-movflags", "+faststart"]));
    }
    a.extend(os(&["-f", c.muxer]));
    a.push(arg_path(&out.temp).into());
    ctx.set_total_weight(1.0);
    ctx.run(ff_step(
        if repair { "Recuperando" } else { "Remux" },
        a,
        info.duration,
    ))
    .await?;
    validate_media(ctx, &out.temp, false, false, None).await?;
    if repair {
        ctx.note("Tentativa de recuperação concluída em MKV. Partes corrompidas podem estar ausentes; o original não foi alterado.");
    }
    Ok(())
}

trait ProbeOr {
    fn unwrap_or_default_media(self) -> (MediaInfo, serde_json::Value);
}
impl ProbeOr for AppResult<(MediaInfo, serde_json::Value)> {
    fn unwrap_or_default_media(self) -> (MediaInfo, serde_json::Value) {
        self.unwrap_or_else(|_| (MediaInfo::default(), serde_json::Value::Null))
    }
}

pub async fn hls(ctx: &ExecContext, input: &Path, h: &Hls) -> AppResult<()> {
    let (info, _) = probe::probe(input).await?;
    let src_h = info.display_size().map(|d| d.1).unwrap_or(720);
    let mut rends: Vec<u32> = h
        .renditions
        .iter()
        .copied()
        .filter(|r| *r >= 144 && *r <= src_h.max(144))
        .collect();
    rends.sort();
    rends.dedup();
    if rends.is_empty() {
        rends.push(src_h.min(720));
    }
    let Some(out) = ctx.output_dir_for(input, "video", " (HLS)")? else {
        return Ok(());
    };
    let enc = encoders::cpu_encoder(&ctx.caps, "h264")?;
    ctx.set_total_weight(rends.len() as f64);
    let mut master = String::from("#EXTM3U\n#EXT-X-VERSION:3\n");
    for r in &rends {
        let kbps = match r {
            0..=240 => 400,
            241..=360 => 800,
            361..=480 => 1400,
            481..=720 => 2800,
            721..=1080 => 5000,
            _ => 9000,
        };
        let mut a = base_args();
        a.extend(input_args(input));
        a.extend(os(&[
            "-map",
            "0:V:0",
            "-map",
            "0:a:0?",
            "-vf",
            &format!("scale=-2:{r},format=yuv420p"),
            "-c:v",
            &enc.encoder,
        ]));
        a.extend(
            encoders::bitrate_args(&enc, kbps)
                .into_iter()
                .map(OsString::from),
        );
        a.extend(os(&[
            "-g",
            "48",
            "-sc_threshold",
            "0",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-ac",
            "2",
            "-f",
            "hls",
            "-hls_time",
            &h.segment_seconds.clamp(2, 30).to_string(),
            "-hls_playlist_type",
            "vod",
            "-hls_segment_filename",
        ]));
        a.push(arg_path(&out.temp.join(format!("{r}p_%04d.ts"))).into());
        a.push(arg_path(&out.temp.join(format!("{r}p.m3u8"))).into());
        ctx.run(ff_step(format!("HLS {r}p"), a, info.duration))
            .await?;
        let w = (src_h as f64).max(1.0);
        let width = info
            .display_size()
            .map(|d| even(d.0 as f64 * *r as f64 / w))
            .unwrap_or(r * 16 / 9);
        master.push_str(&format!(
            "#EXT-X-STREAM-INF:BANDWIDTH={},RESOLUTION={width}x{r}\n{r}p.m3u8\n",
            (kbps + 128) * 1000
        ));
    }
    std::fs::write(out.temp.join("master.m3u8"), master)?;
    ctx.note("Pasta HLS pronta: abra master.m3u8 em um servidor web local ou player compatível.");
    Ok(())
}

pub async fn images_to_video(
    ctx: &ExecContext,
    inputs: &[PathBuf],
    s: &ImagesToVideo,
) -> AppResult<()> {
    if inputs.is_empty() {
        return Err(AppError::invalid("Selecione imagens."));
    }
    let c = container_or_err(&s.container)?;
    let (w, h) = (
        even(s.width.clamp(16, 7680) as f64),
        even(s.height.clamp(16, 4320) as f64),
    );
    let per = s.seconds_per_image.clamp(0.1, 3600.0);
    let fps = s.fps.clamp(1, 60);
    let bg = sanitize_color(&s.background);
    let dir = ctx.final_dir_for(Some(&inputs[0]), "video")?;
    let Some(out) = ctx.reserve_output(
        &dir,
        &format!("{} (apresentação)", file_stem(&inputs[0])),
        c.ext,
        false,
    )?
    else {
        return Ok(());
    };
    let enc = encoders::cpu_encoder(&ctx.caps, c.default_video)?;
    let mut a = base_args();
    for i in inputs {
        a.extend(os(&["-loop", "1", "-t", &format!("{per:.3}")]));
        a.extend(input_args(i));
    }
    let audio = s
        .audio_path
        .as_deref()
        .filter(|p| !p.is_empty())
        .map(crate::security::paths::validate_input_file)
        .transpose()?;
    if let Some(au) = &audio {
        a.extend(input_args(au));
    }
    let mut fc = String::new();
    let mut cat = String::new();
    for i in 0..inputs.len() {
        fc.push_str(&format!(
            "[{i}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color={bg},setsar=1,fps={fps},format=yuv420p[v{i}];"
        ));
        cat.push_str(&format!("[v{i}]"));
    }
    fc.push_str(&format!("{cat}concat=n={}:v=1:a=0[vout]", inputs.len()));
    a.extend(os(&["-filter_complex", &fc, "-map", "[vout]"]));
    if audio.is_some() {
        a.extend(os(&[
            "-map",
            &format!("{}:a:0", inputs.len()),
            "-c:a",
            &encoders::audio_encoder(&ctx.caps, c.default_audio)?,
            "-shortest",
        ]));
    }
    a.extend(os(&["-c:v", &enc.encoder]));
    a.extend(
        encoders::quality_args(&enc, 75)
            .into_iter()
            .map(OsString::from),
    );
    if c.ext == "mp4" {
        a.extend(os(&["-movflags", "+faststart"]));
    }
    a.extend(os(&["-f", c.muxer]));
    a.push(arg_path(&out.temp).into());
    let total = per * inputs.len() as f64;
    ctx.set_total_weight(1.0);
    ctx.run(ff_step("Criando vídeo", a, Some(total))).await?;
    validate_media(ctx, &out.temp, true, false, None).await?;
    Ok(())
}

/// Aceita somente nomes de cor simples ou #RRGGBB.
pub fn sanitize_color(c: &str) -> String {
    let c = c.trim();
    if c.starts_with('#') && c.len() == 7 && c[1..].chars().all(|x| x.is_ascii_hexdigit()) {
        return format!("0x{}", &c[1..]);
    }
    if !c.is_empty() && c.len() <= 20 && c.chars().all(|x| x.is_ascii_alphabetic()) {
        return c.to_string();
    }
    "black".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::ffmpeg::probe::StreamInfo;

    fn info(w: u32, h: u32) -> MediaInfo {
        MediaInfo {
            streams: vec![StreamInfo {
                kind: "video".into(),
                width: Some(w),
                height: Some(h),
                ..Default::default()
            }],
            duration: Some(10.0),
            ..Default::default()
        }
    }

    #[test]
    fn scale_keeps_aspect_and_no_upscale() {
        let s = VideoConvert {
            height: Some(720),
            ..Default::default()
        };
        let f = scale_filters(&info(1920, 1080), &s);
        assert!(f[0].starts_with("scale=1280:720"), "{f:?}");
        let f = scale_filters(&info(640, 360), &s);
        assert!(f[0].starts_with("scale=640:360"), "no upscale: {f:?}");
        let v = VideoConvert {
            aspect: "9:16".into(),
            fit: FitMode::Crop,
            ..Default::default()
        };
        let f = scale_filters(&info(1920, 1080), &v);
        assert!(f.iter().any(|x| x.starts_with("crop=608:1080")), "{f:?}");
    }

    #[test]
    fn colors_sanitized() {
        assert_eq!(sanitize_color("#22D3EE"), "0x22D3EE");
        assert_eq!(sanitize_color("white"), "white");
        assert_eq!(sanitize_color("red;drop"), "black");
    }
}
