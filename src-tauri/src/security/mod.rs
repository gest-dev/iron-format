//! Segurança: resolução de executáveis confiáveis, validação de caminhos,
//! escape de sintaxes internas (filtros FFmpeg, concat) e redação de dados sensíveis.
pub mod escape;
pub mod exec;
pub mod paths;
pub mod redact;
