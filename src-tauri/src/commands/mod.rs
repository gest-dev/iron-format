//! Comandos Tauri de alto nível e tipados. Nenhum comando executa shell ou dá
//! acesso irrestrito ao sistema de arquivos; todos os caminhos são validados.
pub mod preview;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::domain::error::{AppError, ErrorCode};
use crate::domain::job::Job;
use crate::domain::ops::{OperationSpec, VideoConvert};
use crate::domain::settings::Settings;
use crate::engines::{
    archives, capabilities, discs, documents, downloads, ffmpeg, formats, recorder, transcribe,
};
use crate::jobs::{CreateJobsRequest, Queue, QueueSummary};
use crate::persistence::db::{HistoryQuery, Preset};
use crate::security::paths::validate_input;

pub struct AppState {
    pub queue: Arc<Queue>,
    pub recorder: Arc<recorder::Recorder>,
    pub launch_files: Mutex<Vec<String>>,
}

type R<T> = Result<T, AppError>;

// ------------------------------------------------------------ capacidades

#[tauri::command]
pub async fn get_capabilities(
    state: State<'_, AppState>,
    refresh: Option<bool>,
) -> R<capabilities::Capabilities> {
    if refresh.unwrap_or(false) {
        let c = Arc::new(capabilities::detect_all().await);
        state.queue.set_caps(c);
    }
    Ok((*state.queue.caps()).clone())
}

#[derive(Serialize)]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub arch: &'static str,
    pub build: &'static str,
    pub schema: i64,
    pub data_dir: String,
    pub config_dir: String,
    pub cache_dir: String,
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> R<AppInfo> {
    Ok(AppInfo {
        name: "IronFormat",
        version: env!("CARGO_PKG_VERSION"),
        arch: std::env::consts::ARCH,
        build: if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        schema: state.queue.db.schema_version()?,
        data_dir: crate::platform::xdg::data_dir().to_string_lossy().into(),
        config_dir: crate::platform::xdg::config_dir().to_string_lossy().into(),
        cache_dir: crate::platform::xdg::cache_dir().to_string_lossy().into(),
    })
}

/// Diagnóstico redigido (sem caminhos pessoais) para copiar/anexar.
#[tauri::command]
pub fn export_diagnostics(state: State<'_, AppState>) -> R<String> {
    let caps = state.queue.caps();
    let s = state.queue.settings();
    let mut out = format!(
        "IronFormat {} ({}, {})\nSO: {} [{}]\nSessão: {:?}\nEssenciais OK: {}\nParalelismo: {} | GPU: {:?}\n\nFerramentas:\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH,
        if cfg!(debug_assertions) { "debug" } else { "release" },
        caps.os.pretty_name,
        caps.os.version_id,
        caps.session,
        caps.essential_ok,
        s.max_parallel,
        s.hw
    );
    for t in &caps.tools {
        out.push_str(&format!(
            "  - {:<22} {:<10} {}\n",
            t.name,
            if t.available { "ok" } else { "AUSENTE" },
            t.version.clone().unwrap_or_default()
        ));
    }
    out.push_str("\nAceleração de hardware:\n");
    for h in &caps.hw {
        out.push_str(&format!(
            "  - {}: verificados {:?} {}\n",
            h.label,
            h.verified,
            h.reason.clone().unwrap_or_default()
        ));
    }
    out.push_str(&format!(
        "\nOCR: {:?}\nUnidades ópticas: {:?}\nGravador: {:?}\n",
        caps.tesseract_languages, caps.optical_drives, caps.recorder
    ));
    if !caps.problems.is_empty() {
        out.push_str("\nAtenção:\n");
        for p in &caps.problems {
            out.push_str(&format!("  - {p}\n"));
        }
    }
    Ok(crate::security::redact::redact(&out))
}

// ------------------------------------------------------------ arquivos

#[derive(Serialize, Clone)]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub size: u64,
    pub category: String,
    pub duration: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_tracks: u32,
    pub subtitle_tracks: u32,
    pub pages: Option<u32>,
}

