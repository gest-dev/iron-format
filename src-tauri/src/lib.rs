//! IronFormat — backend Rust (Tauri 2).
pub mod commands;
pub mod domain;
pub mod engines;
pub mod jobs;
pub mod persistence;
pub mod platform;
pub mod security;

use std::sync::{Arc, Mutex};

use tauri::{Emitter, Manager};

use commands::AppState;
use domain::presets;
use engines::capabilities::{self, Capabilities};
use jobs::{Queue, QueueEvent};
use persistence::db::{Db, Preset};

/// Insere/atualiza presets embutidos sem tocar nos favoritos do usuário.
fn seed_presets(db: &Db) {
    let existing = db.list_presets().unwrap_or_default();
    for b in presets::builtins() {
        let Some(op) = presets::parse(&b) else {
            continue;
        };
        let fav = existing
            .iter()
            .find(|p| p.id == b.id)
            .map(|p| p.favorite)
            .unwrap_or(false);
        let _ = db.save_preset(&Preset {
            id: b.id.into(),
            name: b.name.into(),
            category: b.category.into(),
            operation: op,
            favorite: fav,
            builtin: true,
            created_at: persistence::db::now(),
        });
    }
}

pub fn run(launch_files: Vec<String>) {
    let db_path = platform::xdg::data_dir().join("ironformat.db");
    let db = match Db::open(&db_path) {
        Ok(d) => Arc::new(d),
        Err(e) => {
            eprintln!(
                "IronFormat: não foi possível abrir o banco de dados {}: {}",
                db_path.display(),
                e.message
            );
            if let Some(h) = e.hint {
                eprintln!("{h}");
            }
            std::process::exit(2);
        }
    };
    seed_presets(&db);
    let settings = db.load_settings().unwrap_or_default();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            let h2 = handle.clone();
            let emit: jobs::Emitter = Arc::new(move |ev: QueueEvent| match &ev {
                QueueEvent::Job { job } => {
                    let _ = h2.emit("job:updated", job);
                }
                QueueEvent::Queue { summary } => {
                    let _ = h2.emit("queue:updated", summary);
                }
                QueueEvent::Finished { job } => {
                    let _ = h2.emit("job:finished", job);
                    notify_finished(&h2, job);
                }
                QueueEvent::Drained { completed, failed } => {
                    let _ = h2.emit("queue:drained", (completed, failed));
                    notify_drained(&h2, *completed, *failed);
                }
            });
            let queue = Queue::new(
                db.clone(),
                Arc::new(Capabilities::pending()),
                settings.clone(),
                emit,
            );
            queue.spawn_scheduler();
            app.manage(AppState {
                queue: queue.clone(),
                recorder: engines::recorder::Recorder::new(),
                launch_files: Mutex::new(launch_files.clone()),
            });
            // Detecção de capacidades em segundo plano (não bloqueia a interface).
            tauri::async_runtime::spawn(async move {
                let caps = Arc::new(capabilities::detect_all().await);
                queue.set_caps(caps.clone());
                let _ = handle.emit("capabilities:updated", &*caps);
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                let ask = state.queue.settings().ask_on_close_with_jobs;
                let busy = state.queue.has_active()
                    || tauri::async_runtime::block_on(state.recorder.is_active());
                if ask && busy {
                    api.prevent_close();
                    let _ = window.emit("app:close-requested", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_capabilities,
            commands::app_info,
            commands::export_diagnostics,
            commands::inspect_files,
            commands::media_info,
            commands::save_report,
            commands::thumbnail,
            commands::frame_at,
            commands::waveform,
            commands::prepare_preview,
            commands::pdf_info,
            commands::archive_list,
            commands::create_jobs,
            commands::list_jobs,
            commands::queue_summary,
            commands::start_queue,
            commands::start_job,
            commands::start_all_jobs,
            commands::pause_queue,
            commands::cancel_job,
            commands::cancel_all,
            commands::pause_job,
            commands::resume_job,
            commands::retry_job,
            commands::clone_job,
            commands::reorder_jobs,
            commands::list_history,
            commands::delete_history,
            commands::clear_history,
            commands::get_job_logs,
            commands::open_output,
            commands::ensure_output_dir,
            commands::get_settings,
            commands::update_settings,
            commands::list_presets,
            commands::save_preset,
            commands::delete_preset,
            commands::export_presets,
            commands::import_presets,
            commands::cache_info,
            commands::clear_cache,
            commands::get_launch_files,
            commands::list_drives,
            commands::cd_toc,
            commands::dvd_titles,
            commands::download_info,
            commands::transcribe_models,
            commands::audio_sources,
            commands::audio_level,
            commands::recording_status,
            commands::start_recording,
            commands::pause_recording,
            commands::resume_recording,
            commands::stop_recording,
            commands::quit_app,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("IronFormat: erro ao iniciar a interface: {e}");
            std::process::exit(1);
        });
}

fn notify_finished(app: &tauri::AppHandle, job: &domain::job::Job) {
    use tauri_plugin_notification::NotificationExt;
    let s = app.state::<AppState>().queue.settings();
    let failed = job.status == domain::job::JobStatus::Failed;
    if !(s.notify_job || failed && s.notify_queue) {
        return;
    }
    let (title, body) = match job.status {
        domain::job::JobStatus::Completed => ("Conversão concluída".to_string(), job.label.clone()),
        domain::job::JobStatus::Failed => (
            "Falha na tarefa".to_string(),
            format!(
                "{}: {}",
                job.label,
                job.error.as_ref().map(|e| e.message.as_str()).unwrap_or("")
            ),
        ),
        _ => return,
    };
    let _ = app.notification().builder().title(title).body(body).show();
}

fn notify_drained(app: &tauri::AppHandle, completed: usize, failed: usize) {
    use tauri_plugin_notification::NotificationExt;
    if !app.state::<AppState>().queue.settings().notify_queue {
        return;
    }
    let body = if failed > 0 {
        format!("{completed} concluída(s), {failed} com falha")
    } else {
        format!("{completed} tarefa(s) concluída(s)")
    };
    let _ = app
        .notification()
        .builder()
        .title("Fila finalizada")
        .body(body)
        .show();
}

/// Diagnóstico sem interface (`ironformat --diagnose [--json]`). Retorna o código de saída.
pub fn diagnose(json: bool) -> i32 {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let caps = rt.block_on(capabilities::detect_all());
    if json {
        println!("{}", caps.redacted_json());
    } else {
        println!("IronFormat {} — diagnóstico", env!("CARGO_PKG_VERSION"));
        println!("Sistema: {} ({})", caps.os.pretty_name, caps.os.arch);
        println!("Sessão gráfica: {}", caps.session.session_type);
        for t in &caps.tools {
            println!(
                "  [{}] {:<22} {:<9} {}",
                if t.available { "ok" } else { "--" },
                t.name,
                t.level,
                t.version.clone().unwrap_or_else(|| if t.available {
                    String::new()
                } else {
                    format!("instale '{}'", t.package)
                })
            );
        }
        for h in &caps.hw {
            println!(
                "  GPU {:<22} verificados: {}",
                h.label,
                if h.verified.is_empty() {
                    "nenhum".into()
                } else {
                    h.verified.join(", ")
                }
            );
        }
        println!(
            "  OCR: {}",
            if caps.tesseract_languages.is_empty() {
                "indisponível".into()
            } else {
                caps.tesseract_languages.join(", ")
            }
        );
        println!(
            "Essenciais: {}",
            if caps.essential_ok {
                "OK"
            } else {
                "FALTANDO (FFmpeg/FFprobe)"
            }
        );
    }
    if caps.essential_ok {
        0
    } else {
        3
    }
}
