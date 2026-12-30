//! Ferramenta de desenvolvimento: executa operações reais pela mesma fila do app,
//! sem interface. Útil para reproduzir problemas com arquivos de usuários.
//!
//! cargo run --example convert -- ENTRADA PASTA_SAIDA '{"kind":"pdf_to_office","format":"docx"}' ...
//!
//! Cada spec JSON tem o mesmo formato que a interface envia (OperationSpec).
//! Usa diretórios XDG temporários: não toca na fila/histórico reais do usuário.
use std::sync::Arc;
use std::time::{Duration, Instant};

use ironformat_lib::domain::ops::OperationSpec;
use ironformat_lib::domain::settings::Settings;
use ironformat_lib::engines::capabilities;
use ironformat_lib::jobs::{CreateJobsRequest, Queue};
use ironformat_lib::persistence::db::Db;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("uso: convert ENTRADA|- PASTA_SAIDA SPEC_JSON [SPEC_JSON...]  (downloads: IRONFORMAT_ALLOW_DOWNLOADS=1)");
        std::process::exit(2);
    }
    // "-" = operação sem arquivo de entrada (download, CD).
    let inputs: Vec<String> = if args[0] == "-" {
        vec![]
    } else {
        vec![std::fs::canonicalize(&args[0])
            .expect("entrada inexistente")
            .to_string_lossy()
            .into()]
    };
    let out = std::path::PathBuf::from(&args[1]);
    std::fs::create_dir_all(&out).unwrap();
    let out = std::fs::canonicalize(out).unwrap();

    // Modelos de transcrição já baixados pelo app são reaproveitados (e novos ficam lá).
    let models = ironformat_lib::engines::transcribe::models_dir();
    let xdg = std::env::temp_dir().join(format!("ironformat-convert-{}", std::process::id()));
    for (k, d) in [
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_CONFIG_HOME", "config"),
    ] {
        std::env::set_var(k, xdg.join(d));
    }

    if std::fs::create_dir_all(&models).is_ok() {
        let data = ironformat_lib::platform::xdg::data_dir();
        std::fs::create_dir_all(&data).unwrap();
        let _ = std::os::unix::fs::symlink(&models, data.join("models"));
    }

    let rt = tokio::runtime::Runtime::new().unwrap();
    let caps = Arc::new(rt.block_on(capabilities::detect_all()));
    let db = Arc::new(Db::open_in_memory().unwrap());
    let settings = Settings {
        output_dir: out.to_string_lossy().into(),
        max_parallel: 1,
        downloads_enabled: std::env::var_os("IRONFORMAT_ALLOW_DOWNLOADS").is_some(),
        ..Default::default()
    };
    let _guard = rt.enter();
    let q = Queue::new(db, caps, settings, Arc::new(|_| {}));
    q.spawn_scheduler();

    let mut jobs = Vec::new();
    for spec in &args[2..] {
        let op: OperationSpec =
            serde_json::from_str(spec).unwrap_or_else(|e| panic!("spec inválida {spec}: {e}"));
        match q.create(CreateJobsRequest {
            operation: op,
            inputs: inputs.clone(),
            output: None,
            secret: None,
            label: None,
            start_now: true,
        }) {
            Ok(j) => jobs.extend(j),
            Err(e) => println!("RECUSADO {spec}: {} {:?}", e.message, e.hint),
        }
    }
    let t = Instant::now();
    let mut failed = 0;
    loop {
        let all: Vec<_> = jobs
            .iter()
            .map(|j| q.db.get_job(&j.id).unwrap().unwrap())
            .collect();
        if all.iter().all(|j| j.status.is_terminal()) {
            for j in all {
                println!("{:?}  {}  {:?}", j.status, j.label, j.artifacts);
                for n in &j.notes {
                    println!("    nota: {n}");
                }
                if let Some(e) = &j.error {
                    failed += 1;
                    println!("    erro: {} {:?}", e.message, e.hint);
                }
            }
            break;
        }
        if t.elapsed() > Duration::from_secs(600) {
            eprintln!("tempo esgotado");
            std::process::exit(1);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = std::fs::remove_dir_all(&xdg);
    std::process::exit(if failed > 0 { 1 } else { 0 });
}
