//! Star ratings in XMP sidecar files (`<name>.xmp` beside the photo), the form ON1 Photo RAW
//! and most editors read. An existing sidecar is edited in place textually so every other
//! field survives untouched.
use crate::edit::Rect;
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

const XMP_NS: &str = "http://ns.adobe.com/xap/1.0/";

pub fn sidecar_path(photo: &Path) -> PathBuf {
    photo.with_extension("xmp")
}

/// Byte range of the rating's digits, in attribute form (`xmp:Rating="3"`) or element form
/// (`<xmp:Rating>3</xmp:Rating>`).
fn rating_span(xmp: &str) -> Option<(usize, usize)> {
    if let Some(p) = xmp.find("xmp:Rating=") {
        let q_at: usize = p + "xmp:Rating=".len();
        let quote: char = xmp[q_at..].chars().next()?;
        if quote == '"' || quote == '\'' {
            let start: usize = q_at + 1;
            let end: usize = start + xmp[start..].find(quote)?;
            return Some((start, end));
        }
    }
    if let Some(p) = xmp.find("<xmp:Rating>") {
        let start: usize = p + "<xmp:Rating>".len();
        let end: usize = start + xmp[start..].find("</xmp:Rating>")?;
        return Some((start, end));
    }
    None
}

pub fn read_rating(xmp: &str) -> Option<u8> {
    let (a, b) = rating_span(xmp)?;
    let v: i32 = xmp[a..b].trim().parse().ok()?;
    Some(v.clamp(0, 5) as u8)
}

/// Capture time recorded in the sidecar (`exif:DateTimeOriginal`), as `YYYY-MM-DDTHH:MM:SS`.
/// An editor's time correction lives here, so it takes precedence over the camera's own value.
pub fn read_captured(xmp: &str) -> Option<String> {
    let p: usize = xmp.find("exif:DateTimeOriginal=")? + "exif:DateTimeOriginal=".len();
    let quote: char = xmp[p..].chars().next()?;
    let value: &str = xmp[p + 1..].split(quote).next()?;
    let b: &[u8] = value.as_bytes();
    if b.len() >= 19 && b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':' && b[16] == b':' {
        Some(value[..19].to_string())
    } else {
        None
    }
}

pub fn read_rating_file(photo: &Path) -> Option<u8> {
    read_rating(&std::fs::read_to_string(sidecar_path(photo)).ok()?)
}

fn new_sidecar(rating: u8, ext: &str) -> String {
    format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Cullinator\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  <rdf:Description rdf:about=\"\"\n    xmlns:xmp=\"{XMP_NS}\"\n    xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\"\n   xmp:Rating=\"{rating}\"\n   photoshop:SidecarForExtension=\"{ext}\"/>\n </rdf:RDF>\n</x:xmpmeta>\n"
    )
}

/// The sidecar text with its rating set to `rating`. Only the rating changes.
pub fn merge_rating(existing: Option<&str>, rating: u8, ext: &str) -> Result<String> {
    let rating: u8 = rating.min(5);
    let Some(xmp) = existing else { return Ok(new_sidecar(rating, ext)) };
    if let Some((a, b)) = rating_span(xmp) {
        return Ok(format!("{}{}{}", &xmp[..a], rating, &xmp[b..]));
    }
    // No rating yet: add it as an attribute on the first description block.
    let Some(p) = xmp.find("<rdf:Description") else { bail!("sidecar has no rdf:Description block; left untouched") };
    let insert_at: usize = p + "<rdf:Description".len();
    let ns: String = if xmp.contains("xmlns:xmp=") { String::new() } else { format!(" xmlns:xmp=\"{XMP_NS}\"") };
    Ok(format!("{}{} xmp:Rating=\"{}\"{}", &xmp[..insert_at], ns, rating, &xmp[insert_at..]))
}

/// Import-time fields written to a sidecar. Empty or absent fields are left as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields {
    /// Capture time, `YYYY-MM-DDTHH:MM:SS`.
    pub captured: Option<String>,
    pub creator: Option<String>,
    pub rights: Option<String>,
    pub description: Option<String>,
    pub keywords: Vec<String>,
}

