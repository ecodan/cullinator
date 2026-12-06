//! A photo's quick edit: rotate, straighten, crop and a few tone controls. Pure data and
//! geometry; drawing lives in `imaging.rs` (geometry) and the develop helper (tone).

use serde::{Deserialize, Deserializer, Serialize};

/// Normalised rectangle, 0..1, in the frame the user sees: after rotate and straighten, within
/// the largest upright rectangle of the straightened image (`max_upright`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// One photo's edit. All defaults means "not edited". Temperature and tint are offsets from the
/// camera's as-shot values.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edit {
    /// Clockwise quarter turns on top of the camera's orientation: 0, 90, 180 or 270.
    pub rotate: u16,
    /// Straighten, degrees, −45..45.
    pub angle: f32,
    pub crop: Option<Rect>,
    /// Crop aspect constraint for the UI ("" = free).
    pub aspect: String,
    pub exposure: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub temperature: f32,
    pub tint: f32,
}

impl Edit {
    pub fn is_default(&self) -> bool {
        self.rotate == 0 && self.angle == 0.0 && self.crop.is_none() && !self.has_tone()
    }

    /// Any change that needs the raw developed (not just geometry on the embedded preview).
    pub fn has_tone(&self) -> bool {
        [self.exposure, self.highlights, self.shadows, self.temperature, self.tint].iter().any(|v| *v != 0.0)
    }

    /// Every field inside its range. A crop that is empty becomes none, as does one that is the
    /// whole frame.
    pub fn clamped(mut self) -> Edit {
        self.rotate = if self.rotate % 90 == 0 { self.rotate % 360 } else { 0 };
        self.angle = fin(self.angle).clamp(-45.0, 45.0);
        self.exposure = ((fin(self.exposure).clamp(-4.0, 4.0) / 0.05).round() * 0.05 * 100.0).round() / 100.0;
        self.highlights = fin(self.highlights).clamp(-100.0, 100.0);
        self.shadows = fin(self.shadows).clamp(-100.0, 100.0);
        self.temperature = fin(self.temperature).clamp(-3000.0, 3000.0);
        self.tint = fin(self.tint).clamp(-150.0, 150.0);
        self.crop = self.crop.and_then(|c| {
            let c = Rect { left: fin(c.left).clamp(0.0, 1.0), top: fin(c.top).clamp(0.0, 1.0), right: fin(c.right).clamp(0.0, 1.0), bottom: fin(c.bottom).clamp(0.0, 1.0) };
            let empty: bool = c.right - c.left < 0.001 || c.bottom - c.top < 0.001;
            let whole: bool = c.left <= 0.0005 && c.top <= 0.0005 && c.right >= 0.9995 && c.bottom >= 0.9995;
            (!empty && !whole).then_some(c)
        });
        self
    }

    /// Stable hash of the edit, for cache keys.
    pub fn key(&self) -> u64 {
        let json: String = serde_json::to_string(self).unwrap_or_default();
        crate::paths::stable_hash(&[json.as_bytes()])
    }

    /// Turn by `quarter_turns_cw` (negative is anticlockwise); the crop turns with the image.
    pub fn rotated(&self, quarter_turns_cw: i32) -> Edit {
        let mut e: Edit = self.clone();
        let n: i32 = quarter_turns_cw.rem_euclid(4);
        for _ in 0..n {
            e.crop = e.crop.map(|c| Rect { left: 1.0 - c.bottom, top: c.left, right: 1.0 - c.top, bottom: c.right });
        }
        e.rotate = ((e.rotate as i32 + 90 * n).rem_euclid(360)) as u16;
        e
    }

    /// Set the straighten angle. The crop is relative to the straightened frame, so it stays.
    pub fn with_angle(&self, angle: f32) -> Edit {
        Edit { angle: fin(angle).clamp(-45.0, 45.0), ..self.clone() }
    }
}

fn fin(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// The largest rectangle with the image's own proportions, centred, that fits inside a `w`×`h`
/// image rotated by `angle_deg`: what straightening crops to.
pub fn max_upright(w: f32, h: f32, angle_deg: f32) -> (f32, f32) {
    let t: f32 = angle_deg.abs().to_radians();
    let (sin, cos): (f32, f32) = t.sin_cos();
    let s: f32 = (w / (w * cos + h * sin)).min(h / (w * sin + h * cos)).min(1.0);
    (w * s, h * s)
}

/// A change to apply to one or more photos: absolute fields replace, `_by` fields add.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Partial {
    pub rotate: Option<u16>,
    pub angle: Option<f32>,
    /// `Some(None)` (JSON `null`) removes the crop; absent leaves it.
    #[serde(deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub crop: Option<Option<Rect>>,
    pub aspect: Option<String>,
    pub exposure: Option<f32>,
    pub highlights: Option<f32>,
    pub shadows: Option<f32>,
    pub temperature: Option<f32>,
    pub tint: Option<f32>,
    pub rotate_by: Option<i32>,
    pub exposure_by: Option<f32>,
    pub highlights_by: Option<f32>,
    pub shadows_by: Option<f32>,
    pub temperature_by: Option<f32>,
    pub tint_by: Option<f32>,
}

fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<Rect>>, D::Error> {
    Ok(Some(Option::<Rect>::deserialize(d)?))
}

impl Partial {
    pub fn apply(&self, base: &Edit) -> Edit {
        let mut e: Edit = base.clone();
        if let Some(v) = self.rotate {
            let turns: i32 = (v as i32 - e.rotate as i32).div_euclid(90);
            e = e.rotated(turns);
        }
        if let Some(n) = self.rotate_by {
            e = e.rotated(n);
        }
        if let Some(a) = self.angle {
            e = e.with_angle(a);
        }
        if let Some(c) = self.crop {
            e.crop = c;
        }
        if let Some(a) = &self.aspect {
            e.aspect = a.clone();
        }
        let set = |field: &mut f32, abs: Option<f32>, by: Option<f32>| {
            if let Some(v) = abs {
                *field = v;
            }
            if let Some(d) = by {
                *field += d;
            }
        };
        set(&mut e.exposure, self.exposure, self.exposure_by);
        set(&mut e.highlights, self.highlights, self.highlights_by);
        set(&mut e.shadows, self.shadows, self.shadows_by);
        set(&mut e.temperature, self.temperature, self.temperature_by);
        set(&mut e.tint, self.tint, self.tint_by);
        e.clamped()
    }
}

/// Clockwise quarter turns of an EXIF orientation (mirrored ones are not handled: `None`).
fn turns_of(orientation: u16) -> Option<i32> {
    match orientation {
        0 | 1 => Some(0),
        6 => Some(1),
        3 => Some(2),
        8 => Some(3),
        _ => None,
    }
}

fn orientation_of(turns: i32) -> u16 {
    [1, 6, 3, 8][turns.rem_euclid(4) as usize]
}

/// Our crop frame to the sidecar's. Identity until real editors have been checked (Task 10 of
/// the quick-edits plan).
fn crop_to_sidecar_frame(c: Rect) -> Rect {
    c
}

fn crop_from_sidecar_frame(c: Rect) -> Rect {
    c
}

/// What of `e` is handed downstream. Fields at their default are `None`.
pub fn to_handoff(e: &Edit, camera_orientation: u16) -> crate::xmp::Handoff {
    let orientation: Option<u16> = if e.rotate != 0 { turns_of(camera_orientation).map(|t| orientation_of(t + e.rotate as i32 / 90)) } else { None };
    crate::xmp::Handoff {
        orientation,
        crop: e.crop.map(crop_to_sidecar_frame),
        angle: (e.angle != 0.0).then_some(e.angle),
        exposure: (e.exposure != 0.0).then_some(e.exposure),
        camera_orientation,
    }
}

