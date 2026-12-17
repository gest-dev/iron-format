//! Motor de imagens (ImageMagick) com política restritiva e limites de recursos.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::context::ExecContext;
use super::ffmpeg::{ext_of, file_stem};
use super::pdfgen;
use super::process::Step;
use crate::domain::error::{AppError, AppResult};
use crate::domain::ops::*;
use crate::security::exec;

/// Política adicional do IronFormat (soma-se à política do sistema).
const POLICY_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE policymap [
<!ELEMENT policymap (policy)*>
<!ATTLIST policymap xmlns CDATA #FIXED "">
<!ELEMENT policy EMPTY>
<!ATTLIST policy xmlns CDATA #FIXED "">
<!ATTLIST policy domain NMTOKEN #REQUIRED>
<!ATTLIST policy name NMTOKEN #IMPLIED>
<!ATTLIST policy pattern CDATA #IMPLIED>
<!ATTLIST policy rights NMTOKEN #IMPLIED>
<!ATTLIST policy stealth NMTOKEN #IMPLIED>
<!ATTLIST policy value CDATA #IMPLIED>
]>
<policymap>
  <policy domain="resource" name="memory" value="1GiB"/>
  <policy domain="resource" name="map" value="2GiB"/>
  <policy domain="resource" name="area" value="256MP"/>
  <policy domain="resource" name="width" value="32KP"/>
  <policy domain="resource" name="height" value="32KP"/>
  <policy domain="resource" name="disk" value="4GiB"/>
  <policy domain="resource" name="time" value="600"/>
  <policy domain="coder" rights="none" pattern="{MVG,MSL,URL,HTTP,HTTPS,FTP,EPHEMERAL,SHOW,WIN,X,PLT,SCRIPT}"/>
  <policy domain="coder" rights="none" pattern="{PS,PS2,PS3,EPS,EPI,EPSF,EPSI,XPS}"/>
  <policy domain="coder" rights="write" pattern="PDF"/>
  <policy domain="path" rights="none" pattern="@*"/>
  <policy domain="delegate" rights="none" pattern="{gs,gs-color,gs-mono,ps:*,eps:*,mpeg:*,http,https}"/>
</policymap>
"#;

/// Programa ImageMagick disponível (IM7 `magick` ou IM6 `convert`).
pub fn magick() -> AppResult<&'static str> {
    if exec::resolve("magick").is_some() {
        Ok("magick")
    } else if exec::resolve("convert").is_some() {
        Ok("convert")
    } else {
        Err(AppError::missing("magick", "imagemagick"))
    }
}

fn policy_dir() -> AppResult<PathBuf> {
    let d = crate::platform::xdg::cache_dir().join("magick-policy");
    crate::platform::xdg::ensure_private_dir(&d)?;
    let f = d.join("policy.xml");
    if std::fs::read_to_string(&f).ok().as_deref() != Some(POLICY_XML) {
        std::fs::write(&f, POLICY_XML)?;
    }
    Ok(d)
}

pub fn im_step(label: &str, scratch: &Path) -> AppResult<Step> {
    let prog = magick()?;
    Ok(Step::new(prog, label)
        .env(
            "MAGICK_CONFIGURE_PATH",
            policy_dir()?.to_string_lossy().to_string(),
        )
        .env(
            "MAGICK_TEMPORARY_PATH",
            scratch.to_string_lossy().to_string(),
        )
        .env("MAGICK_THREAD_LIMIT", "4")
        .timeout(Duration::from_secs(900)))
}

/// Link com nome seguro para a entrada (evita interpretação de '[n]', 'fmt:' e '@').
pub fn safe_input(scratch: &Path, input: &Path, idx: usize) -> AppResult<PathBuf> {
    let ext: String = ext_of(input)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    let link = scratch.join(format!(
        "in-{idx}.{}",
        if ext.is_empty() { "bin" } else { &ext }
    ));
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(input, &link)?;
    Ok(link)
}

fn gravity(pos: &str) -> &'static str {
    match pos {
        "northwest" | "top_left" => "NorthWest",
        "north" | "top" => "North",
        "northeast" | "top_right" => "NorthEast",
        "west" => "West",
        "center" => "Center",
        "east" => "East",
        "southwest" | "bottom_left" => "SouthWest",
        "south" | "bottom" => "South",
        _ => "SouthEast",
    }
}

