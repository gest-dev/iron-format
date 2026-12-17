//! Compactados: listar, extrair com verificação de segurança, criar e testar.
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use super::context::ExecContext;
use super::ffmpeg::file_stem;
use super::process::{run_step, JobControl, ProgressKind, Step};
use crate::domain::error::{AppError, AppResult};
use crate::domain::ops::*;
use crate::security::exec;
use crate::security::paths::arg_path;

#[derive(Debug, Clone, Serialize, Default)]
pub struct ArchiveEntry {
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
    pub is_link: bool,
    pub link_target: Option<String>,
    pub encrypted: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ArchiveListing {
    pub format: String,
    pub entries: Vec<ArchiveEntry>,
    pub total_size: u64,
    pub encrypted: bool,
    pub warnings: Vec<String>,
    pub tool: String,
}

fn is_tar_family(p: &Path) -> bool {
    let n = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    [
        ".tar",
        ".tar.gz",
        ".tgz",
        ".tar.bz2",
        ".tbz2",
        ".tbz",
        ".tar.xz",
        ".txz",
        ".tar.zst",
        ".tzst",
        ".tar.lz",
        ".tar.lzma",
    ]
    .iter()
    .any(|s| n.ends_with(s))
}

fn seven() -> AppResult<&'static str> {
    ["7z", "7zz", "7za"]
        .into_iter()
        .find(|p| exec::resolve(p).is_some())
        .ok_or_else(|| AppError::missing("7z", "7zip"))
}

fn tar_tool() -> AppResult<&'static str> {
    if exec::resolve("bsdtar").is_some() {
        Ok("bsdtar")
    } else if exec::resolve("tar").is_some() {
        Ok("tar")
    } else {
        Err(AppError::missing("bsdtar", "libarchive-tools"))
    }
}

/// Analisa a saída `7z l -slt`.
pub fn parse_7z_slt(out: &str) -> ArchiveListing {
    let mut l = ArchiveListing {
        tool: "7z".into(),
        ..Default::default()
    };
    let mut in_entries = false;
    let mut cur: Option<ArchiveEntry> = None;
    for line in out.lines() {
        if line.starts_with("----------") {
            in_entries = true;
            continue;
        }
        if !in_entries {
            if let Some(t) = line.strip_prefix("Type = ") {
                l.format = t.trim().to_string();
            }
            continue;
        }
        if let Some(p) = line.strip_prefix("Path = ") {
            if let Some(e) = cur.take() {
                l.entries.push(e);
            }
            cur = Some(ArchiveEntry {
                path: p.to_string(),
                ..Default::default()
            });
        } else if let Some(e) = cur.as_mut() {
            if let Some(v) = line.strip_prefix("Size = ") {
                e.size = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("Folder = ") {
                e.is_dir = v.trim() == "+";
            } else if let Some(v) = line.strip_prefix("Attributes = ") {
                e.is_dir |= v.contains('D') || v.trim_start().starts_with('d');
                e.is_link |= v.split_whitespace().any(|t| t.starts_with('l'));
            } else if let Some(v) = line.strip_prefix("Encrypted = ") {
                e.encrypted = v.trim() == "+";
            } else if let Some(v) = line.strip_prefix("Symbolic Link = ") {
                if !v.trim().is_empty() {
                    e.is_link = true;
                    e.link_target = Some(v.trim().to_string());
                }
            } else if let Some(v) = line.strip_prefix("Hard Link = ") {
                if !v.trim().is_empty() {
                    e.link_target = Some(v.trim().to_string());
                }
            }
        }
    }
    if let Some(e) = cur {
        l.entries.push(e);
    }
    l.encrypted = l.entries.iter().any(|e| e.encrypted);
    l.total_size = l.entries.iter().map(|e| e.size).sum();
    l
}

/// Analisa `bsdtar -tvf` (formato semelhante a `ls -l`).
pub fn parse_tar_tv(out: &str) -> ArchiveListing {
    let mut l = ArchiveListing {
        tool: "bsdtar".into(),
        format: "tar".into(),
        ..Default::default()
    };
    for line in out.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 9 {
            continue;
        }
        let kind = toks[0].chars().next().unwrap_or('-');
        let size = toks[4].parse().unwrap_or(0);
        let rest = toks[8..].join(" ");
        let (path, target) = if kind == 'l' {
            match rest.split_once(" -> ") {
                Some((a, b)) => (a.to_string(), Some(b.to_string())),
                None => (rest, None),
            }
        } else if kind == 'h' {
            match rest.split_once(" link to ") {
                Some((a, b)) => (a.to_string(), Some(b.to_string())),
                None => (rest, None),
            }
        } else {
            (rest, None)
        };
        l.entries.push(ArchiveEntry {
            path,
            size,
            is_dir: kind == 'd',
            is_link: kind == 'l' || kind == 'h',
            link_target: target,
            encrypted: false,
        });
    }
    l.total_size = l.entries.iter().map(|e| e.size).sum();
    l
}

