//! Contexto de execução de um job: área temporária privada no mesmo sistema de
//! arquivos do destino, reserva de nomes de saída, progresso ponderado, logs e
//! promoção atômica (sem sobrescrever) dos resultados validados.
use std::collections::HashSet;
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::domain::error::{AppError, AppResult, ErrorCode};
use crate::domain::job::Job;
use crate::domain::ops::ConflictPolicy;
use crate::domain::settings::Settings;
use crate::engines::capabilities::Capabilities;
use crate::engines::process::{run_step, JobControl, Step, StepOutput, StepProgress};
use crate::security::paths;

/// Caminhos de saída reservados por jobs em execução (proteção contra dois jobs no mesmo destino).
#[derive(Default)]
pub struct OutputLocks {
    reserved: Mutex<HashSet<PathBuf>>,
}

impl OutputLocks {
    pub fn try_reserve(&self, p: &Path) -> bool {
        self.reserved.lock().unwrap().insert(p.to_path_buf())
    }
    pub fn release(&self, p: &Path) {
        self.reserved.lock().unwrap().remove(p);
    }
}

#[derive(Debug, Clone)]
pub struct PlannedOutput {
    pub temp: PathBuf,
    pub final_path: PathBuf,
    pub is_dir: bool,
}

/// Atualização de progresso enviada à fila.
#[derive(Debug, Clone, Default)]
pub struct ProgressUpdate {
    pub progress: Option<f64>,
    pub stage: Option<String>,
    pub speed: Option<f64>,
    pub eta_secs: Option<f64>,
}

pub type ProgressFn = Arc<dyn Fn(ProgressUpdate) + Send + Sync>;
pub type LogFn = Arc<dyn Fn(&str) + Send + Sync>;

pub struct ExecContext {
    pub job: Job,
    pub caps: Arc<Capabilities>,
    pub settings: Settings,
    pub ctl: Arc<JobControl>,
    pub secret: Option<String>,
    locks: Arc<OutputLocks>,
    on_progress: ProgressFn,
    on_log: LogFn,
    work_dirs: Mutex<Vec<PathBuf>>,
    outputs: Mutex<Vec<PlannedOutput>>,
    notes: Mutex<Vec<String>>,
    total_weight: Mutex<f64>,
    done_weight: Mutex<f64>,
}

