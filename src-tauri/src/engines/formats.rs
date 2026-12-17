//! Tabelas de formatos: contêineres, codecs lógicos e seus encoders candidatos.
//! A disponibilidade real é decidida em tempo de execução pelas capacidades detectadas.

/// Codec de vídeo lógico → encoders de CPU candidatos (em ordem de preferência).
pub const VIDEO_CODECS: &[(&str, &str, &[&str])] = &[
    ("h264", "H.264 / AVC", &["libx264", "libopenh264"]),
    ("hevc", "H.265 / HEVC", &["libx265"]),
    ("av1", "AV1", &["libsvtav1", "libaom-av1", "librav1e"]),
    ("vp9", "VP9", &["libvpx-vp9"]),
    ("vp8", "VP8", &["libvpx"]),
    ("mpeg2", "MPEG-2", &["mpeg2video"]),
    ("mpeg4", "MPEG-4 Part 2", &["mpeg4", "libxvid"]),
    ("prores", "Apple ProRes", &["prores_ks", "prores"]),
    ("dnxhd", "DNxHD / DNxHR", &["dnxhd"]),
    ("ffv1", "FFV1 (sem perdas)", &["ffv1"]),
    ("theora", "Theora", &["libtheora"]),
    ("wmv2", "Windows Media Video 8", &["wmv2"]),
    ("flv1", "Sorenson H.263 (FLV)", &["flv"]),
    ("h263", "H.263", &["h263"]),
    ("mjpeg", "Motion JPEG", &["mjpeg"]),
];

/// Encoders de hardware por codec lógico e backend.
pub const HW_ENCODERS: &[(&str, &str, &str)] = &[
    ("h264", "vaapi", "h264_vaapi"),
    ("hevc", "vaapi", "hevc_vaapi"),
    ("av1", "vaapi", "av1_vaapi"),
    ("vp9", "vaapi", "vp9_vaapi"),
    ("h264", "nvenc", "h264_nvenc"),
    ("hevc", "nvenc", "hevc_nvenc"),
    ("av1", "nvenc", "av1_nvenc"),
    ("h264", "qsv", "h264_qsv"),
    ("hevc", "qsv", "hevc_qsv"),
    ("av1", "qsv", "av1_qsv"),
];

/// Codec de áudio lógico → encoders candidatos.
pub const AUDIO_CODECS: &[(&str, &str, &[&str])] = &[
    ("aac", "AAC", &["aac", "libfdk_aac"]),
    ("mp3", "MP3", &["libmp3lame"]),
    ("opus", "Opus", &["libopus", "opus"]),
    ("vorbis", "Vorbis", &["libvorbis"]),
    ("flac", "FLAC", &["flac"]),
    ("alac", "ALAC", &["alac"]),
    ("ac3", "Dolby Digital (AC-3)", &["ac3"]),
    ("eac3", "Dolby Digital Plus (E-AC-3)", &["eac3"]),
    ("mp2", "MPEG Layer II", &["mp2", "libtwolame"]),
    ("wmav2", "WMA v2", &["wmav2"]),
    ("amr_nb", "AMR-NB", &["libopencore_amrnb"]),
    ("pcm_s16le", "PCM 16 bits LE", &["pcm_s16le"]),
    ("pcm_s24le", "PCM 24 bits LE", &["pcm_s24le"]),
    ("pcm_s16be", "PCM 16 bits BE", &["pcm_s16be"]),
];

pub struct Container {
    pub ext: &'static str,
    pub label: &'static str,
    pub muxer: &'static str,
    pub video: &'static [&'static str],
    pub audio: &'static [&'static str],
    /// Legendas embutíveis (codec de legenda).
    pub subtitle: Option<&'static str>,
    pub default_video: &'static str,
    pub default_audio: &'static str,
    /// Nota exibida na interface.
    pub note: &'static str,
}