pub async fn list(p: &Path, password: Option<&str>) -> AppResult<ArchiveListing> {
    let ctl = JobControl::new();
    if is_tar_family(p) {
        let t = tar_tool()?;
        let s = Step::new(t, "listar")
            .arg("-tvf")
            .arg(arg_path(p))
            .capture()
            .timeout(Duration::from_secs(300));
        let o = run_step(&s, &ctl, |_| {}, |_| {}).await?;
        let mut l = parse_tar_tv(&o.stdout);
        l.tool = t.into();
        Ok(l)
    } else {
        let mut s = Step::new(seven()?, "listar").args(["l", "-slt", "-sccUTF-8"]);
        // Sem senha: "-p" vazio evita que o 7z espere digitação. Com senha: via stdin.
        match password {
            Some(pw) => s = s.stdin(pw.to_string()),
            None => s = s.arg("-p"),
        }
        let s = s
            .arg("--")
            .arg(arg_path(p))
            .capture()
            .timeout(Duration::from_secs(300))
            .ok_code(2);
        let o = run_step(&s, &ctl, |_| {}, |_| {}).await;
        let o = match o {
            Ok(o) => o,
            Err(e)
                if e.hint.as_deref().unwrap_or("").contains("password")
                    || e.hint.as_deref().unwrap_or("").contains("encrypted") =>
            {
                return Err(AppError::invalid(
                    "Este arquivo é protegido por senha (inclusive a lista de nomes).",
                )
                .with_hint("Marque 'Arquivo protegido por senha' e informe a senha."));
            }
            Err(e) => return Err(e),
        };
        let l = parse_7z_slt(&o.stdout);
        if l.format.is_empty() && l.entries.is_empty() {
            if o.stderr_tail.contains("password") || o.stderr_tail.contains("encrypted") {
                return Err(AppError::invalid("Este arquivo é protegido por senha.")
                    .with_hint("Informe a senha."));
            }
            return Err(AppError::unsupported(
                "Formato de arquivo compactado não reconhecido ou arquivo danificado.",
            ));
        }
        Ok(l)
    }
}

/// Verifica entradas perigosas antes de extrair.
pub fn audit_entries(l: &ArchiveListing) -> Vec<String> {
    let mut problems = Vec::new();
    for e in &l.entries {
        let p = Path::new(&e.path);
        if p.is_absolute() || e.path.starts_with('/') {
            problems.push(format!("caminho absoluto: {}", e.path));
        }
        if p.components().any(|c| matches!(c, Component::ParentDir))
            || e.path.split(['/', '\\']).any(|s| s == "..")
        {
            problems.push(format!("tentativa de sair da pasta: {}", e.path));
        }
        if let Some(t) = &e.link_target {
            let tp = Path::new(t);
            let depth_escape = {
                let base = p.parent().map(|x| x.components().count()).unwrap_or(0) as i64;
                let mut d = base;
                let mut escaped = false;
                for c in tp.components() {
                    match c {
                        Component::ParentDir => {
                            d -= 1;
                            if d < 0 {
                                escaped = true;
                            }
                        }
                        Component::Normal(_) => d += 1,
                        _ => {}
                    }
                }
                escaped
            };
            if tp.is_absolute() || depth_escape {
                problems.push(format!("link aponta para fora: {} → {t}", e.path));
            }
        }
    }
    problems
}

