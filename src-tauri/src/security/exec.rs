//! Resolve executáveis externos somente em diretórios absolutos conhecidos.
//! Nunca usa o diretório de trabalho atual nem entradas relativas do PATH.
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const TRUSTED_DIRS: &[&str] = &["/usr/bin", "/bin", "/usr/local/bin", "/usr/sbin", "/sbin"];

/// Programas que o IronFormat pode invocar. Qualquer outro nome é recusado.
pub const ALLOWED: &[&str] = &[
    "ffmpeg",
    "ffprobe",
    "magick",
    "convert",
    "identify",
    "exiftool",
    "heif-convert",
    "heif-info",
    "pdfinfo",
    "pdftotext",
    "pdftoppm",
    "pdfimages",
    "pdftohtml",
    "pdfseparate",
    "pdfunite",
    "qpdf",
    "gs",
    "tesseract",
    "ocrmypdf",
    "soffice",
    "libreoffice",
    "7z",
    "7zz",
    "7za",
    "bsdtar",
    "tar",
    "unzip",
    "unrar",
    "cdparanoia",
    "gst-launch-1.0",
    "gst-inspect-1.0",
    "yt-dlp",
    "whisper-cli",
    "curl",
    "sha256sum",
    "lsdvd",
    "pactl",
    "vainfo",
    "nvidia-smi",
    "xrandr",
];

fn is_executable(p: &Path) -> bool {
    std::fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Localiza um executável permitido. Ordem: diretórios fixos do sistema, entradas
/// absolutas do PATH e, para o LibreOffice, instalações oficiais em /opt.
pub fn resolve(name: &str) -> Option<PathBuf> {
    if !ALLOWED.contains(&name) {
        return None;
    }
    // yt-dlp precisa acompanhar as mudanças dos sites; a versão do apt costuma ficar
    // meses atrás. Uma instalação do próprio usuário (pipx/pip --user em ~/.local/bin)
    // tem prioridade. Ela roda com os mesmos privilégios do app (sem elevação).
    if name == "yt-dlp" {
        if let Some(home) = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|h| h.is_absolute())
        {
            let p = home.join(".local/bin/yt-dlp");
            if is_executable(&p) {
                return Some(p);
            }
        }
    }
    for d in TRUSTED_DIRS {
        let p = Path::new(d).join(name);
        if is_executable(&p) {
            return Some(p);
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            if !d.is_absolute() {
                continue;
            }
            let p = d.join(name);
            if is_executable(&p) {
                return Some(p);
            }
        }
    }
    if name == "soffice" {
        // Pacotes oficiais do LibreOffice (.deb da TDF) instalam em /opt/libreofficeX.Y.
        if let Ok(rd) = std::fs::read_dir("/opt") {
            let mut cands: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("libreoffice"))
                })
                .map(|p| p.join("program/soffice"))
                .filter(|p| is_executable(p))
                .collect();
            cands.sort();
            return cands.pop();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_unknown() {
        assert!(super::resolve("sh").is_none());
        assert!(super::resolve("../ffmpeg").is_none());
    }
}
