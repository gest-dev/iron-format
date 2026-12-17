//! Fila de jobs compartilhada por todos os módulos.
//! - Estados com transições válidas; paralelismo configurável (padrão: 1 pesado).
//! - Pausar a fila impede novos inícios; suspender um job em execução usa SIGSTOP
//!   (experimental, não persiste após reinício).
//! - Segredos ficam apenas em memória; jobs com senha viram "blocked" após reinício.
//! - Eventos ao frontend limitados em frequência; banco atualizado de forma espaçada.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::Notify;

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::job::{Job, JobError, JobStatus};
use crate::domain::ops::{OperationSpec, OutputPolicy};
use crate::domain::settings::Settings;
use crate::engines::capabilities::Capabilities;
use crate::engines::context::{ExecContext, OutputLocks, ProgressUpdate};
use crate::engines::process::JobControl;
use crate::persistence::db::{self, Db};

#[derive(Debug, Clone, Serialize)]
pub struct QueueSummary {
    pub paused: bool,
    pub running: usize,
    pub pending: usize,
    pub blocked: usize,
    /// Pendentes aguardando o usuário iniciar.
    pub held: usize,
    pub max_parallel: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum QueueEvent {
    Job { job: Job },
    Queue { summary: QueueSummary },
    Finished { job: Job },
    Drained { completed: usize, failed: usize },
}

pub type Emitter = Arc<dyn Fn(QueueEvent) + Send + Sync>;

struct State {
    paused: bool,
    running: HashMap<String, Arc<JobControl>>,
    secrets: HashMap<String, String>,
    live: HashMap<String, Job>,
    session_completed: usize,
    session_failed: usize,
}

pub struct Queue {
    pub db: Arc<Db>,
    caps: RwLock<Arc<Capabilities>>,
    settings: RwLock<Settings>,
    state: Mutex<State>,
    notify: Notify,
    locks: Arc<OutputLocks>,
    emit: Emitter,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct CreateJobsRequest {
    pub operation: OperationSpec,
    #[serde(default)]
    pub inputs: Vec<String>,
    #[serde(default)]
    pub output: Option<OutputPolicy>,
    /// Senha em memória (PDF/arquivo compactado). Nunca persistida.
    #[serde(default)]
    pub secret: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    /// false (padrão): a tarefa entra na fila e aguarda o usuário iniciar.
    /// true: "Converter agora" — entra pronta para execução.
    #[serde(default)]
    pub start_now: bool,
}

impl Queue {
    pub fn new(
        db: Arc<Db>,
        caps: Arc<Capabilities>,
        settings: Settings,
        emit: Emitter,
    ) -> Arc<Self> {
        let q = Arc::new(Self {
            db,
            caps: RwLock::new(caps),
            state: Mutex::new(State {
                paused: false,
                running: HashMap::new(),
                secrets: HashMap::new(),
                live: HashMap::new(),
                session_completed: 0,
                session_failed: 0,
            }),
            settings: RwLock::new(settings),
            notify: Notify::new(),
            locks: Arc::new(OutputLocks::default()),
            emit,
        });
        let _ = q.db.mark_interrupted();
        let _ = q.db.block_secret_jobs();
        q
    }

    pub fn caps(&self) -> Arc<Capabilities> {
        self.caps.read().unwrap().clone()
    }
    pub fn set_caps(&self, c: Arc<Capabilities>) {
        *self.caps.write().unwrap() = c;
        self.notify.notify_one();
    }
    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }
    pub fn set_settings(&self, s: Settings) {
        *self.settings.write().unwrap() = s;
        self.notify.notify_one();
    }

    /// Inicia o laço do escalonador.
    pub fn spawn_scheduler(self: &Arc<Self>) {
        let q = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                q.schedule();
                tokio::select! {
                    _ = q.notify.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
        });
    }

