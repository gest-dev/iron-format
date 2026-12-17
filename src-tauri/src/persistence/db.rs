//! SQLite: migrações versionadas e transacionais, fila, histórico, configurações e presets.
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

use crate::domain::error::{AppError, AppResult};
use crate::domain::job::{Job, JobError, JobStatus};
use crate::domain::ops::{OperationSpec, SPEC_VERSION};
use crate::domain::settings::Settings;

/// Migrações embutidas no binário, aplicadas em ordem.
const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("../../migrations/0001_init.sql")),
    (2, include_str!("../../migrations/0002_hold.sql")),
];

pub struct Db {
    conn: Mutex<Connection>,
    path: Option<PathBuf>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub category: String,
    pub operation: OperationSpec,
    pub favorite: bool,
    pub builtin: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct HistoryQuery {
    pub text: String,
    pub status: Option<String>,
    pub kind_prefix: Option<String>,
    pub limit: Option<u32>,
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            crate::platform::xdg::ensure_private_dir(parent)?;
        }
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Mutex::new(conn),
            path: Some(path.to_path_buf()),
        };
        db.init()?;
        Ok(db)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        let db = Self {
            conn: Mutex::new(Connection::open_in_memory()?),
            path: None,
        };
        db.init()?;
        Ok(db)
    }

    fn init(&self) -> AppResult<()> {
        let mut conn = self.conn.lock().unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;
             CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);",
        )?;
        let current: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )?;
        let latest = MIGRATIONS.last().map(|m| m.0).unwrap_or(0);
        if current > latest {
            return Err(AppError::new(
                crate::domain::error::ErrorCode::Database,
                format!("O banco de dados é de uma versão mais nova do IronFormat (esquema {current})."),
            )
            .with_hint("Instale a versão mais recente do IronFormat. O downgrade não é suportado com segurança."));
        }
        if current < latest && current > 0 {
            // Backup local antes de migrar dados existentes.
            if let Some(p) = &self.path {
                let bak = p.with_extension(format!("v{current}.bak"));
                let _ = conn.execute("VACUUM INTO ?1", params![bak.to_string_lossy()]);
            }
        }
        for (v, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > current) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                params![v, now()],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> AppResult<i64> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row(
            "SELECT COALESCE(MAX(version),0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )?)
    }

    // ------------------------------------------------------------------ jobs

    pub fn insert_job(&self, job: &Job) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO jobs (id, batch_id, position, status, label, kind, spec_version, operation, inputs, output,
                progress, stage, message, error, artifacts, notes, created_at, started_at, finished_at,
                bytes_in, bytes_out, uses_network, needs_secret, held)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
            params![
                job.id,
                job.batch_id,
                job.position,
                job.status.as_str(),
                job.label,
                job.operation.kind(),
                job.spec_version,
                serde_json::to_string(&job.operation)?,
                serde_json::to_string(&job.inputs)?,
                serde_json::to_string(&job.output)?,
                job.progress,
                job.stage,
                job.message,
                job.error.as_ref().map(serde_json::to_string).transpose()?,
                serde_json::to_string(&job.artifacts)?,
                serde_json::to_string(&job.notes)?,
                job.created_at,
                job.started_at,
                job.finished_at,
                job.bytes_in.map(|v| v as i64),
                job.bytes_out.map(|v| v as i64),
                job.uses_network,
                job.needs_secret,
                job.held,
            ],
        )?;
        Ok(())
    }

    /// Atualiza estado e campos mutáveis do job.
    pub fn update_job(&self, job: &Job) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE jobs SET position=?2, status=?3, progress=?4, stage=?5, message=?6, error=?7, artifacts=?8,
                notes=?9, started_at=?10, finished_at=?11, bytes_in=?12, bytes_out=?13, label=?14, held=?15 WHERE id=?1",
            params![
                job.id,
                job.position,
                job.status.as_str(),
                job.progress,
                job.stage,
                job.message,
                job.error.as_ref().map(serde_json::to_string).transpose()?,
                serde_json::to_string(&job.artifacts)?,
                serde_json::to_string(&job.notes)?,
                job.started_at,
                job.finished_at,
                job.bytes_in.map(|v| v as i64),
                job.bytes_out.map(|v| v as i64),
                job.label,
                job.held,
            ],
        )?;
        Ok(())
    }

    pub fn append_log(&self, id: &str, text: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        // Mantém no máximo ~256 KiB de log por job.
        conn.execute(
            "UPDATE jobs SET log = substr(log || ?2, -262144) WHERE id = ?1",
            params![id, text],
        )?;
        Ok(())
    }

    pub fn job_log(&self, id: &str) -> AppResult<String> {
        let conn = self.conn.lock().unwrap();
        Ok(conn
            .query_row("SELECT log FROM jobs WHERE id=?1", params![id], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or_default())
    }

    fn row_to_job(r: &rusqlite::Row) -> rusqlite::Result<(Job, String)> {
        let op_json: String = r.get("operation")?;
        let parse_err = |e: serde_json::Error| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        };
        let operation: OperationSpec = serde_json::from_str(&op_json).map_err(parse_err)?;
        let inputs: Vec<String> =
            serde_json::from_str(&r.get::<_, String>("inputs")?).map_err(parse_err)?;
        let output = serde_json::from_str(&r.get::<_, String>("output")?).map_err(parse_err)?;
        let error: Option<String> = r.get("error")?;
        let error: Option<JobError> = error
            .map(|e| serde_json::from_str(&e))
            .transpose()
            .map_err(parse_err)?;
        let status_s: String = r.get("status")?;
        let job = Job {
            id: r.get("id")?,
            batch_id: r.get("batch_id")?,
            position: r.get("position")?,
            status: JobStatus::parse(&status_s).unwrap_or(JobStatus::Failed),
            label: r.get("label")?,
            operation,
            spec_version: r.get("spec_version")?,
            inputs,
            output,
            progress: r.get("progress")?,
            stage: r.get("stage")?,
            speed: None,
            eta_secs: None,
            message: r.get("message")?,
            error,
            artifacts: serde_json::from_str(&r.get::<_, String>("artifacts")?).unwrap_or_default(),
            notes: serde_json::from_str(&r.get::<_, String>("notes")?).unwrap_or_default(),
            created_at: r.get("created_at")?,
            started_at: r.get("started_at")?,
            finished_at: r.get("finished_at")?,
            bytes_in: r.get::<_, Option<i64>>("bytes_in")?.map(|v| v as u64),
            bytes_out: r.get::<_, Option<i64>>("bytes_out")?.map(|v| v as u64),
            uses_network: r.get("uses_network")?,
            needs_secret: r.get("needs_secret")?,
            held: r.get("held")?,
        };
        Ok((job, status_s))
    }

    /// Todos os jobs ainda na fila (não terminais), na ordem de execução.
    pub fn queue_jobs(&self) -> AppResult<Vec<Job>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(
            "SELECT * FROM jobs WHERE status NOT IN ('completed','failed','cancelled','interrupted')
             ORDER BY position, created_at",
        )?;
        let rows = st.query_map([], Self::row_to_job)?;
        Ok(rows.filter_map(Result::ok).map(|(j, _)| j).collect())
    }

    pub fn get_job(&self, id: &str) -> AppResult<Option<Job>> {
        let conn = self.conn.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT * FROM jobs WHERE id=?1",
                params![id],
                Self::row_to_job,
            )
            .optional()?
            .map(|(j, _)| j))
    }

    pub fn history(&self, q: &HistoryQuery) -> AppResult<Vec<Job>> {
        let conn = self.conn.lock().unwrap();
        let like = format!("%{}%", q.text.replace('%', "\\%").replace('_', "\\_"));
        let kind = format!("{}%", q.kind_prefix.clone().unwrap_or_default());
        let mut st = conn.prepare(
            "SELECT * FROM jobs WHERE status IN ('completed','failed','cancelled','interrupted')
               AND (label LIKE ?1 ESCAPE '\\' OR inputs LIKE ?1 ESCAPE '\\' OR artifacts LIKE ?1 ESCAPE '\\')
               AND kind LIKE ?2 AND (?3 IS NULL OR status = ?3)
             ORDER BY COALESCE(finished_at, created_at) DESC LIMIT ?4",
        )?;
        let rows = st.query_map(
            params![like, kind, q.status, q.limit.unwrap_or(500).min(5000)],
            Self::row_to_job,
        )?;
        Ok(rows.filter_map(Result::ok).map(|(j, _)| j).collect())
    }

    pub fn delete_history_entry(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM jobs WHERE id=?1 AND status IN ('completed','failed','cancelled','interrupted')",
            params![id],
        )?;
        Ok(())
    }

    pub fn clear_history(&self) -> AppResult<usize> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.execute(
            "DELETE FROM jobs WHERE status IN ('completed','failed','cancelled','interrupted')",
            [],
        )?)
    }

    pub fn max_position(&self) -> AppResult<i64> {
        let conn = self.conn.lock().unwrap();
        Ok(
            conn.query_row("SELECT COALESCE(MAX(position), 0) FROM jobs", [], |r| {
                r.get(0)
            })?,
        )
    }

    /// Após um crash/reinício: tudo que estava em execução vira "interrupted".
    pub fn mark_interrupted(&self) -> AppResult<usize> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.execute(
            "UPDATE jobs SET status='interrupted', finished_at=?1,
                 message='O IronFormat foi fechado enquanto esta tarefa era executada. Tente novamente.'
             WHERE status IN ('running','pausing','paused','cancelling')",
            params![now()],
        )?)
    }

    /// Jobs com senha só em memória não sobrevivem ao reinício: ficam bloqueados.
    pub fn block_secret_jobs(&self) -> AppResult<usize> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.execute(
            "UPDATE jobs SET status='blocked', message='Informe a senha novamente para executar esta tarefa.'
             WHERE status='pending' AND needs_secret=1",
            [],
        )?)
    }

    // -------------------------------------------------------------- settings

    pub fn load_settings(&self) -> AppResult<Settings> {
        let conn = self.conn.lock().unwrap();
        let v: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key='app'", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(v.and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .unwrap_or_default()
            .sanitized())
    }

    pub fn save_settings(&self, s: &Settings) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('app', ?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![serde_json::to_string(s)?],
        )?;
        Ok(())
    }

    // --------------------------------------------------------------- presets

    pub fn list_presets(&self) -> AppResult<Vec<Preset>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare("SELECT * FROM presets ORDER BY favorite DESC, name")?;
        let rows = st.query_map([], |r| {
            let op: String = r.get("operation")?;
            Ok((
                r.get::<_, String>("id")?,
                r.get::<_, String>("name")?,
                r.get::<_, String>("category")?,
                op,
                r.get::<_, bool>("favorite")?,
                r.get::<_, bool>("builtin")?,
                r.get::<_, String>("created_at")?,
            ))
        })?;
        Ok(rows
            .filter_map(Result::ok)
            .filter_map(|(id, name, category, op, favorite, builtin, created_at)| {
                serde_json::from_str(&op).ok().map(|operation| Preset {
                    id,
                    name,
                    category,
                    operation,
                    favorite,
                    builtin,
                    created_at,
                })
            })
            .collect())
    }

    pub fn save_preset(&self, p: &Preset) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO presets (id, name, category, operation, favorite, builtin, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, category=excluded.category,
                 operation=excluded.operation, favorite=excluded.favorite",
            params![
                p.id,
                p.name,
                p.category,
                serde_json::to_string(&p.operation)?,
                p.favorite,
                p.builtin,
                p.created_at
            ],
        )?;
        Ok(())
    }

    pub fn delete_preset(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM presets WHERE id=?1 AND builtin=0", params![id])?;
        Ok(())
    }
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn new_job(
    op: OperationSpec,
    inputs: Vec<String>,
    output: crate::domain::ops::OutputPolicy,
    label: String,
    position: i64,
    batch: Option<String>,
) -> Job {
    Job {
        id: uuid::Uuid::new_v4().to_string(),
        batch_id: batch,
        position,
        status: JobStatus::Pending,
        label,
        uses_network: op.uses_network(),
        needs_secret: op.needs_secret(),
        operation: op,
        spec_version: SPEC_VERSION,
        inputs,
        output,
        progress: Some(0.0),
        stage: None,
        speed: None,
        eta_secs: None,
        message: None,
        error: None,
        artifacts: vec![],
        notes: vec![],
        created_at: now(),
        started_at: None,
        finished_at: None,
        bytes_in: None,
        bytes_out: None,
        held: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ops::*;

    #[test]
    fn migrations_and_jobs() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), 2);
        let mut j = new_job(
            OperationSpec::VideoConvert(VideoConvert::default()),
            vec!["/tmp/a.mp4".into()],
            OutputPolicy::default(),
            "a.mp4".into(),
            1,
            None,
        );
        j.held = true;
        db.insert_job(&j).unwrap();
        assert_eq!(db.queue_jobs().unwrap().len(), 1);
        assert!(db.get_job(&j.id).unwrap().unwrap().held);
        j.held = false;
        db.update_job(&j).unwrap();
        assert!(!db.get_job(&j.id).unwrap().unwrap().held);
        j.status = JobStatus::Running;
        db.update_job(&j).unwrap();
        assert_eq!(db.mark_interrupted().unwrap(), 1);
        let h = db.history(&HistoryQuery::default()).unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].status, JobStatus::Interrupted);
        db.append_log(&j.id, "linha\n").unwrap();
        assert!(db.job_log(&j.id).unwrap().contains("linha"));
    }

    #[test]
    fn secrets_never_hit_db() {
        let db = Db::open_in_memory().unwrap();
        let j = new_job(
            OperationSpec::PdfProtect(SecretRef {
                password: Some("TOPSECRET".into()),
            }),
            vec!["/tmp/a.pdf".into()],
            OutputPolicy::default(),
            "a.pdf".into(),
            1,
            None,
        );
        db.insert_job(&j).unwrap();
        let conn = db.conn.lock().unwrap();
        let dump: String = conn
            .query_row("SELECT operation FROM jobs", [], |r| r.get(0))
            .unwrap();
        assert!(!dump.contains("TOPSECRET"));
    }

    #[test]
    fn file_db_reopen_preserves_data() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.db");
        {
            let db = Db::open(&p).unwrap();
            let s = Settings {
                max_parallel: 3,
                ..Default::default()
            };
            db.save_settings(&s).unwrap();
        }
        let db = Db::open(&p).unwrap();
        assert_eq!(db.load_settings().unwrap().max_parallel, 3);
    }
}