#[derive(Serialize)]
pub struct InspectResult {
    pub files: Vec<FileEntry>,
    pub skipped: Vec<(String, String)>,
    pub hidden_skipped: usize,
    pub folders_found: usize,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct InspectOptions {
    pub recursive: bool,
    pub include_hidden: bool,
    pub probe: bool,
}

fn is_hidden(p: &Path) -> bool {
    p.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'))
}

fn walk(
    dir: &Path,
    opts: &InspectOptions,
    depth: u32,
    out: &mut Vec<PathBuf>,
    hidden: &mut usize,
    folders: &mut usize,
) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if out.len() >= 10_000 {
            return;
        }
        if is_hidden(&p) && !opts.include_hidden {
            *hidden += 1;
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if m.file_type().is_symlink() {
            continue;
        }
        if m.is_dir() {
            *folders += 1;
            if opts.recursive && depth < 32 {
                walk(&p, opts, depth + 1, out, hidden, folders);
            }
        } else if m.is_file() {
            out.push(p);
        }
    }
}

#[tauri::command]
pub async fn inspect_files(
    paths: Vec<String>,
    options: Option<InspectOptions>,
) -> R<InspectResult> {
    let opts = options.unwrap_or_default();
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut hidden = 0;
    let mut folders = 0;
    for raw in paths.iter().take(10_000) {
        match validate_input(raw) {
            Ok(p) if p.is_dir() => walk(&p, &opts, 0, &mut files, &mut hidden, &mut folders),
            Ok(p) if p.is_file() => files.push(p),
            Ok(p) => skipped.push((
                p.to_string_lossy().to_string(),
                "não é um arquivo comum".into(),
            )),
            Err(e) => skipped.push((raw.clone(), e.message)),
        }
    }
    let probe = opts.probe && files.len() <= 300;
    let mut out = Vec::new();
    for p in files {
        let category = formats::category_of(&p).to_string();
        let mut e = FileEntry {
            name: p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            ext: ffmpeg::ext_of(&p),
            size: std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0),
            path: p.to_string_lossy().to_string(),
            category: category.clone(),
            duration: None,
            width: None,
            height: None,
            video_codec: None,
            audio_codec: None,
            audio_tracks: 0,
            subtitle_tracks: 0,
            pages: None,
        };
        if probe && (category == "video" || category == "audio" || category == "image") {
            if let Ok((info, _)) = ffmpeg::probe::probe(&p).await {
                e.duration = info.duration;
                if let Some((w, h)) = info.display_size() {
                    e.width = Some(w);
                    e.height = Some(h);
                }
                e.video_codec = info.video().map(|v| v.codec.clone());
                e.audio_codec = info.audio().map(|a| a.codec.clone());
                e.audio_tracks = info.audio_streams().count() as u32;
                e.subtitle_tracks = info.subtitle_streams().count() as u32;
            } else if category != "image" {
                skipped.push((
                    e.path.clone(),
                    "arquivo de mídia ilegível ou danificado".into(),
                ));
                continue;
            }
        }
        if probe && category == "pdf" {
            e.pages = documents::pdf_info(&p).await.ok().map(|i| i.pages);
        }
        out.push(e);
    }
    Ok(InspectResult {
        files: out,
        skipped,
        hidden_skipped: hidden,
        folders_found: folders,
    })
}

#[derive(Serialize)]
pub struct MediaReport {
    pub category: String,
    pub media: Option<ffmpeg::probe::MediaInfo>,
    pub raw: Option<serde_json::Value>,
    pub pdf: Option<documents::PdfInfo>,
    pub archive: Option<archives::ArchiveListing>,
    pub exif: Option<serde_json::Value>,
    pub size: u64,
}

