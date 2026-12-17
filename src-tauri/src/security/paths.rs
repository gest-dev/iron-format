//! Validação de caminhos de entrada e saída.
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use crate::domain::error::AppError;

/// Valida um caminho de entrada local: absoluto, existente, sem esquema de protocolo.
pub fn validate_input(raw: &str) -> Result<PathBuf, AppError> {
    if raw.is_empty() || raw.len() > 4096 || raw.contains('\0') {
        return Err(AppError::invalid("caminho inválido"));
    }
    let p = Path::new(raw);
    if !p.is_absolute() {
        return Err(AppError::invalid(format!(
            "o caminho precisa ser absoluto: {raw}"
        )));
    }
    let canon = std::fs::canonicalize(p)
        .map_err(|e| AppError::invalid(format!("arquivo inacessível ({e}): {raw}")))?;
    Ok(canon)
}

pub fn validate_input_file(raw: &str) -> Result<PathBuf, AppError> {
    let p = validate_input(raw)?;
    if !p.is_file() {
        return Err(AppError::invalid(format!("não é um arquivo comum: {raw}")));
    }
    Ok(p)
}

/// Valida um diretório de destino absoluto (pode ainda não existir).
pub fn validate_output_dir(raw: &str) -> Result<PathBuf, AppError> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(AppError::invalid("pasta de destino inválida"));
    }
    let p = Path::new(raw);
    if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(AppError::invalid(
            "a pasta de destino precisa ser um caminho absoluto sem '..'",
        ));
    }
    if p.exists() && !p.is_dir() {
        return Err(AppError::invalid("o destino existe e não é uma pasta"));
    }
    Ok(p.to_path_buf())
}

/// Garante que o arquivo de saída não é a própria entrada (inclusive via symlink ou hardlink).
pub fn ensure_not_same_file(input: &Path, output: &Path) -> Result<(), AppError> {
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(input), std::fs::canonicalize(output)) {
        if a == b {
            return Err(AppError::invalid(
                "a saída não pode sobrescrever o arquivo de entrada",
            ));
        }
    }
    if let (Ok(a), Ok(b)) = (std::fs::metadata(input), std::fs::metadata(output)) {
        if a.dev() == b.dev() && a.ino() == b.ino() {
            return Err(AppError::invalid(
                "a saída aponta para o mesmo arquivo da entrada (hardlink)",
            ));
        }
    }
    Ok(())
}

/// Nome de arquivo seguro e legível: remove separadores, controles e prefixo '-'.
pub fn sanitize_file_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    s = s.trim().trim_start_matches('.').to_string();
    while s.starts_with('-') {
        s.remove(0);
    }
    if s.is_empty() {
        s = "arquivo".into();
    }
    // Limite de 200 bytes respeitando fronteiras UTF-8 (NAME_MAX é 255).
    if s.len() > 200 {
        let mut cut = 200;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
    }
    s
}

/// Garante que `child` está contido em `root` após normalização léxica.
pub fn is_within(root: &Path, child: &Path) -> bool {
    let mut stack: Vec<Component> = Vec::new();
    for c in child.components() {
        match c {
            Component::ParentDir => {
                if stack.pop().is_none() {
                    return false;
                }
            }
            Component::CurDir => {}
            other => stack.push(other),
        }
    }
    let norm: PathBuf = stack.iter().collect();
    norm.starts_with(root)
}

/// Prefixa caminhos que começam com '-' para não serem lidos como opção pelas ferramentas.
/// Como todos os caminhos são absolutos, isso é uma proteção adicional.
pub fn arg_path(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    if s.starts_with('-') {
        format!("./{s}")
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sanitize() {
        assert_eq!(sanitize_file_name("--rm -rf"), "rm -rf");
        assert_eq!(sanitize_file_name("a/b\\c"), "a_b_c");
        assert_eq!(sanitize_file_name("..."), "arquivo");
        assert_eq!(sanitize_file_name("vídeo \"aspas\" ç"), "vídeo \"aspas\" ç");
        let long = "á".repeat(300);
        assert!(sanitize_file_name(&long).len() <= 200);
    }
    #[test]
    fn within() {
        assert!(is_within(Path::new("/a/b"), Path::new("/a/b/c/../d")));
        assert!(!is_within(
            Path::new("/a/b"),
            Path::new("/a/b/../../etc/passwd")
        ));
        assert!(!is_within(Path::new("/a/b"), Path::new("/etc/passwd")));
    }
    #[test]
    fn relative_input_rejected() {
        assert!(validate_input("relative.mp4").is_err());
        assert!(validate_input("http://example.com/a.mp4").is_err());
        assert!(validate_output_dir("/tmp/../etc").is_err());
    }
    #[test]
    fn hardlink_detected() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.txt");
        std::fs::write(&a, b"x").unwrap();
        let b = d.path().join("b.txt");
        std::fs::hard_link(&a, &b).unwrap();
        assert!(ensure_not_same_file(&a, &b).is_err());
        let c = d.path().join("c.txt");
        std::os::unix::fs::symlink(&a, &c).unwrap();
        assert!(ensure_not_same_file(&a, &c).is_err());
    }
}