    pub fn summary(&self) -> QueueSummary {
        let jobs = self.db.queue_jobs().unwrap_or_default();
        let st = self.state.lock().unwrap();
        QueueSummary {
            paused: st.paused,
            running: st.running.len(),
            pending: jobs
                .iter()
                .filter(|j| j.status == JobStatus::Pending)
                .count(),
            blocked: jobs
                .iter()
                .filter(|j| j.status == JobStatus::Blocked)
                .count(),
            held: jobs
                .iter()
                .filter(|j| j.status == JobStatus::Pending && j.held)
                .count(),
            max_parallel: self.settings().max_parallel,
        }
    }

    fn emit_queue(&self) {
        (self.emit)(QueueEvent::Queue {
            summary: self.summary(),
        });
    }

    /// Lista da fila com progresso ao vivo dos jobs em execução.
    pub fn list(&self) -> AppResult<Vec<Job>> {
        let mut jobs = self.db.queue_jobs()?;
        let st = self.state.lock().unwrap();
        for j in jobs.iter_mut() {
            if let Some(l) = st.live.get(&j.id) {
                *j = l.clone();
            }
        }
        Ok(jobs)
    }

    pub fn create(&self, req: CreateJobsRequest) -> AppResult<Vec<Job>> {
        let caps = self.caps();
        let settings = self.settings();
        let mut op = req.operation.clone();
        let canon = crate::engines::validate(&op, &req.inputs, &caps)?;
        if op.uses_network() && !settings.downloads_enabled {
            return Err(AppError::invalid("O módulo de downloads está desativado.")
                .with_hint("Ative em Configurações → Downloads."));
        }
        let secret = req
            .secret
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| match &op {
                OperationSpec::PdfProtect(s) | OperationSpec::PdfUnlock(s) => s.password.clone(),
                OperationSpec::ArchiveCreate(a) => a.password.clone(),
                OperationSpec::ArchiveExtract(a) => a.password.clone(),
                _ => None,
            });
        // Remove segredos da especificação antes de qualquer persistência.
        match &mut op {
            OperationSpec::PdfProtect(s) | OperationSpec::PdfUnlock(s) => s.password = None,
            OperationSpec::ArchiveCreate(a) => a.password = None,
            OperationSpec::ArchiveExtract(a) => a.password = None,
            _ => {}
        }
        if op.needs_secret() && secret.is_none() && !matches!(op, OperationSpec::PdfUnlock(_)) {
            return Err(AppError::invalid("Informe a senha."));
        }
        let mut output = req.output.clone().unwrap_or_default();
        if output.dir.is_none() && !output.same_as_source {
            output.same_as_source = settings.same_as_source;
            output.dir = Some(settings.output_dir.clone());
        }
        if output.suffix.is_empty() {
            output.suffix = settings.suffix.clone();
        }
        if let Some(d) = output.dir.as_deref().filter(|d| !d.is_empty()) {
            crate::security::paths::validate_output_dir(d)?;
        }
        let mut pos = self.db.max_position()?;
        let groups: Vec<Vec<PathBuf>> = if op.combines_inputs() || op.needs_no_inputs() {
            vec![canon]
        } else {
            canon.into_iter().map(|p| vec![p]).collect()
        };
        let batch = (groups.len() > 1).then(|| uuid::Uuid::new_v4().to_string());
        let mut created = Vec::new();
        for (i, g) in groups.into_iter().enumerate() {
            pos += 1;
            let mut op_i = op.clone();
            // Renomeação em lote: {n} recebe o índice no lote.
            if let OperationSpec::ImageConvert(ic) = &mut op_i {
                if !ic.rename_template.is_empty() {
                    ic.rename_template =
                        ic.rename_template.replace("{n}", &format!("{:03}", i + 1));
                }
            }
            let label = req
                .label
                .clone()
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| match g.len() {
                    0 => match &op_i {
                        OperationSpec::Download(d) => d.url.chars().take(80).collect(),
                        OperationSpec::CdRip(r) => format!("CD ({})", r.device),
                        _ => op_i.kind().into(),
                    },
                    1 => g[0]
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    n => format!(
                        "{} (+{})",
                        g[0].file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        n - 1
                    ),
                });
            let mut job = db::new_job(
                op_i,
                g.iter().map(|p| p.to_string_lossy().to_string()).collect(),
                output.clone(),
                label,
                pos,
                batch.clone(),
            );
            job.held = !req.start_now;
            job.bytes_in = Some(
                g.iter()
                    .filter_map(|p| std::fs::metadata(p).ok())
                    .filter(|m| m.is_file())
                    .map(|m| m.len())
                    .sum(),
            );
            self.db.insert_job(&job)?;
            if let Some(s) = &secret {
                self.state
                    .lock()
                    .unwrap()
                    .secrets
                    .insert(job.id.clone(), s.clone());
            }
            (self.emit)(QueueEvent::Job { job: job.clone() });
            created.push(job);
        }
        self.emit_queue();
        self.notify.notify_one();
        Ok(created)
    }

    fn set_status(&self, job: &mut Job, to: JobStatus) -> AppResult<()> {
        if job.status == to {
            return Ok(());
        }
        if !job.status.can_transition(to) {
            return Err(AppError::invalid(format!(
                "Transição inválida: {} → {}",
                job.status.as_str(),
                to.as_str()
            )));
        }
        job.status = to;
        Ok(())
    }

    fn schedule(self: &Arc<Self>) {
        let settings = self.settings();
        let max = settings.max_parallel.clamp(1, 8) as usize;
        let jobs = match self.db.queue_jobs() {
            Ok(j) => j,
            Err(_) => return,
        };
        for mut job in jobs
            .into_iter()
            .filter(|j| j.status == JobStatus::Pending && !j.held)
        {
            {
                let st = self.state.lock().unwrap();
                if st.paused || st.running.len() >= max {
                    return;
                }
                if job.needs_secret
                    && !st.secrets.contains_key(&job.id)
                    && !matches!(job.operation, OperationSpec::PdfUnlock(_))
                {
                    drop(st);
                    if self.set_status(&mut job, JobStatus::Blocked).is_ok() {
                        job.message =
                            Some("Informe a senha novamente para executar esta tarefa.".into());
                        let _ = self.db.update_job(&job);
                        (self.emit)(QueueEvent::Job { job });
                    }
                    continue;
                }
            }
            self.start_job(job);
        }
    }

    fn start_job(self: &Arc<Self>, mut job: Job) {
        if self.set_status(&mut job, JobStatus::Running).is_err() {
            return;
        }
        job.started_at = Some(db::now());
        job.progress = Some(0.0);
        job.error = None;
        job.message = None;
        let _ = self.db.update_job(&job);
        let ctl = JobControl::new();
        let secret;
        {
            let mut st = self.state.lock().unwrap();
            st.running.insert(job.id.clone(), ctl.clone());
            st.live.insert(job.id.clone(), job.clone());
            secret = st.secrets.get(&job.id).cloned();
        }
        (self.emit)(QueueEvent::Job { job: job.clone() });
        self.emit_queue();
        let q = self.clone();
        tauri::async_runtime::spawn(async move {
            q.run_job(job, ctl, secret).await;
        });
    }

    async fn run_job(self: Arc<Self>, job: Job, ctl: Arc<JobControl>, secret: Option<String>) {
        let id = job.id.clone();
        let q = self.clone();
        let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));
        let last_db = Arc::new(Mutex::new(Instant::now()));
        let on_progress = {
            let q = q.clone();
            let id = id.clone();
            Arc::new(move |u: ProgressUpdate| {
                let snapshot = {
                    let mut st = q.state.lock().unwrap();
                    let Some(j) = st.live.get_mut(&id) else {
                        return;
                    };
                    if u.progress.is_some() || u.stage.is_some() {
                        j.progress = u.progress;
                    }
                    if u.stage.is_some() {
                        j.stage = u.stage.clone();
                    }
                    j.speed = u.speed;
                    j.eta_secs = u.eta_secs;
                    j.clone()
                };
                let mut le = last_emit.lock().unwrap();
                if le.elapsed() >= Duration::from_millis(200) {
                    *le = Instant::now();
                    (q.emit)(QueueEvent::Job {
                        job: snapshot.clone(),
                    });
                }
                let mut ld = last_db.lock().unwrap();
                if ld.elapsed() >= Duration::from_secs(3) {
                    *ld = Instant::now();
                    let _ = q.db.update_job(&snapshot);
                }
            }) as Arc<dyn Fn(ProgressUpdate) + Send + Sync>
        };
        // Log com buffer (descarregado a cada 1 s ou 16 KiB).
        let log_buf = Arc::new(Mutex::new((String::new(), Instant::now())));
        let on_log = {
            let db = q.db.clone();
            let id = id.clone();
            let buf = log_buf.clone();
            Arc::new(move |s: &str| {
                let mut b = buf.lock().unwrap();
                b.0.push_str(s);
                if b.0.len() > 16 * 1024 || b.1.elapsed() > Duration::from_secs(1) {
                    let _ = db.append_log(&id, &crate::security::redact::redact(&b.0));
                    b.0.clear();
                    b.1 = Instant::now();
                }
            }) as Arc<dyn Fn(&str) + Send + Sync>
        };
        let ctx = ExecContext::new(
            job.clone(),
            self.caps(),
            self.settings(),
            ctl.clone(),
            secret,
            self.locks.clone(),
            on_progress,
            on_log,
        );
        let started = Instant::now();
        let result = match crate::engines::execute(&ctx).await {
            Ok(()) => {
                ctx.stage("Salvando");
                ctx.promote()
            }
            Err(e) => Err(e),
        };
        let notes = ctx.notes();
        ctx.cleanup();
        drop(ctx);
        {
            let b = log_buf.lock().unwrap();
            if !b.0.is_empty() {
                let _ = self
                    .db
                    .append_log(&id, &crate::security::redact::redact(&b.0));
            }
        }
        let mut done = {
            let mut st = self.state.lock().unwrap();
            st.running.remove(&id);
            st.live.remove(&id).unwrap_or(job)
        };
        // Um job pausado/cancelando chega aqui em estado intermediário.
        if done.status == JobStatus::Paused || done.status == JobStatus::Pausing {
            done.status = JobStatus::Running;
        }
        done.notes = notes;
        done.finished_at = Some(db::now());
        done.speed = None;
        done.eta_secs = None;
        match result {
            Ok(artifacts) => {
                let _ = self
                    .set_status(&mut done, JobStatus::Completed)
                    .or_else(|_| {
                        done.status = JobStatus::Completed;
                        Ok::<(), AppError>(())
                    });
                done.progress = Some(1.0);
                done.stage = None;
                done.bytes_out = Some(
                    artifacts
                        .iter()
                        .map(|a| dir_size(std::path::Path::new(a)))
                        .sum(),
                );
                done.message = Some(if artifacts.is_empty() {
                    "Nada a fazer (destino existente ignorado).".into()
                } else {
                    format!("Concluído em {:.1} s", started.elapsed().as_secs_f64())
                });
                done.artifacts = artifacts;
                self.state.lock().unwrap().session_completed += 1;
            }
            Err(e) if e.code == ErrorCode::Cancelled || ctl.is_cancelled() => {
                done.status = JobStatus::Cancelled;
                done.message = Some("Cancelado. Arquivos parciais foram removidos.".into());
                done.stage = None;
            }
            Err(e) => {
                done.status = JobStatus::Failed;
                done.stage = None;
                done.error = Some(JobError {
                    code: format!("{:?}", e.code).to_lowercase(),
                    message: e.message.clone(),
                    hint: e.hint.clone(),
                });
                self.state.lock().unwrap().session_failed += 1;
            }
        }
        if done.status != JobStatus::Failed || !done.needs_secret {
            self.state.lock().unwrap().secrets.remove(&id);
        }
        let _ = self.db.update_job(&done);
        (self.emit)(QueueEvent::Job { job: done.clone() });
        (self.emit)(QueueEvent::Finished { job: done });
        self.emit_queue();
        let drained = {
            let st = self.state.lock().unwrap();
            st.running.is_empty()
        } && self
            .db
            .queue_jobs()
            .map(|j| j.iter().all(|x| x.status != JobStatus::Pending))
            .unwrap_or(false);
        if drained {
            let (c, f) = {
                let mut st = self.state.lock().unwrap();
                let r = (st.session_completed, st.session_failed);
                st.session_completed = 0;
                st.session_failed = 0;
                r
            };
            if c + f > 0 {
                (self.emit)(QueueEvent::Drained {
                    completed: c,
                    failed: f,
                });
            }
        }
        self.notify.notify_one();
    }

    // ------------------------------------------------------------- ações

    pub fn pause_queue(&self) {
        self.state.lock().unwrap().paused = true;
        self.emit_queue();
    }
    pub fn start_queue(&self) {
        self.state.lock().unwrap().paused = false;
        self.emit_queue();
        self.notify.notify_one();
    }

    /// Libera uma tarefa aguardando para execução (botão "Converter" da tarefa).
    /// Também retoma a fila se ela estiver pausada.
    pub fn release(&self, id: &str) -> AppResult<Job> {
        let mut job = self
            .db
            .get_job(id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "Tarefa não encontrada."))?;
        if job.status != JobStatus::Pending {
            return Err(AppError::invalid("A tarefa não está aguardando."));
        }
        job.held = false;
        self.db.update_job(&job)?;
        self.state.lock().unwrap().paused = false;
        (self.emit)(QueueEvent::Job { job: job.clone() });
        self.emit_queue();
        self.notify.notify_one();
        Ok(job)
    }

    /// "Converter todas": libera todas as tarefas aguardando, na ordem da fila.
    pub fn release_all(&self) -> AppResult<usize> {
        let mut n = 0;
        for mut job in self
            .db
            .queue_jobs()?
            .into_iter()
            .filter(|j| j.status == JobStatus::Pending && j.held)
        {
            job.held = false;
            self.db.update_job(&job)?;
            (self.emit)(QueueEvent::Job { job });
            n += 1;
        }
        self.state.lock().unwrap().paused = false;
        self.emit_queue();
        self.notify.notify_one();
        Ok(n)
    }

    pub fn cancel(&self, id: &str) -> AppResult<()> {
        let ctl = self.state.lock().unwrap().running.get(id).cloned();
        if let Some(ctl) = ctl {
            {
                let mut st = self.state.lock().unwrap();
                if let Some(j) = st.live.get_mut(id) {
                    j.status = JobStatus::Cancelling;
                    j.stage = Some("Cancelando".into());
                    (self.emit)(QueueEvent::Job { job: j.clone() });
                }
            }
            ctl.cancel();
            return Ok(());
        }
        let mut job = self
            .db
            .get_job(id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "Tarefa não encontrada."))?;
        self.set_status(&mut job, JobStatus::Cancelled)?;
        job.finished_at = Some(db::now());
        self.db.update_job(&job)?;
        self.state.lock().unwrap().secrets.remove(id);
        (self.emit)(QueueEvent::Job { job });
        self.emit_queue();
        Ok(())
    }

    pub fn cancel_all(&self) -> AppResult<usize> {
        let ids: Vec<String> = self.db.queue_jobs()?.into_iter().map(|j| j.id).collect();
        let n = ids.len();
        for id in ids {
            let _ = self.cancel(&id);
        }
        Ok(n)
    }

    /// Suspende um job em execução (SIGSTOP). Não disponível para downloads e capturas.
    pub fn pause_job(&self, id: &str) -> AppResult<()> {
        let mut st = self.state.lock().unwrap();
        let ctl = st
            .running
            .get(id)
            .cloned()
            .ok_or_else(|| AppError::invalid("A tarefa não está em execução."))?;
        let j = st
            .live
            .get_mut(id)
            .ok_or_else(|| AppError::invalid("A tarefa não está em execução."))?;
        if j.uses_network {
            return Err(AppError::unsupported(
                "Downloads não podem ser suspensos com segurança; cancele e baixe novamente.",
            ));
        }
        if !ctl.suspend() {
            return Err(AppError::unsupported(
                "Esta etapa não pode ser suspensa agora.",
            ));
        }
        j.status = JobStatus::Paused;
        j.stage = Some("Suspenso".into());
        (self.emit)(QueueEvent::Job { job: j.clone() });
        Ok(())
    }

    pub fn resume_job(&self, id: &str) -> AppResult<()> {
        let mut st = self.state.lock().unwrap();
        let ctl = st
            .running
            .get(id)
            .cloned()
            .ok_or_else(|| AppError::invalid("A tarefa não está suspensa."))?;
        ctl.resume();
        if let Some(j) = st.live.get_mut(id) {
            j.status = JobStatus::Running;
            j.stage = None;
            (self.emit)(QueueEvent::Job { job: j.clone() });
        }
        Ok(())
    }

    /// Repete uma tarefa que falhou/cancelada/interrompida (ou desbloqueia com senha).
    pub fn retry(&self, id: &str, secret: Option<String>) -> AppResult<Job> {
        let mut job = self
            .db
            .get_job(id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "Tarefa não encontrada."))?;
        if job.status == JobStatus::Completed {
            return self.clone_job(id);
        }
        if let Some(s) = secret.filter(|s| !s.is_empty()) {
            self.state.lock().unwrap().secrets.insert(job.id.clone(), s);
        }
        self.set_status(&mut job, JobStatus::Pending)?;
        job.held = false;
        job.progress = Some(0.0);
        job.error = None;
        job.message = None;
        job.stage = None;
        job.artifacts.clear();
        job.notes.clear();
        job.started_at = None;
        job.finished_at = None;
        job.position = self.db.max_position()? + 1;
        self.db.update_job(&job)?;
        (self.emit)(QueueEvent::Job { job: job.clone() });
        self.emit_queue();
        self.notify.notify_one();
        Ok(job)
    }

    /// Converte novamente / clona com as mesmas opções.
    pub fn clone_job(&self, id: &str) -> AppResult<Job> {
        let src = self
            .db
            .get_job(id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "Tarefa não encontrada."))?;
        if src.needs_secret {
            return Err(AppError::invalid(
                "Tarefas com senha precisam ser criadas novamente (a senha não é guardada).",
            ));
        }
        let req = CreateJobsRequest {
            operation: src.operation,
            inputs: src.inputs,
            output: Some(src.output),
            secret: None,
            label: Some(src.label),
            start_now: true,
        };
        self.create(req)?
            .into_iter()
            .next()
            .ok_or_else(|| AppError::invalid("Nada criado."))
    }

    /// Reordena tarefas aguardando conforme a lista de ids.
    pub fn reorder(&self, ids: &[String]) -> AppResult<()> {
        let jobs = self.db.queue_jobs()?;
        let base = jobs.iter().map(|j| j.position).min().unwrap_or(1);
        let mut pos = base;
        for id in ids {
            if let Some(mut j) = jobs
                .iter()
                .find(|j| &j.id == id && j.status == JobStatus::Pending)
                .cloned()
            {
                j.position = pos;
                pos += 1;
                self.db.update_job(&j)?;
            }
        }
        // Demais pendentes depois, na ordem atual.
        for mut j in jobs
            .into_iter()
            .filter(|j| j.status == JobStatus::Pending && !ids.contains(&j.id))
        {
            j.position = pos;
            pos += 1;
            self.db.update_job(&j)?;
        }
        self.emit_queue();
        Ok(())
    }

    pub fn has_active(&self) -> bool {
        !self.state.lock().unwrap().running.is_empty()
    }

    /// Caminhos de saída conhecidos (para validar "abrir pasta"/"abrir arquivo").
    pub fn is_known_artifact(&self, path: &str) -> bool {
        let q = crate::persistence::db::HistoryQuery {
            text: String::new(),
            limit: Some(5000),
            ..Default::default()
        };
        self.db
            .history(&q)
            .map(|h| {
                h.iter().any(|j| {
                    j.artifacts
                        .iter()
                        .any(|a| a == path || path.starts_with(&format!("{a}/")))
                })
            })
            .unwrap_or(false)
    }
}

pub fn dir_size(p: &std::path::Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else {
        return 0;
    };
    if m.is_file() {
        return m.len();
    }
    if !m.is_dir() {
        return 0;
    }
    std::fs::read_dir(p)
        .map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum())
        .unwrap_or(0)
}