#[tauri::command]
pub async fn media_info(path: String) -> R<MediaReport> {
    let p = crate::security::paths::validate_input_file(&path)?;
    let category = formats::category_of(&p).to_string();
    let mut r = MediaReport {
        category: category.clone(),
        media: None,
        raw: None,
        pdf: None,
        archive: None,
        exif: None,
        size: std::fs::metadata(&p)?.len(),
    };
    match category.as_str() {
        "pdf" => r.pdf = Some(documents::pdf_info(&p).await?),
        "archive" => r.archive = Some(archives::list(&p, None).await?),
        _ => {
            if let Ok((m, raw)) = ffmpeg::probe::probe(&p).await {
                r.media = Some(m);
                r.raw = Some(raw);
            }
        }
    }
    if category == "image" && crate::security::exec::resolve("exiftool").is_some() {
        let ctl = crate::engines::process::JobControl::new();
        let s = crate::engines::process::Step::new("exiftool", "exif")
            .args(["-j", "-G", "-n", "-api", "LargeFileSupport=1", "--"])
            .arg(crate::security::paths::arg_path(&p))
            .capture()
            .timeout(std::time::Duration::from_secs(30));
        if let Ok(o) = crate::engines::process::run_step(&s, &ctl, |_| {}, |_| {}).await {
            r.exif = serde_json::from_str::<serde_json::Value>(&o.stdout)
                .ok()
                .and_then(|v| v.get(0).cloned());
        }
    }
    if r.media.is_none() && r.pdf.is_none() && r.archive.is_none() && r.exif.is_none() {
        return Err(AppError::unsupported(
            "Não foi possível ler informações deste arquivo.",
        ));
    }
    Ok(r)
}

/// Grava um relatório de texto/JSON escolhido pelo usuário no diálogo nativo.
#[tauri::command]
pub fn save_report(path: String, content: String) -> R<()> {
    let p = PathBuf::from(&path);
    let ext = ffmpeg::ext_of(&p);
    if !p.is_absolute() || !["json", "txt", "csv", "log"].contains(&ext.as_str()) {
        return Err(AppError::invalid(
            "Salve relatórios como .json, .txt, .csv ou .log.",
        ));
    }
    if content.len() > 50 * 1024 * 1024 {
        return Err(AppError::invalid("Relatório grande demais."));
    }
    std::fs::write(&p, content)?;
    Ok(())
}

#[tauri::command]
pub async fn thumbnail(
    state: State<'_, AppState>,
    path: String,
    size: Option<u32>,
) -> R<Option<String>> {
    preview::thumbnail(
        &path,
        size.unwrap_or(160),
        state.queue.settings().thumbnail_cache_mb,
    )
    .await
}

#[tauri::command]
pub async fn frame_at(path: String, time: f64, width: Option<u32>) -> R<String> {
    preview::frame_at(&path, time, width.unwrap_or(640)).await
}

#[tauri::command]
pub async fn waveform(path: String, width: Option<u32>, height: Option<u32>) -> R<String> {
    preview::waveform(&path, width.unwrap_or(1200), height.unwrap_or(160)).await
}

#[tauri::command]
pub async fn prepare_preview(
    state: State<'_, AppState>,
    path: String,
    start: Option<f64>,
    seconds: Option<f64>,
    convert: Option<VideoConvert>,
) -> R<preview::PreviewResult> {
    preview::prepare_preview(
        &path,
        start.unwrap_or(0.0),
        seconds.unwrap_or(8.0),
        convert,
        state.queue.caps(),
        state.queue.settings(),
    )
    .await
}

#[tauri::command]
pub async fn pdf_info(path: String) -> R<documents::PdfInfo> {
    documents::pdf_info(&crate::security::paths::validate_input_file(&path)?).await
}

#[tauri::command]
pub async fn archive_list(path: String, password: Option<String>) -> R<archives::ArchiveListing> {
    let p = crate::security::paths::validate_input_file(&path)?;
    let mut l = archives::list(&p, password.as_deref().filter(|s| !s.is_empty())).await?;
    l.warnings = archives::audit_entries(&l);
    l.entries.truncate(20_000);
    Ok(l)
}

// ------------------------------------------------------------ fila

#[tauri::command]
pub fn create_jobs(state: State<'_, AppState>, request: CreateJobsRequest) -> R<Vec<Job>> {
    state.queue.create(request)
}

#[tauri::command]
pub fn list_jobs(state: State<'_, AppState>) -> R<Vec<Job>> {
    state.queue.list()
}

#[tauri::command]
pub fn queue_summary(state: State<'_, AppState>) -> R<QueueSummary> {
    Ok(state.queue.summary())
}

#[tauri::command]
pub fn start_job(state: State<'_, AppState>, id: String) -> R<Job> {
    state.queue.release(&id)
}

#[tauri::command]
pub fn start_all_jobs(state: State<'_, AppState>) -> R<usize> {
    state.queue.release_all()
}