/// Cores: #RRGGBB, #RRGGBBAA ou nomes alfabéticos simples.
pub fn color(c: &str) -> String {
    let c = c.trim();
    let hex = c.strip_prefix('#').unwrap_or("");
    if (hex.len() == 6 || hex.len() == 8) && hex.chars().all(|x| x.is_ascii_hexdigit()) {
        return c.to_string();
    }
    if !c.is_empty() && c.len() <= 20 && c.chars().all(|x| x.is_ascii_alphabetic()) {
        return c.to_string();
    }
    "white".into()
}

/// Texto para -annotate: '%' escapado e '@' inicial neutralizado (leitura de arquivo).
pub fn annotate_text(t: &str) -> String {
    let mut s: String = t
        .chars()
        .filter(|c| !c.is_control())
        .take(300)
        .collect::<String>()
        .replace('%', "%%");
    if s.starts_with('@') {
        s.insert(0, ' ');
    }
    s
}

fn format_info(ctx: &ExecContext, ext: &str) -> AppResult<(&'static str, bool, bool)> {
    let f = super::formats::IMAGE_FORMATS
        .iter()
        .find(|f| f.0 == ext)
        .ok_or_else(|| AppError::unsupported(format!("Formato de imagem desconhecido: {ext}")))?;
    if let Some(s) = ctx.caps.image_formats.iter().find(|x| x.id == f.0) {
        if !s.write {
            return Err(AppError::unsupported(format!(
                "Gravação de {} não está disponível neste computador.",
                f.2
            ))
            .with_hint(
                "O delegate/encoder correspondente não está instalado. Escolha outro formato.",
            ));
        }
    }
    Ok((f.1, f.3, f.4))
}

