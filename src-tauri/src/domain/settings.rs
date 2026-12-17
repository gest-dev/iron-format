//! Preferências do usuário (persistidas no SQLite como JSON versionado).
use serde::{Deserialize, Serialize};

use super::ops::{ConflictPolicy, HwAccel};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// "system", "pt-BR", "en"
    pub language: String,
    /// "dark", "light", "system"
    pub theme: String,
    pub output_dir: String,
    pub same_as_source: bool,
    pub subfolder_by_type: bool,
    pub conflict: ConflictPolicy,
    pub suffix: String,
    pub max_parallel: u32,
    pub hw: HwAccel,
    pub hw_fallback_cpu: bool,
    pub preserve_metadata: bool,
    pub notify_job: bool,
    pub notify_queue: bool,
    pub keep_history: bool,
    pub history_store_paths: bool,
    pub thumbnail_cache_mb: u32,
    pub reduce_motion: bool,
    pub font_scale: f64,
    pub advanced_mode: bool,
    pub first_run_done: bool,
    pub downloads_enabled: bool,
    pub ask_on_close_with_jobs: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            language: "system".into(),
            theme: "dark".into(),
            output_dir: crate::platform::xdg::default_output_dir()
                .to_string_lossy()
                .into(),
            same_as_source: false,
            subfolder_by_type: false,
            conflict: ConflictPolicy::Rename,
            suffix: String::new(),
            max_parallel: 1,
            hw: HwAccel::Auto,
            hw_fallback_cpu: true,
            preserve_metadata: true,
            notify_job: false,
            notify_queue: true,
            keep_history: true,
            history_store_paths: true,
            thumbnail_cache_mb: 200,
            reduce_motion: false,
            font_scale: 1.0,
            advanced_mode: false,
            first_run_done: false,
            downloads_enabled: false,
            ask_on_close_with_jobs: true,
        }
    }
}

impl Settings {
    /// Normaliza valores fora de faixa vindos do frontend ou de arquivos importados.
    pub fn sanitized(mut self) -> Self {
        self.max_parallel = self.max_parallel.clamp(1, 8);
        self.thumbnail_cache_mb = self.thumbnail_cache_mb.clamp(10, 5000);
        if !(0.75..=2.0).contains(&self.font_scale) {
            self.font_scale = 1.0;
        }
        if !["system", "pt-BR", "en"].contains(&self.language.as_str()) {
            self.language = "system".into();
        }
        if !["dark", "light", "system"].contains(&self.theme.as_str()) {
            self.theme = "dark".into();
        }
        if !std::path::Path::new(&self.output_dir).is_absolute() {
            self.output_dir = crate::platform::xdg::default_output_dir()
                .to_string_lossy()
                .into();
        }
        self.suffix = crate::security::paths::sanitize_file_name(&self.suffix)
            .chars()
            .take(40)
            .collect::<String>();
        if self.suffix == "arquivo" {
            self.suffix.clear();
        }
        self
    }
}
