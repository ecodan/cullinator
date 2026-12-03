//! Reads the handful of camera fields the UI shows and filters on. Best effort: a missing or
//! odd field is left empty, never an error.
use crate::model::Meta;
use crate::preview::{bmff_boxes, extension, find, jpeg_exif_tiff, read_at, HEAD_BYTES};
use std::fs::File;
use std::path::Path;

struct Tiff<'a> {
    d: &'a [u8],
    le: bool,
}

impl<'a> Tiff<'a> {
    fn new(d: &'a [u8]) -> Option<Self> {
        if d.len() < 8 || (&d[0..2] != b"II" && &d[0..2] != b"MM") {
            return None;
        }
        Some(Self { d, le: &d[0..2] == b"II" })
    }

    fn u16(&self, o: usize) -> u16 {
        if o + 2 > self.d.len() {
            return 0;
        }
        let b: [u8; 2] = [self.d[o], self.d[o + 1]];
        if self.le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) }
    }

    fn u32(&self, o: usize) -> u32 {
        if o + 4 > self.d.len() {
            return 0;
        }
        let b: [u8; 4] = [self.d[o], self.d[o + 1], self.d[o + 2], self.d[o + 3]];
        if self.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    }

    /// Offsets of the entries in the IFD at `off`.
    fn entries(&self, off: usize) -> Vec<usize> {
        if off == 0 || off + 2 > self.d.len() {
            return Vec::new();
        }
        let n: usize = (self.u16(off) as usize).min(512);
        (0..n).map(|e| off + 2 + e * 12).filter(|p| p + 12 <= self.d.len()).collect()
    }

    fn ascii(&self, p: usize) -> Option<String> {
        let count: usize = self.u32(p + 4) as usize;
        let start: usize = if count <= 4 { p + 8 } else { self.u32(p + 8) as usize };
        let bytes: &[u8] = self.d.get(start..start.checked_add(count)?)?;
        let s: String = String::from_utf8_lossy(bytes).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    fn rational(&self, p: usize) -> Option<(u32, u32)> {
        let off: usize = self.u32(p + 8) as usize;
        if off + 8 > self.d.len() {
            return None;
        }
        Some((self.u32(off), self.u32(off + 4)))
    }

    fn short_or_long(&self, p: usize) -> u32 {
        if self.u16(p + 2) == 3 { self.u16(p + 8) as u32 } else { self.u32(p + 8) }
    }
}

fn format_exposure(num: u32, den: u32) -> Option<String> {
    if num == 0 || den == 0 {
        return None;
    }
    if num < den {
        Some(format!("1/{}", ((den as f64) / (num as f64)).round() as u64))
    } else {
        let v: f64 = num as f64 / den as f64;
        Some(if (v - v.round()).abs() < 0.05 { format!("{}", v.round() as u64) } else { format!("{v:.1}") })
    }
}

/// "5" and "50" are half a second, "05" is 50 ms.
fn subsec_ms(s: &str) -> Option<u16> {
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).take(3).collect();
    if digits.is_empty() {
        return None;
    }
    format!("{digits:0<3}").parse().ok()
}

fn format_captured(s: &str) -> Option<String> {
    // "2025:09:03 18:17:21" -> "2025-09-03T18:17:21"
    let b: &[u8] = s.as_bytes();
    if b.len() < 19 || b[4] != b':' || b[7] != b':' {
        return None;
    }
    if !s[..4].chars().all(|c| c.is_ascii_digit()) || &s[..4] == "0000" {
        return None;
    }
    Some(format!("{}-{}-{}T{}", &s[0..4], &s[5..7], &s[8..10], &s[11..19]))
}

fn read_ifd0(t: &Tiff, meta: &mut Meta) -> usize {
    let mut exif_ifd: usize = 0;
    for p in t.entries(t.u32(4) as usize) {
        match t.u16(p) {
            0x010F => meta.make = t.ascii(p),
            0x0110 => meta.model = t.ascii(p),
            0x8769 => exif_ifd = t.u32(p + 8) as usize,
            _ => {}
        }
    }
    exif_ifd
}

fn read_exif_ifd(t: &Tiff, off: usize, meta: &mut Meta) {
    for p in t.entries(off) {
        match t.u16(p) {
            0x829A => meta.exposure = t.rational(p).and_then(|(n, d)| format_exposure(n, d)),
            0x829D => meta.f_number = t.rational(p).filter(|r| r.1 != 0).map(|(n, d)| n as f32 / d as f32),
            0x8827 => meta.iso = Some(t.short_or_long(p)).filter(|v| *v > 0),
            0x9291 => meta.subsec = t.ascii(p).and_then(|s| subsec_ms(&s)),
            0xA431 => meta.serial = t.ascii(p),
            0x9003 => meta.captured = t.ascii(p).and_then(|s| format_captured(&s)),
            0x920A => meta.focal_mm = t.rational(p).filter(|r| r.1 != 0).map(|(n, d)| n as f32 / d as f32),
            0xA434 => meta.lens = t.ascii(p),
            _ => {}
        }
    }
}

/// Fill `meta` from a TIFF block (the payload of an EXIF segment or item).
pub fn from_tiff_block(d: &[u8], meta: &mut Meta) {
    if let Some(t) = Tiff::new(d) {
        let exif_ifd: usize = read_ifd0(&t, meta);
        read_exif_ifd(&t, exif_ifd, meta);
    }
}

/// Camera fields for one photo. `width`, `height` and `orientation` are filled by the caller
/// from the preview.
pub fn read_exif(path: &Path) -> Meta {
    let mut meta: Meta = Meta { orientation: 1, ..Meta::default() };
    let Ok(file) = File::open(path) else { return meta };
    match extension(path).as_str() {
        "jpg" | "jpeg" => {
            // The EXIF segment sits at the start of the file.
            if let Ok(head) = read_at(&file, 0, 256 * 1024) {
                if let Some(t) = jpeg_exif_tiff(&head) {
                    from_tiff_block(t, &mut meta);
                }
            }
        }
        "cr3" => {
            if let Ok(boxes) = bmff_boxes(&file) {
                for (typ, off, len, _) in boxes {
                    if &typ != b"moov" {
                        continue;
                    }
                    let Ok(body) = read_at(&file, off, len.min(1 << 20) as usize) else { continue };
                    if let Some(p) = find(&body, b"CMT1") {
                        if let Some(t) = Tiff::new(&body[p + 4..]) {
                            read_ifd0(&t, &mut meta);
                        }
                    }
                    if let Some(p) = find(&body, b"CMT2") {
                        if let Some(t) = Tiff::new(&body[p + 4..]) {
                            read_exif_ifd(&t, t.u32(4) as usize, &mut meta);
                        }
                    }
                }
            }
        }
        _ => {
            if let Ok(head) = read_at(&file, 0, HEAD_BYTES) {
                from_tiff_block(&head, &mut meta);
            }
        }
    }
    meta
}