pub fn convert_args(
    spec: &ImageConvert,
    input: &Path,
    out: &Path,
    im_fmt: &str,
    alpha: bool,
    animated: bool,
) -> Vec<OsString> {
    let mut a: Vec<OsString> = Vec::new();
    let mut src = input.to_string_lossy().to_string();
    if !(animated && spec.preserve_animation) {
        src.push_str("[0]");
    }
    a.push(src.into());
    if spec.auto_orient {
        a.push("-auto-orient".into());
    }
    if animated && spec.preserve_animation {
        a.push("-coalesce".into());
    }
    if let Some(r) = &spec.crop {
        if r.w > 0 && r.h > 0 {
            a.extend([
                "-crop".into(),
                format!("{}x{}+{}+{}", r.w, r.h, r.x, r.y).into(),
                "+repage".into(),
            ]);
        }
    }
    if spec.rotate % 360 != 0 {
        a.extend([
            "-background".into(),
            color(&spec.background).into(),
            "-rotate".into(),
            spec.rotate.to_string().into(),
        ]);
    }
    if spec.flip {
        a.push("-flip".into());
    }
    if spec.flop {
        a.push("-flop".into());
    }
    let shrink = if spec.no_upscale { ">" } else { "" };
    match spec.resize {
        ResizeMode::Pixels => {
            let (w, h) = (spec.width.unwrap_or(0), spec.height.unwrap_or(0));
            let geo = match (w, h) {
                (0, 0) => None,
                (w, 0) => Some(format!("{w}")),
                (0, h) => Some(format!("x{h}")),
                (w, h) => Some(format!("{w}x{h}")),
            };
            if let Some(g) = geo {
                match spec.fit {
                    FitMode::Stretch => a.extend(["-resize".into(), format!("{g}!").into()]),
                    FitMode::Crop if w > 0 && h > 0 => a.extend([
                        "-resize".into(),
                        format!("{g}^").into(),
                        "-gravity".into(),
                        "center".into(),
                        "-extent".into(),
                        g.clone().into(),
                    ]),
                    FitMode::Pad if w > 0 && h > 0 => a.extend([
                        "-resize".into(),
                        format!("{g}{shrink}").into(),
                        "-background".into(),
                        color(&spec.background).into(),
                        "-gravity".into(),
                        "center".into(),
                        "-extent".into(),
                        g.clone().into(),
                    ]),
                    _ => a.extend(["-resize".into(), format!("{g}{shrink}").into()]),
                }
            }
        }
        ResizeMode::Percent => {
            if let Some(p) = spec.percent.filter(|p| *p > 0.0) {
                let p = if spec.no_upscale {
                    p.min(100.0)
                } else {
                    p.min(1000.0)
                };
                a.extend(["-resize".into(), format!("{p}%").into()]);
            }
        }
        ResizeMode::MaxSide => {
            if let Some(m) = spec.max_side.filter(|m| *m > 0) {
                a.extend(["-resize".into(), format!("{m}x{m}{shrink}").into()]);
            }
        }
        ResizeMode::None => {}
    }
    if spec.brightness != 0.0 || spec.contrast != 0.0 {
        a.extend([
            "-brightness-contrast".into(),
            format!(
                "{:.0}x{:.0}",
                spec.brightness.clamp(-100.0, 100.0),
                spec.contrast.clamp(-100.0, 100.0)
            )
            .into(),
        ]);
    }
    if (spec.saturation - 100.0).abs() > 0.01 {
        a.extend([
            "-modulate".into(),
            format!("100,{:.0},100", spec.saturation.clamp(0.0, 300.0)).into(),
        ]);
    }
    if spec.sharpen > 0.0 {
        a.extend([
            "-sharpen".into(),
            format!("0x{:.2}", spec.sharpen.clamp(0.0, 10.0)).into(),
        ]);
    }
    if spec.grayscale {
        a.extend(["-colorspace".into(), "Gray".into()]);
    }
    if spec.border > 0 {
        a.extend([
            "-bordercolor".into(),
            color(&spec.border_color).into(),
            "-border".into(),
            spec.border.min(2000).to_string().into(),
        ]);
    }
    if let Some(t) = spec.watermark_text.as_deref().filter(|t| !t.is_empty()) {
        let op = spec.watermark_opacity.clamp(0.05, 1.0);
        a.extend([
            "-gravity".into(),
            gravity(&spec.watermark_position).into(),
            "-fill".into(),
            format!("rgba(255,255,255,{op:.2})").into(),
            "-stroke".into(),
            format!("rgba(0,0,0,{:.2})", op * 0.6).into(),
            "-strokewidth".into(),
            "1".into(),
            "-pointsize".into(),
            "%[fx:max(14,w/25)]".into(),
            "-annotate".into(),
            "+24+24".into(),
            annotate_text(t).into(),
        ]);
    }
    if let Some(wm) = spec.watermark_image.as_deref().filter(|t| !t.is_empty()) {
        let op = spec.watermark_opacity.clamp(0.05, 1.0);
        a.extend([
            "(".into(),
            wm.into(),
            "-alpha".into(),
            "set".into(),
            "-channel".into(),
            "A".into(),
            "-evaluate".into(),
            "multiply".into(),
            format!("{op:.2}").into(),
            "+channel".into(),
            ")".into(),
            "-gravity".into(),
            gravity(&spec.watermark_position).into(),
            "-geometry".into(),
            "+24+24".into(),
            "-composite".into(),
        ]);
    }
    if !alpha {
        a.extend([
            "-background".into(),
            color(&spec.background).into(),
            "-alpha".into(),
            "remove".into(),
            "-alpha".into(),
            "off".into(),
        ]);
    }
    if spec.strip_metadata {
        if spec.keep_icc {
            a.extend(["+profile".into(), "!icc,*".into()]);
        } else {
            a.push("-strip".into());
        }
    }
    a.extend([
        "-quality".into(),
        spec.quality.clamp(1, 100).to_string().into(),
    ]);
    if let Some(kb) = spec.target_size_kb.filter(|k| *k > 0) {
        match im_fmt {
            "JPEG" => a.extend(["-define".into(), format!("jpeg:extent={kb}KB").into()]),
            "WEBP" => a.extend([
                "-define".into(),
                format!("webp:target-size={}", kb as u64 * 1024).into(),
            ]),
            _ => {}
        }
    }
    if im_fmt == "WEBP" && animated && spec.preserve_animation {
        a.extend(["-loop".into(), "0".into()]);
    }
    if animated && spec.preserve_animation && im_fmt == "GIF" {
        a.extend(["-layers".into(), "Optimize".into()]);
    }
    a.push(format!("{im_fmt}:{}", out.to_string_lossy()).into());
    a
}

