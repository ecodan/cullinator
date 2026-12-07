//! JPEG decode at reduced scale, and the two things front ends are sent: thumbnails and
//! screen-sized previews. Both are produced here so a browser never receives a whole preview
//! unless it asks for full resolution.
use crate::edit::{max_upright, Edit};
use crate::preview::Preview;
use anyhow::{Context, Result};

pub const THUMB_LONG_SIDE: u32 = 480;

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

fn encode(img: &image::RgbaImage, quality: i32) -> Result<Vec<u8>> {
    let (w, h): (usize, usize) = (img.width() as usize, img.height() as usize);
    let view = turbojpeg::Image { pixels: img.as_raw().as_slice(), width: w, pitch: w * 4, height: h, format: turbojpeg::PixelFormat::RGBA };
    Ok(turbojpeg::compress(view, quality, turbojpeg::Subsamp::Sub2x2)?.to_vec())
}

/// Upright JPEG with its long side at least `min_long` (or the preview's own size if smaller).
pub fn sized_preview(pv: &Preview, min_long: u32) -> Result<Vec<u8>> {
    encode(&decode_rgba(&pv.jpeg, min_long, pv.orientation)?, 88)
}

/// Upright thumbnail JPEG, long side exactly `THUMB_LONG_SIDE` (or smaller for tiny previews).
pub fn thumbnail(pv: &Preview) -> Result<Vec<u8>> {
    let rgba: image::RgbaImage = decode_rgba(&pv.jpeg, THUMB_LONG_SIDE, pv.orientation)?;
    let small: image::RgbaImage = if rgba.width().max(rgba.height()) > THUMB_LONG_SIDE {
        image::DynamicImage::ImageRgba8(rgba).thumbnail(THUMB_LONG_SIDE, THUMB_LONG_SIDE).to_rgba8()
    } else {
        rgba
    };
    encode(&small, 80)
}

/// Rotate, straighten and crop an upright image, in that order (see `edit.rs`).
pub fn apply_geometry(img: image::RgbaImage, e: &Edit) -> image::RgbaImage {
    let mut img: image::RgbaImage = match e.rotate {
        90 => image::imageops::rotate90(&img),
        180 => image::imageops::rotate180(&img),
        270 => image::imageops::rotate270(&img),
        _ => img,
    };
    if e.angle != 0.0 {
        img = straighten(&img, e.angle);
    }
    if let Some(c) = e.crop {
        let (w, h): (f32, f32) = (img.width() as f32, img.height() as f32);
        let x: u32 = (c.left * w).round() as u32;
        let y: u32 = (c.top * h).round() as u32;
        let cw: u32 = (((c.right - c.left) * w).round() as u32).clamp(1, img.width().saturating_sub(x).max(1));
        let ch: u32 = (((c.bottom - c.top) * h).round() as u32).clamp(1, img.height().saturating_sub(y).max(1));
        img = image::imageops::crop_imm(&img, x.min(img.width() - 1), y.min(img.height() - 1), cw, ch).to_image();
    }
    img
}

/// Turn clockwise by `angle` degrees about the centre and keep the largest upright rectangle
/// with the image's proportions (bilinear sampling).
fn straighten(src: &image::RgbaImage, angle: f32) -> image::RgbaImage {
    let (sw, sh): (f32, f32) = (src.width() as f32, src.height() as f32);
    let (mw, mh): (f32, f32) = max_upright(sw, sh, angle);
    let (ow, oh): (u32, u32) = ((mw.floor() as u32).max(1), (mh.floor() as u32).max(1));
    let (sin, cos): (f32, f32) = angle.to_radians().sin_cos();
    let (scx, scy): (f32, f32) = (sw / 2.0, sh / 2.0);
    let (ocx, ocy): (f32, f32) = (ow as f32 / 2.0, oh as f32 / 2.0);
    let raw: &[u8] = src.as_raw();
    let stride: usize = src.width() as usize * 4;
    let mut out: image::RgbaImage = image::RgbaImage::new(ow, oh);
    for (ox, oy, px) in out.enumerate_pixels_mut() {
        let dx: f32 = ox as f32 + 0.5 - ocx;
        let dy: f32 = oy as f32 + 0.5 - ocy;
        // Inverse of a clockwise turn (y points down).
        let x: f32 = (dx * cos + dy * sin + scx - 0.5).clamp(0.0, sw - 1.0);
        let y: f32 = (-dx * sin + dy * cos + scy - 0.5).clamp(0.0, sh - 1.0);
        let (x0, y0): (usize, usize) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1): (usize, usize) = ((x0 + 1).min(src.width() as usize - 1), (y0 + 1).min(src.height() as usize - 1));
        let (fx, fy): (f32, f32) = (x - x0 as f32, y - y0 as f32);
        let at = |xx: usize, yy: usize, k: usize| raw[yy * stride + xx * 4 + k] as f32;
        for k in 0..4 {
            let top: f32 = at(x0, y0, k) * (1.0 - fx) + at(x1, y0, k) * fx;
            let bot: f32 = at(x0, y1, k) * (1.0 - fx) + at(x1, y1, k) * fx;
            px[k] = (top * (1.0 - fy) + bot * fy).round() as u8;
        }
    }
    out
}