pub const CONTAINERS: &[Container] = &[
    Container {
        ext: "mp4",
        label: "MP4",
        muxer: "mp4",
        video: &["h264", "hevc", "av1", "vp9", "mpeg4"],
        audio: &["aac", "mp3", "opus", "ac3", "eac3", "alac", "flac"],
        subtitle: Some("mov_text"),
        default_video: "h264",
        default_audio: "aac",
        note: "Mais compatível: celulares, TVs, navegadores.",
    },
    Container {
        ext: "mkv",
        label: "MKV (Matroska)",
        muxer: "matroska",
        video: &[
            "h264", "hevc", "av1", "vp9", "vp8", "mpeg2", "mpeg4", "ffv1", "prores", "theora",
            "mjpeg",
        ],
        audio: &[
            "aac",
            "mp3",
            "opus",
            "vorbis",
            "flac",
            "ac3",
            "eac3",
            "alac",
            "pcm_s16le",
            "pcm_s24le",
            "mp2",
        ],
        subtitle: Some("copy_or_ass"),
        default_video: "h264",
        default_audio: "aac",
        note: "Flexível: várias faixas de áudio e legendas.",
    },
    Container {
        ext: "webm",
        label: "WebM",
        muxer: "webm",
        video: &["vp9", "vp8", "av1"],
        audio: &["opus", "vorbis"],
        subtitle: Some("webvtt"),
        default_video: "vp9",
        default_audio: "opus",
        note: "Formato aberto para a web.",
    },
    Container {
        ext: "mov",
        label: "MOV (QuickTime)",
        muxer: "mov",
        video: &["h264", "hevc", "prores", "mpeg4", "dnxhd", "mjpeg"],
        audio: &["aac", "alac", "pcm_s16le", "pcm_s24le", "mp3", "ac3"],
        subtitle: Some("mov_text"),
        default_video: "h264",
        default_audio: "aac",
        note: "Edição e ecossistema Apple.",
    },
    Container {
        ext: "avi",
        label: "AVI",
        muxer: "avi",
        video: &["mpeg4", "h264", "mjpeg", "ffv1"],
        audio: &["mp3", "ac3", "pcm_s16le", "mp2"],
        subtitle: None,
        default_video: "mpeg4",
        default_audio: "mp3",
        note: "Legado: aparelhos de DVD/players antigos.",
    },
    Container {
        ext: "mpg",
        label: "MPEG-PS (MPG)",
        muxer: "mpeg",
        video: &["mpeg2"],
        audio: &["mp2", "ac3"],
        subtitle: None,
        default_video: "mpeg2",
        default_audio: "mp2",
        note: "MPEG-2 para players legados.",
    },
    Container {
        ext: "vob",
        label: "VOB (DVD)",
        muxer: "vob",
        video: &["mpeg2"],
        audio: &["ac3", "mp2"],
        subtitle: None,
        default_video: "mpeg2",
        default_audio: "ac3",
        note: "Estrutura de DVD-Video (sem autoria de menus).",
    },
    Container {
        ext: "ts",
        label: "MPEG-TS",
        muxer: "mpegts",
        video: &["h264", "hevc", "mpeg2"],
        audio: &["aac", "mp2", "ac3", "eac3"],
        subtitle: None,
        default_video: "h264",
        default_audio: "aac",
        note: "Transmissão/TV; tolerante a cortes.",
    },
    Container {
        ext: "m2ts",
        label: "M2TS (AVCHD/Blu-ray)",
        muxer: "mpegts",
        video: &["h264", "hevc", "mpeg2"],
        audio: &["ac3", "aac", "eac3"],
        subtitle: None,
        default_video: "h264",
        default_audio: "ac3",
        note: "Pacotes de 192 bytes (modo M2TS).",
    },
    Container {
        ext: "3gp",
        label: "3GP",
        muxer: "3gp",
        video: &["h264", "mpeg4", "h263"],
        audio: &["aac", "amr_nb"],
        subtitle: None,
        default_video: "h264",
        default_audio: "aac",
        note: "Celulares antigos; resolução baixa.",
    },
    Container {
        ext: "flv",
        label: "FLV",
        muxer: "flv",
        video: &["h264", "flv1"],
        audio: &["aac", "mp3"],
        subtitle: None,
        default_video: "h264",
        default_audio: "aac",
        note: "Legado Flash.",
    },
    Container {
        ext: "wmv",
        label: "WMV",
        muxer: "asf",
        video: &["wmv2", "mpeg4"],
        audio: &["wmav2", "mp3"],
        subtitle: None,
        default_video: "wmv2",
        default_audio: "wmav2",
        note: "Windows Media (encoder livre WMV8).",
    },
    Container {
        ext: "ogv",
        label: "OGV (Ogg)",
        muxer: "ogg",
        video: &["theora", "vp8"],
        audio: &["vorbis", "opus"],
        subtitle: None,
        default_video: "theora",
        default_audio: "vorbis",
        note: "Formato livre Ogg.",
    },
];