/// Após extrair: remove links que apontam para fora e confere que nada escapou.
pub fn verify_tree(root: &Path) -> AppResult<Vec<String>> {
    let canon_root = std::fs::canonicalize(root)?;
    let mut removed = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut count = 0u64;
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir)?.flatten() {
            count += 1;
            if count > 2_000_000 {
                return Err(AppError::invalid("Arquivo compactado contém itens demais."));
            }
            let path = e.path();
            let ft = e.file_type()?;
            if ft.is_symlink() {
                let target = std::fs::read_link(&path)?;
                let resolved = if target.is_absolute() {
                    target.clone()
                } else {
                    path.parent().unwrap_or(root).join(&target)
                };
                let ok = crate::security::paths::is_within(&canon_root, &resolved)
                    || crate::security::paths::is_within(root, &resolved);
                if !ok {
                    std::fs::remove_file(&path)?;
                    removed.push(format!(
                        "{} → {}",
                        path.strip_prefix(root).unwrap_or(&path).display(),
                        target.display()
                    ));
                }
            } else if ft.is_dir() {
                stack.push(path);
            } else if !ft.is_file() {
                // Dispositivos, FIFOs e sockets não são extraídos.
                std::fs::remove_file(&path)?;
                removed.push(format!("{} (arquivo especial)", path.display()));
            }
        }
    }
    Ok(removed)
}

