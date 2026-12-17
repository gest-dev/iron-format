//! Seleção de encoder (CPU/GPU) e tradução de "qualidade 0–100" para parâmetros
//! específicos de cada encoder, sem exigir conhecimento de FFmpeg do usuário.
use crate::domain::error::{AppError, AppResult};
use crate::domain::ops::HwAccel;
use crate::engines::capabilities::Capabilities;
use crate::engines::formats;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoEncoder {
    pub codec: String,
    pub encoder: String,
    /// None = CPU; Some("vaapi"|"nvenc"|"qsv")
    pub hw: Option<String>,
    pub device: Option<String>,
}

impl VideoEncoder {
    pub fn describe(&self) -> String {
        match &self.hw {
            Some(h) => format!("{} via GPU ({})", self.encoder, h.to_uppercase()),
            None => format!("{} (CPU)", self.encoder),
        }
    }
}

/// Escolhe o encoder: preferência do usuário → GPU verificada → CPU.
pub fn choose_video_encoder(
    caps: &Capabilities,
    codec: &str,
    pref: HwAccel,
) -> AppResult<VideoEncoder> {
    let order: &[&str] = match pref {
        HwAccel::Cpu => &[],
        HwAccel::Vaapi => &["vaapi"],
        HwAccel::Nvenc => &["nvenc"],
        HwAccel::Qsv => &["qsv"],
        HwAccel::Auto => &["nvenc", "qsv", "vaapi"],
    };
    for b in order {
        if let Some((enc, dev)) = caps.hw_encoder(codec, b) {
            return Ok(VideoEncoder {
                codec: codec.into(),
                encoder: enc,
                hw: Some((*b).into()),
                device: dev,
            });
        }
    }
    if let Some(enc) = caps.cpu_encoder(codec) {
        return Ok(VideoEncoder {
            codec: codec.into(),
            encoder: enc,
            hw: None,
            device: None,
        });
    }
    let label = formats::video_codec(codec).map(|c| c.1).unwrap_or(codec);
    Err(AppError::unsupported(format!(
        "Nenhum encoder para {label} está disponível nesta instalação do FFmpeg."
    ))
    .with_hint(
        "Escolha outro codec/formato. A lista mostra somente o que foi detectado neste computador.",
    ))
}

pub fn cpu_encoder(caps: &Capabilities, codec: &str) -> AppResult<VideoEncoder> {
    choose_video_encoder(caps, codec, HwAccel::Cpu)
}

/// Argumentos de entrada necessários ao backend de hardware (antes de `-i`).
pub fn hw_input_args(enc: &VideoEncoder) -> Vec<String> {
    match enc.hw.as_deref() {
        Some("vaapi") => vec![
            "-vaapi_device".into(),
            enc.device
                .clone()
                .unwrap_or_else(|| "/dev/dri/renderD128".into()),
        ],
        Some("qsv") => vec![
            "-init_hw_device".into(),
            "qsv=hw".into(),
            "-filter_hw_device".into(),
            "hw".into(),
        ],
        _ => vec![],
    }
}

/// Filtros finais para enviar quadros à GPU (aplicados após os filtros de CPU).
pub fn hw_upload_filter(enc: &VideoEncoder) -> Option<&'static str> {
    match enc.hw.as_deref() {
        Some("vaapi") => Some("format=nv12,hwupload"),
        Some("qsv") => Some("format=nv12,hwupload=extra_hw_frames=64"),
        _ => None,
    }
}

/// Qualidade 0–100 (padrão 70) → parâmetros de controle de taxa.
pub fn quality_args(enc: &VideoEncoder, quality: u8) -> Vec<String> {
    let q = quality.min(100) as f64;
    let lin = |hi: f64, lo: f64| (hi - (q / 100.0) * (hi - lo)).round() as i64;
    let s = |v: i64| v.to_string();
    match enc.encoder.as_str() {
        "libx264" | "libx264rgb" => vec!["-crf".into(), s(lin(35.0, 15.0))],
        "libx265" => vec!["-crf".into(), s(lin(38.0, 18.0))],
        "libsvtav1" => vec!["-crf".into(), s(lin(50.0, 20.0))],
        "libaom-av1" => vec![
            "-crf".into(),
            s(lin(50.0, 20.0)),
            "-b:v".into(),
            "0".into(),
            "-cpu-used".into(),
            "6".into(),
            "-row-mt".into(),
            "1".into(),
        ],
        "librav1e" => vec!["-qp".into(), s(lin(180.0, 60.0))],
        "libvpx-vp9" => vec![
            "-crf".into(),
            s(lin(48.0, 18.0)),
            "-b:v".into(),
            "0".into(),
            "-row-mt".into(),
            "1".into(),
        ],
        "libvpx" => vec!["-crf".into(), s(lin(40.0, 8.0)), "-b:v".into(), "8M".into()],
        "libopenh264" => vec!["-b:v".into(), format!("{}k", lin(800.0, 8000.0).abs())],
        "h264_nvenc" | "hevc_nvenc" | "av1_nvenc" => {
            vec![
                "-rc".into(),
                "vbr".into(),
                "-cq".into(),
                s(lin(40.0, 18.0)),
                "-b:v".into(),
                "0".into(),
            ]
        }
        "h264_vaapi" | "hevc_vaapi" | "av1_vaapi" | "vp9_vaapi" => {
            vec![
                "-rc_mode".into(),
                "CQP".into(),
                "-qp".into(),
                s(lin(38.0, 18.0)),
            ]
        }
        "h264_qsv" | "hevc_qsv" | "av1_qsv" => vec!["-global_quality".into(), s(lin(38.0, 18.0))],
        "libtheora" => vec!["-q:v".into(), s(lin(3.0, 10.0))],
        "prores_ks" | "prores" => {
            let profile = if q >= 85.0 {
                "3"
            } else if q >= 60.0 {
                "2"
            } else if q >= 35.0 {
                "1"
            } else {
                "0"
            };
            vec!["-profile:v".into(), profile.into()]
        }
        "dnxhd" => vec![
            "-profile:v".into(),
            if q >= 70.0 {
                "dnxhr_hq".into()
            } else {
                "dnxhr_sq".into()
            },
        ],
        "ffv1" => vec!["-level".into(), "3".into(), "-slicecrc".into(), "1".into()],
        // mpeg2video, mpeg4, libxvid, wmv2, flv, h263, mjpeg: escala q:v 2 (melhor) – 31
        _ => vec!["-q:v".into(), s(lin(20.0, 2.0))],
    }
}

