//! When, and with what, a file was made: for raw, JPEG, TIFF, HEIC and video. Best effort; a file
//! that says nothing falls back to its modification time and the result says so.
use crate::exif;
use crate::model::Meta;
use crate::preview::{extension, find, read_at};
use crate::xmp;
use std::fs::File;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaInfo {
    /// `YYYY-MM-DDTHH:MM:SS`, camera local time where the file records it.
    pub captured: String,
    pub subsec_ms: u16,
    pub make: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
    /// True when no capture time could be read and the modification time was used.
    pub from_mtime: bool,
}

pub fn is_video(ext: &str) -> bool {
    matches!(ext, "mov" | "mp4" | "m4v" | "mts" | "m2ts" | "avi")
}

fn heic_meta(path: &Path) -> Meta {
    let mut meta: Meta = Meta::default();
    if let Ok(f) = File::open(path) {
        if let Ok(head) = read_at(&f, 0, 4 << 20) {
            // The EXIF item is "Exif\0\0" and then a TIFF block.
            if let Some(p) = find(&head, b"Exif\0\0") {
                exif::from_tiff_block(&head[p + 6..], &mut meta);
            }
        }
    }
    meta
}

/// 1904-based QuickTime seconds to `YYYY-MM-DDTHH:MM:SS` (UTC).
fn quicktime_time(secs: u64) -> Option<String> {
    const EPOCH_OFFSET: u64 = 2_082_844_800;
    let unix: i64 = secs.checked_sub(EPOCH_OFFSET)? as i64;
    Some(format_epoch(unix))
}

/// Time of a movie: Apple's local creation date when present, else the header's UTC time.
fn video_time(path: &Path) -> Option<String> {
    let f: File = File::open(path).ok()?;
    let boxes = crate::preview::bmff_boxes(&f).ok()?;
    for (typ, off, len, _) in boxes {
        if &typ != b"moov" {
            continue;
        }
        let body: Vec<u8> = read_at(&f, off, len.min(4 << 20) as usize).ok()?;
        if let Some(p) = find(&body, b"com.apple.quicktime.creationdate") {
            let tail: &[u8] = &body[p..(p + 200).min(body.len())];
            if let Some(t) = find_iso(tail) {
                return Some(t);
            }
        }
        let p: usize = find(&body, b"mvhd")?;
        let v: &[u8] = body.get(p + 4..)?;
        let secs: u64 = if *v.first()? == 1 { u64::from_be_bytes(v.get(4..12)?.try_into().ok()?) } else { u32::from_be_bytes(v.get(4..8)?.try_into().ok()?) as u64 };
        if secs == 0 {
            return None;
        }
        return quicktime_time(secs).filter(|t| t.as_str() >= "1990");
    }
    None
}

/// First `YYYY-MM-DDTHH:MM:SS` in `b`.
fn find_iso(b: &[u8]) -> Option<String> {
    b.windows(19).find_map(|w| {
        let ok: bool = w[4] == b'-' && w[7] == b'-' && w[10] == b'T' && w[13] == b':' && w[16] == b':' && w.iter().enumerate().all(|(i, c)| matches!(i, 4 | 7 | 10 | 13 | 16) || c.is_ascii_digit());
        ok.then(|| String::from_utf8_lossy(w).into_owned())
    })
}

pub fn format_epoch(unix: i64) -> String {
    let days: i64 = unix.div_euclid(86_400);
    let rem: i64 = unix.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, (rem % 3600) / 60, rem % 60)
}

/// `YYYY-MM-DDTHH:MM:SS` as seconds since 1970 (no time zone applied).
pub fn parse_naive(s: &str) -> Option<i64> {
    let b: &[u8] = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y: i64 = if m <= 2 { y - 1 } else { y };
    let era: i64 = y.div_euclid(400);
    let yoe: i64 = y - era * 400;
    let doy: i64 = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe: i64 = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z: i64 = z + 719_468;
    let era: i64 = z.div_euclid(146_097);
    let doe: i64 = z - era * 146_097;
    let yoe: i64 = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y: i64 = yoe + era * 400;
    let doy: i64 = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp: i64 = (5 * doy + 2) / 153;
    let d: i64 = doy - (153 * mp + 2) / 5 + 1;
    let m: i64 = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Add `seconds` to a capture time. A string that is not a time is returned unchanged.
pub fn shift(captured: &str, seconds: i64) -> String {
    match parse_naive(captured) {
        Some(t) => format_epoch(t + seconds),
        None => captured.to_string(),
    }
}

/// What the file says about itself. `sidecar` is the text of an `.xmp` beside it: an editor's
/// time correction there beats the camera's.
pub fn read(path: &Path, sidecar: Option<&str>) -> MediaInfo {
    let ext: String = extension(path);
    let mut info: MediaInfo = MediaInfo::default();
    let mut captured: Option<String>;
    if is_video(&ext) {
        captured = video_time(path);
    } else {
        let meta: Meta = if matches!(ext.as_str(), "heic" | "heif") { heic_meta(path) } else if matches!(ext.as_str(), "png") { Meta::default() } else { exif::read_exif(path) };
        info.make = meta.make;
        info.model = meta.model;
        info.serial = meta.serial;
        info.subsec_ms = meta.subsec.unwrap_or(0);
        captured = meta.captured;
    }
    if let Some(t) = sidecar.and_then(xmp::read_captured) {
        captured = Some(t);
    }
    match captured {
        Some(t) => info.captured = t,
        None => {
            info.from_mtime = true;
            let mtime: i64 = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
            // File times are UTC seconds; show them in local time like the camera would.
            info.captured = format_epoch(mtime + local_offset(mtime));
        }
    }
    info
}

/// Seconds east of UTC at `unix` for this computer's time zone.
fn local_offset(unix: i64) -> i64 {
    let t: libc::time_t = unix as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return 0;
    }
    tm.tm_gmtoff as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_round_trip_and_shift() {
        assert_eq!(parse_naive("2025-09-01T14:51:46").map(format_epoch).as_deref(), Some("2025-09-01T14:51:46"));
        assert_eq!(shift("2025-12-31T23:59:30", 45), "2026-01-01T00:00:15");
        assert_eq!(shift("2024-03-01T00:00:00", -1), "2024-02-29T23:59:59");
        assert_eq!(shift("nonsense", 5), "nonsense");
    }
}
