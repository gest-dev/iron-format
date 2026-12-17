//! Redação de dados sensíveis para logs e diagnósticos exportados.

/// Substitui o diretório HOME por "~" e mascara credenciais/consultas em URLs.
pub fn redact(text: &str) -> String {
    let mut s = text.to_string();
    if let Some(home) = std::env::var_os("HOME") {
        let h = home.to_string_lossy().to_string();
        if h.len() > 1 {
            s = s.replace(&h, "~");
        }
    }
    redact_urls(&s)
}

fn redact_urls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, tok) in s.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        if tok.starts_with("http://") || tok.starts_with("https://") {
            let (scheme, rest) = tok.split_once("://").unwrap_or(("", tok));
            let rest = match rest.split_once('@') {
                Some((cred, after)) if !cred.contains('/') => after,
                _ => rest,
            };
            let rest = rest.split(['?', '#']).next().unwrap_or(rest);
            out.push_str(scheme);
            out.push_str("://");
            out.push_str(rest);
            if tok.contains('?') {
                out.push_str("?…");
            }
        } else {
            out.push_str(tok);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn masks_url_credentials_and_query() {
        let r = super::redact_urls("get https://user:pw@host.com/x?token=abc ok");
        assert_eq!(r, "get https://host.com/x?… ok");
    }
}