/// Bitrate alvo (modo tamanho/bitrate) para qualquer encoder.
pub fn bitrate_args(enc: &VideoEncoder, kbps: u32) -> Vec<String> {
    let mut v = vec!["-b:v".into(), format!("{kbps}k")];
    match enc.encoder.as_str() {
        "ffv1" | "prores_ks" | "prores" => {}
        "h264_vaapi" | "hevc_vaapi" | "av1_vaapi" | "vp9_vaapi" => {
            v.extend([
                "-rc_mode".into(),
                "VBR".into(),
                "-maxrate".into(),
                format!("{}k", kbps * 3 / 2),
            ]);
        }
        "h264_nvenc" | "hevc_nvenc" | "av1_nvenc" => {
            v.extend([
                "-rc".into(),
                "vbr".into(),
                "-maxrate".into(),
                format!("{}k", kbps * 3 / 2),
            ]);
        }
        _ => v.extend([
            "-maxrate".into(),
            format!("{}k", kbps * 3 / 2),
            "-bufsize".into(),
            format!("{}k", kbps * 2),
        ]),
    }
    v
}

/// "fast" | "balanced" | "slow" → preset do encoder.
pub fn preset_args(enc: &VideoEncoder, preset: Option<&str>) -> Vec<String> {
    let p = preset.unwrap_or("balanced");
    let pick = |fast: &str, bal: &str, slow: &str| match p {
        "fast" => fast.to_string(),
        "slow" => slow.to_string(),
        _ => bal.to_string(),
    };
    match enc.encoder.as_str() {
        "libx264" | "libx265" => vec!["-preset".into(), pick("veryfast", "medium", "slow")],
        "libsvtav1" => vec!["-preset".into(), pick("10", "8", "5")],
        "libvpx-vp9" | "libvpx" => vec![
            "-deadline".into(),
            "good".into(),
            "-cpu-used".into(),
            pick("5", "3", "1"),
        ],
        "h264_nvenc" | "hevc_nvenc" | "av1_nvenc" => vec!["-preset".into(), pick("p2", "p5", "p7")],
        "h264_qsv" | "hevc_qsv" | "av1_qsv" => {
            vec!["-preset".into(), pick("veryfast", "medium", "veryslow")]
        }
        _ => vec![],
    }
}

/// Formato de pixel adequado ao encoder (compatibilidade por padrão).
pub fn default_pix_fmt(enc: &VideoEncoder) -> Option<&'static str> {
    if enc.hw.is_some() {
        return None;
    }
    match enc.encoder.as_str() {
        "prores_ks" | "prores" => Some("yuv422p10le"),
        "dnxhd" => Some("yuv422p"),
        "ffv1" => None,
        "mjpeg" => Some("yuvj420p"),
        _ => Some("yuv420p"),
    }
}

/// Encoder de áudio para um codec lógico.
pub fn audio_encoder(caps: &Capabilities, codec: &str) -> AppResult<String> {
    caps.cpu_encoder(codec).ok_or_else(|| {
        let label = formats::audio_codec(codec).map(|c| c.1).unwrap_or(codec);
        AppError::unsupported(format!(
            "O encoder de áudio {label} não está disponível nesta instalação."
        ))
        .with_hint("Escolha outro formato de áudio.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(enc: &str) -> VideoEncoder {
        VideoEncoder {
            codec: "h264".into(),
            encoder: enc.into(),
            hw: None,
            device: None,
        }
    }
    #[test]
    fn quality_mapping_monotonic() {
        let lo = quality_args(&e("libx264"), 10);
        let hi = quality_args(&e("libx264"), 90);
        let crf = |v: &Vec<String>| v[1].parse::<i64>().unwrap();
        assert!(crf(&hi) < crf(&lo));
        assert_eq!(quality_args(&e("libx264"), 70)[1], "21");
        assert_eq!(quality_args(&e("mpeg4"), 100)[1], "2");
    }
}