impl Fields {
    pub fn is_empty(&self) -> bool {
        self.captured.is_none() && self.creator.is_none() && self.rights.is_none() && self.description.is_none() && self.keywords.is_empty()
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unesc(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

/// Replace the inner text of `<name>..</name>` or the value of attribute `name="..."`, returning
/// whether it was found.
fn replace_simple(xmp: &mut String, name: &str, value: &str) -> bool {
    let attr: String = format!("{name}=\"");
    if let Some(p) = xmp.find(&attr) {
        let start: usize = p + attr.len();
        if let Some(len) = xmp[start..].find('"') {
            xmp.replace_range(start..start + len, &esc(value));
            return true;
        }
    }
    let open: String = format!("<{name}>");
    if let Some(p) = xmp.find(&open) {
        let start: usize = p + open.len();
        if let Some(len) = xmp[start..].find(&format!("</{name}>")) {
            xmp.replace_range(start..start + len, &esc(value));
            return true;
        }
    }
    false
}

/// Byte range of a whole `<name ...>...</name>` element.
fn element_span(xmp: &str, name: &str) -> Option<(usize, usize)> {
    let start: usize = xmp.find(&format!("<{name}>")).or_else(|| xmp.find(&format!("<{name} ")))?;
    let close: String = format!("</{name}>");
    let end: usize = start + xmp[start..].find(&close)? + close.len();
    Some((start, end))
}

fn list_items(element: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest: &str = element;
    while let Some(p) = rest.find("<rdf:li") {
        let Some(gt) = rest[p..].find('>') else { break };
        let from: usize = p + gt + 1;
        let Some(end) = rest[from..].find("</rdf:li>") else { break };
        out.push(unesc(&rest[from..from + end]));
        rest = &rest[from + end..];
    }
    out
}

fn container(name: &str, kind: &str, items: &[String]) -> String {
    let lang: &str = if kind == "Alt" { " xml:lang=\"x-default\"" } else { "" };
    let li: String = items.iter().map(|i| format!("<rdf:li{lang}>{}</rdf:li>", esc(i))).collect();
    format!("<{name}><rdf:{kind}>{li}</rdf:{kind}></{name}>")
}

/// The sidecar text with `f` merged in. Everything else in the file is kept byte for byte.
/// An existing file that is not XMP is an error and must be left alone by the caller.
pub fn merge_fields(existing: Option<&str>, f: &Fields, ext: &str) -> Result<String> {
    let mut x: String = match existing {
        Some(t) => t.to_string(),
        None => new_sidecar(0, ext),
    };
    let Some(p) = x.find("<rdf:Description") else { bail!("sidecar has no rdf:Description block; left untouched") };
    // Declare the namespaces we use.
    let mut decl: String = String::new();
    for (prefix, uri) in [("exif", "http://ns.adobe.com/exif/1.0/"), ("photoshop", "http://ns.adobe.com/photoshop/1.0/"), ("dc", "http://purl.org/dc/elements/1.1/")] {
        if !x.contains(&format!("xmlns:{prefix}=")) {
            decl.push_str(&format!(" xmlns:{prefix}=\"{uri}\""));
        }
    }
    if !decl.is_empty() {
        let at: usize = p + "<rdf:Description".len();
        x.insert_str(at, &decl);
    }
    if let Some(t) = &f.captured {
        let attrs_of_tag = |x: &str| x.find("<rdf:Description").map(|p| p + "<rdf:Description".len());
        for name in ["exif:DateTimeOriginal", "photoshop:DateCreated"] {
            if !replace_simple(&mut x, name, t) {
                let at: usize = attrs_of_tag(&x).ok_or_else(|| anyhow::anyhow!("sidecar has no rdf:Description block"))?;
                x.insert_str(at, &format!(" {name}=\"{}\"", esc(t)));
            }
        }
    }
    let mut nested: Vec<(&str, &str, Vec<String>)> = Vec::new();
    if let Some(v) = &f.creator { nested.push(("dc:creator", "Seq", vec![v.clone()])); }
    if let Some(v) = &f.rights { nested.push(("dc:rights", "Alt", vec![v.clone()])); }
    if let Some(v) = &f.description { nested.push(("dc:description", "Alt", vec![v.clone()])); }
    if !f.keywords.is_empty() {
        let mut items: Vec<String> = element_span(&x, "dc:subject").map(|(a, b)| list_items(&x[a..b])).unwrap_or_default();
        for k in &f.keywords {
            if !items.contains(k) { items.push(k.clone()); }
        }
        nested.push(("dc:subject", "Bag", items));
    }
    for (name, kind, items) in nested {
        let element: String = container(name, kind, &items);
        if let Some((a, b)) = element_span(&x, name) {
            x.replace_range(a..b, &element);
        } else if let Some(end) = x.find("</rdf:Description>") {
            x.insert_str(end, &format!("   {element}\n  "));
        } else {
            // A self-closing description: open it up.
            let p: usize = x.find("<rdf:Description").unwrap_or(0);
            let close: usize = p + x[p..].find("/>").ok_or_else(|| anyhow::anyhow!("sidecar description is not closed"))?;
            x.replace_range(close..close + 2, &format!(">\n   {element}\n  </rdf:Description>"));
        }
    }
    Ok(x)
}

/// Write the rating for `photo` into its sidecar, creating it if needed. Atomic.
pub fn write_rating(photo: &Path, rating: u8) -> Result<()> {
    let side: PathBuf = sidecar_path(photo);
    let existing: Option<String> = match std::fs::read_to_string(&side) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("read {}", side.display())),
    };
    let ext: String = crate::preview::extension(photo);
    let merged: String = merge_rating(existing.as_deref(), rating, &ext)?;
    if existing.as_deref() == Some(merged.as_str()) {
        return Ok(());
    }
    let tmp: PathBuf = side.with_extension(format!("xmp.tmp{}", std::process::id()));
    std::fs::write(&tmp, merged)?;
    std::fs::rename(&tmp, &side).with_context(|| format!("write {}", side.display()))?;
    Ok(())
}

/// The edit fields handed to downstream editors in standard XMP (see the quick-edits design).
/// `None` means "not set by Cullinator": merging removes that field if present.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Handoff {
    /// `tiff:Orientation`, written only when the photo was turned in Cullinator.
    pub orientation: Option<u16>,
    /// `crs:CropLeft/Top/Right/Bottom` with `crs:HasCrop`, in the sidecar's frame.
    pub crop: Option<Rect>,
    /// `crs:CropAngle`.
    pub angle: Option<f32>,
    /// `crs:Exposure2012`.
    pub exposure: Option<f32>,
    /// Not written: the camera's own orientation, put back when a turn is undone.
    pub camera_orientation: u16,
}

