//! Modelo de job compartilhado por todos os módulos.
use serde::{Deserialize, Serialize};

use super::ops::{OperationSpec, OutputPolicy};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Pending,
    Running,
    Pausing,
    Paused,
    Cancelling,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
    Blocked,
}

impl JobStatus {
    pub fn as_str(&self) -> &'static str {
        use JobStatus::*;
        match self {
            Pending => "pending",
            Running => "running",
            Pausing => "pausing",
            Paused => "paused",
            Cancelling => "cancelling",
            Completed => "completed",
            Failed => "failed",
            Cancelled => "cancelled",
            Interrupted => "interrupted",
            Blocked => "blocked",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        use JobStatus::*;
        Some(match s {
            "pending" => Pending,
            "running" => Running,
            "pausing" => Pausing,
            "paused" => Paused,
            "cancelling" => Cancelling,
            "completed" => Completed,
            "failed" => Failed,
            "cancelled" => Cancelled,
            "interrupted" => Interrupted,
            "blocked" => Blocked,
            _ => return None,
        })
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            JobStatus::Completed
                | JobStatus::Failed
                | JobStatus::Cancelled
                | JobStatus::Interrupted
        )
    }

    /// Estados em que existe um processo vivo associado ao job.
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            JobStatus::Running | JobStatus::Pausing | JobStatus::Paused | JobStatus::Cancelling
        )
    }

    /// Somente transições válidas da máquina de estados.
    pub fn can_transition(self, to: JobStatus) -> bool {
        use JobStatus::*;
        matches!(
            (self, to),
            (Pending, Running)
                | (Pending, Cancelled)
                | (Pending, Blocked)
                | (Blocked, Pending)
                | (Blocked, Cancelled)
                | (Running, Pausing)
                | (Running, Cancelling)
                | (Running, Completed)
                | (Running, Failed)
                | (Running, Interrupted)
                | (Pausing, Paused)
                | (Pausing, Failed)
                | (Pausing, Cancelling)
                | (Pausing, Running)
                | (Paused, Running)
                | (Paused, Cancelling)
                | (Paused, Interrupted)
                | (Cancelling, Cancelled)
                | (Cancelling, Failed)
                | (Cancelling, Completed)
                | (Cancelling, Interrupted)
                | (Failed, Pending)
                | (Cancelled, Pending)
                | (Interrupted, Pending)
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JobError {
    pub code: String,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Job {
    pub id: String,
    pub batch_id: Option<String>,
    pub position: i64,
    pub status: JobStatus,
    pub label: String,
    pub operation: OperationSpec,
    pub spec_version: u32,
    pub inputs: Vec<String>,
    pub output: OutputPolicy,
    /// 0.0–1.0; None = indeterminado.
    pub progress: Option<f64>,
    pub stage: Option<String>,
    pub speed: Option<f64>,
    pub eta_secs: Option<f64>,
    pub message: Option<String>,
    pub error: Option<JobError>,
    pub artifacts: Vec<String>,
    /// Observações de execução (ex.: "GPU VAAPI", "fallback para CPU: ...").
    pub notes: Vec<String>,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub bytes_in: Option<u64>,
    pub bytes_out: Option<u64>,
    pub uses_network: bool,
    pub needs_secret: bool,
    /// Aguardando o usuário iniciar ("Converter" na fila). Só vale para `pending`.
    #[serde(default)]
    pub held: bool,
}

#[cfg(test)]
mod tests {
    use super::JobStatus::*;
    #[test]
    fn transitions() {
        assert!(Pending.can_transition(Running));
        assert!(!Completed.can_transition(Running));
        assert!(!Pending.can_transition(Completed));
        assert!(Failed.can_transition(Pending));
        assert!(Running.can_transition(Interrupted));
        assert!(!Cancelled.can_transition(Completed));
    }
    #[test]
    fn parse_roundtrip() {
        for s in [
            Pending,
            Running,
            Pausing,
            Paused,
            Cancelling,
            Completed,
            Failed,
            Cancelled,
            Interrupted,
            Blocked,
        ] {
            assert_eq!(super::JobStatus::parse(s.as_str()), Some(s));
        }
    }
}
