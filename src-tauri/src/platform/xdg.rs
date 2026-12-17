//! Diretórios XDG (configuração, dados, cache) com padrões ~/.config, ~/.local/share e ~/.cache.
use std::path::PathBuf;

pub const APP_DIR: &str = "ironformat";

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn xdg(var: &str, default_rel: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        // A especificação XDG manda ignorar caminhos relativos.
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(default_rel))
}

pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join(APP_DIR)
}
pub fn data_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join(APP_DIR)
}
pub fn cache_dir() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache").join(APP_DIR)
}
pub fn thumbnails_dir() -> PathBuf {
    cache_dir().join("thumbnails")
}
pub fn previews_dir() -> PathBuf {
    cache_dir().join("previews")
}
pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

/// Pasta padrão de saída: XDG_VIDEOS_DIR não é confiável em todos os sistemas,
/// então usamos ~/IronFormat como padrão simples e legível.
pub fn default_output_dir() -> PathBuf {
    home().join("IronFormat")
}

pub fn home_dir() -> PathBuf {
    home()
}

/// Cria um diretório privado (0700).
pub fn ensure_private_dir(p: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    if !p.exists() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(p)?;
    } else {
        let meta = std::fs::metadata(p)?;
        if meta.permissions().mode() & 0o077 != 0 {
            let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relative_xdg_is_ignored() {
        std::env::set_var("XDG_CACHE_HOME", "relative/path");
        assert!(cache_dir().is_absolute());
        std::env::remove_var("XDG_CACHE_HOME");
    }
}
