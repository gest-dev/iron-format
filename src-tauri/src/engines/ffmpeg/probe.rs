//! FFprobe JSON → resumo tipado de mídia.
use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::domain::error::{AppError, AppResult};
use crate::engines::process::{run_step, JobControl, Step};
use crate::security::paths::arg_path;

#[derive(Debug, Clone, Serialize, Default)]
pub struct StreamInfo {
    pub index: u32,
    /// video, audio, subtitle, data, attachment
    pub kind: String,
    pub codec: String,
    pub codec_long: String,
    pub profile: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub pix_fmt: Option<String>,
    pub channels: Option<u32>,
    pub channel_layout: Option<String>,
    pub sample_rate: Option<u32>,
    pub bit_rate: Option<u64>,
    pub language: Option<String>,
    pub title: Option<String>,
    pub default: bool,
    /// Legenda baseada em imagem (PGS/VobSub/DVB): só extraível, OCR é etapa separada.
    pub bitmap_subtitle: bool,
    pub attached_pic: bool,
    pub rotation: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct MediaInfo {
    pub format_name: String,
    pub format_long: String,
    pub duration: Option<f64>,
    pub size: Option<u64>,
    pub bit_rate: Option<u64>,
    pub streams: Vec<StreamInfo>,
    pub chapters: u32,
    pub tags: serde_json::Map<String, Value>,
}

impl MediaInfo {
    pub fn video(&self) -> Option<&StreamInfo> {
        self.streams
            .iter()
            .find(|s| s.kind == "video" && !s.attached_pic)
    }
    pub fn audio(&self) -> Option<&StreamInfo> {
        self.streams.iter().find(|s| s.kind == "audio")
    }
    pub fn audio_streams(&self) -> impl Iterator<Item = &StreamInfo> {
        self.streams.iter().filter(|s| s.kind == "audio")
    }
    pub fn subtitle_streams(&self) -> impl Iterator<Item = &StreamInfo> {
        self.streams.iter().filter(|s| s.kind == "subtitle")
    }
    pub fn duration_us(&self) -> Option<i64> {
        self.duration.map(|d| (d * 1e6) as i64)
    }
    /// Dimensões exibidas considerando rotação (metadado displaymatrix).
    pub fn display_size(&self) -> Option<(u32, u32)> {
        let v = self.video()?;
        let (w, h) = (v.width?, v.height?);
        match v.rotation.map(|r| r.rem_euclid(360)) {
            Some(90) | Some(270) => Some((h, w)),
            _ => Some((w, h)),
        }
    }
}

fn num<T: std::str::FromStr>(v: &Value) -> Option<T> {
    match v {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.to_string().parse().ok(),
        _ => None,
    }
}

fn parse_rate(s: &str) -> Option<f64> {
    let (a, b) = s.split_once('/')?;
    let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
    (b > 0.0 && a > 0.0).then_some(a / b)
}

pub fn parse_probe(json: &str) -> AppResult<(MediaInfo, Value)> {
    let v: Value = serde_json::from_str(json)?;
    let f = &v["format"];
    let mut info = MediaInfo {
        format_name: f["format_name"].as_str().unwrap_or("").into(),
        format_long: f["format_long_name"].as_str().unwrap_or("").into(),
        duration: num::<f64>(&f["duration"]).filter(|d| d.is_finite() && *d > 0.0),
        size: num(&f["size"]),
        bit_rate: num(&f["bit_rate"]),
        chapters: v["chapters"]
            .as_array()
            .map(|a| a.len() as u32)
            .unwrap_or(0),
        tags: f["tags"].as_object().cloned().unwrap_or_default(),
        streams: vec![],
    };
    for s in v["streams"].as_array().into_iter().flatten() {
        let kind = s["codec_type"].as_str().unwrap_or("data").to_string();
        let codec = s["codec_name"].as_str().unwrap_or("").to_string();
        let rotation = s["side_data_list"]
            .as_array()
            .and_then(|a| a.iter().find_map(|sd| sd["rotation"].as_i64()))
            .or_else(|| num::<i64>(&s["tags"]["rotate"]))
            .map(|r| r as i32);
        info.streams.push(StreamInfo {
            index: s["index"].as_u64().unwrap_or(0) as u32,
            bitmap_subtitle: kind == "subtitle"
                && matches!(
                    codec.as_str(),
                    "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub"
                ),
            attached_pic: s["disposition"]["attached_pic"].as_i64() == Some(1),
            default: s["disposition"]["default"].as_i64() == Some(1),
            kind,
            codec_long: s["codec_long_name"].as_str().unwrap_or("").into(),
            codec,
            profile: s["profile"].as_str().map(String::from),
            width: s["width"].as_u64().map(|x| x as u32),
            height: s["height"].as_u64().map(|x| x as u32),
            fps: s["avg_frame_rate"]
                .as_str()
                .and_then(parse_rate)
                .or_else(|| s["r_frame_rate"].as_str().and_then(parse_rate)),
            pix_fmt: s["pix_fmt"].as_str().map(String::from),
            channels: s["channels"].as_u64().map(|x| x as u32),
            channel_layout: s["channel_layout"].as_str().map(String::from),
            sample_rate: num(&s["sample_rate"]),
            bit_rate: num(&s["bit_rate"]),
            language: s["tags"]["language"].as_str().map(String::from),
            title: s["tags"]["title"].as_str().map(String::from),
            rotation,
        });
    }
    // Duração do stream quando o contêiner não informa.
    if info.duration.is_none() {
        info.duration = v["streams"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| num::<f64>(&s["duration"]))
            .fold(None, |acc: Option<f64>, d| {
                Some(acc.map_or(d, |a| a.max(d)))
            });
    }
    Ok((info, v))
}

pub async fn probe(path: &Path) -> AppResult<(MediaInfo, Value)> {
    let ctl = JobControl::new();
    let step = Step::new("ffprobe", "ffprobe")
        .args([
            "-hide_banner",
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            "-show_chapters",
            // Bloqueia protocolos de rede/arquivos referenciados em listas (ex.: .m3u8, concat).
            "-protocol_whitelist",
            "file,pipe",
        ])
        .arg(arg_path(path))
        .capture()
        .timeout(Duration::from_secs(30));
    let out = run_step(&step, &ctl, |_| {}, |_| {}).await.map_err(|e| {
        AppError::unsupported(format!(
            "Não foi possível ler a mídia: {}",
            path.file_name().unwrap_or_default().to_string_lossy()
        ))
        .with_hint(e.hint.unwrap_or(e.message))
    })?;
    parse_probe(&out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_sample_json() {
        let j = r#"{"streams":[{"index":0,"codec_name":"h264","codec_type":"video","width":1920,"height":1080,
            "avg_frame_rate":"30000/1001","side_data_list":[{"rotation":-90}]},
            {"index":1,"codec_name":"aac","codec_type":"audio","channels":2,"sample_rate":"48000","tags":{"language":"por"}},
            {"index":2,"codec_name":"hdmv_pgs_subtitle","codec_type":"subtitle"}],
            "format":{"format_name":"mov,mp4","duration":"10.5","size":"1000","bit_rate":"800"}}"#;
        let (m, _) = parse_probe(j).unwrap();
        assert_eq!(m.duration, Some(10.5));
        assert!((m.video().unwrap().fps.unwrap() - 29.97).abs() < 0.01);
        assert_eq!(m.audio().unwrap().sample_rate, Some(48000));
        assert_eq!(m.display_size(), Some((1080, 1920)));
        assert!(m.streams[2].bitmap_subtitle);
    }
}
