//! Gerador mínimo de PDF (sem dependências): páginas com imagens JPEG embutidas
//! sem recompressão (DCTDecode) e páginas de sobreposição com texto (marca d'água,
//! numeração) para aplicar com `qpdf --overlay`.

/// Dimensões e componentes de cor lidos do marcador SOF de um JPEG.
pub fn jpeg_info(data: &[u8]) -> Option<(u32, u32, u8)> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut i = 2;
    while i + 9 < data.len() {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            i += 2;
            continue;
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        // SOF0..SOF15 exceto DHT(C4), JPG(C8), DAC(CC)
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let h = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
            let w = u16::from_be_bytes([data[i + 7], data[i + 8]]) as u32;
            let comps = data[i + 9];
            return Some((w, h, comps));
        }
        i += 2 + len;
    }
    None
}

struct Writer {
    buf: Vec<u8>,
    offsets: Vec<usize>,
}

impl Writer {
    fn new() -> Self {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n");
        Self {
            buf,
            offsets: vec![0],
        }
    }
    /// Reserva um número de objeto.
    fn alloc(&mut self) -> usize {
        self.offsets.push(0);
        self.offsets.len() - 1
    }
    fn obj(&mut self, id: usize, body: &[u8]) {
        self.offsets[id] = self.buf.len();
        self.buf
            .extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        self.buf.extend_from_slice(body);
        self.buf.extend_from_slice(b"\nendobj\n");
    }
    fn stream(&mut self, id: usize, dict: &str, data: &[u8]) {
        self.offsets[id] = self.buf.len();
        self.buf.extend_from_slice(
            format!("{id} 0 obj\n<< {dict} /Length {} >>\nstream\n", data.len()).as_bytes(),
        );
        self.buf.extend_from_slice(data);
        self.buf.extend_from_slice(b"\nendstream\nendobj\n");
    }
    fn finish(mut self, root: usize, info: Option<usize>) -> Vec<u8> {
        let xref = self.buf.len();
        self.buf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", self.offsets.len()).as_bytes(),
        );
        for off in &self.offsets[1..] {
            self.buf
                .extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        let info = info.map(|i| format!(" /Info {i} 0 R")).unwrap_or_default();
        self.buf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root {root} 0 R{info} >>\nstartxref\n{xref}\n%%EOF\n",
                self.offsets.len()
            )
            .as_bytes(),
        );
        self.buf
    }
}

pub struct JpegPage {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub components: u8,
}

/// Monta um PDF com uma imagem por página. `page` = (largura, altura) em pontos ou None
/// para usar o tamanho da imagem a 96 dpi. Margem em pontos.
pub fn images_pdf(pages: &[JpegPage], page: Option<(f64, f64)>, margin: f64) -> Vec<u8> {
    let mut w = Writer::new();
    let catalog = w.alloc();
    let pages_id = w.alloc();
    let mut kids = Vec::new();
    for p in pages {
        let img = w.alloc();
        let content = w.alloc();
        let page_id = w.alloc();
        let cs = match p.components {
            1 => "/DeviceGray",
            4 => "/DeviceCMYK /Decode [1 0 1 0 1 0 1 0]",
            _ => "/DeviceRGB",
        };
        w.stream(
            img,
            &format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {cs} /BitsPerComponent 8 /Filter /DCTDecode", p.width, p.height),
            &p.data,
        );
        let (iw, ih) = (p.width as f64 * 0.75, p.height as f64 * 0.75);
        let (pw, ph) = page.unwrap_or((iw + 2.0 * margin, ih + 2.0 * margin));
        let (aw, ah) = ((pw - 2.0 * margin).max(1.0), (ph - 2.0 * margin).max(1.0));
        let k = (aw / iw)
            .min(ah / ih)
            .min(if page.is_some() { f64::MAX } else { 1.0 });
        let (dw, dh) = (iw * k, ih * k);
        let (x, y) = ((pw - dw) / 2.0, (ph - dh) / 2.0);
        let ops = format!("q {dw:.3} 0 0 {dh:.3} {x:.3} {y:.3} cm /Im0 Do Q");
        w.stream(content, "", ops.as_bytes());
        w.obj(
            page_id,
            format!(
                "<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Resources << /XObject << /Im0 {img} 0 R >> >> /Contents {content} 0 R >>"
            )
            .as_bytes(),
        );
        kids.push(format!("{page_id} 0 R"));
    }
    w.obj(
        pages_id,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        )
        .as_bytes(),
    );
    w.obj(
        catalog,
        format!("<< /Type /Catalog /Pages {pages_id} 0 R >>").as_bytes(),
    );
    let info = w.alloc();
    w.obj(info, b"<< /Producer (IronFormat) >>");
    w.finish(catalog, Some(info))
}