/// How much of the upright image's long side survives the edit's straighten and crop (0..1].
fn kept_fraction(pv: &Preview, e: &Edit) -> f32 {
    let (w, h): (f32, f32) = (pv.width.max(1) as f32, pv.height.max(1) as f32);
    let s: f32 = max_upright(w, h, e.angle).0 / w;
    let c: f32 = e.crop.map(|c| (c.right - c.left).min(c.bottom - c.top)).unwrap_or(1.0);
    (s * c).clamp(0.05, 1.0)
}

/// Long side to ask of the source so that after `e`'s straighten and crop at least `min_long`
/// pixels are left (0 stays 0: everything). Generous for any straighten up to 45°.
pub fn source_long(e: &Edit, min_long: u32) -> u32 {
    if min_long == 0 {
        return 0;
    }
    let crop: f32 = e.crop.map(|c| (c.right - c.left).min(c.bottom - c.top)).unwrap_or(1.0);
    let turn: f32 = if e.angle != 0.0 { 0.5 } else { 1.0 };
    (min_long as f32 / (crop * turn).clamp(0.05, 1.0)).ceil().min(20000.0) as u32
}

/// Screen-sized JPEG of an edited photo drawn from its embedded preview (geometry only): long
/// side at least `min_long` where the preview has the pixels.
pub fn sized_edited(pv: &Preview, e: &Edit, min_long: u32) -> Result<Vec<u8>> {
    let need: u32 = (min_long as f32 / kept_fraction(pv, e)).ceil() as u32;
    encode(&apply_geometry(decode_rgba(&pv.jpeg, need, pv.orientation)?, e), 88)
}

/// Thumbnail of an edited photo (geometry only), long side `THUMB_LONG_SIDE`.
pub fn thumbnail_edited(pv: &Preview, e: &Edit) -> Result<Vec<u8>> {
    let need: u32 = (THUMB_LONG_SIDE as f32 / kept_fraction(pv, e)).ceil() as u32;
    let img: image::RgbaImage = apply_geometry(decode_rgba(&pv.jpeg, need, pv.orientation)?, e);
    let small: image::RgbaImage = if img.width().max(img.height()) > THUMB_LONG_SIDE {
        image::DynamicImage::ImageRgba8(img).thumbnail(THUMB_LONG_SIDE, THUMB_LONG_SIDE).to_rgba8()
    } else {
        img
    };
    encode(&small, 80)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Rect;

    fn halves(w: u32, h: u32) -> image::RgbaImage {
        image::RgbaImage::from_fn(w, h, |x, _| if x < w / 2 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 255]) })
    }

    #[test]
    fn rotate_swaps_dimensions() {
        let out = apply_geometry(halves(400, 200), &Edit { rotate: 90, ..Edit::default() });
        assert_eq!(out.dimensions(), (200, 400));
        // Clockwise: the left (red) half ends up on top.
        assert_eq!(out.get_pixel(100, 10)[0], 255);
        assert_eq!(apply_geometry(halves(400, 200), &Edit::default()).dimensions(), (400, 200));
    }

    #[test]
    fn crop_takes_the_region() {
        let out = apply_geometry(halves(400, 200), &Edit { crop: Some(Rect { left: 0.5, top: 0.0, right: 1.0, bottom: 1.0 }), ..Edit::default() });
        let (w, h) = out.dimensions();
        assert!((199..=201).contains(&w) && (199..=201).contains(&h), "{w}x{h}");
        assert!(out.pixels().all(|p| p[2] > 200 && p[0] < 60), "all blue");
    }

    #[test]
    fn angle_crops_inside() {
        let src = image::RgbaImage::from_pixel(400, 300, image::Rgba([200, 200, 200, 255]));
        let out = apply_geometry(src, &Edit { angle: 10.0, ..Edit::default() });
        let (mw, mh) = max_upright(400.0, 300.0, 10.0);
        assert!(out.width() as f32 <= mw + 1.0 && out.height() as f32 <= mh + 1.0);
        for (x, y) in [(0, 0), (out.width() - 1, 0), (0, out.height() - 1), (out.width() - 1, out.height() - 1)] {
            let p = out.get_pixel(x, y);
            assert!(p[3] == 255 && p[0] > 150, "corner {x},{y} is {p:?}");
        }
    }

    #[test]
    fn edited_cache_key_differs() {
        let p = std::path::Path::new("/x/a.nef");
        assert_ne!(crate::cache::thumb_path_edited(p, 1, 2, 7), crate::cache::thumb_path(p, 1, 2));
        assert_ne!(crate::cache::thumb_path_edited(p, 1, 2, 7), crate::cache::thumb_path_edited(p, 1, 2, 8));
    }

    #[test]
    fn sized_edited_keeps_enough_pixels_after_the_crop() {
        let rgba = halves(1600, 800);
        let jpeg = encode(&rgba, 90).unwrap();
        let pv = Preview { jpeg, orientation: 1, width: 1600, height: 800 };
        let e = Edit { crop: Some(Rect { left: 0.0, top: 0.0, right: 0.5, bottom: 1.0 }), ..Edit::default() };
        let out = decode_rgba(&sized_edited(&pv, &e, 400).unwrap(), u32::MAX, 1).unwrap();
        assert!(out.width().max(out.height()) >= 400, "{:?}", out.dimensions());
        let t = decode_rgba(&thumbnail_edited(&pv, &Edit { rotate: 90, ..Edit::default() }).unwrap(), u32::MAX, 1).unwrap();
        assert_eq!(t.dimensions(), (THUMB_LONG_SIDE / 2, THUMB_LONG_SIDE));
    }
}