pub struct AudioFormat {
    pub ext: &'static str,
    pub label: &'static str,
    pub muxer: &'static str,
    pub codec: &'static str,
    pub lossless: bool,
    pub default_bitrate: Option<u32>,
    /// Taxas de amostragem aceitas (vazio = qualquer até 192k).
    pub rates: &'static [u32],
}

pub const AUDIO_FORMATS: &[AudioFormat] = &[
    AudioFormat {
        ext: "mp3",
        label: "MP3",
        muxer: "mp3",
        codec: "mp3",
        lossless: false,
        default_bitrate: Some(192),
        rates: &[8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000],
    },
    AudioFormat {
        ext: "m4a",
        label: "M4A (AAC)",
        muxer: "ipod",
        codec: "aac",
        lossless: false,
        default_bitrate: Some(192),
        rates: &[],
    },
    AudioFormat {
        ext: "aac",
        label: "AAC (ADTS)",
        muxer: "adts",
        codec: "aac",
        lossless: false,
        default_bitrate: Some(192),
        rates: &[],
    },
    AudioFormat {
        ext: "opus",
        label: "Opus",
        muxer: "opus",
        codec: "opus",
        lossless: false,
        default_bitrate: Some(128),
        rates: &[8000, 12000, 16000, 24000, 48000],
    },
    AudioFormat {
        ext: "ogg",
        label: "OGG Vorbis",
        muxer: "ogg",
        codec: "vorbis",
        lossless: false,
        default_bitrate: Some(192),
        rates: &[],
    },
    AudioFormat {
        ext: "flac",
        label: "FLAC",
        muxer: "flac",
        codec: "flac",
        lossless: true,
        default_bitrate: None,
        rates: &[],
    },
    AudioFormat {
        ext: "wav",
        label: "WAV (PCM)",
        muxer: "wav",
        codec: "pcm_s16le",
        lossless: true,
        default_bitrate: None,
        rates: &[],
    },
    AudioFormat {
        ext: "aiff",
        label: "AIFF",
        muxer: "aiff",
        codec: "pcm_s16be",
        lossless: true,
        default_bitrate: None,
        rates: &[],
    },
    AudioFormat {
        ext: "alac",
        label: "ALAC (.m4a)",
        muxer: "ipod",
        codec: "alac",
        lossless: true,
        default_bitrate: None,
        rates: &[],
    },
    AudioFormat {
        ext: "wma",
        label: "WMA",
        muxer: "asf",
        codec: "wmav2",
        lossless: false,
        default_bitrate: Some(128),
        rates: &[],
    },
    AudioFormat {
        ext: "ac3",
        label: "AC-3",
        muxer: "ac3",
        codec: "ac3",
        lossless: false,
        default_bitrate: Some(384),
        rates: &[32000, 44100, 48000],
    },
    AudioFormat {
        ext: "eac3",
        label: "E-AC-3",
        muxer: "eac3",
        codec: "eac3",
        lossless: false,
        default_bitrate: Some(384),
        rates: &[32000, 44100, 48000],
    },
    AudioFormat {
        ext: "mp2",
        label: "MP2",
        muxer: "mp2",
        codec: "mp2",
        lossless: false,
        default_bitrate: Some(224),
        rates: &[16000, 22050, 24000, 32000, 44100, 48000],
    },
    AudioFormat {
        ext: "au",
        label: "AU (Sun)",
        muxer: "au",
        codec: "pcm_s16be",
        lossless: true,
        default_bitrate: None,
        rates: &[],
    },
    AudioFormat {
        ext: "amr",
        label: "AMR-NB",
        muxer: "amr",
        codec: "amr_nb",
        lossless: false,
        default_bitrate: Some(12),
        rates: &[8000],
    },
];

