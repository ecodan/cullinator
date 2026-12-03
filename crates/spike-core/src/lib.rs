//! THROWAWAY SPIKE: folder scan, embedded-preview extraction, thumbnail cache.
use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashSet;
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const THUMB_LONG_SIDE: u32 = 320;
const EXTENSIONS: [&str; 6] = ["cr3", "cr2", "nef", "arw", "jpg", "jpeg"];

#[derive(Clone, Debug)]
pub struct Photo {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub mtime: u64,
}

/// Embedded JPEG preview plus the EXIF orientation (1, 3, 6 or 8) of the photo.
pub struct Preview {
    pub jpeg: Vec<u8>,
    pub orientation: u16,
    pub width: u32,
    pub height: u32,
}

pub fn scan(dir: &Path) -> Vec<Photo> {
    let mut photos: Vec<Photo> = walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let name: String = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            let ext: String = e.path().extension()?.to_string_lossy().to_lowercase();
            if !EXTENSIONS.contains(&ext.as_str()) {
                return None;
            }
            let md = e.metadata().ok()?;
            let mtime: u64 = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            Some(Photo { path: e.path().to_path_buf(), name, size: md.len(), mtime })
        })
        .collect();
    photos.sort_by(|a, b| a.path.cmp(&b.path));
    photos
}

// ---------- JPEG helpers ----------

/// Returns (width, height) if `d` starts with a baseline/progressive JPEG (not lossless raw data).
fn jpeg_dims(d: &[u8]) -> Option<(u32, u32)> {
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
                return Some((w, h));
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xDA => return None,
            _ => i += 2 + len,
        }
    }
    None
}

/// Orientation from a JPEG file's own EXIF block.
fn jpeg_orientation(d: &[u8]) -> u16 {
    let mut i: usize = 2;
    while i + 4 < d.len() && d[i] == 0xFF {
        let m: u8 = d[i + 1];
        let len: usize = u16::from_be_bytes([d[i + 2], d[i + 3]]) as usize;
        if m == 0xE1 && i + 10 < d.len() && &d[i + 4..i + 10] == b"Exif\0\0" {
            let end: usize = (i + 2 + len).min(d.len());
            return walk_tiff(&d[i + 10..end]).1;
        }
        if m == 0xDA {
            break;
        }
        i += 2 + len;
    }
    1
}