/// Frames de uma imagem (para saber se é animada) — `identify` pode não existir; usa magick.
async fn frame_count(ctx: &ExecContext, input: &Path) -> u32 {
    let Ok(scratch) = ctx.scratch_dir() else {
        return 1;
    };
    let Ok(mut s) = im_step("Lendo imagem", &scratch) else {
        return 1;
    };
    if s.program == "magick" {
        s.args = vec![
            "identify".into(),
            "-format".into(),
            "%n\n".into(),
            input.into(),
        ];
    } else {
        return 1;
    }
    s = s.capture().timeout(Duration::from_secs(60));
    match super::process::run_step(&s, &ctx.ctl, |_| {}, |_| {}).await {
        Ok(o) => o
            .stdout
            .lines()
            .next()
            .and_then(|l| l.trim().parse().ok())
            .unwrap_or(1),
        Err(_) => 1,
    }
}

pub async fn convert(ctx: &ExecContext, input: &Path, spec: &ImageConvert) -> AppResult<()> {
    let ext = if spec.format == "jpeg" {
        "jpg".to_string()
    } else {
        spec.format.clone()
    };
    if ext == "pdf" {
        return images_to_pdf(ctx, &[input.to_path_buf()], &ImagesToPdf::default()).await;
    }
    let (im_fmt, alpha, anim_ok) = format_info(ctx, &ext)?;
    let scratch = ctx.scratch_dir()?;
    let mut src = safe_input(&scratch, input, 0)?;
    // HEIC/HEIF: decodificação dedicada com heif-convert quando disponível.
    let in_ext = ext_of(input);
    if (in_ext == "heic" || in_ext == "heif") && exec::resolve("heif-convert").is_some() {
        let png = scratch.join("heif.png");
        ctx.run(
            Step::new("heif-convert", "Decodificando HEIC")
                .arg(&src)
                .arg(&png)
                .weight(0.0),
        )
        .await?;
        src = png;
    }
    let animated = anim_ok && spec.preserve_animation && frame_count(ctx, &src).await > 1;
    let base = if spec.rename_template.is_empty() {
        file_stem(input)
    } else {
        spec.rename_template
            .replace("{name}", &file_stem(input))
            .replace("{ext}", &in_ext)
    };
    let dir = ctx.final_dir_for(Some(input), "image")?;
    let Some(out) = ctx.reserve_output(&dir, &base, &ext, false)? else {
        return Ok(());
    };
    let mut wm_spec = spec.clone();
    if let Some(w) = spec.watermark_image.as_deref().filter(|s| !s.is_empty()) {
        let wp = crate::security::paths::validate_input_file(w)?;
        wm_spec.watermark_image = Some(safe_input(&scratch, &wp, 1)?.to_string_lossy().to_string());
    }
    let mut step = im_step("Convertendo imagem", &scratch)?;
    step.args = convert_args(&wm_spec, &src, &out.temp, im_fmt, alpha, animated);
    ctx.set_total_weight(1.0);
    ctx.run(step).await?;
    if spec.strip_gps
        && !spec.strip_metadata
        && exec::resolve("exiftool").is_some()
        && matches!(
            ext.as_str(),
            "jpg" | "tiff" | "webp" | "png" | "heic" | "avif"
        )
    {
        let r = ctx
            .run(
                Step::new("exiftool", "Removendo localização")
                    .args(["-q", "-overwrite_original", "-gps:all=", "-xmp:geotag="])
                    .arg(&out.temp)
                    .weight(0.0)
                    .ok_code(1),
            )
            .await;
        if r.is_err() {
            ctx.note("Não foi possível remover a localização GPS deste formato.");
        }
    }
    if spec.target_size_kb.is_some() && !matches!(im_fmt, "JPEG" | "WEBP") {
        ctx.note(
            "Tamanho alvo só é aplicado a JPEG e WebP; outros formatos usam a qualidade escolhida.",
        );
    }
    if let Some(kb) = spec.target_size_kb {
        let got = std::fs::metadata(&out.temp)
            .map(|m| m.len() / 1024)
            .unwrap_or(0);
        ctx.note(format!("Tamanho final: {got} KB (alvo {kb} KB)."));
    }
    Ok(())
}