/// Texto para string literal PDF em WinAnsi (Latin-1); caracteres fora viram '?'.
pub fn pdf_string(s: &str) -> Vec<u8> {
    let mut out = vec![b'('];
    for c in s.chars() {
        let b = if (c as u32) < 256 {
            c as u32 as u8
        } else {
            b'?'
        };
        match b {
            b'(' | b')' | b'\\' => {
                out.push(b'\\');
                out.push(b);
            }
            b'\n' | b'\r' => out.push(b' '),
            _ => out.push(b),
        }
    }
    out.push(b')');
    out
}

/// Largura aproximada de texto em Helvetica (média 0,52 em).
fn text_width(s: &str, size: f64) -> f64 {
    s.chars().count() as f64 * size * 0.52
}

pub struct OverlayText {
    pub text: String,
    pub size: f64,
    /// "center", "diagonal", "bottom_center", "bottom_right", "bottom_left", "top_center", "top_right", "top_left"
    pub position: String,
    pub opacity: f64,
    pub gray: f64,
}

/// PDF de sobreposição com uma página por tamanho informado.
pub fn overlay_pdf(pages: &[((f64, f64), OverlayText)]) -> Vec<u8> {
    let mut w = Writer::new();
    let catalog = w.alloc();
    let pages_id = w.alloc();
    let font = w.alloc();
    w.obj(
        font,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    );
    let mut kids = Vec::new();
    for ((pw, ph), t) in pages {
        let gs = w.alloc();
        w.obj(
            gs,
            format!(
                "<< /Type /ExtGState /ca {:.3} /CA {:.3} >>",
                t.opacity, t.opacity
            )
            .as_bytes(),
        );
        let tw = text_width(&t.text, t.size);
        let m = 24.0;
        let mut ops = format!(
            "q /GS0 gs {g:.2} {g:.2} {g:.2} rg BT /F1 {s:.1} Tf ",
            g = t.gray,
            s = t.size
        )
        .into_bytes();
        let tm = match t.position.as_str() {
            "diagonal" => {
                let ang = (ph / pw).atan();
                let (c, s) = (ang.cos(), ang.sin());
                let (cx, cy) = (pw / 2.0, ph / 2.0);
                let x = cx - c * tw / 2.0 + s * t.size / 3.0;
                let y = cy - s * tw / 2.0 - c * t.size / 3.0;
                format!("{c:.4} {s:.4} {:.4} {c:.4} {x:.2} {y:.2} Tm ", -s)
            }
            "center" => format!("1 0 0 1 {:.2} {:.2} Tm ", (pw - tw) / 2.0, ph / 2.0),
            "bottom_right" => format!("1 0 0 1 {:.2} {:.2} Tm ", pw - tw - m, m),
            "top_right" => format!("1 0 0 1 {:.2} {:.2} Tm ", pw - tw - m, ph - m - t.size),
            "bottom_left" => format!("1 0 0 1 {m:.2} {m:.2} Tm "),
            "top_left" => format!("1 0 0 1 {m:.2} {:.2} Tm ", ph - m - t.size),
            "top_center" => format!("1 0 0 1 {:.2} {:.2} Tm ", (pw - tw) / 2.0, ph - m - t.size),
            _ => format!("1 0 0 1 {:.2} {:.2} Tm ", (pw - tw) / 2.0, m),
        };
        ops.extend_from_slice(tm.as_bytes());
        ops.extend_from_slice(&pdf_string(&t.text));
        ops.extend_from_slice(b" Tj ET Q");
        let content = w.alloc();
        w.stream(content, "", &ops);
        let page_id = w.alloc();
        w.obj(
            page_id,
            format!(
                "<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Resources << /Font << /F1 {font} 0 R >> /ExtGState << /GS0 {gs} 0 R >> >> /Contents {content} 0 R >>"
            )
            .as_bytes(),
        );
        kids.push(format!("{page_id} 0 R"));
    }
    w.obj(
        pages_id,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            kids.len()
        )
        .as_bytes(),
    );
    w.obj(
        catalog,
        format!("<< /Type /Catalog /Pages {pages_id} 0 R >>").as_bytes(),
    );
    w.finish(catalog, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escapes_strings() {
        assert_eq!(pdf_string("a(b)\\"), b"(a\\(b\\)\\\\)".to_vec());
        assert_eq!(pdf_string("ç"), vec![b'(', 0xE7, b')']);
    }
    #[test]
    fn overlay_is_wellformed() {
        let pdf = overlay_pdf(&[(
            (612.0, 792.0),
            OverlayText {
                text: "1 / 2".into(),
                size: 10.0,
                position: "bottom_center".into(),
                opacity: 1.0,
                gray: 0.0,
            },
        )]);
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.starts_with("%PDF-1.5") && s.trim_end().ends_with("%%EOF"));
        assert!(s.contains("/Count 1"));
    }
    #[test]
    fn jpeg_sof() {
        // SOI, SOF0 (len 17, 8 bits, h=2, w=3, 3 comps)
        let d = [
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x02, 0x00, 0x03, 0x03, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0,
        ];
        assert_eq!(jpeg_info(&d), Some((3, 2, 3)));
    }
}