/// Formatos de imagem: extensão, nome ImageMagick, rótulo, suporta alpha, suporta animação.
pub const IMAGE_FORMATS: &[(&str, &str, &str, bool, bool)] = &[
    ("jpg", "JPEG", "JPEG", false, false),
    ("png", "PNG", "PNG", true, false),
    ("webp", "WEBP", "WebP", true, true),
    ("gif", "GIF", "GIF", true, true),
    ("bmp", "BMP", "BMP", false, false),
    ("tiff", "TIFF", "TIFF", true, false),
    ("ico", "ICO", "ICO", true, false),
    ("tga", "TGA", "TGA", true, false),
    ("avif", "AVIF", "AVIF", true, false),
    ("heic", "HEIC", "HEIC", true, false),
    ("jp2", "JP2", "JPEG 2000", true, false),
    ("pdf", "PDF", "PDF", false, false),
];

/// Extensões de entrada reconhecidas por categoria (para agrupamento e triagem).
pub const VIDEO_EXT: &[&str] = &[
    "mp4", "m4v", "mkv", "avi", "mov", "webm", "mpeg", "mpg", "ts", "mts", "m2ts", "3gp", "3g2",
    "flv", "wmv", "asf", "vob", "rm", "rmvb", "ogv", "divx", "f4v", "mxf", "dv", "swf",
];
pub const AUDIO_EXT: &[&str] = &[
    "mp3", "aac", "m4a", "wav", "flac", "ogg", "oga", "opus", "wma", "amr", "aiff", "aif", "ac3",
    "eac3", "alac", "mp2", "au", "snd", "mka", "ape", "wv", "dts", "caf",
];
pub const IMAGE_EXT: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "ico", "tga", "avif", "heic",
    "heif", "svg", "jp2", "j2k", "psd", "cr2", "nef", "arw", "dng", "orf", "rw2", "raf", "jfif",
];
pub const DOC_EXT: &[&str] = &[
    "pdf", "doc", "docx", "odt", "rtf", "txt", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp",
    "html", "htm",
];
pub const ARCHIVE_EXT: &[&str] = &[
    "zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst", "iso",
    "cab", "lz", "lzma",
];

pub fn category_of(path: &std::path::Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let e = ext.as_str();
    if VIDEO_EXT.contains(&e) {
        "video"
    } else if AUDIO_EXT.contains(&e) {
        "audio"
    } else if IMAGE_EXT.contains(&e) {
        "image"
    } else if DOC_EXT.contains(&e) {
        if e == "pdf" {
            "pdf"
        } else {
            "document"
        }
    } else if ARCHIVE_EXT.contains(&e) {
        "archive"
    } else {
        "other"
    }
}

pub fn container(ext: &str) -> Option<&'static Container> {
    CONTAINERS.iter().find(|c| c.ext == ext)
}

pub fn audio_format(ext: &str) -> Option<&'static AudioFormat> {
    AUDIO_FORMATS.iter().find(|a| a.ext == ext)
}

pub fn video_codec(
    id: &str,
) -> Option<&'static (&'static str, &'static str, &'static [&'static str])> {
    VIDEO_CODECS.iter().find(|c| c.0 == id)
}

pub fn audio_codec(
    id: &str,
) -> Option<&'static (&'static str, &'static str, &'static [&'static str])> {
    AUDIO_CODECS.iter().find(|c| c.0 == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_are_consistent() {
        for c in CONTAINERS {
            assert!(c.video.contains(&c.default_video), "{}", c.ext);
            assert!(c.audio.contains(&c.default_audio), "{}", c.ext);
            for v in c.video {
                assert!(video_codec(v).is_some(), "{v}");
            }
            for a in c.audio {
                assert!(audio_codec(a).is_some(), "{a}");
            }
        }
        for a in AUDIO_FORMATS {
            assert!(audio_codec(a.codec).is_some());
        }
        assert_eq!(category_of(std::path::Path::new("/x/Vídeo.MP4")), "video");
    }
}