pub async fn icon(ctx: &ExecContext, inputs: &[PathBuf], spec: &ImageIcon) -> AppResult<()> {
    let input = inputs
        .first()
        .ok_or_else(|| AppError::invalid("Selecione uma imagem."))?;
    format_info(ctx, "ico")?;
    let mut sizes: Vec<u32> = spec
        .sizes
        .iter()
        .copied()
        .filter(|s| (8..=256).contains(s))
        .collect();
    if sizes.is_empty() {
        sizes = vec![16, 32, 48, 256];
    }
    let scratch = ctx.scratch_dir()?;
    let src = safe_input(&scratch, input, 0)?;
    let Some(out) = ctx.output_for(input, "image", "ico")? else {
        return Ok(());
    };
    let mut s = im_step("Gerando ícone", &scratch)?;
    s.args = vec![
        format!("{}[0]", src.to_string_lossy()).into(),
        "-background".into(),
        "none".into(),
        "-define".into(),
        format!(
            "icon:auto-resize={}",
            sizes
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join(",")
        )
        .into(),
        format!("ICO:{}", out.temp.to_string_lossy()).into(),
    ];
    if inputs.len() > 1 {
        ctx.note("O ícone usa somente a primeira imagem selecionada.");
    }
    ctx.set_total_weight(1.0);
    ctx.run(s).await?;
    Ok(())
}

pub async fn montage(ctx: &ExecContext, inputs: &[PathBuf], m: &ImageMontage) -> AppResult<()> {
    if inputs.is_empty() {
        return Err(AppError::invalid("Selecione imagens."));
    }
    let ext = if m.format == "png" { "png" } else { "jpg" };
    let scratch = ctx.scratch_dir()?;
    let dir = ctx.final_dir_for(Some(&inputs[0]), "image")?;
    let Some(out) = ctx.reserve_output(
        &dir,
        &format!("{} (montagem)", file_stem(&inputs[0])),
        ext,
        false,
    )?
    else {
        return Ok(());
    };
    let mut s = im_step("Montando", &scratch)?;
    if s.program != "magick" {
        return Err(AppError::unsupported(
            "Montagem requer ImageMagick 7 (comando 'magick').",
        ));
    }
    let tile = m.tile_size.clamp(32, 2048);
    let mut args: Vec<OsString> = vec!["montage".into()];
    for (i, p) in inputs.iter().enumerate().take(500) {
        args.push(format!("{}[0]", safe_input(&scratch, p, i)?.to_string_lossy()).into());
    }
    args.extend([
        "-tile".into(),
        format!("{}x", m.columns.clamp(1, 50)).into(),
        "-geometry".into(),
        format!("{tile}x{tile}+{s}+{s}", s = m.spacing.min(200)).into(),
        "-background".into(),
        color(&m.background).into(),
        "-quality".into(),
        "90".into(),
        format!(
            "{}:{}",
            if ext == "png" { "PNG" } else { "JPEG" },
            out.temp.to_string_lossy()
        )
        .into(),
    ]);
    s.args = args;
    ctx.set_total_weight(1.0);
    ctx.run(s).await?;
    Ok(())
}