impl ExecContext {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        job: Job,
        caps: Arc<Capabilities>,
        settings: Settings,
        ctl: Arc<JobControl>,
        secret: Option<String>,
        locks: Arc<OutputLocks>,
        on_progress: ProgressFn,
        on_log: LogFn,
    ) -> Self {
        Self {
            job,
            caps,
            settings,
            ctl,
            secret,
            locks,
            on_progress,
            on_log,
            work_dirs: Mutex::new(vec![]),
            outputs: Mutex::new(vec![]),
            notes: Mutex::new(vec![]),
            total_weight: Mutex::new(1.0),
            done_weight: Mutex::new(0.0),
        }
    }

    pub fn note(&self, n: impl Into<String>) {
        let n = n.into();
        self.log(&format!("[nota] {n}\n"));
        self.notes.lock().unwrap().push(n);
    }
    pub fn notes(&self) -> Vec<String> {
        self.notes.lock().unwrap().clone()
    }
    pub fn log(&self, s: &str) {
        (self.on_log)(s);
    }

    /// Define o peso total dos passos para cálculo do progresso global.
    pub fn set_total_weight(&self, w: f64) {
        *self.total_weight.lock().unwrap() = w.max(0.0001);
        *self.done_weight.lock().unwrap() = 0.0;
    }

    pub fn stage(&self, label: &str) {
        (self.on_progress)(ProgressUpdate {
            progress: Some(
                (*self.done_weight.lock().unwrap() / *self.total_weight.lock().unwrap()).min(0.999),
            ),
            stage: Some(label.into()),
            ..Default::default()
        });
    }

    pub fn check_cancel(&self) -> AppResult<()> {
        if self.ctl.is_cancelled() {
            return Err(AppError::new(ErrorCode::Cancelled, "Tarefa cancelada"));
        }
        Ok(())
    }

    /// Executa um passo, mapeando seu progresso na fatia correspondente ao seu peso.
    pub async fn run(&self, step: Step) -> AppResult<StepOutput> {
        self.check_cancel()?;
        let total = *self.total_weight.lock().unwrap();
        let base = *self.done_weight.lock().unwrap();
        let w = step.weight;
        let cb = self.on_progress.clone();
        let label = step.label.clone();
        cb(ProgressUpdate {
            progress: Some((base / total).min(0.999)),
            stage: Some(label.clone()),
            ..Default::default()
        });
        let log = self.on_log.clone();
        let out = run_step(
            &step,
            &self.ctl,
            move |p: StepProgress| {
                let progress = p.fraction.map(|f| ((base + f * w) / total).min(0.999));
                cb(ProgressUpdate {
                    progress,
                    stage: Some(label.clone()),
                    speed: p.speed,
                    eta_secs: p.eta_secs,
                });
            },
            move |s| log(s),
        )
        .await?;
        *self.done_weight.lock().unwrap() += w;
        Ok(out)
    }

    // --------------------------------------------------------------- saídas

    /// Pasta final para um arquivo de entrada (ou para o job, se não houver entradas).
    pub fn final_dir_for(&self, input: Option<&Path>, category: &str) -> AppResult<PathBuf> {
        let pol = &self.job.output;
        let mut dir = if pol.same_as_source {
            input
                .and_then(|i| i.parent())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(&self.settings.output_dir))
        } else {
            PathBuf::from(
                pol.dir
                    .clone()
                    .filter(|d| !d.is_empty())
                    .unwrap_or_else(|| self.settings.output_dir.clone()),
            )
        };
        dir = paths::validate_output_dir(&dir.to_string_lossy())?;
        if pol.subfolder_by_type {
            dir.push(match category {
                "video" => "Vídeos",
                "audio" => "Áudio",
                "image" => "Imagens",
                "pdf" | "document" => "Documentos",
                "archive" => "Compactados",
                _ => "Outros",
            });
        }
        std::fs::create_dir_all(&dir).map_err(|e| {
            AppError::from(e).with_hint(format!(
                "Não foi possível criar a pasta de destino {}",
                dir.display()
            ))
        })?;
        Ok(dir)
    }

    /// Diretório temporário privado dentro da pasta de destino (mesmo FS → rename atômico).
    pub fn work_dir_in(&self, final_dir: &Path) -> AppResult<PathBuf> {
        let wd = final_dir.join(format!(".ironformat-tmp-{}", &self.job.id[..8]));
        crate::platform::xdg::ensure_private_dir(&wd).map_err(|e| {
            AppError::from(e).with_hint("Sem permissão de escrita na pasta de destino. Escolha outra pasta nas opções de saída.")
        })?;
        let mut wds = self.work_dirs.lock().unwrap();
        if !wds.contains(&wd) {
            wds.push(wd.clone());
        }
        Ok(wd)
    }

    /// Nome de saída: base + sufixo + extensão, resolvendo conflitos conforme a política.
    /// Retorna None se a política for "pular" e o destino existir.
    pub fn reserve_output(
        &self,
        final_dir: &Path,
        base: &str,
        ext: &str,
        is_dir: bool,
    ) -> AppResult<Option<PlannedOutput>> {
        let base = paths::sanitize_file_name(&format!("{base}{}", self.job.output.suffix));
        let ext = ext.trim_start_matches('.');
        let name_for = |i: u32| {
            let stem = if i == 0 {
                base.clone()
            } else {
                format!("{base} ({i})")
            };
            if ext.is_empty() {
                stem
            } else {
                format!("{stem}.{ext}")
            }
        };
        let mut i = 0;
        let final_path = loop {
            let cand = final_dir.join(name_for(i));
            let exists = cand.symlink_metadata().is_ok();
            let is_input = self
                .job
                .inputs
                .iter()
                .any(|inp| paths::ensure_not_same_file(Path::new(inp), &cand).is_err());
            if is_input {
                i += 1;
                continue;
            }
            if exists {
                match self.job.output.conflict {
                    ConflictPolicy::Skip => {
                        self.note(format!("Ignorado: {} já existe", cand.display()));
                        return Ok(None);
                    }
                    ConflictPolicy::Overwrite if !is_dir && self.locks.try_reserve(&cand) => {
                        break cand;
                    }
                    _ => {}
                }
                i += 1;
                continue;
            }
            if self.locks.try_reserve(&cand) {
                break cand;
            }
            i += 1;
            if i > 10_000 {
                return Err(AppError::new(
                    ErrorCode::Conflict,
                    "Não foi possível escolher um nome de saída livre",
                ));
            }
        };
        let wd = self.work_dir_in(final_dir)?;
        let temp = wd.join(format!(
            "out-{}{}",
            self.outputs.lock().unwrap().len(),
            if ext.is_empty() {
                String::new()
            } else {
                format!(".{ext}")
            }
        ));
        if is_dir {
            std::fs::create_dir_all(&temp)?;
        }
        let po = PlannedOutput {
            temp,
            final_path,
            is_dir,
        };
        self.outputs.lock().unwrap().push(po.clone());
        Ok(Some(po))
    }

    /// Saída padrão de um arquivo a partir de uma entrada.
    pub fn output_for(
        &self,
        input: &Path,
        category: &str,
        ext: &str,
    ) -> AppResult<Option<PlannedOutput>> {
        let dir = self.final_dir_for(Some(input), category)?;
        let stem = input
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "saida".into());
        self.check_space(&dir, input)?;
        self.reserve_output(&dir, &stem, ext, false)
    }

    pub fn output_dir_for(
        &self,
        input: &Path,
        category: &str,
        suffix: &str,
    ) -> AppResult<Option<PlannedOutput>> {
        let dir = self.final_dir_for(Some(input), category)?;
        let stem = input
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "saida".into());
        self.check_space(&dir, input)?;
        self.reserve_output(&dir, &format!("{stem}{suffix}"), "", true)
    }

    /// Recusa iniciar se o espaço livre for claramente insuficiente (heurística: tamanho da entrada + 50 MB).
    fn check_space(&self, dir: &Path, input: &Path) -> AppResult<()> {
        let need = std::fs::metadata(input).map(|m| m.len()).unwrap_or(0) / 4 + 50 * 1024 * 1024;
        if let Some(free) = crate::platform::system::free_space(dir) {
            if free < need {
                return Err(AppError::new(
                    ErrorCode::NoSpace,
                    format!("Espaço livre insuficiente em {}", dir.display()),
                )
                .with_hint(format!(
                    "Livre: {} MB. Libere espaço ou escolha outra pasta.",
                    free / 1_048_576
                )));
            }
        }
        Ok(())
    }

    pub fn outputs(&self) -> Vec<PlannedOutput> {
        self.outputs.lock().unwrap().clone()
    }

    /// Descarta uma saída planejada que não foi produzida (ex.: faixa sem dados).
    pub fn drop_output(&self, temp: &Path) {
        let mut o = self.outputs.lock().unwrap();
        if let Some(pos) = o.iter().position(|p| p.temp == temp) {
            let p = o.remove(pos);
            self.locks.release(&p.final_path);
        }
    }

    /// Promove saídas validadas (rename atômico sem sobrescrever). Retorna caminhos finais.
    pub fn promote(&self) -> AppResult<Vec<String>> {
        let mut done = Vec::new();
        for o in self.outputs() {
            let meta = std::fs::symlink_metadata(&o.temp).map_err(|_| {
                AppError::engine(format!(
                    "A ferramenta terminou sem gerar {}",
                    o.final_path.display()
                ))
            })?;
            if meta.file_type().is_symlink() {
                return Err(AppError::engine(
                    "Saída inesperada (link simbólico) recusada",
                ));
            }
            if !o.is_dir && meta.len() == 0 {
                return Err(AppError::engine(format!(
                    "Arquivo de saída vazio: {}",
                    o.final_path.display()
                )));
            }
            let overwrite = self.job.output.conflict == ConflictPolicy::Overwrite && !o.is_dir;
            let mut target = o.final_path.clone();
            let mut n = 1;
            loop {
                match rename_noreplace(&o.temp, &target, overwrite) {
                    Ok(()) => break,
                    Err(e)
                        if e.raw_os_error() == Some(libc::EEXIST)
                            || e.raw_os_error() == Some(libc::ENOTEMPTY) =>
                    {
                        // Alguém criou o arquivo entre a reserva e a promoção: novo nome.
                        let stem = o
                            .final_path
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();
                        let ext = o
                            .final_path
                            .extension()
                            .map(|e| format!(".{}", e.to_string_lossy()))
                            .unwrap_or_default();
                        target = o.final_path.with_file_name(format!("{stem} ({n}){ext}"));
                        n += 1;
                        if n > 1000 {
                            return Err(e.into());
                        }
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            done.push(target.to_string_lossy().to_string());
        }
        Ok(done)
    }

    /// Remove áreas temporárias e libera reservas. Nunca toca em arquivos fora delas.
    pub fn cleanup(&self) {
        for o in self.outputs() {
            self.locks.release(&o.final_path);
        }
        for wd in self.work_dirs.lock().unwrap().iter() {
            if wd
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(".ironformat-tmp-"))
            {
                let _ = std::fs::remove_dir_all(wd);
            }
        }
    }

    /// Diretório de trabalho auxiliar (arquivos intermediários) no cache do usuário.
    pub fn scratch_dir(&self) -> AppResult<PathBuf> {
        let d = crate::platform::xdg::cache_dir()
            .join("work")
            .join(&self.job.id);
        crate::platform::xdg::ensure_private_dir(&d)?;
        let mut wds = self.work_dirs.lock().unwrap();
        if !wds.contains(&d) {
            wds.push(d.clone());
        }
        Ok(d)
    }
}

impl Drop for ExecContext {
    fn drop(&mut self) {
        // Limpeza do scratch no cache (nome = id do job).
        for wd in self.work_dirs.lock().unwrap().iter() {
            if wd.starts_with(crate::platform::xdg::cache_dir().join("work")) {
                let _ = std::fs::remove_dir_all(wd);
            }
        }
    }
}

/// renameat2(RENAME_NOREPLACE); com overwrite usa rename normal.
pub fn rename_noreplace(from: &Path, to: &Path, overwrite: bool) -> std::io::Result<()> {
    if overwrite {
        return std::fs::rename(from, to);
    }
    let a = CString::new(from.as_os_str().as_bytes())?;
    let b = CString::new(to.as_os_str().as_bytes())?;
    let r = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if r == 0 {
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    if err.raw_os_error() == Some(libc::EINVAL) || err.raw_os_error() == Some(libc::ENOSYS) {
        // Sistema de arquivos sem suporte: verificação + rename (pequena janela de corrida).
        if to.symlink_metadata().is_ok() {
            return Err(std::io::Error::from_raw_os_error(libc::EEXIST));
        }
        return std::fs::rename(from, to);
    }
    Err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn noreplace_refuses_existing() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        let b = d.path().join("b");
        std::fs::write(&a, "1").unwrap();
        std::fs::write(&b, "2").unwrap();
        assert!(rename_noreplace(&a, &b, false).is_err());
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "2");
        let c = d.path().join("c");
        rename_noreplace(&a, &c, false).unwrap();
        assert!(c.exists() && !a.exists());
    }
}
