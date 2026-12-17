//! Escape para linguagens internas do FFmpeg. Segurança de shell não é suficiente:
//! a sintaxe de filtros (filtergraph) tem seus próprios metacaracteres.

/// Escapa um valor de opção de filtro para uso direto no filtergraph (sem aspas).
/// Nível 1 (opção do filtro): \ ' :   — Nível 2 (filtergraph): \ ' [ ] , ;
pub fn filter_value(s: &str) -> String {
    let mut lvl1 = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '\\' | '\'' | ':' => {
                lvl1.push('\\');
                lvl1.push(c);
            }
            '\n' | '\r' => lvl1.push(' '),
            c => lvl1.push(c),
        }
    }
    let mut out = String::with_capacity(lvl1.len() + 8);
    for c in lvl1.chars() {
        match c {
            '\\' | '\'' | '[' | ']' | ',' | ';' => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

/// Escapa um caminho para uso como opção de filtro (subtitles=filename=..., movie=...).
pub fn filter_path(p: &std::path::Path) -> String {
    filter_value(&p.to_string_lossy())
}

/// Linha de arquivo do demuxer concat: file 'caminho' com aspas simples escapadas.
pub fn concat_line(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\'', "'\\''");
    format!("file '{s}'\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escapes_filter_metachars() {
        assert_eq!(filter_value("a:b"), "a\\\\:b");
        assert_eq!(filter_value("x,y"), "x\\,y");
        assert_eq!(filter_value("[z]"), "\\[z\\]");
    }
    #[test]
    fn concat_quotes() {
        assert_eq!(
            concat_line(std::path::Path::new("/a/it's.mp4")),
            "file '/a/it'\\''s.mp4'\n"
        );
    }
}
