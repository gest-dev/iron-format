//! Documentos e PDF: QPDF, Poppler, Ghostscript, Tesseract e LibreOffice headless.
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use super::context::ExecContext;
use super::ffmpeg::{ext_of, file_stem};
use super::pdfgen::{self, OverlayText};
use super::process::{run_step, JobControl, Step};
use crate::domain::error::{AppError, AppResult};
use crate::domain::ops::*;
use crate::security::exec;
use crate::security::paths::arg_path;

#[derive(Debug, Clone, Serialize, Default)]
pub struct PdfInfo {
    pub pages: u32,
    pub encrypted: bool,
    pub title: Option<String>,
    pub author: Option<String>,
    pub producer: Option<String>,
    pub page_size: Option<String>,
    pub pdf_version: Option<String>,
    pub has_text: Option<bool>,
    pub signed: bool,
    pub page_sizes: Vec<(f64, f64)>,
}

fn kv(text: &str, key: &str) -> Option<String> {
    text.lines()
        .find_map(|l| {
            l.strip_prefix(&format!("{key}:"))
                .map(|v| v.trim().to_string())
        })
        .filter(|v| !v.is_empty())
}

/// Assinatura digital presente? (procura /ByteRange e /Sig no arquivo)
pub fn has_signature(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else {
        return false;
    };
    if meta.len() > 300 * 1024 * 1024 {
        return false;
    }
    std::fs::read(p)
        .map(|d| d.windows(10).any(|w| w == b"/ByteRange") && d.windows(4).any(|w| w == b"/Sig"))
        .unwrap_or(false)
}

pub async fn pdf_info(p: &Path) -> AppResult<PdfInfo> {
    let ctl = JobControl::new();
    let s = Step::new("pdfinfo", "pdfinfo")
        .args(["-f", "1", "-l", "100000"])
        .arg(arg_path(p))
        .capture()
        .timeout(Duration::from_secs(60))
        .ok_code(1);
    let out = run_step(&s, &ctl, |_| {}, |_| {}).await?;
    let t = out.stdout;
    let mut info = PdfInfo {
        pages: kv(&t, "Pages").and_then(|v| v.parse().ok()).unwrap_or(0),
        encrypted: kv(&t, "Encrypted").is_some_and(|v| v.starts_with("yes")),
        title: kv(&t, "Title"),
        author: kv(&t, "Author"),
        producer: kv(&t, "Producer"),
        page_size: kv(&t, "Page size"),
        pdf_version: kv(&t, "PDF version"),
        signed: has_signature(p),
        ..Default::default()
    };
    for l in t.lines() {
        // "Page    1 size: 612 x 792 pts (letter)"
        if l.starts_with("Page ") && l.contains(" size:") {
            if let Some(rest) = l.split(" size:").nth(1) {
                let nums: Vec<f64> = rest
                    .split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect();
                if nums.len() >= 2 {
                    info.page_sizes.push((nums[0], nums[1]));
                }
            }
        }
    }
    if info.pages == 0 && out.code != 0 {
        return Err(AppError::invalid(
            "Não foi possível ler o PDF (protegido por senha ou danificado).",
        ));
    }
    // Texto pesquisável na primeira página?
    if !info.encrypted && exec::resolve("pdftotext").is_some() {
        let s = Step::new("pdftotext", "pdftotext")
            .args(["-f", "1", "-l", "3", "-enc", "UTF-8"])
            .arg(arg_path(p))
            .arg("-")
            .capture()
            .timeout(Duration::from_secs(30));
        if let Ok(o) = run_step(&s, &ctl, |_| {}, |_| {}).await {
            info.has_text = Some(o.stdout.chars().filter(|c| c.is_alphanumeric()).count() > 20);
        }
    }
    Ok(info)
}

/// Converte "1-3,5,8-z" em intervalos 1-based, validando contra o total.
pub fn parse_ranges(spec: &str, total: u32) -> AppResult<Vec<(u32, u32)>> {
    let mut out = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let parse = |s: &str| -> AppResult<u32> {
            let s = s.trim();
            if s == "z" || s == "fim" {
                return Ok(total);
            }
            s.parse::<u32>()
                .map_err(|_| AppError::invalid(format!("Intervalo inválido: '{part}'")))
        };
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (parse(a)?, parse(b)?),
            None => {
                let v = parse(part)?;
                (v, v)
            }
        };
        if a == 0 || b == 0 || a > total || b > total {
            return Err(AppError::invalid(format!(
                "Página fora do documento ({total} páginas): '{part}'"
            )));
        }
        out.push((a.min(b), a.max(b)));
    }
    if out.is_empty() {
        return Err(AppError::invalid("Informe as páginas (ex.: 1-3,5)."));
    }
    Ok(out)
}