impl Handoff {
    fn writes_anything(&self) -> bool {
        self.orientation.is_some() || self.crop.is_some() || self.angle.is_some() || self.exposure.is_some()
    }
}

const CROP_FIELDS: [&str; 6] = ["crs:HasCrop", "crs:CropLeft", "crs:CropTop", "crs:CropRight", "crs:CropBottom", "crs:CropAngle"];

/// Value of attribute `name="..."` or element `<name>...</name>`.
fn get_simple(xmp: &str, name: &str) -> Option<String> {
    let attr: String = format!("{name}=\"");
    if let Some(p) = xmp.find(&attr) {
        let start: usize = p + attr.len();
        return Some(unesc(&xmp[start..start + xmp[start..].find('"')?]));
    }
    let open: String = format!("<{name}>");
    let p: usize = xmp.find(&open)?;
    let start: usize = p + open.len();
    Some(unesc(&xmp[start..start + xmp[start..].find(&format!("</{name}>"))?]))
}

/// Remove attribute `name="..."` (with the space before it) or element `<name>...</name>`
/// (with its line's leading space).
fn remove_simple(xmp: &mut String, name: &str) {
    let attr: String = format!("{name}=\"");
    if let Some(p) = xmp.find(&attr) {
        if let Some(len) = xmp[p + attr.len()..].find('"') {
            let end: usize = p + attr.len() + len + 1;
            let start: usize = xmp[..p].trim_end_matches([' ', '\t', '\n', '\r']).len();
            xmp.replace_range(start..end, "");
            return;
        }
    }
    let open: String = format!("<{name}>");
    if let Some(p) = xmp.find(&open) {
        let close: String = format!("</{name}>");
        if let Some(len) = xmp[p..].find(&close) {
            let end: usize = p + len + close.len();
            let start: usize = xmp[..p].trim_end_matches([' ', '\t']).len();
            xmp.replace_range(start..end, "");
            // Drop the line it leaves empty.
            if xmp[start..].starts_with('\n') && xmp[..start].ends_with('\n') {
                xmp.replace_range(start..start + 1, "");
            }
        }
    }
}

