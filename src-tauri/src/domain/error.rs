use serde::Serialize;

/// Erro tipado entregue ao frontend: código estável, mensagem e dica de solução.
#[derive(Debug, Clone, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Invalid,
    NotFound,
    MissingEngine,
    Unsupported,
    Engine,
    Io,
    Database,
    Conflict,
    NoSpace,
    Cancelled,
    Permission,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            hint: None,
        }
    }
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
    pub fn invalid(m: impl Into<String>) -> Self {
        Self::new(ErrorCode::Invalid, m)
    }
    pub fn unsupported(m: impl Into<String>) -> Self {
        Self::new(ErrorCode::Unsupported, m)
    }
    pub fn engine(m: impl Into<String>) -> Self {
        Self::new(ErrorCode::Engine, m)
    }
    pub fn missing(tool: &str, package: &str) -> Self {
        Self::new(ErrorCode::MissingEngine, format!("A ferramenta '{tool}' não está instalada."))
            .with_hint(format!("Instale o pacote Ubuntu '{package}' (sudo apt install {package}) ou o perfil completo do IronFormat."))
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        let code = match e.kind() {
            std::io::ErrorKind::NotFound => ErrorCode::NotFound,
            std::io::ErrorKind::PermissionDenied => ErrorCode::Permission,
            _ if e.raw_os_error() == Some(libc::ENOSPC) => ErrorCode::NoSpace,
            _ => ErrorCode::Io,
        };
        let hint = match code {
            ErrorCode::Permission => {
                Some("Verifique se você tem permissão de escrita na pasta escolhida.".to_string())
            }
            ErrorCode::NoSpace => {
                Some("Libere espaço em disco ou escolha outra pasta de destino.".to_string())
            }
            _ => None,
        };
        Self {
            code,
            message: e.to_string(),
            hint,
        }
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        Self::new(ErrorCode::Database, e.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::invalid(format!("dados inválidos: {e}"))
    }
}

pub type AppResult<T> = Result<T, AppError>;