fn ranges_str(r: &[(u32, u32)]) -> String {
    r.iter()
        .map(|(a, b)| {
            if a == b {
                a.to_string()
            } else {
                format!("{a}-{b}")
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn qpdf() -> Step {
    Step::new("qpdf", "qpdf")
        .timeout(Duration::from_secs(1800))
        .ok_code(3)
}

/// O Ubuntu traz um perfil AppArmor para o qpdf que só permite abrir arquivos
/// .pdf/.json em pastas não ocultas da HOME, /tmp, /var/tmp, /mnt e /media.
/// Esta função imita essa regra para decidir quando preparar uma cópia.
fn qpdf_path_ok(p: &Path) -> bool {
    if !matches!(ext_of(p).as_str(), "pdf" | "json") {
        return false;
    }
    if let Some(home) = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_absolute())
    {
        if let Ok(rest) = p.strip_prefix(&home) {
            return rest.components().count() > 0
                && rest
                    .components()
                    .all(|c| !matches!(c, std::path::Component::ParentDir))
                && !rest.to_string_lossy().starts_with('.');
        }
    }
    ["/tmp/", "/var/tmp/", "/mnt/", "/media/"]
        .iter()
        .any(|d| p.starts_with(d))
}

/// Pasta de trabalho do qpdf: a pasta temporária privada do job dentro do destino
/// (permitida pelo perfil do qpdf quando o destino também é).
fn qpdf_dir(out: &super::context::PlannedOutput) -> PathBuf {
    out.temp
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| out.temp.clone())
}

/// Entrada que o qpdf consegue abrir: o próprio arquivo ou um link/cópia na pasta de trabalho.
fn qpdf_input(dir: &Path, input: &Path, n: usize) -> AppResult<PathBuf> {
    if qpdf_path_ok(input) {
        return Ok(input.to_path_buf());
    }
    let staged = dir.join(format!("qin-{n}.pdf"));
    let _ = std::fs::remove_file(&staged);
    if std::fs::hard_link(input, &staged).is_err() {
        std::fs::copy(input, &staged)?;
    }
    Ok(staged)
}

/// Executa o qpdf traduzindo bloqueios do AppArmor numa mensagem compreensível.
async fn run_qpdf(ctx: &ExecContext, s: Step) -> AppResult<()> {
    ctx.run(s).await.map(|_| ()).map_err(|e| {
        if e.hint.as_deref().unwrap_or("").contains("Permission denied") || e.message.contains("Permission denied") {
            AppError::engine("O qpdf não teve permissão para acessar a pasta de destino.").with_hint(
                "No Ubuntu o qpdf é restrito pelo AppArmor a pastas da sua pasta pessoal (não ocultas), /tmp, /mnt e /media. Escolha um destino dentro delas.",
            )
        } else {
            e
        }
    })
}

fn warn_signature(ctx: &ExecContext, p: &Path) {
    if has_signature(p) {
        ctx.note("Este PDF tem assinatura digital: a cópia modificada não terá assinatura válida.");
    }
}

async fn ensure_readable(p: &Path) -> AppResult<PdfInfo> {
    let i = pdf_info(p).await?;
    if i.encrypted {
        return Err(AppError::invalid("O PDF está protegido por senha.")
            .with_hint("Use 'Remover proteção' informando a senha antes desta operação."));
    }
    Ok(i)
}

pub async fn merge(ctx: &ExecContext, inputs: &[PathBuf]) -> AppResult<()> {
    if inputs.len() < 2 {
        return Err(AppError::invalid("Selecione pelo menos dois PDFs."));
    }
    for i in inputs {
        ensure_readable(i).await?;
        warn_signature(ctx, i);
    }
    let dir = ctx.final_dir_for(Some(&inputs[0]), "pdf")?;
    let Some(out) = ctx.reserve_output(
        &dir,
        &format!("{} (unido)", file_stem(&inputs[0])),
        "pdf",
        false,
    )?
    else {
        return Ok(());
    };
    let qd = qpdf_dir(&out);
    let mut s = qpdf().args(["--empty", "--pages"]);
    for (n, i) in inputs.iter().enumerate() {
        s = s.arg(arg_path(&qpdf_input(&qd, i, n)?));
    }
    s = s.arg("--").arg(arg_path(&out.temp));
    s.label = "Mesclando PDFs".into();
    ctx.set_total_weight(1.0);
    run_qpdf(ctx, s).await?;
    Ok(())
}

pub async fn split(ctx: &ExecContext, input: &Path, p: &PdfPages) -> AppResult<()> {
    let info = ensure_readable(input).await?;
    warn_signature(ctx, input);
    let Some(out) = ctx.output_dir_for(input, "pdf", " (páginas)")? else {
        return Ok(());
    };
    let stem = file_stem(input).replace('%', "_");
    let input = &qpdf_input(&qpdf_dir(&out), input, 0)?;
    if p.ranges.trim().is_empty() {
        let every = p.every.unwrap_or(1).max(1);
        let mut s = qpdf()
            .arg(format!("--split-pages={every}"))
            .arg(arg_path(input))
            .arg(arg_path(&out.temp.join(format!("{stem}-%d.pdf"))));
        s.label = "Dividindo".into();
        ctx.set_total_weight(1.0);
        run_qpdf(ctx, s).await?;
    } else {
        let ranges = parse_ranges(&p.ranges, info.pages)?;
        ctx.set_total_weight(ranges.len() as f64);
        for (i, r) in ranges.iter().enumerate() {
            let name = format!("{stem} - {:02} (p{}).pdf", i + 1, ranges_str(&[*r]));
            let mut s = qpdf()
                .arg("--empty")
                .arg("--pages")
                .arg(arg_path(input))
                .arg(ranges_str(&[*r]))
                .arg("--")
                .arg(arg_path(&out.temp.join(name)));
            s.label = format!("Parte {}", i + 1);
            run_qpdf(ctx, s).await?;
        }
    }
    Ok(())
}

pub async fn select_pages(
    ctx: &ExecContext,
    input: &Path,
    p: &PdfPages,
    delete: bool,
) -> AppResult<()> {
    let info = ensure_readable(input).await?;
    warn_signature(ctx, input);
    let ranges = parse_ranges(&p.ranges, info.pages)?;
    let keep: Vec<(u32, u32)> = if delete {
        let mut del = vec![false; info.pages as usize + 1];
        for (a, b) in &ranges {
            for x in *a..=*b {
                del[x as usize] = true;
            }
        }
        let kept: Vec<u32> = (1..=info.pages).filter(|x| !del[*x as usize]).collect();
        if kept.is_empty() {
            return Err(AppError::invalid(
                "Não é possível excluir todas as páginas.",
            ));
        }
        kept.into_iter().map(|x| (x, x)).collect()
    } else {
        ranges
    };
    let Some(out) = ctx.output_for(input, "pdf", "pdf")? else {
        return Ok(());
    };
    let qi = qpdf_input(&qpdf_dir(&out), input, 0)?;
    let mut s = qpdf()
        .arg("--empty")
        .arg("--pages")
        .arg(arg_path(&qi))
        .arg(ranges_str(&keep))
        .arg("--")
        .arg(arg_path(&out.temp));
    s.label = if delete {
        "Excluindo páginas".into()
    } else {
        "Extraindo páginas".into()
    };
    ctx.set_total_weight(1.0);
    run_qpdf(ctx, s).await?;
    Ok(())
}

pub async fn rotate(ctx: &ExecContext, input: &Path, r: &PdfRotate) -> AppResult<()> {
    let info = ensure_readable(input).await?;
    warn_signature(ctx, input);
    if ![90, 180, 270, -90].contains(&r.angle) {
        return Err(AppError::invalid("Ângulo deve ser 90, 180 ou 270."));
    }
    let range = if r.ranges.trim().is_empty() {
        "1-z".to_string()
    } else {
        ranges_str(&parse_ranges(&r.ranges, info.pages)?)
    };
    let Some(out) = ctx.output_for(input, "pdf", "pdf")? else {
        return Ok(());
    };
    let qi = qpdf_input(&qpdf_dir(&out), input, 0)?;
    let mut s = qpdf()
        .arg(arg_path(&qi))
        .arg(arg_path(&out.temp))
        .arg(format!("--rotate=+{}:{range}", r.angle.rem_euclid(360)));
    s.label = "Girando páginas".into();
    ctx.set_total_weight(1.0);
    run_qpdf(ctx, s).await?;
    Ok(())
}

pub async fn to_images(ctx: &ExecContext, input: &Path, p: &PdfToImages) -> AppResult<()> {
    let info = ensure_readable(input).await?;
    let Some(out) = ctx.output_dir_for(input, "image", " (imagens)")? else {
        return Ok(());
    };
    let fmt = match p.format.as_str() {
        "jpg" | "jpeg" => "-jpeg",
        "tiff" => "-tiff",
        _ => "-png",
    };
    let mut s = Step::new("pdftoppm", "Renderizando páginas")
        .arg(fmt)
        .arg("-r")
        .arg(p.dpi.clamp(36, 1200).to_string());
    if !p.ranges.trim().is_empty() {
        let r = parse_ranges(&p.ranges, info.pages)?;
        let (a, b) = (
            r.iter().map(|x| x.0).min().unwrap(),
            r.iter().map(|x| x.1).max().unwrap(),
        );
        s = s.args([
            "-f".to_string(),
            a.to_string(),
            "-l".to_string(),
            b.to_string(),
        ]);
    }
    s = s
        .arg(arg_path(input))
        .arg(arg_path(&out.temp.join("pagina")))
        .timeout(Duration::from_secs(3600));
    ctx.set_total_weight(1.0);
    ctx.run(s).await?;
    Ok(())
}

pub async fn to_text(ctx: &ExecContext, input: &Path) -> AppResult<()> {
    let info = ensure_readable(input).await?;
    let Some(out) = ctx.output_for(input, "document", "txt")? else {
        return Ok(());
    };
    let s = Step::new("pdftotext", "Extraindo texto")
        .args(["-layout", "-enc", "UTF-8"])
        .arg(arg_path(input))
        .arg(arg_path(&out.temp));
    ctx.set_total_weight(1.0);
    ctx.run(s).await?;
    if info.has_text == Some(false) {
        ctx.note("Pouco ou nenhum texto encontrado: o PDF parece escaneado. Use OCR para reconhecer o texto.");
    }
    if std::fs::metadata(&out.temp).map(|m| m.len()).unwrap_or(0) == 0 {
        std::fs::write(&out.temp, "\n")?;
    }
    Ok(())
}

pub async fn to_html(ctx: &ExecContext, input: &Path) -> AppResult<()> {
    ensure_readable(input).await?;
    let Some(out) = ctx.output_dir_for(input, "document", " (HTML)")? else {
        return Ok(());
    };
    let s = Step::new("pdftohtml", "Gerando HTML")
        .args(["-s", "-noframes", "-q", "-enc", "UTF-8"])
        .arg(arg_path(input))
        .arg(arg_path(&out.temp.join(
            crate::security::paths::sanitize_file_name(&file_stem(input)),
        )));
    ctx.set_total_weight(1.0);
    ctx.run(s).await?;
    ctx.note("HTML aproximado: o layout pode diferir do PDF original.");
    Ok(())
}

pub async fn extract_images(ctx: &ExecContext, input: &Path) -> AppResult<()> {
    ensure_readable(input).await?;
    let Some(out) = ctx.output_dir_for(input, "image", " (imagens incorporadas)")? else {
        return Ok(());
    };
    let s = Step::new("pdfimages", "Extraindo imagens")
        .arg("-all")
        .arg(arg_path(input))
        .arg(arg_path(&out.temp.join("img")));
    ctx.set_total_weight(1.0);
    ctx.run(s).await?;
    if std::fs::read_dir(&out.temp)?.next().is_none() {
        ctx.note("Nenhuma imagem incorporada encontrada.");
        std::fs::write(
            out.temp.join("LEIA-ME.txt"),
            "Nenhuma imagem incorporada foi encontrada neste PDF.\n",
        )?;
    }
    Ok(())
}

pub async fn compress(ctx: &ExecContext, input: &Path, c: &PdfCompress) -> AppResult<()> {
    ensure_readable(input).await?;
    warn_signature(ctx, input);
    let Some(out) = ctx.output_for(input, "pdf", "pdf")? else {
        return Ok(());
    };
    ctx.set_total_weight(1.0);
    if c.preset == "lossless" || exec::resolve("gs").is_none() {
        if c.preset != "lossless" {
            ctx.note("Ghostscript ausente: aplicada somente otimização sem perdas.");
        }
        let qi = qpdf_input(&qpdf_dir(&out), input, 0)?;
        let mut s = qpdf()
            .args([
                "--object-streams=generate",
                "--compress-streams=y",
                "--recompress-flate",
                "--compression-level=9",
            ])
            .arg(arg_path(&qi))
            .arg(arg_path(&out.temp));
        s.label = "Otimizando (sem perdas)".into();
        run_qpdf(ctx, s).await?;
    } else {
        let setting = match c.preset.as_str() {
            "screen" => "/screen",
            "printer" => "/printer",
            "prepress" => "/prepress",
            _ => "/ebook",
        };
        let s = Step::new("gs", "Comprimindo PDF")
            .args([
                "-q",
                "-dSAFER",
                "-dNOPAUSE",
                "-dBATCH",
                "-sDEVICE=pdfwrite",
                "-dCompatibilityLevel=1.6",
            ])
            .arg(format!("-dPDFSETTINGS={setting}"))
            .arg(format!("-sOutputFile={}", out.temp.to_string_lossy()))
            .arg("--")
            .arg(arg_path(input))
            .timeout(Duration::from_secs(3600));
        ctx.run(s).await?;
    }
    let (a, b) = (
        std::fs::metadata(input).map(|m| m.len()).unwrap_or(0),
        std::fs::metadata(&out.temp).map(|m| m.len()).unwrap_or(0),
    );
    if b >= a {
        ctx.note(format!(
            "O PDF já estava otimizado: a cópia ficou com {} KB (original {} KB).",
            b / 1024,
            a / 1024
        ));
    } else {
        ctx.note(format!(
            "Redução: {} KB → {} KB ({:.0}%).",
            a / 1024,
            b / 1024,
            100.0 * (1.0 - b as f64 / a.max(1) as f64)
        ));
    }
    Ok(())
}

/// Arquivo privado temporário para segredos (0600), removido após o uso.
fn secret_file(dir: &Path, name: &str, content: &str) -> AppResult<PathBuf> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let p = dir.join(name);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&p)?;
    f.write_all(content.as_bytes())?;
    Ok(p)
}