/// A starting edit from a sidecar written elsewhere: geometry only (exposure is not read in, so
/// photos edited elsewhere stay on the fast browsing path).
pub fn from_handoff(h: &crate::xmp::Handoff, camera_orientation: u16) -> Edit {
    let rotate: u16 = match (h.orientation.and_then(turns_of), turns_of(camera_orientation)) {
        (Some(to), Some(from)) => ((to - from).rem_euclid(4) * 90) as u16,
        _ => 0,
    };
    Edit { rotate, angle: h.angle.unwrap_or(0.0), crop: h.crop.map(crop_from_sidecar_frame), ..Edit::default() }.clamped()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(l: f32, t: f32, rr: f32, b: f32) -> Rect {
        Rect { left: l, top: t, right: rr, bottom: b }
    }
    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn default_is_default() {
        assert!(Edit::default().is_default());
        assert!(!Edit { exposure: 0.05, ..Edit::default() }.is_default());
        assert!(!Edit { exposure: 0.05, ..Edit::default() }.clamped().is_default());
        assert!(Edit { exposure: 0.05, ..Edit::default() }.has_tone());
        assert!(!Edit { rotate: 90, ..Edit::default() }.has_tone());
    }

    #[test]
    fn clamped_limits_and_rounds() {
        let e = Edit { exposure: 9.0, angle: -60.0, rotate: 450, temperature: 5000.0, tint: -400.0, highlights: 300.0, ..Edit::default() }.clamped();
        assert_eq!(e.exposure, 4.0);
        assert_eq!(e.angle, -45.0);
        assert_eq!(e.rotate, 90);
        assert_eq!(e.temperature, 3000.0);
        assert_eq!(e.tint, -150.0);
        assert_eq!(e.highlights, 100.0);
        assert!(close(Edit { exposure: 0.123, ..Edit::default() }.clamped().exposure, 0.10));
        assert_eq!(Edit { crop: Some(r(0.5, 0.0, 0.4, 1.0)), ..Edit::default() }.clamped().crop, None);
        assert_eq!(Edit { crop: Some(r(-0.2, 0.1, 1.3, 1.0)), ..Edit::default() }.clamped().crop, Some(r(0.0, 0.1, 1.0, 1.0)));
        assert_eq!(Edit { crop: Some(r(-0.2, 0.0, 1.3, 1.0)), ..Edit::default() }.clamped().crop, None, "a full-frame crop is no crop");
        assert_eq!(Edit { rotate: 45, ..Edit::default() }.clamped().rotate, 0, "only quarter turns");
    }

    #[test]
    fn rotating_turns_the_crop() {
        let e = Edit { crop: Some(r(0.1, 0.2, 0.5, 0.6)), ..Edit::default() };
        let one = e.rotated(1);
        assert_eq!(one.rotate, 90);
        let c = one.crop.unwrap();
        assert!(close(c.left, 0.4) && close(c.top, 0.1) && close(c.right, 0.8) && close(c.bottom, 0.5), "{c:?}");
        let back = e.rotated(1).rotated(1).rotated(1).rotated(1);
        assert_eq!(back.rotate, 0);
        let b = back.crop.unwrap();
        assert!(close(b.left, 0.1) && close(b.top, 0.2) && close(b.right, 0.5) && close(b.bottom, 0.6));
        assert_eq!(e.rotated(-1).rotate, 270);
        let rt = e.rotated(-1).rotated(1).crop.unwrap();
        assert!(close(rt.left, 0.1) && close(rt.top, 0.2) && close(rt.right, 0.5) && close(rt.bottom, 0.6));
    }

    #[test]
    fn angle_keeps_the_crop_in_its_frame() {
        // The crop is relative to the largest upright rectangle of the straightened image, so a
        // new angle keeps the same normalised crop (same centre) and it always fits.
        let e = Edit { crop: Some(r(0.1, 0.2, 0.7, 0.9)), ..Edit::default() }.with_angle(10.0);
        assert_eq!(e.angle, 10.0);
        assert_eq!(e.crop, Some(r(0.1, 0.2, 0.7, 0.9)));
        assert_eq!(Edit::default().with_angle(80.0).angle, 45.0);
    }

    #[test]
    fn max_upright_known_values() {
        assert_eq!(max_upright(3.0, 2.0, 0.0), (3.0, 2.0));
        let (w, h) = max_upright(1.0, 1.0, 45.0);
        assert!(close(w, 0.70710677) && close(h, 0.70710677), "{w} {h}");
        let (a, b) = max_upright(3.0, 2.0, -7.0);
        let (c, d) = max_upright(3.0, 2.0, 7.0);
        assert!(close(a, c) && close(b, d) && close(a / b, 1.5));
    }

    #[test]
    fn partial_relative_clamps_each() {
        let p = Partial { exposure_by: Some(1.0), ..Partial::default() };
        assert_eq!(p.apply(&Edit { exposure: 3.8, ..Edit::default() }).exposure, 4.0);
        assert!(close(p.apply(&Edit { exposure: -1.0, ..Edit::default() }).exposure, 0.0));
        let abs = Partial { angle: Some(3.0), rotate_by: Some(1), ..Partial::default() };
        let out = abs.apply(&Edit { rotate: 270, temperature: 100.0, ..Edit::default() });
        assert_eq!((out.rotate, out.angle, out.temperature), (0, 3.0, 100.0));
        let crop = Partial { crop: Some(Some(r(0.0, 0.0, 0.5, 0.5))), ..Partial::default() };
        assert!(crop.apply(&Edit::default()).crop.is_some());
        let uncrop = Partial { crop: Some(None), ..Partial::default() };
        assert!(uncrop.apply(&Edit { crop: Some(r(0.0, 0.0, 0.5, 0.5)), ..Edit::default() }).crop.is_none());
        let json: Partial = serde_json::from_str(r#"{"exposure_by":0.5,"crop":null}"#).unwrap();
        assert_eq!(json.exposure_by, Some(0.5));
        assert_eq!(json.crop, Some(None), "an explicit null clears the crop");
        let none: Partial = serde_json::from_str("{}").unwrap();
        assert_eq!(none.crop, None);
    }

    #[test]
    fn key_changes_with_the_edit() {
        assert_ne!(Edit::default().key(), Edit { rotate: 90, ..Edit::default() }.key());
        assert_eq!(Edit { rotate: 90, ..Edit::default() }.key(), Edit { rotate: 90, ..Edit::default() }.key());
    }
}
