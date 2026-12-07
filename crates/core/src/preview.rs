//! Gets a JPEG to show for each photo: the preview a camera embeds in its raw files (raw sensor
//! data is never decoded for browsing), the file itself for a JPEG, or a decode by macOS for HEIC
//! and for raws without a usable preview. Which, and in what order, comes from `formats`.
use crate::formats::{self, Reader};
use anyhow::{anyhow, bail, Context, Result};
use std::collections::{HashSet, VecDeque};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// How much of a file's start is read to find its directories.
pub(crate) const HEAD_BYTES: usize = 512 * 1024;

#[derive(Clone)]
pub struct Preview {
    pub jpeg: Vec<u8>,
    /// EXIF orientation of the photo: 1, 3, 6 or 8 (others treated as 1).
    pub orientation: u16,
    /// Size of the largest picture there is to show (what `full` sends), before orientation.
    /// For an embedded preview that is the preview itself; for a photo macOS decodes it is the
    /// photo's full size, and `jpeg` may be smaller.
    pub width: u32,
    pub height: u32,
}

pub fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Read up to `len` bytes at `off` (short at end of file). Positioned reads: memory mapping
/// serialises worker threads on macOS.
pub(crate) fn read_at(f: &File, off: u64, len: usize) -> Result<Vec<u8>> {
    use std::os::unix::fs::FileExt;
    let mut buf: Vec<u8> = vec![0u8; len];
    let mut got: usize = 0;
    while got < len {
        let n: usize = f.read_at(&mut buf[got..], off + got as u64)?;
        if n == 0 {
            break;
        }
        got += n;
    }
    buf.truncate(got);
    Ok(buf)
}

/// (width, height) if `d` starts with a baseline or progressive JPEG. Lossless JPEG (raw sensor
/// data in CR2) is rejected.
pub(crate) fn jpeg_dims(d: &[u8]) -> Option<(u32, u32)> {
    if d.len() < 4 || d[0] != 0xFF || d[1] != 0xD8 {
        return None;
    }
    let mut i: usize = 2;
    while i + 9 < d.len() {
        if d[i] != 0xFF {
            return None;
        }
        let m: u8 = d[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0xD8 || (0xD0..=0xD7).contains(&m) || m == 0x01 {
            i += 2;
            continue;
        }
        let len: usize = u16::from_be_bytes([d[i + 2], d[i + 3]]) as usize;
        match m {
            0xC0 | 0xC1 | 0xC2 => {
                let h: u32 = u16::from_be_bytes([d[i + 5], d[i + 6]]) as u32;
                let w: u32 = u16::from_be_bytes([d[i + 7], d[i + 8]]) as u32;
                return if w > 0 && h > 0 { Some((w, h)) } else { None };
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xDA => return None,
            _ => i += 2 + len,
        }
    }
    None
}

/// The TIFF block inside a JPEG's EXIF segment, if any.
pub(crate) fn jpeg_exif_tiff(d: &[u8]) -> Option<&[u8]> {
    let mut i: usize = 2;
    while i + 4 < d.len() && d[i] == 0xFF {
        let m: u8 = d[i + 1];
        let len: usize = u16::from_be_bytes([d[i + 2], d[i + 3]]) as usize;
        if m == 0xE1 && i + 10 < d.len() && &d[i + 4..i + 10] == b"Exif\0\0" {
            let end: usize = (i + 2 + len).min(d.len());
            return Some(&d[i + 10..end]);
        }
        if m == 0xDA || len < 2 {
            break;
        }
        i += 2 + len;
    }
    None
}

/// Prefix a JPEG with a minimal EXIF block so a browser displays it upright.
pub fn with_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(jpeg.len() + 36);
    out.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xE1, 0x00, 34]);
    out.extend_from_slice(b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01");
    out.extend_from_slice(&[(orientation >> 8) as u8, orientation as u8, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(&jpeg[2..]);
    out
}

/// Walks all IFDs and SubIFDs of a TIFF block; returns candidate JPEG byte ranges and the
/// orientation from the first IFD that has one.
pub(crate) fn walk_tiff(d: &[u8]) -> (Vec<(usize, usize)>, u16) {
    let mut cands: Vec<(usize, usize)> = Vec::new();
    let mut orientation: u16 = 0;
    if d.len() < 8 || (&d[0..2] != b"II" && &d[0..2] != b"MM") {
        return (cands, 1);
    }
    let le: bool = &d[0..2] == b"II";
    let u16at = |o: usize| -> u16 {
        if o + 2 > d.len() {
            return 0;
        }
        let b: [u8; 2] = [d[o], d[o + 1]];
        if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) }
    };
    let u32at = |o: usize| -> u32 {
        if o + 4 > d.len() {
            return 0;
        }
        let b: [u8; 4] = [d[o], d[o + 1], d[o + 2], d[o + 3]];
        if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    };
    let mut queue: Vec<usize> = vec![u32at(4) as usize];
    let mut seen: HashSet<usize> = HashSet::new();
    while let Some(off) = queue.pop() {
        if off == 0 || off + 2 > d.len() || seen.len() > 64 || !seen.insert(off) {
            continue;
        }
        let n: usize = u16at(off) as usize;
        let (mut jpg_off, mut jpg_len, mut strip_off, mut strip_len, mut compression): (usize, usize, usize, usize, u32) =
            (0, 0, 0, 0, 0);
        for e in 0..n {
            let p: usize = off + 2 + e * 12;
            if p + 12 > d.len() {
                break;
            }
            let tag: u16 = u16at(p);
            let typ: u16 = u16at(p + 2);
            let count: usize = u32at(p + 4) as usize;
            let val: u32 = if typ == 3 { u16at(p + 8) as u32 } else { u32at(p + 8) };
            match tag {
                0x0103 => compression = val,
                0x0112 if orientation == 0 => orientation = val as u16,
                0x0111 if count == 1 => strip_off = val as usize,
                0x0117 if count == 1 => strip_len = val as usize,
                0x0201 => jpg_off = val as usize,
                0x0202 => jpg_len = val as usize,
                0x014A => {
                    if count == 1 {
                        queue.push(val as usize);
                    } else {
                        for k in 0..count.min(16) {
                            queue.push(u32at(val as usize + k * 4) as usize);
                        }
                    }
                }
                _ => {}
            }
        }
        if jpg_off > 0 && jpg_len > 0 {
            cands.push((jpg_off, jpg_len));
        }
        if strip_off > 0 && strip_len > 0 && (compression == 6 || compression == 7) {
            cands.push((strip_off, strip_len));
        }
        queue.push(u32at(off + 2 + n * 12) as usize);
    }
    (cands, if matches!(orientation, 3 | 6 | 8) { orientation } else { 1 })
}

