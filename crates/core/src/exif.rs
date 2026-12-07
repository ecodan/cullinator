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

/// The TIFF block of a HEIF file's EXIF item. The item's data is "Exif\0\0" and then a TIFF
/// header; the same six bytes also occur earlier, in the item-info entry that names the item's
/// type, so a match only counts when a TIFF header follows.
pub(crate) fn heif_exif_tiff(head: &[u8]) -> Option<&[u8]> {
    let mut from: usize = 0;
    while let Some(p) = find(&head[from..], b"Exif\0\0") {
        let at: usize = from + p + 6;
        let tiff: &[u8] = &head[at..];
        if tiff.starts_with(b"II*\0") || tiff.starts_with(b"MM\0*") {
            return Some(tiff);
        }
        from = at;
    }
    None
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
        "heic" | "heif" | "hif" => {
            if let Ok(head) = read_at(&file, 0, 4 << 20) {
                if let Some(t) = heif_exif_tiff(&head) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A TIFF block with IFD0 and an EXIF IFD. Entries are (tag, type, value bytes); values over
    /// four bytes go in a data area after the IFDs.
    fn tiff(le: bool, ifd0: &[(u16, u16, Vec<u8>)], exif: &[(u16, u16, Vec<u8>)]) -> Vec<u8> {
        let w16 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let w32 = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let size = |n: usize| 2 + n * 12 + 4;
        let n0: usize = ifd0.len() + usize::from(!exif.is_empty());
        let exif_at: usize = 8 + size(n0);
        let mut data_at: usize = exif_at + if exif.is_empty() { 0 } else { size(exif.len()) };
        let mut d: Vec<u8> = if le { b"II".to_vec() } else { b"MM".to_vec() };
        d.extend(w16(42));
        d.extend(w32(8));
        let mut data: Vec<u8> = Vec::new();
        let mut ifd = |d: &mut Vec<u8>, entries: Vec<(u16, u16, Vec<u8>)>| {
            d.extend(w16(entries.len() as u16));
            for (tag, typ, v) in entries {
                let count: u32 = match typ { 5 => (v.len() / 8) as u32, 3 => (v.len() / 2) as u32, 4 => (v.len() / 4) as u32, _ => v.len() as u32 };
                d.extend(w16(tag));
                d.extend(w16(typ));
                d.extend(w32(count));
                if v.len() <= 4 {
                    let mut inline: Vec<u8> = v.clone();
                    inline.resize(4, 0);
                    d.extend(inline);
                } else {
                    d.extend(w32(data_at as u32));
                    data_at += v.len();
                    data.extend(v);
                }
            }
            d.extend(w32(0));
        };
        let mut first: Vec<(u16, u16, Vec<u8>)> = ifd0.to_vec();
        if !exif.is_empty() {
            first.push((0x8769, 4, w32(exif_at as u32).to_vec()));
        }
        ifd(&mut d, first);
        if !exif.is_empty() {
            ifd(&mut d, exif.to_vec());
        }
        d.extend(data);
        d
    }

    fn fields(le: bool) -> (Vec<(u16, u16, Vec<u8>)>, Vec<(u16, u16, Vec<u8>)>) {
        let w16 = |v: u16| (if le { v.to_le_bytes() } else { v.to_be_bytes() }).to_vec();
        let rat = |n: u32, d: u32| [if le { n.to_le_bytes() } else { n.to_be_bytes() }, if le { d.to_le_bytes() } else { d.to_be_bytes() }].concat();
        let ascii = |s: &str| format!("{s}\0").into_bytes();
        (
            vec![(0x010F, 2, ascii("Canon")), (0x0110, 2, ascii("Canon EOS R5")), (0x0112, 3, w16(1))],
            vec![
                (0x829A, 5, rat(1, 250)), (0x829D, 5, rat(28, 10)), (0x8827, 3, w16(400)), (0x9291, 2, ascii("05")), (0xA431, 2, ascii("0123456789")),
                (0x9003, 2, ascii("2025:09:03 18:17:21")), (0x920A, 5, rat(50, 1)), (0xA434, 2, ascii("RF24-70mm F2.8 L IS USM")),
            ],
        )
    }

    fn check(m: &Meta) {
        assert_eq!((m.make.as_deref(), m.model.as_deref()), (Some("Canon"), Some("Canon EOS R5")));
        assert_eq!((m.exposure.as_deref(), m.f_number, m.iso, m.subsec), (Some("1/250"), Some(2.8), Some(400), Some(50)));
        assert_eq!((m.serial.as_deref(), m.captured.as_deref(), m.focal_mm, m.lens.as_deref()), (Some("0123456789"), Some("2025-09-03T18:17:21"), Some(50.0), Some("RF24-70mm F2.8 L IS USM")));
    }

    #[test]
    fn both_byte_orders_give_every_field() {
        for le in [true, false] {
            let (a, b) = fields(le);
            let mut m: Meta = Meta::default();
            from_tiff_block(&tiff(le, &a, &b), &mut m);
            check(&m);
        }
    }

    #[test]
    fn a_cr3_reads_its_camera_fields_from_the_cmt_boxes() {
        let (a, b) = fields(true);
        // CMT1 is IFD0; CMT2 holds the EXIF fields as the first IFD of its own TIFF block.
        let (cmt1, cmt2) = (tiff(true, &a, &[]), tiff(true, &b, &[]));
        let boxed = |typ: &[u8], body: &[u8]| [((8 + body.len()) as u32).to_be_bytes().to_vec(), typ.to_vec(), body.to_vec()].concat();
        let moov: Vec<u8> = boxed(b"moov", &[boxed(b"uuid", &[vec![0u8; 16], boxed(b"CMT1", &cmt1), boxed(b"CMT2", &cmt2)].concat())].concat());
        let file: Vec<u8> = [boxed(b"ftyp", b"crx \0\0\0\x01crx isom"), boxed(b"free", &[0u8; 8]), moov].concat();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.cr3");
        std::fs::write(&path, &file).unwrap();
        check(&read_exif(&path));
        // A missing or garbled file is empty, never an error.
        assert_eq!(read_exif(&dir.path().join("none.nef")).make, None);
        std::fs::write(dir.path().join("junk.cr3"), b"not a box").unwrap();
        assert_eq!(read_exif(&dir.path().join("junk.cr3")).captured, None);
        std::fs::write(dir.path().join("junk.jpg"), b"\xFF\xD8 nothing").unwrap();
        assert_eq!(read_exif(&dir.path().join("junk.jpg")).orientation, 1);
    }

    #[test]
    fn odd_values_are_left_empty_or_shown_plainly() {
        assert_eq!(format_exposure(0, 1), None);
        assert_eq!(format_exposure(2, 0), None);
        assert_eq!(format_exposure(30, 1).as_deref(), Some("30"));
        assert_eq!(format_exposure(25, 10).as_deref(), Some("2.5"));
        assert_eq!(format_exposure(1, 3).as_deref(), Some("1/3"));
        assert_eq!((subsec_ms("5"), subsec_ms("50"), subsec_ms("05"), subsec_ms("x")), (Some(500), Some(500), Some(50), None));
        assert_eq!(format_captured("0000:00:00 00:00:00"), None);
        assert_eq!(format_captured("2025-09-03 18:17:21"), None);
        assert_eq!(format_captured("short"), None);
        assert!(Tiff::new(b"XX\0\0\0\0\0\0").is_none() && Tiff::new(b"II").is_none());
        let t: Tiff = Tiff::new(b"II*\0\x08\0\0\0").unwrap();
        assert_eq!((t.u16(100), t.u32(100), t.entries(0).len(), t.entries(100).len()), (0, 0, 0, 0));
        let mut m: Meta = Meta::default();
        from_tiff_block(b"not a tiff at all", &mut m);
        assert_eq!(m.make, None);
    }
}