/// Set `name` to `value`, replacing it where it is or adding it as an attribute.
fn set_simple(xmp: &mut String, name: &str, value: &str) -> Result<()> {
    if replace_simple(xmp, name, value) {
        return Ok(());
    }
    let p: usize = xmp.find("<rdf:Description").ok_or_else(|| anyhow::anyhow!("sidecar has no rdf:Description block"))? + "<rdf:Description".len();
    xmp.insert_str(p, &format!("\n   {name}=\"{}\"", esc(value)));
    Ok(())
}

fn num(v: Option<String>) -> Option<f32> {
    v?.trim().trim_start_matches('+').parse::<f32>().ok().filter(|f| f.is_finite())
}

pub fn read_handoff(xmp: &str) -> Handoff {
    if !xmp.contains("<rdf:Description") {
        return Handoff::default();
    }
    let has_crop: bool = get_simple(xmp, "crs:HasCrop").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false);
    let crop: Option<Rect> = if has_crop {
        match (num(get_simple(xmp, "crs:CropLeft")), num(get_simple(xmp, "crs:CropTop")), num(get_simple(xmp, "crs:CropRight")), num(get_simple(xmp, "crs:CropBottom"))) {
            (Some(left), Some(top), Some(right), Some(bottom)) => Some(Rect { left, top, right, bottom }),
            _ => None,
        }
    } else {
        None
    };
    Handoff {
        orientation: get_simple(xmp, "tiff:Orientation").and_then(|v| v.trim().parse::<u16>().ok()),
        crop,
        angle: if has_crop { num(get_simple(xmp, "crs:CropAngle")) } else { None },
        exposure: num(get_simple(xmp, "crs:Exposure2012")),
        camera_orientation: 0,
    }
}

/// The sidecar with Cullinator's change from `before` to `h` merged in. A group of fields
/// (orientation; crop with angle; exposure) is touched only when Cullinator's own value for it
/// changed, so another editor's settings, including values in those same fields, are kept byte
/// for byte by any edit that does not change them.
pub fn merge_handoff(existing: Option<&str>, before: &Handoff, h: &Handoff, ext: &str) -> Result<String> {
    let mut x: String = match existing {
        Some(t) => t.to_string(),
        None => new_sidecar(0, ext),
    };
    let Some(p) = x.find("<rdf:Description") else { bail!("sidecar has no rdf:Description block; left untouched") };
    let turn_changed: bool = before.orientation != h.orientation;
    let crop_changed: bool = before.crop != h.crop || before.angle != h.angle;
    let exposure_changed: bool = before.exposure != h.exposure;
    if (turn_changed && h.orientation.is_some()) || (crop_changed && (h.crop.is_some() || h.angle.is_some())) || (exposure_changed && h.exposure.is_some()) {
        let mut decl: String = String::new();
        for (prefix, uri) in [("crs", "http://ns.adobe.com/camera-raw-settings/1.0/"), ("tiff", "http://ns.adobe.com/tiff/1.0/")] {
            if !x.contains(&format!("xmlns:{prefix}=")) {
                decl.push_str(&format!(" xmlns:{prefix}=\"{uri}\""));
            }
        }
        x.insert_str(p + "<rdf:Description".len(), &decl);
    }
    match h.orientation {
        _ if !turn_changed => {}
        Some(o) => set_simple(&mut x, "tiff:Orientation", &o.to_string())?,
        None => {
            if get_simple(&x, "tiff:Orientation").is_some() {
                set_simple(&mut x, "tiff:Orientation", &h.camera_orientation.max(1).to_string())?;
            }
        }
    }
    if !crop_changed {
    } else if h.crop.is_some() || h.angle.is_some() {
        let c: Rect = h.crop.unwrap_or(Rect { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 });
        set_simple(&mut x, "crs:HasCrop", "True")?;
        set_simple(&mut x, "crs:CropLeft", &format!("{:.6}", c.left))?;
        set_simple(&mut x, "crs:CropTop", &format!("{:.6}", c.top))?;
        set_simple(&mut x, "crs:CropRight", &format!("{:.6}", c.right))?;
        set_simple(&mut x, "crs:CropBottom", &format!("{:.6}", c.bottom))?;
        set_simple(&mut x, "crs:CropAngle", &format!("{:.2}", h.angle.unwrap_or(0.0)))?;
    } else {
        for f in CROP_FIELDS {
            remove_simple(&mut x, f);
        }
    }
    match h.exposure {
        _ if !exposure_changed => {}
        Some(e) => set_simple(&mut x, "crs:Exposure2012", &format!("{e:+.2}"))?,
        None => remove_simple(&mut x, "crs:Exposure2012"),
    }
    Ok(x)
}