fn tiff_preview(f: &File) -> Result<Preview> {
    let head: Vec<u8> = read_at(f, 0, HEAD_BYTES)?;
    let (cands, orientation) = walk_tiff(&head);
    let mut best: Option<(usize, usize, u32, u32)> = None;
    for (off, len) in cands {
        let probe: Vec<u8> = read_at(f, off as u64, len.min(64 * 1024))?;
        if let Some((w, h)) = jpeg_dims(&probe) {
            if best.map_or(true, |b| (w as u64 * h as u64) > (b.2 as u64 * b.3 as u64)) {
                best = Some((off, len, w, h));
            }
        }
    }
    let (off, len, width, height) = best.ok_or_else(|| anyhow!("no embedded JPEG preview found"))?;
    Ok(Preview { jpeg: read_at(f, off as u64, len)?, orientation, width, height })
}

pub(crate) fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Top-level boxes of an ISO BMFF file (CR3): (type, body offset, body length).
pub(crate) fn bmff_boxes(f: &File) -> Result<Vec<([u8; 4], u64, u64, Vec<u8>)>> {
    let mut out: Vec<([u8; 4], u64, u64, Vec<u8>)> = Vec::new();
    let mut i: u64 = 0;
    for _ in 0..64 {
        let h: Vec<u8> = read_at(f, i, 32)?;
        if h.len() < 16 {
            break;
        }
        let mut size: u64 = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let typ: [u8; 4] = [h[4], h[5], h[6], h[7]];
        let mut hdr: u64 = 8;
        if size == 1 {
            size = u64::from_be_bytes(h[8..16].try_into().unwrap());
            hdr = 16;
        }
        if size < hdr {
            break;
        }
        out.push((typ, i + hdr, size - hdr, h[hdr as usize..].to_vec()));
        i += size;
    }
    Ok(out)
}

/// CR3 preview. UNVERIFIED against a real CR3: no sample was available when this was written.
fn cr3_preview(f: &File) -> Result<Preview> {
    const PRVW_UUID: [u8; 16] =
        [0xea, 0xf4, 0x2b, 0x5e, 0x1c, 0x98, 0x4b, 0x88, 0xb9, 0xfb, 0xb7, 0xdc, 0x40, 0x6e, 0x4d, 0x16];
    let mut orientation: u16 = 1;
    for (typ, off, len, start) in bmff_boxes(f)? {
        if &typ == b"moov" {
            let body: Vec<u8> = read_at(f, off, len.min(1 << 20) as usize)?;
            if let Some(p) = find(&body, b"CMT1") {
                orientation = walk_tiff(&body[p + 4..]).1;
            }
        } else if &typ == b"uuid" && start.len() >= 16 && start[..16] == PRVW_UUID {
            let body: Vec<u8> = read_at(f, off, len as usize)?;
            let p: usize = find(&body, &[0xFF, 0xD8, 0xFF]).context("PRVW box has no JPEG")?;
            let jpeg: Vec<u8> = body[p..].to_vec();
            let (width, height) = jpeg_dims(&jpeg).context("PRVW JPEG unreadable")?;
            return Ok(Preview { jpeg, orientation, width, height });
        }
    }
    bail!("no PRVW preview box found in CR3")
}

