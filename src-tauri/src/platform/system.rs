//! Informações do sistema: sessão gráfica, espaço livre, versão do SO.
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub session_type: String,
    pub wayland: bool,
    pub x11_display: Option<String>,
    pub desktop: Option<String>,
}

pub fn session_info() -> SessionInfo {
    let st = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some() || st == "wayland";
    SessionInfo {
        session_type: if st.is_empty() { "unknown".into() } else { st },
        wayland,
        x11_display: std::env::var("DISPLAY").ok().filter(|d| !d.is_empty()),
        desktop: std::env::var("XDG_CURRENT_DESKTOP").ok(),
    }
}

/// Bytes livres para usuários não-root no sistema de arquivos de `p`.
pub fn free_space(p: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let mut probe = p.to_path_buf();
    while !probe.exists() {
        if !probe.pop() {
            return None;
        }
    }
    let c = CString::new(probe.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    let r = unsafe { libc::statvfs(c.as_ptr(), &mut st) };
    if r != 0 {
        return None;
    }
    Some(st.f_bavail as u64 * st.f_frsize as u64)
}

#[derive(Debug, Clone, Serialize)]
pub struct OsInfo {
    pub pretty_name: String,
    pub version_id: String,
    pub arch: String,
}

pub fn os_info() -> OsInfo {
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let get = |k: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("{k}=")))
            .map(|v| v.trim_matches('"').to_string())
            .unwrap_or_default()
    };
    OsInfo {
        pretty_name: get("PRETTY_NAME"),
        version_id: get("VERSION_ID"),
        arch: std::env::consts::ARCH.to_string(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn free_space_of_tmp() {
        assert!(super::free_space(std::path::Path::new("/tmp/does/not/exist")).is_some());
    }
}