pub async fn protect(ctx: &ExecContext, input: &Path) -> AppResult<()> {
    let pw = ctx
        .secret
        .clone()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::invalid("Informe a senha."))?;
    if pw.contains('\n') {
        return Err(AppError::invalid(
            "A senha não pode conter quebras de linha.",
        ));
    }
    ensure_readable(input).await?;
    warn_signature(ctx, input);
    let Some(out) = ctx.output_for(input, "pdf", "pdf")? else {
        return Ok(());
    };
    // Arquivo de job JSON do qpdf (0600, na pasta privada 0700 do job): a senha
    // não aparece na lista de processos. Fica no destino porque o perfil AppArmor
    // do qpdf não permite ler pastas ocultas como ~/.cache.
    let qd = qpdf_dir(&out);
    let qi = qpdf_input(&qd, input, 0)?;
    let job = serde_json::json!({
        "inputFile": qi.to_string_lossy(),
        "outputFile": out.temp.to_string_lossy(),
        "encrypt": { "userPassword": pw, "ownerPassword": pw, "256bit": {} }
    });
    let jf = secret_file(&qd, "job.json", &job.to_string())?;
    let mut s = qpdf().arg(format!("--job-json-file={}", jf.to_string_lossy()));
    s.label = "Protegendo PDF".into();
    ctx.set_total_weight(1.0);
    let r = run_qpdf(ctx, s).await;
    let _ = std::fs::remove_file(&jf);
    r?;
    Ok(())
}

