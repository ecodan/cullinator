//! Serving a video file (a Live Photo's motion) to a front end in pieces. WebKit's video player
//! asks for byte ranges and won't play from a server that ignores them.
use crate::formats;
use anyhow::{bail, Context, Result};
use std::fs::File;
use std::path::Path;

/// Most bytes sent in one reply; the player asks again for the rest.
const MAX_PIECE: u64 = 8 << 20;

#[derive(Debug)]
pub struct Clip {
    pub body: Vec<u8>,
    /// Offset of `body` in the file.
    pub start: u64,
    /// Size of the whole file.
    pub total: u64,
    /// True when `body` is not the whole file: answer 206 with `content_range()`.
    pub partial: bool,
    /// False when the range asked for lies outside the file: answer 416 with `content_range()`.
    pub satisfiable: bool,
    pub content_type: &'static str,
}

impl Clip {
    /// The `Content-Range` header value for a partial reply.
    pub fn content_range(&self) -> String {
        if !self.satisfiable {
            return unsatisfiable(self.total);
        }
        let end: u64 = (self.start + self.body.len() as u64).saturating_sub(1);
        format!("bytes {}-{}/{}", self.start, end, self.total)
    }
}

fn unsatisfiable(total: u64) -> String {
    format!("bytes */{total}")
}

/// (start, end inclusive) of an HTTP `Range` header (`bytes=a-b`, `bytes=a-`, `bytes=-n`) for a
/// file of `total` bytes. `None` for no range or one this doesn't understand (send it all); an
/// error for a range outside the file.
fn parse_range(header: Option<&str>, total: u64) -> Result<Option<(u64, u64)>> {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else { return Ok(None) };
    // Several ranges at once are not used by video players; serve the first.
    let first: &str = spec.split(',').next().unwrap_or("").trim();
    let Some((a, b)) = first.split_once('-') else { return Ok(None) };
    let (start, end): (u64, u64) = match (a.trim().parse::<u64>().ok(), b.trim().parse::<u64>().ok()) {
        (Some(s), Some(e)) => (s, e.min(total.saturating_sub(1))),
        (Some(s), None) => (s, total.saturating_sub(1)),
        (None, Some(n)) if n > 0 => (total.saturating_sub(n), total.saturating_sub(1)),
        (None, Some(_)) => bail!("range {first} asks for nothing"),
        _ => return Ok(None),
    };
    if start >= total || start > end {
        bail!("range {first} is outside the clip ({total} bytes)");
    }
    Ok(Some((start, end)))
}

/// The bytes of `path` that `range` (an HTTP `Range` header value) asks for.
pub fn read(path: &Path, range: Option<&str>) -> Result<Clip> {
    let file: File = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let total: u64 = file.metadata()?.len();
    let ext: String = crate::preview::extension(path);
    let content_type: &'static str = formats::video_mime(&ext);
    let Ok(asked) = parse_range(range, total) else {
        return Ok(Clip { body: Vec::new(), start: 0, total, partial: false, satisfiable: false, content_type });
    };
    let (start, mut end): (u64, u64) = asked.unwrap_or((0, total.saturating_sub(1)));
    // Only a ranged request is answered in pieces; without one the whole file must come.
    if asked.is_some() {
        end = end.min(start + MAX_PIECE - 1);
    }
    let len: usize = if total == 0 { 0 } else { (end - start + 1) as usize };
    let body: Vec<u8> = crate::preview::read_at(&file, start, len)?;
    let partial: bool = asked.is_some();
    Ok(Clip { body, start, total, partial, satisfiable: true, content_type })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range(None, 100).unwrap(), None);
        assert_eq!(parse_range(Some("bytes=0-9"), 100).unwrap(), Some((0, 9)));
        assert_eq!(parse_range(Some("bytes=90-"), 100).unwrap(), Some((90, 99)));
        assert_eq!(parse_range(Some("bytes=-10"), 100).unwrap(), Some((90, 99)));
        assert_eq!(parse_range(Some("bytes=50-500"), 100).unwrap(), Some((50, 99)));
        assert_eq!(parse_range(Some("bytes=0-1, 5-6"), 100).unwrap(), Some((0, 1)));
        assert_eq!(parse_range(Some("items=0-1"), 100).unwrap(), None);
        assert!(parse_range(Some("bytes=100-"), 100).is_err());
        assert!(parse_range(Some("bytes=9-3"), 100).is_err());
        assert!(parse_range(Some("bytes=-0"), 100).is_err(), "an empty suffix asks for nothing");
    }

    #[test]
    fn a_request_for_the_first_two_bytes_gets_two_bytes() {
        // Safari's first probe.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.MOV");
        std::fs::write(&p, b"0123456789").unwrap();
        let c: Clip = read(&p, Some("bytes=0-1")).unwrap();
        assert_eq!((c.body.as_slice(), c.partial, c.content_range().as_str(), c.content_type), (&b"01"[..], true, "bytes 0-1/10", "video/quicktime"));
        let all: Clip = read(&p, None).unwrap();
        assert_eq!((all.body.len(), all.partial), (10, false));
    }

    #[test]
    fn without_a_range_the_whole_file_comes_even_when_large() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("big.mov");
        std::fs::write(&p, vec![7u8; (MAX_PIECE + 10) as usize]).unwrap();
        let all: Clip = read(&p, None).unwrap();
        assert_eq!((all.body.len() as u64, all.partial), (MAX_PIECE + 10, false));
        let piece: Clip = read(&p, Some("bytes=0-")).unwrap();
        assert_eq!((piece.body.len() as u64, piece.partial), (MAX_PIECE, true));
    }

    #[test]
    fn unsatisfiable_reply_header() {
        assert_eq!(unsatisfiable(10), "bytes */10");
    }
}
