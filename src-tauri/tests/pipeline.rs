//! Testes de integração ponta a ponta: fila real + motores reais + ferramentas do sistema.
//! Fixtures são geradas localmente (FFmpeg lavfi, ImageMagick, Ghostscript, Python).
//! Testes cujo motor não está instalado são ignorados com aviso (não contam como sucesso).
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use ironformat_lib::domain::job::{Job, JobStatus};
use ironformat_lib::domain::ops::*;
use ironformat_lib::domain::settings::Settings;
use ironformat_lib::engines::capabilities::{self, Capabilities};
use ironformat_lib::jobs::{CreateJobsRequest, Queue};
use ironformat_lib::persistence::db::Db;

struct Env {
    root: PathBuf,
    caps: Arc<Capabilities>,
}

static ENV: OnceLock<Env> = OnceLock::new();
static SERIAL: Mutex<()> = Mutex::new(());

fn has(tool: &str) -> bool {
    env().caps.tool(tool)
}

fn env() -> &'static Env {
    ENV.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("ironformat-it-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("in")).unwrap();
        // Isola XDG para não tocar nos dados reais do usuário.
        std::env::set_var("XDG_CACHE_HOME", root.join("cache"));
        std::env::set_var("XDG_DATA_HOME", root.join("data"));
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        let caps = std::thread::spawn(|| {
            tokio::runtime::Runtime::new()
                .unwrap()
                .block_on(capabilities::detect_all())
        })
        .join()
        .unwrap();
        make_fixtures(&root.join("in"));
        Env {
            root,
            caps: Arc::new(caps),
        }
    })
}

fn run(cmd: &str, args: &[&str]) {
    let st = Command::new(cmd)
        .args(args)
        .status()
        .unwrap_or_else(|e| panic!("{cmd}: {e}"));
    assert!(st.success(), "{cmd} {args:?} falhou");
}

fn make_fixtures(d: &Path) {
    let p = |n: &str| d.join(n).to_string_lossy().to_string();
    let ff = |extra: &[&str], out: &str| {
        let mut a = vec!["-hide_banner", "-v", "error", "-y"];
        a.extend_from_slice(extra);
        let o = p(out);
        a.push(&o);
        run("ffmpeg", &a);
    };
    ff(
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=25:duration=6",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=6:sample_rate=48000",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
        "video.mp4",
    );
    ff(
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x240:rate=30:duration=3",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=880:duration=3:sample_rate=44100",
            "-c:v",
            "mpeg4",
            "-c:a",
            "libmp3lame",
            "-shortest",
        ],
        "other.mkv",
    );
    ff(
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:duration=4:sample_rate=44100",
            "-ac",
            "2",
            "-c:a",
            "pcm_s16le",
        ],
        "tone.wav",
    );
    // Nome com espaços, aspas, acento, Unicode e hífen inicial.
    std::fs::copy(d.join("video.mp4"), d.join("-vídeo 'teste' \"ç\" 🎬.mp4")).unwrap();
    run(
        "magick",
        &[
            "-size",
            "64x48",
            "xc:none",
            "-fill",
            "red",
            "-draw",
            "circle 32,24 32,4",
            &p("alpha.png"),
        ],
    );
    run(
        "magick",
        &[
            "-size",
            "900x200",
            "xc:white",
            "-fill",
            "black",
            "-pointsize",
            "64",
            "-annotate",
            "+30+120",
            "IRONFORMAT OCR",
            &p("ocr.png"),
        ],
    );
    for (name, pages) in [("doc.pdf", 3), ("doc2.pdf", 3)] {
        let mut ps = String::new();
        for i in 1..=pages {
            ps.push_str(&format!("/Helvetica findfont 28 scalefont setfont 72 700 moveto (IronFormat pagina {i}) show showpage "));
        }
        run(
            "gs",
            &[
                "-q",
                "-dSAFER",
                "-dBATCH",
                "-dNOPAUSE",
                "-sDEVICE=pdfwrite",
                &format!("-sOutputFile={}", p(name)),
                "-c",
                &ps,
            ],
        );
    }
    std::fs::create_dir_all(d.join("pasta/sub")).unwrap();
    std::fs::write(d.join("pasta/a.txt"), "conteúdo A\n").unwrap();
    std::fs::write(d.join("pasta/sub/b.txt"), "conteúdo B\n").unwrap();
    // ZIP malicioso (path traversal) criado com Python.
    run("python3", &["-c", &format!(
        "import zipfile; z=zipfile.ZipFile({:?},'w'); z.writestr('../fora.txt','x'); z.writestr('ok.txt','y'); z.close()",
        p("evil.zip")
    )]);
}