/// Merge Cullinator's change from `before` to `h` into `photo`'s sidecar. Atomic; nothing is
/// written when nothing changes, and no sidecar is created just to say "no edit".
pub fn write_handoff(photo: &Path, before: &Handoff, h: &Handoff) -> Result<()> {
    let side: PathBuf = sidecar_path(photo);
    let existing: Option<String> = match std::fs::read_to_string(&side) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("read {}", side.display())),
    };
    if existing.is_none() && !h.writes_anything() {
        return Ok(());
    }
    let merged: String = merge_handoff(existing.as_deref(), before, h, &crate::preview::extension(photo))?;
    if existing.as_deref() == Some(merged.as_str()) {
        return Ok(());
    }
    let tmp: PathBuf = side.with_extension(format!("xmp.tmp{}", std::process::id()));
    std::fs::write(&tmp, merged)?;
    std::fs::rename(&tmp, &side).with_context(|| format!("write {}", side.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON1: &str = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"XMP Core 7.0\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  <rdf:Description rdf:about=\"\"\n    xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\"\n    xmlns:onone=\"http://www.ononesoftware.com/vcb/1.0/\"\n   exif:ExposureTime=\"1/640\"\n   xmp:Rating=\"0\"\n   tiff:Model=\"NIKON D7100\"\n   onone:UserFlag=\"4\">\n   <dc:rights><rdf:Alt><rdf:li xml:lang=\"x-default\">Dan Cripe Photography</rdf:li></rdf:Alt></dc:rights>\n  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n";

    #[test]
    fn merge_keeps_other_fields() {
        let out: String = merge_rating(Some(ON1), 4, "nef").unwrap();
        assert_eq!(out, ON1.replace("xmp:Rating=\"0\"", "xmp:Rating=\"4\""));
        assert_eq!(read_rating(&out), Some(4));
    }

    #[test]
    fn adds_rating_and_namespace_when_missing() {
        let bare: &str = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF><rdf:Description rdf:about=\"\" tiff:Model=\"X\"/></rdf:RDF></x:xmpmeta>";
        let out: String = merge_rating(Some(bare), 3, "cr2").unwrap();
        assert!(out.contains("xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmp:Rating=\"3\""));
        assert!(out.contains("tiff:Model=\"X\""));
        assert_eq!(read_rating(&out), Some(3));
    }

    #[test]
    fn element_form_and_new_file() {
        let el: &str = "<rdf:Description><xmp:Rating>2</xmp:Rating></rdf:Description>";
        assert_eq!(read_rating(el), Some(2));
        assert_eq!(merge_rating(Some(el), 5, "nef").unwrap(), el.replace(">2<", ">5<"));
        let fresh: String = merge_rating(None, 1, "arw").unwrap();
        assert_eq!(read_rating(&fresh), Some(1));
        assert!(fresh.contains("SidecarForExtension=\"arw\""));
    }

    #[test]
    fn reads_corrected_capture_time() {
        assert_eq!(read_captured("exif:DateTimeOriginal=\"2025-09-03T17:35:32\""), Some("2025-09-03T17:35:32".into()));
        assert_eq!(read_captured("exif:DateTimeOriginal=\"2025-09-03T17:35:32.50+02:00\""), Some("2025-09-03T17:35:32".into()));
        assert_eq!(read_captured("exif:DateTimeOriginal=\"yesterday\""), None);
        assert_eq!(read_captured(ON1), None);
    }

    #[test]
    fn refuses_to_guess_on_unrecognised_sidecar() {
        assert!(merge_rating(Some("not xmp at all"), 3, "nef").is_err());
    }

    #[test]
    fn fields_merge_into_a_new_and_an_existing_sidecar() {
        let f: Fields = Fields { captured: Some("2025-09-03T17:35:32".into()), creator: Some("Dan".into()), rights: Some("(c) Dan & Co".into()), description: Some("Trip".into()), keywords: vec!["nz".into()] };
        let fresh: String = merge_fields(None, &f, "nef").unwrap();
        assert_eq!(read_captured(&fresh), Some("2025-09-03T17:35:32".into()));
        assert!(fresh.contains("(c) Dan &amp; Co") && fresh.contains("<dc:subject><rdf:Bag><rdf:li>nz</rdf:li>"));
        let merged: String = merge_fields(Some(ON1), &f, "nef").unwrap();
        assert!(merged.contains("onone:UserFlag=\"4\"") && merged.contains("tiff:Model=\"NIKON D7100\""));
        assert!(merged.contains("<dc:rights><rdf:Alt><rdf:li xml:lang=\"x-default\">(c) Dan &amp; Co</rdf:li>"));
        assert!(!merged.contains("Dan Cripe Photography"));
        assert_eq!(merged.matches("<dc:rights>").count(), 1);
        // Again: nothing doubles.
        let twice: String = merge_fields(Some(&merged), &f, "nef").unwrap();
        assert_eq!(twice, merged);
        assert_eq!(read_rating(&merged), Some(0));
        // Keywords add to the ones already there.
        let more: String = merge_fields(Some(&merged), &Fields { keywords: vec!["trip".into()], ..Fields::default() }, "nef").unwrap();
        assert!(more.contains("<rdf:li>nz</rdf:li><rdf:li>trip</rdf:li>"));
        assert!(merge_fields(Some("junk"), &f, "nef").is_err());
        let bare: String = merge_fields(Some("<rdf:RDF><rdf:Description rdf:about=\"\"/></rdf:RDF>"), &f, "nef").unwrap();
        assert!(bare.contains("</rdf:Description>") && bare.contains("dc:creator"));
    }

    #[test]
    fn write_creates_then_updates() {
        let dir = tempfile::tempdir().unwrap();
        let photo: PathBuf = dir.path().join("a.nef");
        write_rating(&photo, 2).unwrap();
        assert_eq!(read_rating_file(&photo), Some(2));
        write_rating(&photo, 5).unwrap();
        assert_eq!(read_rating_file(&photo), Some(5));
    }

    fn foreign() -> String {
        ON1.replace("   xmp:Rating=\"0\"", "   xmp:Rating=\"0\"\n   crs:ProcessVersion=\"15.4\"\n   crs:Contrast2012=\"+12\"\n   crs:Exposure2012=\"+0.30\"")
    }

    #[test]
    fn handoff_round_trips() {
        let h = Handoff { orientation: Some(6), crop: Some(Rect { left: 0.1, top: 0.2, right: 0.8, bottom: 0.9 }), angle: Some(-3.5), exposure: Some(0.5), camera_orientation: 1 };
        let x = merge_handoff(None, &Handoff::default(), &h, "NEF").unwrap();
        let back = read_handoff(&x);
        assert_eq!(back.orientation, Some(6));
        assert_eq!(back.angle, Some(-3.5));
        assert_eq!(back.exposure, Some(0.5));
        let c = back.crop.unwrap();
        assert!((c.left - 0.1).abs() < 1e-5 && (c.bottom - 0.9).abs() < 1e-5);
        assert!(x.contains("crs:HasCrop=\"True\"") && x.contains("crs:Exposure2012=\"+0.50\""), "{x}");
        assert!(x.contains("xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\"") && x.contains("xmlns:tiff="));
    }

    #[test]
    fn foreign_crs_settings_survive() {
        let h = Handoff { exposure: Some(0.5), camera_orientation: 1, ..Handoff::default() };
        let x = merge_handoff(Some(&foreign()), &Handoff::default(), &h, "NEF").unwrap();
        assert!(x.contains("crs:ProcessVersion=\"15.4\"") && x.contains("crs:Contrast2012=\"+12\""), "{x}");
        assert!(x.contains("crs:Exposure2012=\"+0.50\"") && !x.contains("+0.30"));
        assert!(x.contains("onone:UserFlag=\"4\"") && x.contains("xmp:Rating=\"0\""));
        assert!(!x.contains("crs:HasCrop"), "no crop, no crop fields");
    }

    #[test]
    fn unrelated_edit_keeps_another_editors_fields() {
        // Another editor set exposure, a crop and a turn; Cullinator never wrote any of them.
        let theirs = foreign().replace("   crs:Exposure2012=\"+0.30\"", "   crs:Exposure2012=\"+0.30\"\n   crs:HasCrop=\"True\"\n   crs:CropLeft=\"0.1\"\n   crs:CropTop=\"0.1\"\n   crs:CropRight=\"0.9\"\n   crs:CropBottom=\"0.9\"\n   crs:CropAngle=\"1.5\"\n   tiff:Orientation=\"8\"");
        let none = Handoff { camera_orientation: 1, ..Handoff::default() };
        // A tone-only edit (nothing handed off) changes nothing.
        let x = merge_handoff(Some(&theirs), &none, &none, "NEF").unwrap();
        assert_eq!(x, theirs);
        // A turn changes only the orientation.
        let turned = merge_handoff(Some(&theirs), &none, &Handoff { orientation: Some(6), ..none.clone() }, "NEF").unwrap();
        let back = read_handoff(&turned);
        assert_eq!(back.orientation, Some(6));
        assert_eq!(back.exposure, Some(0.3), "{turned}");
        assert_eq!(back.angle, Some(1.5));
        assert!((back.crop.unwrap().left - 0.1).abs() < 1e-6);
        // Undoing our exposure, when theirs was there before, removes only what we wrote.
        let ours = merge_handoff(Some(&theirs), &none, &Handoff { exposure: Some(1.0), ..none.clone() }, "NEF").unwrap();
        let undone = merge_handoff(Some(&ours), &Handoff { exposure: Some(1.0), ..none.clone() }, &none, "NEF").unwrap();
        assert_eq!(read_handoff(&undone).orientation, Some(8), "orientation untouched");
        assert!(read_handoff(&undone).crop.is_some(), "their crop untouched");
    }

    #[test]
    fn reset_removes_only_ours() {
        let ours = Handoff { exposure: Some(0.5), crop: Some(Rect { left: 0.0, top: 0.0, right: 0.5, bottom: 0.5 }), angle: Some(2.0), camera_orientation: 1, ..Handoff::default() };
        let with = merge_handoff(Some(&foreign()), &Handoff::default(), &ours, "NEF").unwrap();
        let x = merge_handoff(Some(&with), &ours, &Handoff { camera_orientation: 1, ..Handoff::default() }, "NEF").unwrap();
        for gone in ["crs:Exposure2012", "crs:CropTop", "crs:CropLeft", "crs:CropBottom", "crs:CropRight", "crs:HasCrop", "crs:CropAngle"] {
            assert!(!x.contains(gone), "{gone} left in {x}");
        }
        assert!(x.contains("crs:ProcessVersion=\"15.4\"") && x.contains("crs:Contrast2012=\"+12\""));
        assert!(x.contains("<rdf:Description") && x.contains("</x:xmpmeta>"));
    }

    #[test]
    fn reset_puts_back_the_camera_orientation() {
        let turned = merge_handoff(None, &Handoff::default(), &Handoff { orientation: Some(8), camera_orientation: 6, ..Handoff::default() }, "NEF").unwrap();
        let x = merge_handoff(Some(&turned), &Handoff { orientation: Some(8), camera_orientation: 6, ..Handoff::default() }, &Handoff { camera_orientation: 6, ..Handoff::default() }, "NEF").unwrap();
        assert_eq!(read_handoff(&x).orientation, Some(6));
        let plain = merge_handoff(None, &Handoff::default(), &Handoff { exposure: Some(1.0), camera_orientation: 6, ..Handoff::default() }, "NEF").unwrap();
        assert!(!plain.contains("tiff:Orientation"), "orientation is only written when turned");
    }

    #[test]
    fn element_form_is_replaced() {
        let el = foreign().replace("   crs:Exposure2012=\"+0.30\"", "").replace("<dc:rights>", "<crs:Exposure2012>+1.00</crs:Exposure2012>\n   <dc:rights>");
        assert_eq!(read_handoff(&el).exposure, Some(1.0));
        let x = merge_handoff(Some(&el), &Handoff::default(), &Handoff { exposure: Some(-0.25), camera_orientation: 1, ..Handoff::default() }, "NEF").unwrap();
        assert_eq!(read_handoff(&x).exposure, Some(-0.25));
        assert_eq!(x.matches("Exposure2012").count(), 2, "one element, open and close: {x}");
        let gone = merge_handoff(Some(&el), &Handoff { exposure: Some(1.0), ..Handoff::default() }, &Handoff { camera_orientation: 1, ..Handoff::default() }, "NEF").unwrap();
        assert!(!gone.contains("Exposure2012"));
    }

    #[test]
    fn orientation_composes() {
        use crate::edit::{from_handoff, to_handoff, Edit};
        assert_eq!(to_handoff(&Edit { rotate: 90, ..Edit::default() }, 1).orientation, Some(6));
        assert_eq!(to_handoff(&Edit { rotate: 90, ..Edit::default() }, 6).orientation, Some(3));
        assert_eq!(to_handoff(&Edit { rotate: 270, ..Edit::default() }, 1).orientation, Some(8));
        assert_eq!(to_handoff(&Edit::default(), 6).orientation, None);
        assert_eq!(to_handoff(&Edit { exposure: 0.0, ..Edit::default() }, 1).exposure, None);
        assert_eq!(to_handoff(&Edit { exposure: 1.0, ..Edit::default() }, 1).exposure, Some(1.0));
        let h = Handoff { orientation: Some(3), angle: Some(2.0), exposure: Some(1.0), camera_orientation: 6, ..Handoff::default() };
        let e = from_handoff(&h, 6);
        assert_eq!((e.rotate, e.angle, e.exposure), (90, 2.0, 0.0), "exposure is not read in");
        assert_eq!(to_handoff(&Edit { rotate: 90, ..Edit::default() }, 2).orientation, None, "mirrored originals are not turned");
    }

    #[test]
    fn not_xmp_left_alone() {
        assert!(merge_handoff(Some("garbage"), &Handoff::default(), &Handoff { exposure: Some(1.0), ..Handoff::default() }, "NEF").is_err());
        assert_eq!(read_handoff("garbage"), Handoff::default());
    }

    #[test]
    fn write_handoff_creates_only_when_needed() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("a.nef");
        std::fs::write(&photo, b"raw").unwrap();
        write_handoff(&photo, &Handoff::default(), &Handoff { camera_orientation: 1, ..Handoff::default() }).unwrap();
        assert!(!sidecar_path(&photo).exists());
        write_handoff(&photo, &Handoff::default(), &Handoff { exposure: Some(1.0), camera_orientation: 1, ..Handoff::default() }).unwrap();
        assert_eq!(read_handoff(&std::fs::read_to_string(sidecar_path(&photo)).unwrap()).exposure, Some(1.0));
        assert_eq!(std::fs::read(&photo).unwrap(), b"raw");
    }

}