pub async fn unlock(ctx: &ExecContext, input: &Path) -> AppResult<()> {
    let pw = ctx.secret.clone().unwrap_or_default();
    let Some(out) = ctx.output_for(input, "pdf", "pdf")? else {
        return Ok(());
    };
    if pw.contains('\n') {
        return Err(AppError::invalid(
            "A senha não pode conter quebras de linha.",
        ));
    }
    let qi = qpdf_input(&qpdf_dir(&out), input, 0)?;
    // Senha pela entrada padrão ("-"): nunca em argumentos nem em arquivo.
    let mut s = qpdf()
        .arg("--password-file=-")
        .arg("--decrypt")
        .arg(arg_path(&qi))
        .arg(arg_path(&out.temp))
        .stdin(format!("{pw}\n"));
    s.label = "Removendo proteção".into();
    s.ok_codes = vec![3];
    ctx.set_total_weight(1.0);
    let r = run_qpdf(ctx, s).await;
    r.map_err(|e| {
        if e.hint.as_deref().unwrap_or("").contains("invalid password") {
            AppError::invalid("Senha incorreta.")
        } else {
            e
        }
    })?;
    Ok(())
}

async fn overlay(
    ctx: &ExecContext,
    input: &Path,
    label: &str,
    make: impl Fn(usize, usize, (f64, f64)) -> OverlayText,
) -> AppResult<()> {
    let info = ensure_readable(input).await?;
    warn_signature(ctx, input);
    if info.page_sizes.is_empty() {
        return Err(AppError::engine(
            "Não foi possível ler o tamanho das páginas.",
        ));
    }
    let n = info.page_sizes.len();
    let pages: Vec<((f64, f64), OverlayText)> = info
        .page_sizes
        .iter()
        .enumerate()
        .map(|(i, s)| (*s, make(i, n, *s)))
        .collect();
    let Some(out) = ctx.output_for(input, "pdf", "pdf")? else {
        return Ok(());
    };
    let qd = qpdf_dir(&out);
    let ov = qd.join("overlay.pdf");
    std::fs::write(&ov, pdfgen::overlay_pdf(&pages))?;
    let qi = qpdf_input(&qd, input, 0)?;
    let mut s = qpdf()
        .arg(arg_path(&qi))
        .arg("--overlay")
        .arg(arg_path(&ov))
        .args(["--to=1-z", "--from=1-z", "--"])
        .arg(arg_path(&out.temp));
    s.label = label.into();
    ctx.set_total_weight(1.0);
    run_qpdf(ctx, s).await?;
    let _ = std::fs::remove_file(&ov);
    Ok(())
}

