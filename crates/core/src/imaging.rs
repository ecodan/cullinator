//! JPEG decode at reduced scale, and the two things front ends are sent: thumbnails and
//! screen-sized previews. Both are produced here so a browser never receives a whole preview
//! unless it asks for full resolution.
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