#[tauri::command]
pub fn start_queue(state: State<'_, AppState>) -> R<()> {
    state.queue.start_queue();
    Ok(())
}

#[tauri::command]
pub fn pause_queue(state: State<'_, AppState>) -> R<()> {
    state.queue.pause_queue();
    Ok(())
}

#[tauri::command]
pub fn cancel_job(state: State<'_, AppState>, id: String) -> R<()> {
    state.queue.cancel(&id)
}

#[tauri::command]
pub fn cancel_all(state: State<'_, AppState>) -> R<usize> {
    state.queue.cancel_all()
}

#[tauri::command]
pub fn pause_job(state: State<'_, AppState>, id: String) -> R<()> {
    state.queue.pause_job(&id)
}

#[tauri::command]
pub fn resume_job(state: State<'_, AppState>, id: String) -> R<()> {
    state.queue.resume_job(&id)
}

#[tauri::command]
pub fn retry_job(state: State<'_, AppState>, id: String, secret: Option<String>) -> R<Job> {
    state.queue.retry(&id, secret)
}

#[tauri::command]
pub fn clone_job(state: State<'_, AppState>, id: String) -> R<Job> {
    state.queue.clone_job(&id)
}

#[tauri::command]
pub fn reorder_jobs(state: State<'_, AppState>, ids: Vec<String>) -> R<()> {
    state.queue.reorder(&ids)
}

#[tauri::command]
pub fn list_history(state: State<'_, AppState>, query: Option<HistoryQuery>) -> R<Vec<Job>> {
    state.queue.db.history(&query.unwrap_or_default())
}

#[tauri::command]
pub fn delete_history(state: State<'_, AppState>, id: String) -> R<()> {
    state.queue.db.delete_history_entry(&id)
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> R<usize> {
    state.queue.db.clear_history()
}

#[tauri::command]
pub fn get_job_logs(state: State<'_, AppState>, id: String) -> R<String> {
    Ok(crate::security::redact::redact(
        &state.queue.db.job_log(&id)?,
    ))
}

/// Abre um arquivo/pasta de saída conhecido (ou revela na pasta).
#[tauri::command]
pub fn open_output(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    reveal: Option<bool>,
) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    let p = PathBuf::from(&path);
    let settings = state.queue.settings();
    let allowed = state.queue.is_known_artifact(&path)
        || p == Path::new(&settings.output_dir)
        || p.starts_with(&settings.output_dir) && p.is_dir()
        || state.recorder_output_is(&path);
    if !allowed {
        return Err(AppError::invalid(
            "Somente arquivos gerados pelo IronFormat ou a pasta de saída podem ser abertos aqui.",
        ));
    }
    if !p.exists() {
        return Err(AppError::new(
            ErrorCode::NotFound,
            "O arquivo não existe mais (foi movido ou excluído).",
        ));
    }
    let r = if reveal.unwrap_or(false) {
        app.opener().reveal_item_in_dir(&p)
    } else {
        app.opener().open_path(path.clone(), None::<&str>)
    };
    r.map_err(|e| AppError::engine(format!("Não foi possível abrir: {e}")))
}

impl AppState {
    fn recorder_output_is(&self, path: &str) -> bool {
        self.queue
            .db
            .history(&HistoryQuery {
                kind_prefix: Some("screen_record".into()),
                limit: Some(500),
                ..Default::default()
            })
            .map(|h| h.iter().any(|j| j.artifacts.iter().any(|a| a == path)))
            .unwrap_or(false)
    }
}