pub async fn watermark(ctx: &ExecContext, input: &Path, w: &PdfWatermark) -> AppResult<()> {
    if w.text.trim().is_empty() {
        return Err(AppError::invalid("Informe o texto da marca d'água."));
    }
    let text: String = w
        .text
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    if text.chars().any(|c| c as u32 > 255) {
        ctx.note("Caracteres fora do Latin-1 aparecem como '?' na marca d'água.");
    }
    overlay(ctx, input, "Aplicando marca d'água", |_, _, _| {
        OverlayText {
            text: text.clone(),
            size: w.font_size.clamp(6, 200) as f64,
            position: if w.diagonal {
                "diagonal".into()
            } else {
                "center".into()
            },
            opacity: w.opacity.clamp(0.02, 1.0),
            gray: 0.4,
        }
    })
    .await
}

pub async fn page_numbers(ctx: &ExecContext, input: &Path, p: &PdfPageNumbers) -> AppResult<()> {
    let tpl: String = p
        .template
        .chars()
        .filter(|c| !c.is_control())
        .take(60)
        .collect();
    overlay(ctx, input, "Numerando páginas", |i, n, _| OverlayText {
        text: tpl
            .replace("{n}", &(i as u32 + p.start_at).to_string())
            .replace("{total}", &(n as u32 + p.start_at - 1).to_string()),
        size: p.font_size.clamp(6, 48) as f64,
        position: p.position.clone(),
        opacity: 1.0,
        gray: 0.15,
    })
    .await
}