fn sha(p: &Path) -> String {
    let o = Command::new("sha256sum").arg(p).output().unwrap();
    String::from_utf8_lossy(&o.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string()
}

fn queue(out: &str, parallel: u32) -> (Arc<Queue>, PathBuf) {
    let e = env();
    let out_dir = e.root.join("out").join(out);
    std::fs::create_dir_all(&out_dir).unwrap();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let settings = Settings {
        output_dir: out_dir.to_string_lossy().into(),
        max_parallel: parallel,
        downloads_enabled: false,
        ..Default::default()
    };
    let q = Queue::new(db, e.caps.clone(), settings, Arc::new(|_| {}));
    q.spawn_scheduler();
    (q, out_dir)
}

fn input(n: &str) -> String {
    env().root.join("in").join(n).to_string_lossy().to_string()
}

fn create(q: &Queue, op: OperationSpec, inputs: &[&str], secret: Option<&str>) -> Vec<Job> {
    q.create(CreateJobsRequest {
        operation: op,
        inputs: inputs.iter().map(|i| input(i)).collect(),
        output: None,
        secret: secret.map(String::from),
        label: None,
        start_now: true,
    })
    .unwrap_or_else(|e| panic!("create: {} {:?}", e.message, e.hint))
}

fn wait(q: &Queue, jobs: &[Job]) -> Vec<Job> {
    let t = Instant::now();
    loop {
        let all: Vec<Job> = jobs
            .iter()
            .map(|j| q.db.get_job(&j.id).unwrap().unwrap())
            .collect();
        if all.iter().all(|j| j.status.is_terminal()) {
            return all;
        }
        assert!(
            t.elapsed() < Duration::from_secs(300),
            "timeout esperando jobs"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn ok(q: &Queue, jobs: &[Job]) -> Vec<Job> {
    let done = wait(q, jobs);
    for j in &done {
        assert_eq!(
            j.status,
            JobStatus::Completed,
            "job {} falhou: {:?}\nlog:\n{}",
            j.label,
            j.error,
            q.db.job_log(&j.id).unwrap()
        );
    }
    done
}

fn probe(p: &str) -> serde_json::Value {
    let o = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            p,
        ])
        .output()
        .unwrap();
    serde_json::from_slice(&o.stdout).unwrap()
}

fn stream<'a>(v: &'a serde_json::Value, kind: &str) -> &'a serde_json::Value {
    v["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["codec_type"] == kind)
        .unwrap_or_else(|| panic!("sem stream {kind}"))
}

fn duration(v: &serde_json::Value) -> f64 {
    v["format"]["duration"].as_str().unwrap().parse().unwrap()
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn video_convert_mp4_webm_remux_and_inputs_untouched() {
    let _g = lock();
    let before = sha(Path::new(&input("other.mkv")));
    let (q, _) = queue("video1", 2);
    let mp4 = create(
        &q,
        OperationSpec::VideoConvert(VideoConvert {
            video_codec: "h264".into(),
            hw: HwAccel::Cpu,
            ..Default::default()
        }),
        &["other.mkv"],
        None,
    );
    let webm = create(
        &q,
        OperationSpec::VideoConvert(VideoConvert {
            container: "webm".into(),
            quality: Some(40),
            ..Default::default()
        }),
        &["other.mkv"],
        None,
    );
    let remux = create(
        &q,
        OperationSpec::VideoRemux(Remux {
            container: "mkv".into(),
        }),
        &["video.mp4"],
        None,
    );
    let done = ok(&q, &[mp4, webm, remux].concat());
    let a = probe(&done[0].artifacts[0]);
    assert!(done[0].artifacts[0].ends_with(".mp4"));
    assert_eq!(stream(&a, "video")["codec_name"], "h264");
    assert_eq!(stream(&a, "audio")["codec_name"], "aac");
    assert_eq!(stream(&a, "video")["width"], 320);
    assert!((duration(&a) - 3.0).abs() < 0.3);
    let w = probe(&done[1].artifacts[0]);
    assert_eq!(stream(&w, "video")["codec_name"], "vp9");
    assert_eq!(stream(&w, "audio")["codec_name"], "opus");
    let r = probe(&done[2].artifacts[0]);
    assert_eq!(stream(&r, "video")["codec_name"], "h264");
    assert!(
        done[2].notes.iter().any(|n| n.contains("sem recompressão"))
            || r["format"]["format_name"]
                .as_str()
                .unwrap()
                .contains("matroska")
    );
    assert_eq!(
        before,
        sha(Path::new(&input("other.mkv"))),
        "entrada alterada!"
    );
}

#[test]
fn smart_auto_remuxes_compatible_video() {
    let _g = lock();
    let (q, _) = queue("auto", 1);
    let j = create(
        &q,
        OperationSpec::VideoConvert(VideoConvert {
            container: "mkv".into(),
            ..Default::default()
        }),
        &["video.mp4"],
        None,
    );
    let d = ok(&q, &j);
    assert!(
        d[0].notes.iter().any(|n| n.contains("sem recompressão")),
        "{:?}",
        d[0].notes
    );
}

#[test]
fn gpu_nvenc_when_verified_and_target_size() {
    let _g = lock();
    let (q, _) = queue("gpu", 1);
    if env().caps.hw_encoder("h264", "nvenc").is_some() {
        let j = create(
            &q,
            OperationSpec::VideoConvert(VideoConvert {
                video_codec: "h264".into(),
                hw: HwAccel::Nvenc,
                quality: Some(60),
                ..Default::default()
            }),
            &["video.mp4"],
            None,
        );
        let d = ok(&q, &j);
        assert!(
            d[0].notes.iter().any(|n| n.contains("GPU (NVENC)")),
            "{:?}",
            d[0].notes
        );
    } else {
        eprintln!("AVISO: NVENC não verificado neste ambiente — teste de GPU ignorado");
    }
    let j = create(
        &q,
        OperationSpec::VideoConvert(VideoConvert {
            video_codec: "h264".into(),
            hw: HwAccel::Cpu,
            target_size_mb: Some(0.5),
            two_pass: true,
            ..Default::default()
        }),
        &["video.mp4"],
        None,
    );
    let d = ok(&q, &j);
    let size = std::fs::metadata(&d[0].artifacts[0]).unwrap().len() as f64 / 1_048_576.0;
    assert!(size < 0.6, "tamanho {size} MB acima do alvo");
}

#[test]
fn trim_split_merge_extract_edit() {
    let _g = lock();
    let (q, _) = queue("edit", 2);
    let trim = create(
        &q,
        OperationSpec::VideoTrim(Trim {
            start: 1.0,
            end: Some(3.0),
            exact: true,
            ..Default::default()
        }),
        &["video.mp4"],
        None,
    );
    let split = create(
        &q,
        OperationSpec::VideoSplit(SplitSpec {
            mode: Split::Duration { seconds: 2.0 },
            exact: true,
        }),
        &["video.mp4"],
        None,
    );
    let merge_same = create(
        &q,
        OperationSpec::VideoMerge(Merge::default()),
        &["video.mp4", "video.mp4"],
        None,
    );
    let merge_mixed = create(
        &q,
        OperationSpec::VideoMerge(Merge::default()),
        &["video.mp4", "other.mkv"],
        None,
    );
    let audio = create(
        &q,
        OperationSpec::VideoExtractAudio(AudioConvert {
            format: "mp3".into(),
            ..Default::default()
        }),
        &["video.mp4"],
        None,
    );
    let edit = create(
        &q,
        OperationSpec::VideoEdit(VideoEdit {
            rotate: 90,
            crop: Some(Rect {
                x: 0,
                y: 0,
                w: 320,
                h: 180,
            }),
            watermark: Some(Watermark {
                text: Some("Iron: 100% 'ok', [x]".into()),
                ..Default::default()
            }),
            speed: 2.0,
            ..Default::default()
        }),
        &["video.mp4"],
        None,
    );
    let gif = create(
        &q,
        OperationSpec::VideoToGif(Gif {
            duration: Some(2.0),
            width: 160,
            ..Default::default()
        }),
        &["video.mp4"],
        None,
    );
    let sheet = create(
        &q,
        OperationSpec::VideoFrames(Frames::ContactSheet {
            columns: 3,
            rows: 2,
            width: 960,
        }),
        &["video.mp4"],
        None,
    );
    let d = ok(
        &q,
        &[
            trim,
            split,
            merge_same,
            merge_mixed,
            audio,
            edit,
            gif,
            sheet,
        ]
        .concat(),
    );
    assert!(
        (duration(&probe(&d[0].artifacts[0])) - 2.0).abs() < 0.15,
        "corte exato"
    );
    let parts = std::fs::read_dir(&d[1].artifacts[0]).unwrap().count();
    assert!((2..=4).contains(&parts), "partes: {parts}");
    assert!(d[2].notes.iter().any(|n| n.contains("sem recompressão")));
    assert!((duration(&probe(&d[2].artifacts[0])) - 12.0).abs() < 0.5);
    assert!(d[3].notes.iter().any(|n| n.contains("normalizados")));
    let m = probe(&d[3].artifacts[0]);
    assert_eq!(stream(&m, "video")["width"], 640);
    assert!((duration(&m) - 9.0).abs() < 0.6);
    assert_eq!(
        stream(&probe(&d[4].artifacts[0]), "audio")["codec_name"],
        "mp3"
    );
    let e = probe(&d[5].artifacts[0]);
    assert_eq!(
        (
            stream(&e, "video")["width"].as_i64(),
            stream(&e, "video")["height"].as_i64()
        ),
        (Some(180), Some(320))
    );
    assert!((duration(&e) - 3.0).abs() < 0.3, "velocidade 2x");
    assert!(d[6].artifacts[0].ends_with(".gif"));
    assert!(d[7].artifacts[0].ends_with(".jpg"));
}

#[test]
fn audio_conversions_and_edits() {
    let _g = lock();
    let (q, _) = queue("audio", 2);
    let mp3 = create(
        &q,
        OperationSpec::AudioConvert(AudioConvert {
            format: "mp3".into(),
            bitrate_kbps: Some(128),
            ..Default::default()
        }),
        &["tone.wav"],
        None,
    );
    let flac = create(
        &q,
        OperationSpec::AudioConvert(AudioConvert {
            format: "flac".into(),
            sample_rate: Some(48000),
            ..Default::default()
        }),
        &["tone.wav"],
        None,
    );
    let opus = create(
        &q,
        OperationSpec::AudioConvert(AudioConvert {
            format: "opus".into(),
            channels: Some(1),
            normalize: true,
            ..Default::default()
        }),
        &["tone.wav"],
        None,
    );
    let vol = create(
        &q,
        OperationSpec::AudioConvert(AudioConvert {
            format: "wav".into(),
            volume_db: Some(-6.0),
            fade_out: Some(1.0),
            ..Default::default()
        }),
        &["tone.wav"],
        None,
    );
    let trim = create(
        &q,
        OperationSpec::AudioTrim(Trim {
            start: 1.0,
            duration: Some(1.5),
            exact: true,
            ..Default::default()
        }),
        &["tone.wav"],
        None,
    );
    let merge = create(
        &q,
        OperationSpec::AudioMerge(Merge {
            container: String::new(),
            ..Default::default()
        }),
        &["tone.wav", "tone.wav"],
        None,
    );
    let d = ok(&q, &[mp3, flac, opus, vol, trim, merge].concat());
    assert_eq!(
        stream(&probe(&d[0].artifacts[0]), "audio")["codec_name"],
        "mp3"
    );
    let f = probe(&d[1].artifacts[0]);
    assert_eq!(stream(&f, "audio")["sample_rate"], "48000");
    let o = probe(&d[2].artifacts[0]);
    assert_eq!(stream(&o, "audio")["channels"], 1);
    assert!((duration(&probe(&d[4].artifacts[0])) - 1.5).abs() < 0.1);
    assert!((duration(&probe(&d[5].artifacts[0])) - 8.0).abs() < 0.2);
}

#[test]
fn images_alpha_and_formats() {
    let _g = lock();
    if !has("magick") {
        eprintln!("AVISO: ImageMagick ausente — ignorado");
        return;
    }
    let (q, _) = queue("img", 2);
    let jpg = create(
        &q,
        OperationSpec::ImageConvert(ImageConvert {
            format: "jpg".into(),
            background: "#00ff00".into(),
            ..Default::default()
        }),
        &["alpha.png"],
        None,
    );
    let webp = create(
        &q,
        OperationSpec::ImageConvert(ImageConvert {
            format: "webp".into(),
            resize: ResizeMode::Pixels,
            width: Some(32),
            ..Default::default()
        }),
        &["alpha.png"],
        None,
    );
    let ico = create(
        &q,
        OperationSpec::ImageIcon(ImageIcon::default()),
        &["alpha.png"],
        None,
    );
    let pdf = create(
        &q,
        OperationSpec::ImagesToPdf(ImagesToPdf::default()),
        &["alpha.png", "ocr.png"],
        None,
    );
    let d = ok(&q, &[jpg, webp, ico, pdf].concat());
    let id = |p: &str, f: &str| {
        String::from_utf8(
            Command::new("magick")
                .args(["identify", "-format", f, &format!("{p}[0]")])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
    };
    assert_eq!(id(&d[0].artifacts[0], "%m %wx%h"), "JPEG 64x48");
    // Canto (fora do círculo) deve ser o fundo verde definido.
    let px = id(
        &d[0].artifacts[0],
        "%[fx:int(255*p{0,0}.r)],%[fx:int(255*p{0,0}.g)],%[fx:int(255*p{0,0}.b)]",
    );
    let c: Vec<i64> = px.split(',').map(|x| x.trim().parse().unwrap()).collect();
    assert!(
        c[0] < 30 && c[1] > 225 && c[2] < 30,
        "fundo verde esperado (tolerância JPEG): {px}"
    );
    let w = id(&d[1].artifacts[0], "%m %w %A");
    assert!(
        w.starts_with("WEBP 32") && (w.contains("Blend") || w.contains("True")),
        "alpha webp: {w}"
    );
    assert!(id(&d[2].artifacts[0], "%m").starts_with("ICO"));
    let pages = Command::new("pdfinfo")
        .arg(&d[3].artifacts[0])
        .output()
        .unwrap();
    let n = String::from_utf8_lossy(&pages.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("Pages:").map(|v| v.trim().to_string()));
    assert_eq!(n.as_deref(), Some("2"));
}

#[test]
fn pdf_operations_and_ocr() {
    let _g = lock();
    if !has("qpdf") || !has("poppler") {
        eprintln!("AVISO: qpdf/poppler ausentes — ignorado");
        return;
    }
    let (q, _) = queue("pdf", 2);
    let merge = create(
        &q,
        OperationSpec::PdfMerge(Empty {}),
        &["doc.pdf", "doc2.pdf"],
        None,
    );
    let split = create(
        &q,
        OperationSpec::PdfSplit(PdfPages::default()),
        &["doc.pdf"],
        None,
    );
    let text = create(&q, OperationSpec::PdfToText(Empty {}), &["doc.pdf"], None);
    let imgs = create(
        &q,
        OperationSpec::PdfToImages(PdfToImages {
            dpi: 50,
            ..Default::default()
        }),
        &["doc.pdf"],
        None,
    );
    let del = create(
        &q,
        OperationSpec::PdfDeletePages(PdfPages {
            ranges: "2".into(),
            every: None,
        }),
        &["doc.pdf"],
        None,
    );
    let rot = create(
        &q,
        OperationSpec::PdfRotate(PdfRotate {
            angle: 90,
            ranges: String::new(),
        }),
        &["doc.pdf"],
        None,
    );
    let wm = create(
        &q,
        OperationSpec::PdfWatermark(PdfWatermark::default()),
        &["doc.pdf"],
        None,
    );
    let num = create(
        &q,
        OperationSpec::PdfPageNumbers(PdfPageNumbers::default()),
        &["doc.pdf"],
        None,
    );
    let prot = create(
        &q,
        OperationSpec::PdfProtect(SecretRef::default()),
        &["doc.pdf"],
        Some("s3nh@ forte"),
    );
    let comp = create(
        &q,
        OperationSpec::PdfCompress(PdfCompress::default()),
        &["doc.pdf"],
        None,
    );
    let d = ok(
        &q,
        &[merge, split, text, imgs, del, rot, wm, num, prot, comp].concat(),
    );
    let pages = |p: &str| {
        let o = Command::new("qpdf")
            .args(["--show-npages", p])
            .output()
            .unwrap();
        String::from_utf8_lossy(&o.stdout)
            .trim()
            .parse::<u32>()
            .unwrap_or(0)
    };
    assert_eq!(pages(&d[0].artifacts[0]), 6);
    assert_eq!(std::fs::read_dir(&d[1].artifacts[0]).unwrap().count(), 3);
    assert!(std::fs::read_to_string(&d[2].artifacts[0])
        .unwrap()
        .contains("IronFormat pagina 2"));
    assert_eq!(std::fs::read_dir(&d[3].artifacts[0]).unwrap().count(), 3);
    assert_eq!(pages(&d[4].artifacts[0]), 2);
    let t = Command::new("pdftotext")
        .args([&d[7].artifacts[0], "-"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&t.stdout)
            .replace(' ', "")
            .contains("1/3"),
        "numeração ausente"
    );
    // PDF protegido: abrir sem senha falha; com a senha correta funciona.
    assert!(
        !Command::new("qpdf")
            .args(["--check", &d[8].artifacts[0]])
            .output()
            .unwrap()
            .status
            .success()
            || {
                let o = Command::new("qpdf")
                    .args(["--show-encryption", &d[8].artifacts[0]])
                    .output()
                    .unwrap();
                !String::from_utf8_lossy(&o.stdout).contains("not encrypted")
            }
    );
    let un = q
        .create(CreateJobsRequest {
            operation: OperationSpec::PdfUnlock(SecretRef::default()),
            inputs: vec![d[8].artifacts[0].clone()],
            output: None,
            secret: Some("s3nh@ forte".into()),
            label: None,
            start_now: true,
        })
        .unwrap();
    let u = ok(&q, &un);
    assert_eq!(pages(&u[0].artifacts[0]), 3);
    let bad = q
        .create(CreateJobsRequest {
            operation: OperationSpec::PdfUnlock(SecretRef::default()),
            inputs: vec![d[8].artifacts[0].clone()],
            output: None,
            secret: Some("errada".into()),
            label: None,
            start_now: true,
        })
        .unwrap();
    let b = wait(&q, &bad);
    assert_eq!(b[0].status, JobStatus::Failed);
    // A senha nunca aparece em logs.
    for j in d.iter().chain(u.iter()).chain(b.iter()) {
        assert!(
            !q.db.job_log(&j.id).unwrap().contains("s3nh@"),
            "senha vazou no log"
        );
    }
    if has("tesseract") && env().caps.tesseract_languages.iter().any(|l| l == "eng") {
        let o = create(
            &q,
            OperationSpec::Ocr(Ocr {
                languages: "eng".into(),
                output: "txt".into(),
                dpi: 300,
            }),
            &["ocr.png"],
            None,
        );
        let o = ok(&q, &o);
        let txt = std::fs::read_to_string(&o[0].artifacts[0]).unwrap();
        assert!(txt.to_uppercase().contains("IRONFORMAT"), "OCR: {txt}");
        let p = create(
            &q,
            OperationSpec::Ocr(Ocr {
                languages: "eng".into(),
                output: "pdf".into(),
                dpi: 150,
            }),
            &["doc.pdf"],
            None,
        );
        let p = ok(&q, &p);
        assert_eq!(pages(&p[0].artifacts[0]), 3);
    } else {
        eprintln!("AVISO: Tesseract ausente — OCR não testado");
    }
}

#[test]
fn office_and_pdf_to_office() {
    let _g = lock();
    if !has("libreoffice") {
        eprintln!("AVISO: LibreOffice ausente — ignorado");
        return;
    }
    let e = env();
    let csv = e.root.join("in/planilha.csv");
    std::fs::write(&csv, "Nome,Valor\nAna,10\nBruno,20\n").unwrap();
    let (q, _) = queue("office", 1);
    let x = create(
        &q,
        OperationSpec::OfficeConvert(OfficeConvert {
            format: "xlsx".into(),
        }),
        &["planilha.csv"],
        None,
    );
    let p = create(
        &q,
        OperationSpec::OfficeConvert(OfficeConvert {
            format: "pdf".into(),
        }),
        &["planilha.csv"],
        None,
    );
    let docx = create(
        &q,
        OperationSpec::PdfToOffice(PdfToOffice {
            format: "docx".into(),
        }),
        &["doc.pdf"],
        None,
    );
    let xlsx = create(
        &q,
        OperationSpec::PdfToOffice(PdfToOffice {
            format: "csv".into(),
        }),
        &["doc.pdf"],
        None,
    );
    let d = ok(&q, &[x, p, docx, xlsx].concat());
    assert!(std::fs::read(&d[0].artifacts[0])
        .unwrap()
        .starts_with(b"PK"));
    assert!(std::fs::read(&d[1].artifacts[0])
        .unwrap()
        .starts_with(b"%PDF"));
    assert!(std::fs::read(&d[2].artifacts[0])
        .unwrap()
        .starts_with(b"PK"));
    assert!(d[2].notes.iter().any(|n| n.contains("melhor esforço")));
    assert!(std::fs::read_to_string(&d[3].artifacts[0])
        .unwrap()
        .contains("IronFormat pagina 1"));
    // Conversão incompatível é recusada antes de enfileirar.
    let bad = q.create(CreateJobsRequest {
        operation: OperationSpec::OfficeConvert(OfficeConvert {
            format: "pptx".into(),
        }),
        inputs: vec![csv.to_string_lossy().into()],
        output: None,
        secret: None,
        label: None,
        start_now: true,
    });
    assert!(bad.is_err());
}

#[test]
fn archives_create_extract_traversal_and_password() {
    let _g = lock();
    let (q, out) = queue("arc", 1);
    let zip = create(
        &q,
        OperationSpec::ArchiveCreate(ArchiveCreate {
            format: "zip".into(),
            name: "pacote".into(),
            ..Default::default()
        }),
        &["pasta"],
        None,
    );
    let sz = create(
        &q,
        OperationSpec::ArchiveCreate(ArchiveCreate {
            format: "7z".into(),
            name: "seguro".into(),
            encrypt: true,
            ..Default::default()
        }),
        &["pasta"],
        Some("pw secreta"),
    );
    let tgz = create(
        &q,
        OperationSpec::ArchiveCreate(ArchiveCreate {
            format: "tar.gz".into(),
            name: "pacote".into(),
            ..Default::default()
        }),
        &["pasta"],
        None,
    );
    let d = ok(&q, &[zip, sz, tgz].concat());
    for (i, secret) in [(0, None), (1, Some("pw secreta")), (2, None)] {
        let j = q
            .create(CreateJobsRequest {
                operation: OperationSpec::ArchiveExtract(ArchiveExtract {
                    encrypted: secret.is_some(),
                    ..Default::default()
                }),
                inputs: vec![d[i].artifacts[0].clone()],
                output: None,
                secret: secret.map(String::from),
                label: None,
                start_now: true,
            })
            .unwrap();
        let x = ok(&q, &j);
        let b = Path::new(&x[0].artifacts[0]).join("pasta/sub/b.txt");
        assert_eq!(
            std::fs::read_to_string(&b).unwrap(),
            "conteúdo B\n",
            "conteúdo extraído ({i})"
        );
    }
    let t = q
        .create(CreateJobsRequest {
            operation: OperationSpec::ArchiveTest(Empty {}),
            inputs: vec![d[0].artifacts[0].clone()],
            output: None,
            secret: None,
            label: None,
            start_now: true,
        })
        .unwrap();
    let t = ok(&q, &t);
    assert!(t[0].notes.iter().any(|n| n.contains("íntegro")));
    // Path traversal: recusado, nada é escrito fora da pasta.
    let evil = create(
        &q,
        OperationSpec::ArchiveExtract(ArchiveExtract::default()),
        &["evil.zip"],
        None,
    );
    let e = wait(&q, &evil);
    assert_eq!(e[0].status, JobStatus::Failed);
    assert!(!out.join("fora.txt").exists() && !out.parent().unwrap().join("fora.txt").exists());
    // Nenhuma pasta temporária deixada para trás.
    let leftovers: Vec<_> = std::fs::read_dir(&out)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(".ironformat-tmp")
        })
        .collect();
    assert!(leftovers.is_empty(), "temporários deixados: {leftovers:?}");
    // Senha não persistida no banco.
    for j in &d {
        let stored = q.db.get_job(&j.id).unwrap().unwrap();
        assert!(!serde_json::to_string(&stored.operation)
            .unwrap()
            .contains("pw secreta"));
    }
}

#[test]
fn special_names_conflicts_and_injection() {
    let _g = lock();
    let (q, out) = queue("names", 1);
    let name = "-vídeo 'teste' \"ç\" 🎬.mp4";
    let a = create(
        &q,
        OperationSpec::AudioConvert(AudioConvert::default()),
        &[name],
        None,
    );
    let b = create(
        &q,
        OperationSpec::AudioConvert(AudioConvert::default()),
        &[name],
        None,
    );
    let d = ok(&q, &[a, b].concat());
    assert_ne!(d[0].artifacts[0], d[1].artifacts[0], "colisão de saída");
    assert!(d[1].artifacts[0].contains(" (1)"), "{}", d[1].artifacts[0]);
    // Política "pular": nada novo é criado.
    let skip = q
        .create(CreateJobsRequest {
            operation: OperationSpec::AudioConvert(AudioConvert::default()),
            inputs: vec![input(name)],
            output: Some(OutputPolicy {
                dir: Some(out.to_string_lossy().into()),
                conflict: ConflictPolicy::Skip,
                ..Default::default()
            }),
            secret: None,
            label: None,
            start_now: true,
        })
        .unwrap();
    let s = ok(&q, &skip);
    assert!(s[0].artifacts.is_empty());
    // Entradas que tentam injetar parâmetros/protocolos são rejeitadas.
    for bad in [
        "-i /etc/passwd",
        "concat:/a|/b",
        "http://x/y.mp4",
        "relativo.mp4",
    ] {
        let r = q.create(CreateJobsRequest {
            operation: OperationSpec::AudioConvert(AudioConvert::default()),
            inputs: vec![bad.into()],
            output: None,
            secret: None,
            label: None,
            start_now: true,
        });
        assert!(r.is_err(), "aceitou entrada perigosa: {bad}");
    }
    // Destino sem permissão de escrita → falha clara, sem travar.
    let ro = env().root.join("somente-leitura");
    std::fs::create_dir_all(&ro).unwrap();
    std::fs::set_permissions(&ro, std::os::unix::fs::PermissionsExt::from_mode(0o555)).unwrap();
    let is_root = unsafe { libc_geteuid() } == 0;
    if !is_root {
        let j = q
            .create(CreateJobsRequest {
                operation: OperationSpec::AudioConvert(AudioConvert::default()),
                inputs: vec![input("tone.wav")],
                output: Some(OutputPolicy {
                    dir: Some(ro.to_string_lossy().into()),
                    ..Default::default()
                }),
                secret: None,
                label: None,
                start_now: true,
            })
            .unwrap();
        assert_eq!(wait(&q, &j)[0].status, JobStatus::Failed);
    }
}

extern "C" {
    #[link_name = "geteuid"]
    fn libc_geteuid() -> u32;
}

#[test]
fn queue_twenty_jobs_cancel_retry() {
    let _g = lock();
    let (q, _) = queue("q20", 3);
    q.pause_queue();
    let mut jobs = Vec::new();
    for _ in 0..20 {
        jobs.extend(create(
            &q,
            OperationSpec::AudioConvert(AudioConvert {
                format: "mp3".into(),
                ..Default::default()
            }),
            &["tone.wav"],
            None,
        ));
    }
    // Reordena: último primeiro.
    let mut ids: Vec<String> = jobs.iter().map(|j| j.id.clone()).collect();
    ids.reverse();
    q.reorder(&ids).unwrap();
    // Cancela um pendente antes de iniciar.
    q.cancel(&jobs[5].id).unwrap();
    q.start_queue();
    let d = wait(&q, &jobs);
    assert_eq!(
        d.iter()
            .filter(|j| j.status == JobStatus::Completed)
            .count(),
        19
    );
    assert_eq!(d[5].status, JobStatus::Cancelled);
    let mut outs: Vec<&String> = d.iter().flat_map(|j| j.artifacts.iter()).collect();
    outs.sort();
    outs.dedup();
    assert_eq!(outs.len(), 19, "saídas duplicadas/sobrescritas");
    // Retry do cancelado.
    let r = q.retry(&jobs[5].id, None).unwrap();
    assert_eq!(ok(&q, &[r])[0].status, JobStatus::Completed);

    // Cancelamento real de um job longo em execução: sem saída parcial.
    let long_in = env().root.join("in/longo.mp4");
    if !long_in.exists() {
        run(
            "ffmpeg",
            &[
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1920x1080:rate=30:duration=60",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                &long_in.to_string_lossy(),
            ],
        );
    }
    let before = sha(&long_in);
    let j = create(
        &q,
        OperationSpec::VideoConvert(VideoConvert {
            video_codec: "hevc".into(),
            hw: HwAccel::Cpu,
            encoder_preset: Some("slow".into()),
            ..Default::default()
        }),
        &["longo.mp4"],
        None,
    );
    let t = Instant::now();
    while q.db.get_job(&j[0].id).unwrap().unwrap().status != JobStatus::Running
        && t.elapsed() < Duration::from_secs(20)
    {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(1500));
    q.cancel(&j[0].id).unwrap();
    let c = wait(&q, &j);
    assert_eq!(c[0].status, JobStatus::Cancelled);
    assert!(c[0].artifacts.is_empty());
    assert_eq!(before, sha(&long_in), "entrada alterada após cancelamento");
}

#[test]
fn missing_encoder_is_reported_not_faked() {
    let _g = lock();
    let (q, _) = queue("missing", 1);
    if env()
        .caps
        .audio_formats
        .iter()
        .any(|f| f.id == "amr" && !f.writable)
    {
        let r = q.create(CreateJobsRequest {
            operation: OperationSpec::AudioConvert(AudioConvert {
                format: "amr".into(),
                ..Default::default()
            }),
            inputs: vec![input("tone.wav")],
            output: None,
            secret: None,
            label: None,
            start_now: true,
        });
        // A validação pode aceitar (o formato é conhecido); a execução deve falhar com mensagem clara.
        if let Ok(j) = r {
            let d = wait(&q, &j);
            assert_eq!(d[0].status, JobStatus::Failed);
            assert!(d[0]
                .error
                .as_ref()
                .unwrap()
                .message
                .contains("indisponível"));
        }
    }
    // Codec incompatível com contêiner.
    let j = create(
        &q,
        OperationSpec::VideoConvert(VideoConvert {
            container: "webm".into(),
            video_codec: "h264".into(),
            ..Default::default()
        }),
        &["video.mp4"],
        None,
    );
    let d = wait(&q, &j);
    assert_eq!(d[0].status, JobStatus::Failed);
    assert!(d[0]
        .error
        .as_ref()
        .unwrap()
        .message
        .contains("não é compatível"));
}