#[tauri::command]
pub fn ensure_output_dir(state: State<'_, AppState>) -> R<String> {
    let d = state.queue.settings().output_dir;
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

// ------------------------------------------------------------ configurações e presets

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> R<Settings> {
    Ok(state.queue.settings())
}

#[tauri::command]
pub fn update_settings(state: State<'_, AppState>, settings: Settings) -> R<Settings> {
    let s = settings.sanitized();
    state.queue.db.save_settings(&s)?;
    state.queue.set_settings(s.clone());
    Ok(s)
}

#[tauri::command]
pub fn list_presets(state: State<'_, AppState>) -> R<Vec<Preset>> {
    state.queue.db.list_presets()
}

#[derive(Deserialize)]
pub struct SavePresetRequest {
    pub id: Option<String>,
    pub name: String,
    pub category: String,
    pub operation: OperationSpec,
    pub favorite: bool,
}

#[tauri::command]
pub fn save_preset(state: State<'_, AppState>, preset: SavePresetRequest) -> R<Preset> {
    let name: String = preset
        .name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    if name.is_empty() {
        return Err(AppError::invalid("Dê um nome ao preset."));
    }
    let existing = preset.id.as_ref().and_then(|id| {
        state
            .queue
            .db
            .list_presets()
            .ok()?
            .into_iter()
            .find(|p| &p.id == id)
    });
    let p = Preset {
        id: preset
            .id
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        name: if existing.as_ref().is_some_and(|e| e.builtin) {
            existing.as_ref().unwrap().name.clone()
        } else {
            name
        },
        category: preset.category.chars().take(20).collect(),
        operation: if existing.as_ref().is_some_and(|e| e.builtin) {
            existing.as_ref().unwrap().operation.clone()
        } else {
            preset.operation
        },
        favorite: preset.favorite,
        builtin: existing.as_ref().is_some_and(|e| e.builtin),
        created_at: existing
            .map(|e| e.created_at)
            .unwrap_or_else(crate::persistence::db::now),
    };
    state.queue.db.save_preset(&p)?;
    Ok(p)
}

#[tauri::command]
pub fn delete_preset(state: State<'_, AppState>, id: String) -> R<()> {
    state.queue.db.delete_preset(&id)
}

#[derive(Serialize, Deserialize)]
struct PresetFile {
    format: String,
    version: u32,
    presets: Vec<Preset>,
}

#[tauri::command]
pub fn export_presets(state: State<'_, AppState>, path: String) -> R<usize> {
    let p = PathBuf::from(&path);
    if !p.is_absolute() || ffmpeg::ext_of(&p) != "json" {
        return Err(AppError::invalid("Escolha um arquivo .json."));
    }
    let presets: Vec<Preset> = state
        .queue
        .db
        .list_presets()?
        .into_iter()
        .filter(|p| !p.builtin)
        .collect();
    let n = presets.len();
    let f = PresetFile {
        format: "ironformat-presets".into(),
        version: 1,
        presets,
    };
    std::fs::write(&p, serde_json::to_string_pretty(&f)?)?;
    Ok(n)
}

#[tauri::command]
pub fn import_presets(state: State<'_, AppState>, path: String) -> R<usize> {
    let p = crate::security::paths::validate_input_file(&path)?;
    if std::fs::metadata(&p)?.len() > 5 * 1024 * 1024 {
        return Err(AppError::invalid("Arquivo de presets grande demais."));
    }
    let f: PresetFile = serde_json::from_str(&std::fs::read_to_string(&p)?)
        .map_err(|e| AppError::invalid(format!("Arquivo de presets inválido: {e}")))?;
    if f.format != "ironformat-presets" || f.version > 1 {
        return Err(AppError::invalid(
            "Formato ou versão de presets não suportados.",
        ));
    }
    let mut n = 0;
    for mut pr in f.presets.into_iter().take(1000) {
        // Presets importados nunca substituem embutidos e nunca trazem senhas (não serializadas).
        pr.id = uuid::Uuid::new_v4().to_string();
        pr.builtin = false;
        pr.name = pr
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect();
        if pr.operation.needs_no_inputs() {
            continue;
        }
        state.queue.db.save_preset(&pr)?;
        n += 1;
    }
    Ok(n)
}

// ------------------------------------------------------------ cache

#[derive(Serialize)]
pub struct CacheInfo {
    pub bytes: u64,
    pub history_entries: usize,
}

#[tauri::command]
pub fn cache_info(state: State<'_, AppState>) -> R<CacheInfo> {
    Ok(CacheInfo {
        bytes: preview::cache_size(),
        history_entries: state
            .queue
            .db
            .history(&HistoryQuery {
                limit: Some(5000),
                ..Default::default()
            })?
            .len(),
    })
}

#[tauri::command]
pub fn clear_cache() -> R<u64> {
    preview::clear_cache()
}

#[tauri::command]
pub fn get_launch_files(state: State<'_, AppState>) -> R<Vec<String>> {
    Ok(std::mem::take(&mut *state.launch_files.lock().unwrap()))
}

// ------------------------------------------------------------ discos

#[derive(Serialize)]
pub struct DiscStatus {
    pub drives: Vec<discs::DriveInfo>,
    pub cdparanoia: bool,
}

#[tauri::command]
pub fn list_drives(state: State<'_, AppState>) -> R<DiscStatus> {
    Ok(DiscStatus {
        drives: discs::drives(),
        cdparanoia: state.queue.caps().tool("cdparanoia"),
    })
}

#[tauri::command]
pub async fn cd_toc(device: String) -> R<Vec<discs::CdTrack>> {
    discs::cd_toc(&device).await
}

#[tauri::command]
pub fn dvd_titles(path: String) -> R<Vec<(u32, u64)>> {
    let p = validate_input(&path)?;
    if !p.is_dir() {
        return Err(AppError::invalid("Selecione uma pasta."));
    }
    let t = discs::title_sets(&p);
    if t.is_empty() {
        return Err(AppError::invalid(
            "Nenhum título de DVD-Video (VIDEO_TS) encontrado nesta pasta.",
        ));
    }
    Ok(t)
}

// ------------------------------------------------------------ download

#[tauri::command]
pub async fn download_info(state: State<'_, AppState>, url: String) -> R<downloads::RemoteInfo> {
    if !state.queue.settings().downloads_enabled {
        return Err(AppError::invalid(
            "Ative o módulo de downloads em Configurações.",
        ));
    }
    if !state.queue.caps().tool("ytdlp") {
        return Err(AppError::missing("yt-dlp", "yt-dlp"));
    }
    downloads::info(&url).await
}

// ------------------------------------------------------------ gravação

#[tauri::command]
pub fn transcribe_models() -> Vec<transcribe::ModelStatus> {
    transcribe::list_models()
}

#[tauri::command]
pub async fn audio_sources() -> R<Vec<recorder::AudioSource>> {
    Ok(recorder::audio_sources().await)
}

#[tauri::command]
pub async fn audio_level(source: String) -> R<(f64, f64)> {
    recorder::audio_level(&source).await
}

#[tauri::command]
pub async fn recording_status(state: State<'_, AppState>) -> R<recorder::RecorderStatus> {
    Ok(state.recorder.status().await)
}

#[tauri::command]
pub async fn start_recording(
    state: State<'_, AppState>,
    options: recorder::RecordOptions,
) -> R<recorder::RecorderStatus> {
    let dir = state.queue.settings().output_dir;
    state.recorder.start(options, &dir).await
}

#[tauri::command]
pub async fn pause_recording(state: State<'_, AppState>) -> R<recorder::RecorderStatus> {
    state.recorder.pause().await
}

#[tauri::command]
pub async fn resume_recording(state: State<'_, AppState>) -> R<recorder::RecorderStatus> {
    state.recorder.resume().await
}

#[tauri::command]
pub async fn stop_recording(state: State<'_, AppState>) -> R<String> {
    let path = state.recorder.stop().await?;
    // Registra no histórico como tarefa concluída.
    let mut job = crate::persistence::db::new_job(
        OperationSpec::ScreenRecord(Default::default()),
        vec![],
        Default::default(),
        Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        state.queue.db.max_position()? + 1,
        None,
    );
    job.status = crate::domain::job::JobStatus::Completed;
    job.progress = Some(1.0);
    job.finished_at = Some(crate::persistence::db::now());
    job.bytes_out = std::fs::metadata(&path).ok().map(|m| m.len());
    job.artifacts = vec![path.clone()];
    state.queue.db.insert_job(&job)?;
    Ok(path)
}

/// Confirma o fechamento: cancela tarefas e sai.
#[tauri::command]
pub async fn quit_app(app: AppHandle, state: State<'_, AppState>, cancel_jobs: bool) -> R<()> {
    if cancel_jobs {
        let _ = state.queue.cancel_all();
        for _ in 0..100 {
            if !state.queue.has_active() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
    if state.recorder.is_active().await {
        let _ = state.recorder.stop().await;
    }
    app.exit(0);
    Ok(())
}
