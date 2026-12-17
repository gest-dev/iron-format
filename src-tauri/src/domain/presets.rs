//! Presets embutidos ("objetivos em linguagem comum"). São configurações reais e
//! editáveis; não alegam certificação nem aceitação universal por plataformas.
use serde_json::json;

use super::ops::OperationSpec;

pub struct Builtin {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub spec: serde_json::Value,
}

pub fn builtins() -> Vec<Builtin> {
    vec![
        // ---- vídeo
        Builtin {
            id: "goal-whatsapp",
            name: "Enviar pelo WhatsApp",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mp4","video_codec":"h264","audio_codec":"aac","height":720,"quality":58,"encoder_preset":"balanced","audio_bitrate_kbps":96,"faststart":true}),
        },
        Builtin {
            id: "goal-reduce",
            name: "Reduzir tamanho",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mp4","video_codec":"h264","audio_codec":"aac","quality":52,"encoder_preset":"slow","audio_bitrate_kbps":96}),
        },
        Builtin {
            id: "goal-universal",
            name: "Abrir em qualquer computador",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mp4","video_codec":"h264","audio_codec":"aac","height":1080,"quality":70,"pixel_format":"yuv420p","faststart":true}),
        },
        Builtin {
            id: "goal-tv",
            name: "Converter para TV",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mp4","video_codec":"h264","audio_codec":"aac","height":1080,"quality":75,"audio_bitrate_kbps":192,"channels":2}),
        },
        Builtin {
            id: "goal-instagram-reels",
            name: "Preparar para Instagram (Reels/Stories)",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mp4","video_codec":"h264","audio_codec":"aac","width":1080,"height":1920,"aspect":"9:16","fit":"pad","fps":30,"quality":72,"audio_bitrate_kbps":128}),
        },
        Builtin {
            id: "goal-instagram-feed",
            name: "Preparar para Instagram (feed 4:5)",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mp4","video_codec":"h264","audio_codec":"aac","width":1080,"height":1350,"fit":"pad","fps":30,"quality":72}),
        },
        Builtin {
            id: "goal-vertical-crop",
            name: "Vídeo vertical (recorte 9:16)",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mp4","video_codec":"h264","audio_codec":"aac","aspect":"9:16","fit":"crop","height":1920,"quality":70}),
        },
        Builtin {
            id: "goal-best",
            name: "Melhor qualidade",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mkv","video_codec":"hevc","audio_codec":"copy","quality":90,"encoder_preset":"slow","keep_subtitles":true}),
        },
        Builtin {
            id: "goal-lossless",
            name: "Sem perder qualidade (trocar formato sem recomprimir)",
            category: "video",
            spec: json!({"kind":"video_remux","container":"mkv"}),
        },
        Builtin {
            id: "goal-web",
            name: "Publicar na web (WebM)",
            category: "video",
            spec: json!({"kind":"video_convert","container":"webm","video_codec":"vp9","audio_codec":"opus","height":1080,"quality":65}),
        },
        Builtin {
            id: "dev-android",
            name: "Android",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mp4","video_codec":"h264","audio_codec":"aac","height":1080,"quality":68}),
        },
        Builtin {
            id: "dev-iphone",
            name: "iPhone/iPad",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mov","video_codec":"h264","audio_codec":"aac","height":1080,"quality":72}),
        },
        Builtin {
            id: "dev-archive",
            name: "Arquivo sem perdas (FFV1/MKV)",
            category: "video",
            spec: json!({"kind":"video_convert","container":"mkv","video_codec":"ffv1","audio_codec":"flac"}),
        },
        Builtin {
            id: "goal-gif",
            name: "GIF animado leve",
            category: "video",
            spec: json!({"kind":"video_to_gif","fps":12,"width":480}),
        },
        Builtin {
            id: "goal-extract-audio",
            name: "Extrair música/áudio (MP3)",
            category: "video",
            spec: json!({"kind":"video_extract_audio","format":"mp3","bitrate_kbps":192}),
        },
        // ---- áudio
        Builtin {
            id: "audio-podcast",
            name: "Podcast (voz, -16 LUFS)",
            category: "audio",
            spec: json!({"kind":"audio_convert","format":"mp3","bitrate_kbps":96,"channels":1,"normalize":true,"target_lufs":-16.0,"true_peak":-1.5}),
        },
        Builtin {
            id: "audio-voice",
            name: "Voz compacta (Opus)",
            category: "audio",
            spec: json!({"kind":"audio_convert","format":"opus","bitrate_kbps":32,"channels":1}),
        },
        Builtin {
            id: "audio-music",
            name: "Música (MP3 320 kbps)",
            category: "audio",
            spec: json!({"kind":"audio_convert","format":"mp3","bitrate_kbps":320}),
        },
        Builtin {
            id: "audio-lossless",
            name: "Áudio sem perdas (FLAC)",
            category: "audio",
            spec: json!({"kind":"audio_convert","format":"flac"}),
        },
        Builtin {
            id: "audio-compat",
            name: "Alta compatibilidade (MP3 192 kbps)",
            category: "audio",
            spec: json!({"kind":"audio_convert","format":"mp3","bitrate_kbps":192,"sample_rate":44100,"channels":2}),
        },
        Builtin {
            id: "audio-whatsapp",
            name: "Enviar pelo WhatsApp (áudio)",
            category: "audio",
            spec: json!({"kind":"audio_convert","format":"m4a","bitrate_kbps":96}),
        },
        // ---- imagens
        Builtin {
            id: "img-share",
            name: "Compartilhar fotos",
            category: "image",
            spec: json!({"kind":"image_convert","format":"jpg","quality":82,"resize":"max_side","max_side":2048,"strip_gps":true}),
        },
        Builtin {
            id: "img-web",
            name: "Imagens para sites (WebP)",
            category: "image",
            spec: json!({"kind":"image_convert","format":"webp","quality":80,"resize":"max_side","max_side":1920,"strip_metadata":true,"keep_icc":true}),
        },
        Builtin {
            id: "img-print",
            name: "Impressão (JPEG alta qualidade)",
            category: "image",
            spec: json!({"kind":"image_convert","format":"jpg","quality":95}),
        },
        Builtin {
            id: "img-reduce",
            name: "Reduzir tamanho (até 500 KB)",
            category: "image",
            spec: json!({"kind":"image_convert","format":"jpg","quality":85,"target_size_kb":500,"resize":"max_side","max_side":2560}),
        },
        Builtin {
            id: "img-png",
            name: "PNG (preserva transparência)",
            category: "image",
            spec: json!({"kind":"image_convert","format":"png"}),
        },
        // ---- documentos
        Builtin {
            id: "doc-pdf",
            name: "Transformar em PDF",
            category: "document",
            spec: json!({"kind":"office_convert","format":"pdf"}),
        },
        Builtin {
            id: "pdf-small",
            name: "PDF menor (e-mail)",
            category: "pdf",
            spec: json!({"kind":"pdf_compress","preset":"ebook"}),
        },
        Builtin {
            id: "pdf-ocr",
            name: "PDF pesquisável (OCR)",
            category: "pdf",
            spec: json!({"kind":"ocr","languages":"por+eng","output":"pdf"}),
        },
    ]
}

pub fn parse(b: &Builtin) -> Option<OperationSpec> {
    serde_json::from_value(b.spec.clone()).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_builtins_parse() {
        for b in super::builtins() {
            assert!(super::parse(&b).is_some(), "{}", b.id);
        }
    }
}
