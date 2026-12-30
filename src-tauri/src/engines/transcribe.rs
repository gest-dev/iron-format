//! Transcrição de fala em texto com o whisper.cpp, no próprio computador.
//! O modelo de voz é baixado uma única vez (HTTPS, tamanho e SHA-256 conferidos);
//! o áudio nunca sai da máquina.
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::ops::Transcribe;
use crate::engines::context::{ExecContext, PlannedOutput};
use crate::engines::ffmpeg::{base_args, ff_step, input_args, os, probe};
use crate::engines::process::{ProgressKind, Step};
use crate::security::paths::arg_path;

pub struct Model {
    pub id: &'static str,
    file: &'static str,
    pub size: u64,
    sha256: &'static str,
}

const BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";

pub const MODELS: &[Model] = &[
    Model {
        id: "base",
        file: "ggml-base.bin",
        size: 147_951_465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    },
    Model {
        id: "small",
        file: "ggml-small.bin",
        size: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
    Model {
        id: "large-v3-turbo-q5",
        file: "ggml-large-v3-turbo-q5_0.bin",
        size: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    },
    Model {
        id: "large-v3-turbo",
        file: "ggml-large-v3-turbo.bin",
        size: 1_624_555_275,
        sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
    },
];

pub const LANGUAGES: &[&str] = &["auto", "pt", "en", "es", "fr", "it", "de", "ja", "zh"];
pub const FORMATS: &[&str] = &["txt", "srt", "vtt"];

#[derive(Debug, Clone, Serialize)]
pub struct ModelStatus {
    pub id: &'static str,
    pub size: u64,
    pub installed: bool,
}

/// Um download de modelo por vez: num lote, as demais tarefas esperam e reaproveitam.
static MODEL_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub fn models_dir() -> PathBuf {
    crate::platform::xdg::data_dir().join("models")
}

fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

fn file_size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// O arquivo só recebe o nome final depois de conferido; aqui basta o tamanho.
fn installed(m: &Model) -> bool {
    file_size(&models_dir().join(m.file)) == m.size
}

pub fn list_models() -> Vec<ModelStatus> {
    MODELS
        .iter()
        .map(|m| ModelStatus {
            id: m.id,
            size: m.size,
            installed: installed(m),
        })
        .collect()
}

pub fn validate(t: &Transcribe) -> AppResult<()> {
    if model(&t.model).is_none() {
        return Err(AppError::invalid("Modelo de transcrição desconhecido."));
    }
    if !LANGUAGES.contains(&t.language.as_str()) {
        return Err(AppError::invalid("Idioma de transcrição não suportado."));
    }
    if t.formats.is_empty() || t.formats.iter().any(|f| !FORMATS.contains(&f.as_str())) {
        return Err(AppError::invalid(
            "Escolha ao menos um formato de saída: TXT, SRT ou VTT.",
        ));
    }
    Ok(())
}

async fn ensure_model(ctx: &ExecContext, m: &Model) -> AppResult<PathBuf> {
    let dir = models_dir();
    let path = dir.join(m.file);
    if installed(m) {
        return Ok(path);
    }
    ctx.stage("Aguardando o modelo de voz");
    let _guard = loop {
        ctx.check_cancel()?;
        if let Ok(g) = MODEL_LOCK.try_lock() {
            break g;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    };
    // Outra tarefa pode ter baixado enquanto esta esperava.
    if installed(m) {
        return Ok(path);
    }
    crate::platform::xdg::ensure_private_dir(&dir)?;
    let part_name = format!("{}.part", m.file);
    let part = dir.join(&part_name);
    let have = file_size(&part);
    if let Some(free) = crate::platform::system::free_space(&dir) {
        if free < m.size.saturating_sub(have) + 200 * 1024 * 1024 {
            return Err(AppError::new(
                ErrorCode::NoSpace,
                "Espaço livre insuficiente para baixar o modelo de voz.",
            )
            .with_hint(format!("O modelo ocupa {} MB.", m.size / 1_000_000)));
        }
    }
    if have < m.size {
        // -q ignora o ~/.curlrc; -C - continua um download interrompido.
        let s = Step::new("curl", "Baixando o modelo de voz (só na primeira vez)")
            .args([
                "-q",
                "--fail",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--connect-timeout",
                "30",
                "--speed-limit",
                "1000",
                "--speed-time",
                "60",
                "--retry",
                "3",
                "--progress-bar",
                "-C",
                "-",
                "-o",
            ])
            .arg(&part)
            .arg(format!("{BASE_URL}{}", m.file))
            .progress(ProgressKind::Percent)
            .weight(2.0);
        ctx.run(s).await.map_err(|e| {
            if e.code == ErrorCode::Engine {
                AppError::engine("Não foi possível baixar o modelo de voz.").with_hint(
                    "Verifique a internet e tente de novo: o download continua de onde parou.",
                )
            } else {
                e
            }
        })?;
    }
    let sum = ctx
        .run(
            Step::new("sha256sum", "Conferindo o modelo de voz")
                .arg(&part_name)
                .cwd(dir)
                .capture()
                .weight(0.1),
        )
        .await?;
    if sum.stdout.split_whitespace().next() != Some(m.sha256) {
        let _ = std::fs::remove_file(&part);
        return Err(
            AppError::engine("O modelo de voz baixado está corrompido e foi descartado.")
                .with_hint("Tente novamente para baixar outra vez."),
        );
    }
    std::fs::rename(&part, &path)?;
    Ok(path)
}

/// (início, fim, texto) de cada trecho de um SRT.
fn parse_srt(srt: &str) -> Vec<(f64, f64, String)> {
    let time = |s: &str| crate::engines::process::parse_hms(&s.trim().replace(',', "."));
    let mut out: Vec<(f64, f64, String)> = vec![];
    let normalized = srt.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let mut lines = block.lines().skip_while(|l| !l.contains(" --> "));
        let Some((a, b)) = lines.next().and_then(|l| l.split_once(" --> ")) else {
            continue;
        };
        let text = lines.map(str::trim).collect::<Vec<_>>().join(" ");
        if let (Some(a), Some(b), false) = (time(a), time(b), text.trim().is_empty()) {
            out.push((a, b, text.trim().to_string()));
        }
    }
    out
}

/// Texto corrido: abre parágrafo numa pausa longa ou no fim de frase de um parágrafo já extenso.
fn paragraphs(segs: &[(f64, f64, String)]) -> String {
    let mut out = String::new();
    let mut len = 0;
    let mut last_end = 0.0;
    for (start, end, text) in segs {
        if len > 0 {
            let sentence_end = out.ends_with(['.', '?', '!', '…', '。']);
            if start - last_end > 2.0 || (len > 500 && sentence_end) {
                out.push_str("\n\n");
                len = 0;
            } else {
                out.push(' ');
            }
        }
        out.push_str(text);
        len += text.chars().count();
        last_end = *end;
    }
    out.push('\n');
    out
}

pub async fn transcribe(ctx: &ExecContext, input: &Path, t: &Transcribe) -> AppResult<()> {
    validate(t)?;
    let m = model(&t.model).ok_or_else(|| AppError::invalid("Modelo desconhecido."))?;
    let (info, _) = probe::probe(input).await?;
    if info.audio().is_none() {
        return Err(AppError::invalid(
            "Este arquivo não tem áudio para transcrever.",
        ));
    }
    let mut outs: Vec<(&str, PlannedOutput)> = vec![];
    for f in FORMATS.iter().filter(|f| t.formats.iter().any(|x| x == *f)) {
        if let Some(o) = ctx.output_for(input, "document", f)? {
            outs.push((f, o));
        }
    }
    if outs.is_empty() {
        return Ok(());
    }

    ctx.set_total_weight(if installed(m) { 3.1 } else { 5.2 });
    let model_path = ensure_model(ctx, m).await?;

    let work = ctx.scratch_dir()?;
    let wav = work.join("fala.wav");
    let mut a = base_args();
    a.extend(input_args(input));
    a.extend(os(&[
        "-map",
        "0:a:0",
        "-vn",
        "-ac",
        "1",
        "-ar",
        "16000",
        "-c:a",
        "pcm_s16le",
        "-f",
        "wav",
    ]));
    a.push(arg_path(&wav).into());
    ctx.run(ff_step("Preparando o áudio", a, info.duration).weight(0.1))
        .await?;

    // Núcleos físicos (aprox.): passar disso deixa o whisper.cpp mais lento.
    let threads = std::thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(1, 16))
        .unwrap_or(4);
    let base = work.join("texto");
    // stdout é capturado para que o conteúdo falado não vá parar nos logs.
    let s = Step::new("whisper-cli", "Transcrevendo")
        .arg("-m")
        .arg(&model_path)
        .arg("-f")
        .arg(&wav)
        .arg("-of")
        .arg(&base)
        .args(["-l", &t.language, "-t", &threads.to_string()])
        .args(["-osrt", "-ovtt", "-pp"])
        .capture()
        .progress(ProgressKind::Percent)
        .weight(3.0);
    ctx.run(s).await?;
    let _ = std::fs::remove_file(&wav);

    // O whisper-cli pode sair com código 0 mesmo quando falha: confere o arquivo.
    let raw = std::fs::read(base.with_extension("srt"))
        .map_err(|_| AppError::engine("O whisper.cpp terminou sem gerar a transcrição."))?;
    let segs = parse_srt(&String::from_utf8_lossy(&raw));
    if segs.is_empty() {
        return Err(AppError::engine("Nenhuma fala foi reconhecida no áudio."));
    }
    for (f, o) in &outs {
        if *f == "txt" {
            std::fs::write(&o.temp, paragraphs(&segs))?;
        } else {
            std::fs::copy(base.with_extension(f), &o.temp)?;
        }
    }
    ctx.note("Transcrição automática: revise nomes próprios, números e trechos com ruído.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_to_paragraphs() {
        let srt = "1\n00:00:00,000 --> 00:00:02,000\n Olá, tudo bem?\n\n2\n00:00:02,000 --> 00:00:04,500\n Tudo ótimo.\n\n3\n00:00:09,000 --> 00:00:10,000\n Outro assunto.\n\n";
        let s = parse_srt(srt);
        assert_eq!(s.len(), 3);
        assert_eq!(s[1].1, 4.5);
        assert_eq!(
            paragraphs(&s),
            "Olá, tudo bem? Tudo ótimo.\n\nOutro assunto.\n"
        );
        assert!(parse_srt("").is_empty());
    }

    #[test]
    fn rejects_bad_options() {
        let ok = Transcribe::default();
        assert!(validate(&ok).is_ok());
        for bad in [
            Transcribe {
                model: "../../etc/passwd".into(),
                ..ok.clone()
            },
            Transcribe {
                language: "--help".into(),
                ..ok.clone()
            },
            Transcribe {
                formats: vec![],
                ..ok.clone()
            },
            Transcribe {
                formats: vec!["exe".into()],
                ..ok.clone()
            },
        ] {
            assert!(validate(&bad).is_err());
        }
    }
}