pub async fn metadata(ctx: &ExecContext, input: &Path, m: &PdfMetadata) -> AppResult<()> {
    ensure_readable(input).await?;
    warn_signature(ctx, input);
    if exec::resolve("exiftool").is_none() {
        return Err(AppError::missing("exiftool", "libimage-exiftool-perl"));
    }
    let Some(out) = ctx.output_for(input, "pdf", "pdf")? else {
        return Ok(());
    };
    let mut s = Step::new("exiftool", "Atualizando metadados").args(["-q", "-m"]);
    if m.clear {
        s = s.args(["-all:all="]);
    }
    for (k, v) in [
        ("Title", &m.title),
        ("Author", &m.author),
        ("Subject", &m.subject),
        ("Keywords", &m.keywords),
    ] {
        if let Some(v) = v {
            let v: String = v.chars().filter(|c| !c.is_control()).take(500).collect();
            s = s.arg(format!("-PDF:{k}={v}"));
        }
    }
    s = s
        .arg("-o")
        .arg(arg_path(&out.temp))
        .arg("--")
        .arg(arg_path(input));
    ctx.set_total_weight(1.0);
    ctx.run(s).await?;
    // Reescreve com qpdf para não deixar metadados antigos recuperáveis por atualização incremental.
    if m.clear {
        let tmp2 = out.temp.with_extension("lin.pdf");
        let mut q = qpdf().arg(arg_path(&out.temp)).arg(arg_path(&tmp2));
        q.label = "Regravando".into();
        q.weight = 0.0;
        run_qpdf(ctx, q).await?;
        std::fs::rename(&tmp2, &out.temp)?;
    }
    Ok(())
}

fn check_langs(ctx: &ExecContext, langs: &str) -> AppResult<String> {
    let wanted: Vec<&str> = langs
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if wanted.is_empty()
        || wanted
            .iter()
            .any(|l| !l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    {
        return Err(AppError::invalid("Idioma de OCR inválido."));
    }
    let missing: Vec<&&str> = wanted
        .iter()
        .filter(|l| !ctx.caps.tesseract_languages.iter().any(|x| x == **l))
        .collect();
    if !missing.is_empty() {
        return Err(AppError::missing(
            "tesseract",
            &format!("tesseract-ocr-{}", missing[0].replace('_', "-")),
        )
        .with_hint(format!(
            "Pacote de idioma ausente: instale tesseract-ocr-{} (sudo apt install).",
            missing[0].replace('_', "-")
        )));
    }
    Ok(wanted.join("+"))
}

pub async fn ocr(ctx: &ExecContext, input: &Path, o: &Ocr) -> AppResult<()> {
    if exec::resolve("tesseract").is_none() {
        return Err(AppError::missing("tesseract", "tesseract-ocr"));
    }
    let langs = check_langs(ctx, &o.languages)?;
    let want_pdf = o.output == "pdf";
    let scratch = ctx.scratch_dir()?;
    let is_pdf = ext_of(input) == "pdf";
    // Páginas a reconhecer (imagens).
    let mut pages: Vec<PathBuf> = Vec::new();
    if is_pdf {
        let info = ensure_readable(input).await?;
        if info.has_text == Some(true) {
            ctx.note(
                "O PDF já contém texto; o OCR adicionará uma nova camada de texto reconhecido.",
            );
        }
        let s = Step::new("pdftoppm", "Renderizando páginas")
            .args(["-r", &o.dpi.clamp(100, 600).to_string(), "-png"])
            .arg(arg_path(input))
            .arg(arg_path(&scratch.join("p")))
            .weight(1.0)
            .timeout(Duration::from_secs(3600));
        ctx.set_total_weight(1.0 + info.pages.max(1) as f64 + 0.2);
        ctx.run(s).await?;
        let mut v: Vec<PathBuf> = std::fs::read_dir(&scratch)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| ext_of(p) == "png")
            .collect();
        v.sort();
        pages = v;
    } else {
        pages.push(crate::engines::images::safe_input(&scratch, input, 0)?);
        ctx.set_total_weight(1.2);
    }
    let Some(out) = ctx.output_for(input, "document", if want_pdf { "pdf" } else { "txt" })? else {
        return Ok(());
    };
    let mut parts: Vec<PathBuf> = Vec::new();
    for (i, pg) in pages.iter().enumerate() {
        let base = scratch.join(format!("ocr-{i:05}"));
        let mut s = Step::new("tesseract", format!("Reconhecendo página {}", i + 1))
            .arg(pg)
            .arg(&base)
            .args(["-l", &langs])
            .env("OMP_THREAD_LIMIT", "2")
            .timeout(Duration::from_secs(900));
        if want_pdf {
            s = s.arg("pdf");
        } else {
            s = s.arg("txt");
        }
        ctx.run(s).await?;
        parts.push(base.with_extension(if want_pdf { "pdf" } else { "txt" }));
    }
    if want_pdf {
        if parts.len() == 1 {
            std::fs::copy(&parts[0], &out.temp)?;
        } else {
            let qd = qpdf_dir(&out);
            let mut s = qpdf().args(["--empty", "--pages"]);
            for (n, p) in parts.iter().enumerate() {
                s = s.arg(arg_path(&qpdf_input(&qd, p, n)?));
            }
            s = s.arg("--").arg(arg_path(&out.temp));
            s.label = "Montando PDF pesquisável".into();
            s.weight = 0.2;
            run_qpdf(ctx, s).await?;
        }
    } else {
        let mut txt = String::new();
        for (i, p) in parts.iter().enumerate() {
            if parts.len() > 1 {
                txt.push_str(&format!("===== Página {} =====\n", i + 1));
            }
            txt.push_str(&std::fs::read_to_string(p).unwrap_or_default());
            txt.push('\n');
        }
        std::fs::write(&out.temp, txt)?;
    }
    ctx.note(format!(
        "OCR local com Tesseract ({langs}). Revise o texto: o reconhecimento pode conter erros."
    ));
    Ok(())
}