/// Imagens → PDF. JPEGs entram sem recompressão; demais formatos viram JPEG (fundo branco).
pub async fn images_to_pdf(
    ctx: &ExecContext,
    inputs: &[PathBuf],
    spec: &ImagesToPdf,
) -> AppResult<()> {
    if inputs.is_empty() {
        return Err(AppError::invalid("Selecione imagens."));
    }
    let scratch = ctx.scratch_dir()?;
    let dir = ctx.final_dir_for(Some(&inputs[0]), "pdf")?;
    let name = if inputs.len() > 1 {
        format!("{} (+{})", file_stem(&inputs[0]), inputs.len() - 1)
    } else {
        file_stem(&inputs[0])
    };
    let Some(out) = ctx.reserve_output(&dir, &name, "pdf", false)? else {
        return Ok(());
    };
    ctx.set_total_weight(inputs.len() as f64 + 0.1);
    let mut pages = Vec::new();
    for (i, p) in inputs.iter().enumerate() {
        ctx.check_cancel()?;
        let data = std::fs::read(p)?;
        let jpeg = match pdfgen::jpeg_info(&data) {
            // JPEG com orientação EXIF diferente de 1 é normalizado para não sair girado.
            Some(_) if !has_exif_rotation(&data) => data,
            _ => {
                let src = safe_input(&scratch, p, i)?;
                let tmp = scratch.join(format!("page-{i}.jpg"));
                let mut s = im_step(&format!("Preparando página {}", i + 1), &scratch)?;
                s.args = vec![
                    format!("{}[0]", src.to_string_lossy()).into(),
                    "-auto-orient".into(),
                    "-background".into(),
                    "white".into(),
                    "-alpha".into(),
                    "remove".into(),
                    "-alpha".into(),
                    "off".into(),
                    "-colorspace".into(),
                    "sRGB".into(),
                    "-quality".into(),
                    spec.quality.clamp(10, 100).to_string().into(),
                    format!("JPEG:{}", tmp.to_string_lossy()).into(),
                ];
                ctx.run(s).await?;
                std::fs::read(&tmp)?
            }
        };
        let (w, h, c) =
            pdfgen::jpeg_info(&jpeg).ok_or_else(|| AppError::engine("JPEG inválido"))?;
        pages.push(pdfgen::JpegPage {
            data: jpeg,
            width: w,
            height: h,
            components: c,
        });
    }
    let page = match spec.page_size.as_str() {
        "a4" => Some((595.28, 841.89)),
        "letter" => Some((612.0, 792.0)),
        "a4_landscape" => Some((841.89, 595.28)),
        _ => None,
    };
    let margin = spec.margin_mm.min(100) as f64 * 72.0 / 25.4;
    std::fs::write(&out.temp, pdfgen::images_pdf(&pages, page, margin))?;
    Ok(())
}

/// Detecta orientação EXIF diferente de 1 (procura a tag 0x0112 no segmento APP1).
fn has_exif_rotation(data: &[u8]) -> bool {
    let n = data.len().min(65536);
    let d = &data[..n];
    let Some(pos) = d.windows(6).position(|w| w == b"Exif\0\0") else {
        return false;
    };
    let tiff = &d[pos + 6..];
    if tiff.len() < 8 {
        return false;
    }
    let le = &tiff[0..2] == b"II";
    let rd16 = |b: &[u8]| {
        if le {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        }
    };
    let rd32 = |b: &[u8]| {
        if le {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        }
    };
    let ifd = rd32(&tiff[4..8]) as usize;
    if ifd + 2 > tiff.len() {
        return false;
    }
    let count = rd16(&tiff[ifd..]) as usize;
    for i in 0..count {
        let e = ifd + 2 + i * 12;
        if e + 12 > tiff.len() {
            break;
        }
        if rd16(&tiff[e..]) == 0x0112 {
            return rd16(&tiff[e + 8..]) != 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn annotate_is_neutralized() {
        assert_eq!(annotate_text("@/etc/passwd"), " @/etc/passwd");
        assert_eq!(annotate_text("50%"), "50%%");
    }
    #[test]
    fn resize_args() {
        let s = ImageConvert {
            resize: ResizeMode::MaxSide,
            max_side: Some(800),
            ..Default::default()
        };
        let a = convert_args(
            &s,
            Path::new("/x/in-0.png"),
            Path::new("/x/out.jpg"),
            "JPEG",
            false,
            false,
        );
        let v: Vec<String> = a.iter().map(|x| x.to_string_lossy().to_string()).collect();
        assert!(v.contains(&"800x800>".to_string()));
        assert!(v.last().unwrap().starts_with("JPEG:"));
        assert!(v.contains(&"remove".to_string()));
        assert_eq!(color("#22d3ee"), "#22d3ee");
        assert_eq!(color("red)\"; rm"), "white");
    }
}
