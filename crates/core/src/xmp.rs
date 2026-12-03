//! Star ratings in XMP sidecar files (`<name>.xmp` beside the photo), the form ON1 Photo RAW
//! and most editors read. An existing sidecar is edited in place textually so every other
//! field survives untouched.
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
}