pub async fn extract(ctx: &ExecContext, input: &Path, x: &ArchiveExtract) -> AppResult<()> {
    let listing = list(input, ctx.secret.as_deref()).await?;
    let problems = audit_entries(&listing);
    if !problems.is_empty() {
        ctx.note(format!(
            "Entradas perigosas detectadas e bloqueadas: {}",
            problems
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    let blocking: Vec<&String> = problems
        .iter()
        .filter(|p| !p.starts_with("link aponta"))
        .collect();
    if !blocking.is_empty() {
        return Err(AppError::invalid("O arquivo contém caminhos que tentam gravar fora da pasta escolhida; a extração foi recusada por segurança.")
            .with_hint(blocking.iter().take(3).map(|s| s.as_str()).collect::<Vec<_>>().join("\n")));
    }
    if listing.encrypted && ctx.secret.is_none() {
        return Err(AppError::invalid("Este arquivo é protegido por senha.")
            .with_hint("Marque 'Arquivo protegido por senha' e informe a senha."));
    }
    let Some(out) = ctx.output_dir_for(input, "archive", "")? else {
        return Ok(());
    };
    // Bomba de descompressão: tamanho expandido vs espaço livre e razão de compressão.
    let packed = std::fs::metadata(input)
        .map(|m| m.len())
        .unwrap_or(1)
        .max(1);
    let expanded = listing.total_size;
    if let Some(free) = crate::platform::system::free_space(&out.temp) {
        if expanded > free.saturating_sub(100 * 1024 * 1024) {
            return Err(AppError::new(
                crate::domain::error::ErrorCode::NoSpace,
                format!(
                    "Espaço insuficiente: o conteúdo ocupa {} MB e há {} MB livres.",
                    expanded / 1_048_576,
                    free / 1_048_576
                ),
            ));
        }
    }
    if expanded > 1024 * 1024 * 1024 && expanded / packed > 1000 {
        return Err(AppError::invalid(
            "Taxa de compressão suspeita (possível 'bomba de descompressão'). Extração recusada.",
        ));
    }
    ctx.set_total_weight(1.0);
    let items: Vec<String> = x.items.iter().filter(|s| !s.is_empty()).cloned().collect();
    if is_tar_family(input) {
        let t = tar_tool()?;
        let mut s = Step::new(t, "Extraindo")
            .arg("-xf")
            .arg(arg_path(input))
            .arg("-C")
            .arg(&out.temp);
        if t == "tar" {
            s = s.args([
                "--no-same-owner",
                "--no-same-permissions",
                "--no-overwrite-dir",
            ]);
        } else {
            s = s.args(["--no-same-owner", "--no-same-permissions"]);
        }
        if !items.is_empty() {
            s = s.arg("--").args(items);
        }
        s.progress = ProgressKind::None;
        ctx.run(s).await?;
    } else {
        let mut s = Step::new(seven()?, "Extraindo")
            .args(["x", "-y", "-bsp1", "-bso0"])
            .arg(format!("-o{}", out.temp.to_string_lossy()))
            .arg("--")
            .arg(arg_path(input))
            .progress(ProgressKind::Percent)
            .timeout(Duration::from_secs(6 * 3600));
        for i in items {
            s = s.arg(i);
        }
        if let Some(pw) = &ctx.secret {
            s = s.stdin(pw.clone());
        }
        let r = ctx.run(s).await;
        if let Err(e) = r {
            let h = e.hint.clone().unwrap_or_default();
            if h.contains("Wrong password") {
                return Err(AppError::invalid("Senha incorreta."));
            }
            if h.contains("Unsupported") && h.to_lowercase().contains("rar") {
                return Err(AppError::unsupported(
                    "Este RAR usa um método não suportado pelo 7-Zip instalado.",
                ));
            }
            return Err(e);
        }
    }
    let removed = verify_tree(&out.temp)?;
    if !removed.is_empty() {
        ctx.note(format!(
            "Itens removidos por segurança: {}",
            removed.join("; ")
        ));
    }
    Ok(())
}

pub async fn test(ctx: &ExecContext, input: &Path) -> AppResult<()> {
    ctx.set_total_weight(1.0);
    if is_tar_family(input) {
        let s = Step::new(tar_tool()?, "Testando")
            .arg("-tf")
            .arg(arg_path(input))
            .capture();
        ctx.run(s).await?;
    } else {
        let mut s = Step::new(seven()?, "Testando")
            .args(["t", "-bsp1", "-bso0"])
            .arg("--")
            .arg(arg_path(input))
            .progress(ProgressKind::Percent);
        if let Some(pw) = &ctx.secret {
            s = s.stdin(pw.clone());
        }
        ctx.run(s).await.map_err(|e| {
            AppError::engine("O arquivo compactado está danificado ou a senha está incorreta.")
                .with_hint(e.hint.unwrap_or(e.message))
        })?;
    }
    ctx.note(format!(
        "Integridade verificada: {} está íntegro.",
        input.file_name().unwrap_or_default().to_string_lossy()
    ));
    Ok(())
}

pub async fn create(ctx: &ExecContext, inputs: &[PathBuf], c: &ArchiveCreate) -> AppResult<()> {
    if inputs.is_empty() {
        return Err(AppError::invalid("Selecione arquivos ou pastas."));
    }
    let fmt = c.format.as_str();
    let ext = match fmt {
        "zip" | "7z" | "tar" | "tar.gz" | "tar.bz2" | "tar.xz" | "tar.zst" => fmt,
        _ => {
            return Err(AppError::unsupported(format!(
                "Formato de criação não suportado: {fmt}"
            )))
        }
    };
    if c.encrypt && !matches!(fmt, "zip" | "7z") {
        return Err(AppError::unsupported(
            "Senha disponível somente para ZIP e 7z.",
        ));
    }
    let base = if c.name.trim().is_empty() {
        file_stem(&inputs[0])
    } else {
        c.name.trim().to_string()
    };
    let dir = ctx.final_dir_for(Some(&inputs[0]), "archive")?;
    let Some(out) = ctx.reserve_output(&dir, &base, ext, c.split_mb.is_some())? else {
        return Ok(());
    };
    let level = c.level.min(9);
    ctx.set_total_weight(1.0);
    if fmt.starts_with("tar") {
        let t = tar_tool()?;
        let mut s = Step::new(t, "Compactando")
            .arg("-c")
            .arg("-f")
            .arg(arg_path(&out.temp));
        s = match fmt {
            "tar.gz" => s.arg("-z"),
            "tar.bz2" => s.arg("-j"),
            "tar.xz" => s.arg("-J"),
            "tar.zst" => s.arg("--zstd"),
            _ => s,
        };
        for i in inputs {
            let parent = i.parent().unwrap_or(Path::new("/"));
            let name = i
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            s = s.arg("-C").arg(parent).arg(if name.starts_with('-') {
                format!("./{name}")
            } else {
                name
            });
        }
        ctx.run(s).await?;
    } else {
        let target = if c.split_mb.is_some() {
            out.temp.join(format!(
                "{}.{ext}",
                crate::security::paths::sanitize_file_name(&base)
            ))
        } else {
            out.temp.clone()
        };
        let mut s = Step::new(seven()?, "Compactando")
            .args(["a", "-bsp1", "-bso0", "-y"])
            .arg(format!("-t{fmt}"))
            .arg(format!("-mx={level}"))
            .progress(ProgressKind::Percent)
            .timeout(Duration::from_secs(6 * 3600));
        if let Some(mb) = c.split_mb.filter(|m| *m > 0) {
            s = s.arg(format!("-v{mb}m"));
        }
        if c.encrypt {
            let pw = ctx
                .secret
                .clone()
                .filter(|p| !p.is_empty())
                .ok_or_else(|| AppError::invalid("Informe a senha."))?;
            if pw.contains('\n') {
                return Err(AppError::invalid(
                    "A senha não pode conter quebras de linha.",
                ));
            }
            s = s.arg("-p");
            if fmt == "zip" {
                s = s.arg("-mem=AES256");
            } else {
                s = s.arg("-mhe=on");
            }
            // Senha e confirmação pelo stdin: nunca nos argumentos.
            s = s.stdin(format!("{pw}\n{pw}"));
        }
        s = s.arg("--").arg(arg_path(&target));
        for i in inputs {
            s = s.arg(arg_path(i));
        }
        ctx.run(s).await?;
        if c.encrypt {
            ctx.note(if fmt == "zip" {
                "ZIP protegido com AES-256 (alguns programas antigos não abrem AES; use 7-Zip/Arquivos do Ubuntu)."
            } else {
                "7z protegido com AES-256, incluindo nomes dos arquivos."
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audit_detects_traversal() {
        let l = ArchiveListing {
            entries: vec![
                ArchiveEntry {
                    path: "ok/file.txt".into(),
                    ..Default::default()
                },
                ArchiveEntry {
                    path: "../evil.txt".into(),
                    ..Default::default()
                },
                ArchiveEntry {
                    path: "/etc/passwd".into(),
                    ..Default::default()
                },
                ArchiveEntry {
                    path: "a/link".into(),
                    is_link: true,
                    link_target: Some("../../x".into()),
                    ..Default::default()
                },
                ArchiveEntry {
                    path: "a/inner".into(),
                    is_link: true,
                    link_target: Some("../b".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let p = audit_entries(&l);
        assert_eq!(p.len(), 3, "{p:?}");
    }
    #[test]
    fn parses_tar_listing() {
        let out = "-rw-r--r--  0 u g   12 Jan  1  2024 dir/my file.txt\nlrwxrwxrwx  0 u g    0 Jan  1  2024 l -> /etc/passwd\n";
        let l = parse_tar_tv(out);
        assert_eq!(l.entries[0].path, "dir/my file.txt");
        assert_eq!(l.entries[0].size, 12);
        assert_eq!(l.entries[1].link_target.as_deref(), Some("/etc/passwd"));
    }
    #[test]
    fn verify_removes_escaping_links() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", d.path().join("sub/bad")).unwrap();
        std::os::unix::fs::symlink("../sub", d.path().join("sub/good")).unwrap();
        let r = verify_tree(d.path()).unwrap();
        assert_eq!(r.len(), 1);
        assert!(!d.path().join("sub/bad").exists());
        assert!(d.path().join("sub/good").symlink_metadata().is_ok());
    }
}