/// Família do documento para validar conversões oferecidas pelo LibreOffice.
pub fn office_family(ext: &str) -> Option<&'static str> {
    match ext {
        "doc" | "docx" | "odt" | "rtf" | "txt" | "html" | "htm" | "wpd" | "fodt" => Some("writer"),
        "xls" | "xlsx" | "ods" | "csv" | "fods" => Some("calc"),
        "ppt" | "pptx" | "odp" | "fodp" => Some("impress"),
        _ => None,
    }
}

pub fn office_targets(family: &str) -> &'static [&'static str] {
    match family {
        "writer" => &["pdf", "docx", "odt", "rtf", "txt", "html", "doc"],
        "calc" => &["pdf", "xlsx", "ods", "csv", "html", "xls"],
        "impress" => &["pdf", "pptx", "odp", "ppt"],
        _ => &[],
    }
}

fn soffice_step(scratch: &Path, label: &str) -> Step {
    let profile = scratch.join("lo-profile");
    let _ = std::fs::create_dir_all(&profile);
    Step::new("soffice", label)
        .arg(format!(
            "-env:UserInstallation=file://{}",
            profile.to_string_lossy().replace(' ', "%20")
        ))
        .args([
            "--headless",
            "--invisible",
            "--nologo",
            "--nodefault",
            "--norestore",
            "--nolockcheck",
        ])
        .env("HOME", scratch.to_string_lossy().to_string())
        .timeout(Duration::from_secs(900))
}

/// Executa a conversão do LibreOffice e devolve o arquivo gerado.
async fn soffice_convert(
    ctx: &ExecContext,
    input: &Path,
    filter: &str,
    infilter: Option<&str>,
    label: &str,
) -> AppResult<PathBuf> {
    if exec::resolve("soffice").is_none() {
        return Err(AppError::missing("soffice", "libreoffice-core"));
    }
    let scratch = ctx.scratch_dir()?;
    let outdir = scratch.join("lo-out");
    std::fs::create_dir_all(&outdir)?;
    // Entrada com nome seguro (LibreOffice interpreta alguns caracteres em URLs).
    let src = crate::engines::images::safe_input(&scratch, input, 0)?;
    let mut s = soffice_step(&scratch, label);
    if let Some(f) = infilter {
        s = s.arg(format!("--infilter={f}"));
    }
    s = s
        .arg("--convert-to")
        .arg(filter)
        .arg("--outdir")
        .arg(&outdir)
        .arg(&src);
    ctx.run(s).await?;
    let produced = std::fs::read_dir(&outdir)?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_file())
        .ok_or_else(|| {
            AppError::engine("O LibreOffice não gerou o arquivo convertido.").with_hint(
                "O documento pode estar danificado, protegido ou em formato não suportado.",
            )
        })?;
    Ok(produced)
}

pub async fn office_convert(ctx: &ExecContext, input: &Path, o: &OfficeConvert) -> AppResult<()> {
    let ext = ext_of(input);
    let fam = office_family(&ext).ok_or_else(|| {
        AppError::unsupported(format!(
            "O LibreOffice não converte arquivos .{ext} neste modo."
        ))
    })?;
    let target = o.format.as_str();
    if !office_targets(fam).contains(&target) {
        return Err(AppError::unsupported(format!(
            "Um documento {fam} não pode virar .{target}. Opções: {}",
            office_targets(fam).join(", ")
        )));
    }
    if target == ext {
        return Err(AppError::invalid(
            "O formato de saída é igual ao de entrada.",
        ));
    }
    let filter = match (fam, target) {
        ("writer", "txt") => "txt:Text (encoded):UTF8",
        ("calc", "csv") => "csv:Text - txt - csv (StarCalc):44,34,76,1",
        ("writer", "html") | ("calc", "html") => "html",
        _ => target,
    };
    ctx.set_total_weight(1.0);
    let produced = soffice_convert(ctx, input, filter, None, "Convertendo documento").await?;
    let Some(out) = ctx.output_for(input, "document", target)? else {
        return Ok(());
    };
    std::fs::rename(&produced, &out.temp)
        .or_else(|_| std::fs::copy(&produced, &out.temp).map(|_| ()))?;
    if fam == "calc" && target == "csv" {
        ctx.note("CSV contém apenas a primeira planilha.");
    }
    Ok(())
}