/// Prefix the JPEG with a minimal EXIF block so browsers display it upright.
pub fn with_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(jpeg.len() + 36);
    out.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xE1, 0x00, 34]);
    out.extend_from_slice(b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01");
    out.extend_from_slice(&[(orientation >> 8) as u8, orientation as u8, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(&jpeg[2..]);
    out
}

// ---------- TIFF-based raws (CR2, NEF, ARW) ----------

/// Walks all IFDs and SubIFDs; returns candidate (offset, length) byte ranges and the orientation.
fn walk_tiff(d: &[u8]) -> (Vec<(usize, usize)>, u16) {
    let mut cands: Vec<(usize, usize)> = Vec::new();
    let mut orientation: u16 = 0;
    if d.len() < 8 {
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
        if off == 0 || off + 2 > d.len() || !seen.insert(off) || seen.len() > 64 {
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
    (cands, if orientation == 0 { 1 } else { orientation })
}

/// Read up to `len` bytes at `off` (short at end of file).
fn read_at(f: &File, off: u64, len: usize) -> Result<Vec<u8>> {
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

const HEAD_BYTES: usize = 512 * 1024;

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

// ---------- CR3 (ISO BMFF). UNTESTED: no sample file was available. ----------

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn cr3_preview(f: &File) -> Result<Preview> {
    const PRVW_UUID: [u8; 16] =
        [0xea, 0xf4, 0x2b, 0x5e, 0x1c, 0x98, 0x4b, 0x88, 0xb9, 0xfb, 0xb7, 0xdc, 0x40, 0x6e, 0x4d, 0x16];
    let mut orientation: u16 = 1;
    let mut i: u64 = 0;
    for _ in 0..64 {
        let h: Vec<u8> = read_at(f, i, 32)?;
        if h.len() < 16 {
            break;
        }
        let mut size: u64 = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let typ: &[u8] = &h[4..8];
        let mut hdr: u64 = 8;
        if size == 1 {
            size = u64::from_be_bytes(h[8..16].try_into().unwrap());
            hdr = 16;
        }
        if size < hdr {
            break;
        }
        if typ == b"moov" {
            let body: Vec<u8> = read_at(f, i + hdr, (size - hdr).min(1 << 20) as usize)?;
            if let Some(p) = find(&body, b"CMT1") {
                orientation = walk_tiff(&body[p + 4..]).1;
            }
        } else if typ == b"uuid" && h.len() >= (hdr as usize + 16) && h[hdr as usize..hdr as usize + 16] == PRVW_UUID {
            let body: Vec<u8> = read_at(f, i + hdr, (size - hdr) as usize)?;
            let p: usize = find(&body, &[0xFF, 0xD8, 0xFF]).context("PRVW box has no JPEG")?;
            let jpeg: Vec<u8> = body[p..].to_vec();
            let (width, height) = jpeg_dims(&jpeg).context("PRVW JPEG unreadable")?;
            return Ok(Preview { jpeg, orientation, width, height });
        }
        i += size;
    }
    bail!("no PRVW preview box found in CR3")
}

pub fn extract_preview(path: &Path) -> Result<Preview> {
    // Positioned reads of just the header and the preview bytes (matters on network disks).
    let file: File = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let ext: String = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => {
            let d: Vec<u8> = std::fs::read(path)?;
            let (width, height) = jpeg_dims(&d).context("not a readable JPEG")?;
            let orientation: u16 = jpeg_orientation(&d);
            Ok(Preview { jpeg: d, orientation, width, height })
        }
        "cr3" => cr3_preview(&file),
        _ => tiff_preview(&file),
    }
}

// ---------- decoding and thumbnails ----------

/// Decode at the smallest JPEG scale whose long side is at least `min_long`, upright, as RGBA.
pub fn decode_rgba(jpeg: &[u8], min_long: u32, orientation: u16) -> Result<image::RgbaImage> {
    let mut dec: turbojpeg::Decompressor = turbojpeg::Decompressor::new()?;
    let header: turbojpeg::DecompressHeader = dec.read_header(jpeg)?;
    let long: usize = header.width.max(header.height);
    let mut factor: turbojpeg::ScalingFactor = turbojpeg::ScalingFactor::ONE;
    for (num, den) in [(1usize, 8usize), (1, 4), (3, 8), (1, 2), (5, 8), (3, 4), (7, 8)] {
        if long * num / den >= min_long as usize {
            factor = turbojpeg::ScalingFactor::new(num, den);
            break;
        }
    }
    dec.set_scaling_factor(factor)?;
    let scaled: turbojpeg::DecompressHeader = header.scaled(factor);
    let (w, h): (usize, usize) = (scaled.width, scaled.height);
    let mut pixels: Vec<u8> = vec![0u8; w * h * 4];
    dec.decompress(
        jpeg,
        turbojpeg::Image { pixels: pixels.as_mut_slice(), width: w, pitch: w * 4, height: h, format: turbojpeg::PixelFormat::RGBA },
    )?;
    let img: image::RgbaImage = image::RgbaImage::from_raw(w as u32, h as u32, pixels).context("bad RGBA buffer")?;
    Ok(match orientation {
        3 => image::imageops::rotate180(&img),
        6 => image::imageops::rotate90(&img),
        8 => image::imageops::rotate270(&img),
        _ => img,
    })
}

/// The preview scaled so its long side is at least `min_long`, upright, re-encoded as a JPEG.
/// This is what a web or remote front end should be sent instead of the whole embedded preview.
pub fn sized_preview(path: &Path, min_long: u32) -> Result<Vec<u8>> {
    let pv: Preview = extract_preview(path)?;
    let rgba: image::RgbaImage = decode_rgba(&pv.jpeg, min_long, pv.orientation)?;
    let (w, h): (usize, usize) = (rgba.width() as usize, rgba.height() as usize);
    let img = turbojpeg::Image { pixels: rgba.as_raw().as_slice(), width: w, pitch: w * 4, height: h, format: turbojpeg::PixelFormat::RGBA };
    Ok(turbojpeg::compress(img, 88, turbojpeg::Subsamp::Sub2x2)?.to_vec())
}

pub fn cache_dir() -> PathBuf {
    let home: String = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join("Library/Caches/cullinator-spike/thumbs")
}

pub fn thumb_path(photo: &Photo) -> PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    photo.path.hash(&mut h);
    photo.size.hash(&mut h);
    photo.mtime.hash(&mut h);
    cache_dir().join(format!("{:016x}.jpg", h.finish()))
}

/// Returns the cached upright thumbnail, creating it if needed.
pub fn ensure_thumb(photo: &Photo) -> Result<PathBuf> {
    let out: PathBuf = thumb_path(photo);
    if out.exists() {
        return Ok(out);
    }
    let pv: Preview = extract_preview(&photo.path)?;
    let rgba: image::RgbaImage = decode_rgba(&pv.jpeg, THUMB_LONG_SIDE, pv.orientation)?;
    let small: image::DynamicImage =
        image::DynamicImage::ImageRgba8(rgba).thumbnail(THUMB_LONG_SIDE, THUMB_LONG_SIDE);
    std::fs::create_dir_all(cache_dir())?;
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq: u64 = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp: PathBuf = out.with_extension(format!("tmp{}-{}", std::process::id(), seq));
    // Encode in memory: writing straight to the file costs one system call per few bytes.
    let mut buf: Vec<u8> = Vec::with_capacity(32 * 1024);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 82).encode_image(&small.to_rgb8())?;
    std::fs::write(&tmp, &buf)?;
    std::fs::rename(&tmp, &out)?;
    Ok(out)
}

/// Peak resident memory of this process in MB (macOS reports bytes).
pub fn peak_memory_mb() -> f64 {
    let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) };
    ru.ru_maxrss as f64 / (1024.0 * 1024.0)
}
