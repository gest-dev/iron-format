//! A fila não converte "logo de cara": tarefas adicionadas aguardam o usuário
//! iniciar individualmente ("Converter") ou todas ("Converter todas").
//! "Converter agora" (start_now) continua iniciando imediatamente.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ironformat_lib::domain::job::{Job, JobStatus};
use ironformat_lib::domain::ops::*;
use ironformat_lib::domain::settings::Settings;
use ironformat_lib::engines::capabilities;
use ironformat_lib::jobs::{CreateJobsRequest, Queue};
use ironformat_lib::persistence::db::Db;

fn setup() -> Option<(Arc<Queue>, PathBuf)> {
    let root = std::env::temp_dir().join(format!("ironformat-hold-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("out")).unwrap();
    std::env::set_var("XDG_CACHE_HOME", root.join("cache"));
    std::env::set_var("XDG_DATA_HOME", root.join("data"));
    std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
    let caps = std::thread::spawn(|| {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(capabilities::detect_all())
    })
    .join()
    .unwrap();
    if !caps.tool("ffmpeg") {
        eprintln!("AVISO: ffmpeg ausente — teste da fila ignorado");
        return None;
    }
    let wav = root.join("tom.wav");
    let st = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(&wav)
        .status()
        .unwrap();
    assert!(st.success());
    let db = Arc::new(Db::open_in_memory().unwrap());
    let settings = Settings {
        output_dir: root.join("out").to_string_lossy().into(),
        max_parallel: 2,
        downloads_enabled: false,
        ..Default::default()
    };
    let q = Queue::new(db, Arc::new(caps), settings, Arc::new(|_| {}));
    q.spawn_scheduler();
    Some((q, wav))
}

fn add(q: &Queue, wav: &Path, format: &str, start_now: bool) -> Job {
    let op = OperationSpec::AudioConvert(AudioConvert {
        format: format.into(),
        ..Default::default()
    });
    let req = CreateJobsRequest {
        operation: op,
        inputs: vec![wav.to_string_lossy().into()],
        output: None,
        secret: None,
        label: None,
        start_now,
    };
    q.create(req).unwrap().remove(0)
}

fn get(q: &Queue, j: &Job) -> Job {
    q.db.get_job(&j.id).unwrap().unwrap()
}

fn wait_done(q: &Queue, j: &Job) -> Job {
    let t = Instant::now();
    loop {
        let x = get(q, j);
        if x.status.is_terminal() {
            return x;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "timeout");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn queued_jobs_wait_for_user_and_start_now_runs() {
    let Some((q, wav)) = setup() else { return };

    let a = add(&q, &wav, "mp3", false);
    let b = add(&q, &wav, "flac", false);
    let c = add(&q, &wav, "opus", false);
    assert!(a.held && b.held && c.held);
    // O escalonador roda a cada notificação/5 s: dá tempo de sobra para (não) iniciar.
    std::thread::sleep(Duration::from_secs(6));
    for j in [&a, &b, &c] {
        let x = get(&q, j);
        assert_eq!(x.status, JobStatus::Pending, "{} iniciou sozinho", x.label);
        assert!(x.held);
    }
    assert_eq!(q.summary().held, 3);

    // "Converter agora" não espera.
    let now = add(&q, &wav, "ogg", true);
    assert!(!now.held);
    assert_eq!(wait_done(&q, &now).status, JobStatus::Completed);

    // Iniciar uma tarefa individual: só ela roda.
    q.release(&a.id).unwrap();
    assert_eq!(wait_done(&q, &a).status, JobStatus::Completed);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(get(&q, &b).status, JobStatus::Pending);
    assert_eq!(get(&q, &c).status, JobStatus::Pending);

    // "Converter todas": libera o restante.
    assert_eq!(q.release_all().unwrap(), 2);
    assert_eq!(wait_done(&q, &b).status, JobStatus::Completed);
    assert_eq!(wait_done(&q, &c).status, JobStatus::Completed);
    assert_eq!(q.summary().held, 0);

    // Liberar algo que não está aguardando é recusado.
    assert!(q.release(&a.id).is_err());
}