/// Divide linhas de texto com layout em colunas (2+ espaços) → CSV.
pub fn layout_text_to_csv(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut cols: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut spaces = 0;
        for ch in line.trim().chars() {
            if ch == ' ' {
                spaces += 1;
                continue;
            }
            if spaces >= 2 {
                cols.push(std::mem::take(&mut cur));
            } else if spaces == 1 {
                cur.push(' ');
            }
            spaces = 0;
            cur.push(ch);
        }
        cols.push(cur);
        let row: Vec<String> = cols
            .into_iter()
            .map(|c| {
                if c.contains([',', '"', '\n']) {
                    format!("\"{}\"", c.replace('"', "\"\""))
                } else {
                    c
                }
            })
            .collect();
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}

pub async fn pdf_to_office(ctx: &ExecContext, input: &Path, p: &PdfToOffice) -> AppResult<()> {
    let info = ensure_readable(input).await?;
    if info.has_text == Some(false) {
        ctx.note("O PDF parece escaneado (sem texto): o resultado terá apenas imagens. Faça OCR antes para obter texto editável.");
    }
    match p.format.as_str() {
        "docx" | "odt" => {
            ctx.set_total_weight(1.0);
            let produced = soffice_convert(
                ctx,
                input,
                &p.format,
                Some("writer_pdf_import"),
                "Reconstruindo documento",
            )
            .await?;
            let Some(out) = ctx.output_for(input, "document", &p.format)? else {
                return Ok(());
            };
            std::fs::rename(&produced, &out.temp)
                .or_else(|_| std::fs::copy(&produced, &out.temp).map(|_| ()))?;
            ctx.note("Conversão de melhor esforço: o layout é aproximado (caixas de texto) e pode exigir ajustes manuais.");
        }
        "csv" | "xlsx" | "ods" => {
            let scratch = ctx.scratch_dir()?;
            let txt = scratch.join("layout.txt");
            ctx.set_total_weight(if p.format == "csv" { 1.0 } else { 2.0 });
            ctx.run(
                Step::new("pdftotext", "Extraindo tabelas")
                    .args(["-layout", "-enc", "UTF-8"])
                    .arg(arg_path(input))
                    .arg(arg_path(&txt)),
            )
            .await?;
            let csv = layout_text_to_csv(&std::fs::read_to_string(&txt).unwrap_or_default());
            if p.format == "csv" {
                let Some(out) = ctx.output_for(input, "document", "csv")? else {
                    return Ok(());
                };
                std::fs::write(&out.temp, csv)?;
            } else {
                let csvp = scratch.join(format!(
                    "{}.csv",
                    crate::security::paths::sanitize_file_name(&file_stem(input))
                ));
                std::fs::write(&csvp, csv)?;
                let produced = soffice_convert(
                    ctx,
                    &csvp,
                    &p.format,
                    Some("CSV:44,34,76,1"),
                    "Montando planilha",
                )
                .await?;
                let Some(out) = ctx.output_for(input, "document", &p.format)? else {
                    return Ok(());
                };
                std::fs::rename(&produced, &out.temp)
                    .or_else(|_| std::fs::copy(&produced, &out.temp).map(|_| ()))?;
            }
            ctx.note("Tabelas reconstruídas pelo alinhamento do texto (melhor esforço). Confira colunas mescladas e números.");
        }
        other => {
            return Err(AppError::unsupported(format!(
                "PDF → {other} não é suportado."
            )))
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qpdf_apparmor_rule() {
        let home = std::env::var("HOME").unwrap();
        assert!(qpdf_path_ok(Path::new(&format!("{home}/Documentos/a.pdf"))));
        assert!(qpdf_path_ok(Path::new(&format!(
            "{home}/IronFormat/.ironformat-tmp-1/x.pdf"
        ))));
        assert!(!qpdf_path_ok(Path::new(&format!("{home}/.cache/x.pdf"))));
        assert!(!qpdf_path_ok(Path::new(&format!(
            "{home}/Documentos/a.PDFX"
        ))));
        assert!(!qpdf_path_ok(Path::new("/srv/a.pdf")));
        assert!(qpdf_path_ok(Path::new("/tmp/a/b.Pdf")));
    }
    #[test]
    fn ranges() {
        assert_eq!(
            parse_ranges("1-3, 5,z", 10).unwrap(),
            vec![(1, 3), (5, 5), (10, 10)]
        );
        assert!(parse_ranges("0", 10).is_err());
        assert!(parse_ranges("11", 10).is_err());
        assert!(parse_ranges("a-b", 10).is_err());
        assert_eq!(ranges_str(&[(1, 3), (5, 5)]), "1-3,5");
    }
    #[test]
    fn csv_from_layout() {
        let c = layout_text_to_csv("Nome      Valor\nJoão Silva   1,50\n");
        assert_eq!(c, "Nome,Valor\nJoão Silva,\"1,50\"\n");
    }
    #[test]
    fn office_matrix() {
        assert_eq!(office_family("docx"), Some("writer"));
        assert!(office_targets("calc").contains(&"xlsx"));
        assert!(!office_targets("impress").contains(&"xlsx"));
    }
}