/// An embedded preview smaller than this (long side) is passed over for a decode by macOS, when
/// the format allows one and it works.
const SMALL_PREVIEW: u32 = 1024;

/// The JPEG to show for `path`, with a long side of at least `min_long` where the photo has the
/// pixels (0 = the largest there is). Embedded previews come as they are, whatever `min_long`;
/// only a decode by macOS is sized to it.
pub fn extract_preview(path: &Path, min_long: u32) -> Result<Preview> {
    let readers: &[Reader] = formats::of_path(path).map(|f| f.readers).unwrap_or(&[Reader::Tiff]);
    let mut small: Option<Preview> = None;
    let mut first_error: Option<anyhow::Error> = None;
    for (i, reader) in readers.iter().enumerate() {
        let last: bool = i + 1 == readers.len();
        match read_with(*reader, path, min_long) {
            // A small preview is still enough when it covers the size asked for.
            Ok(pv) if !last && *reader != Reader::System && pv.width.max(pv.height) < SMALL_PREVIEW && (min_long == 0 || pv.width.max(pv.height) < min_long) => small = Some(pv),
            Ok(pv) => return Ok(pv),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    small.ok_or_else(|| first_error.unwrap_or_else(|| anyhow!("no way to read {}", path.display())))
}

fn read_with(reader: Reader, path: &Path, min_long: u32) -> Result<Preview> {
    match reader {
        Reader::Jpeg => {
            let d: Vec<u8> = std::fs::read(path).with_context(|| format!("open {}", path.display()))?;
            let (width, height) = jpeg_dims(&d).context("not a readable JPEG")?;
            let orientation: u16 = jpeg_exif_tiff(&d).map(|t| walk_tiff(t).1).unwrap_or(1);
            Ok(Preview { jpeg: d, orientation, width, height })
        }
        Reader::Tiff => tiff_preview(&File::open(path).with_context(|| format!("open {}", path.display()))?),
        Reader::Cr3 => cr3_preview(&File::open(path).with_context(|| format!("open {}", path.display()))?),
        Reader::System => system_preview(path, min_long),
    }
}

/// Recent decodes by macOS, so the single view's neighbours and repeated requests don't decode
/// again: (path, size, mtime, decoded at full size, preview).
type Decodes = VecDeque<(PathBuf, u64, u64, bool, Preview)>;
static RECENT: Mutex<Decodes> = Mutex::new(VecDeque::new());
const RECENT_MAX: usize = 6;

fn system_preview(path: &Path, min_long: u32) -> Result<Preview> {
    let md = std::fs::metadata(path).with_context(|| format!("open {}", path.display()))?;
    let mtime: u64 = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let fits = |full: bool, pv: &Preview| -> bool {
        let have: u32 = jpeg_dims(&pv.jpeg).map(|(w, h)| w.max(h)).unwrap_or(0);
        full || (min_long > 0 && have >= min_long)
    };
    {
        let recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((.., pv)) = recent.iter().find(|(p, s, m, full, pv)| p == path && *s == md.len() && *m == mtime && fits(*full, pv)) {
            return Ok(pv.clone());
        }
    }
    let d: crate::decode::Decoded = crate::decode::decode(path, min_long)?;
    let pv: Preview = Preview { jpeg: d.jpeg, orientation: d.orientation, width: d.width, height: d.height };
    // A photo smaller than asked comes back whole: remember that, or it would be decoded again.
    let whole: bool = min_long == 0 || jpeg_dims(&pv.jpeg).map_or(false, |(w, h)| w.max(h) >= d.width.max(d.height));
    // Thumbnails are made once and cached on disk; keeping them here would push out the views.
    if min_long == 0 || min_long > crate::imaging::THUMB_LONG_SIDE {
        let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        recent.retain(|(p, ..)| p != path);
        recent.push_front((path.to_path_buf(), md.len(), mtime, whole, pv.clone()));
        recent.truncate(RECENT_MAX);
    }
    Ok(pv)
}
