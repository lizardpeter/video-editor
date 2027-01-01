//! Perspective corner pin, using normalized canvas coordinates and clip-local ticks.
//! A single inverse homography samples the image without a diagonal seam.
use anyhow::{ensure, Context, Result};
use image::RgbaImage;
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

pub type Quad = [[f64; 2]; 4];
pub const FULL: Quad = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SurfaceKey {
    pub tick: i64,
    /// Top left, top right, bottom right, bottom left. Y grows down.
    pub corners: Quad,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SurfacePin {
    pub keys: Vec<SurfaceKey>,
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn edge(q: &Quad, i: usize) -> [f64; 2] {
    sub(q[(i + 1) % 4], q[i % 4])
}

impl SurfacePin {
    /// A starting move for either inspector. Written as ordinary, editable pins.
    /// Land within one second and leave a reading interval on short clips.
    pub fn fly(duration: i64) -> Result<Self> {
        ensure!(duration > 1, "Clip is too short for a transition");
        let start = [[0.16, 0.14], [0.55, 0.26], [0.55, 0.74], [0.16, 0.86]];
        let end = duration.min(crate::TICKS_PER_SECOND * 2) / 2;
        let steps = end.min(16);
        let mut keys = Vec::new();
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let z = t * t * t * (10. + t * (-15. + 6. * t));
            let mut corners = start;
            for (xy, target) in corners.iter_mut().flatten().zip(FULL.iter().flatten()) {
                *xy += z * (*target - *xy);
            }
            keys.push(SurfaceKey {
                tick: i * end / steps,
                corners: if i == steps { FULL } else { corners },
            });
        }
        Ok(Self { keys })
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=16384).contains(&self.keys.len()),
            "Expected 1 to 16384 surface keys"
        );
        for key in &self.keys {
            ensure!(
                key.corners
                    .iter()
                    .flatten()
                    .all(|v| (-8.0..=9.0).contains(v)),
                "Surface coordinates outside safe range"
            );
            for i in 0..4 {
                ensure!(
                    cross(edge(&key.corners, i), edge(&key.corners, i + 1)) > 1e-10,
                    "Surface must be a clockwise convex quadrilateral"
                );
            }
        }
        for w in self.keys.windows(2) {
            ensure!(
                w[0].tick < w[1].tick,
                "Surface keys must be strictly ordered"
            );
            // The signed turn at each corner is quadratic between linear keys.
            // Test its minimum too, so a valid pair cannot fold between frames.
            for i in 0..4 {
                let a = edge(&w[0].corners, i);
                let b = edge(&w[0].corners, i + 1);
                let u = sub(edge(&w[1].corners, i), a);
                let v = sub(edge(&w[1].corners, i + 1), b);
                let aa = cross(u, v);
                let bb = cross(a, v) + cross(u, b);
                if aa > 0. && bb < 0. && -bb < 2. * aa {
                    ensure!(
                        cross(a, b) - bb * bb / (4. * aa) > 1e-10,
                        "Surface folds between keys"
                    );
                }
            }
        }
        Ok(())
    }

    pub fn at(&self, tick: i64) -> Result<Quad> {
        let i = self.keys.partition_point(|k| k.tick <= tick);
        if i == 0 {
            return Ok(self.keys.first().context("Missing surface key")?.corners);
        }
        let a = &self.keys[i - 1];
        if i == self.keys.len() || tick == a.tick {
            return Ok(a.corners);
        }
        let b = &self.keys[i];
        let mix = (tick as i128 - a.tick as i128) as f64 / (b.tick as i128 - a.tick as i128) as f64;
        let mut out = a.corners;
        for (o, t) in out.iter_mut().flatten().zip(b.corners.iter().flatten()) {
            *o += (*t - *o) * mix;
        }
        Ok(out)
    }

    pub fn set_key(&mut self, key: SurfaceKey) {
        match self.keys.binary_search_by_key(&key.tick, |k| k.tick) {
            Ok(i) => self.keys[i] = key,
            Err(i) => self.keys.insert(i, key),
        }
    }
}

/// Invert the square-to-quad homography, expressed about the top-left corner.
/// Returns scaled numerator rows and a shared denominator row.
fn inverse(q: Quad) -> Result<[[f64; 3]; 3]> {
    let [a, b, c, d] = q;
    let s = sub(sub(a, b), sub(d, c));
    let bc = sub(b, c);
    let dc = sub(d, c);
    let det = cross(bc, dc);
    ensure!(det.abs() > 1e-12, "Degenerate surface");
    let g = cross(s, dc) / det;
    let h = cross(bc, s) / det;
    let e = sub(b, a);
    let f = sub(d, a);
    let x = e[0] * (1. + g);
    let y = e[1] * (1. + g);
    let u = f[0] * (1. + h);
    let v = f[1] * (1. + h);
    Ok([
        [v, -u, 0.],
        [-y, x, 0.],
        [y * h - v * g, u * g - x * h, x * v - u * y],
    ])
}

pub fn project(
    image: RgbaImage,
    w: u32,
    h: u32,
    pin: &SurfacePin,
    tick: i64,
    sampling: crate::raster::Sampling,
) -> Result<RgbaImage> {
    let q = pin.at(tick)?;
    if q == FULL && image.dimensions() == (w, h) {
        return Ok(image);
    }
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 16_777_216,
        "Surface canvas exceeds 16 Mi pixels"
    );
    ensure!(
        image.width() > 0
            && image.height() > 0
            && image.width() <= 16384
            && image.height() <= 16384,
        "Invalid surface source"
    );
    let m = inverse(q)?;
    let wf = w as f64;
    let hf = h as f64;
    let bounds = |i: usize, n: f64| {
        let lo = q.iter().map(|v| v[i]).fold(1., f64::min);
        let hi = q.iter().map(|v| v[i]).fold(0., f64::max);
        (
            (lo * n).floor().clamp(0., n) as usize,
            (hi * n).ceil().clamp(0., n) as usize,
        )
    };
    let (left, right) = bounds(0, wf);
    let (top, bottom) = bounds(1, hf);
    let mut out = RgbaImage::new(w, h);
    if left >= right || top >= bottom {
        return Ok(out);
    }
    // Prefilter strong reductions. Keep the opaque plate sharp at full size.
    let mut src = image;
    if sampling != crate::raster::Sampling::Nearest
        && src.width() > (right - left) as u32 * 2
        && src.height() > (bottom - top) as u32 * 2
    {
        let tw = ((right - left) as u32 * 2).max(1);
        let th = ((bottom - top) as u32 * 2).max(1);
        // Keep the premultiplied sampler for alpha-bearing media.
        if src.as_raw().chunks_exact(4).all(|p| p[3] == 255) {
            src = image::imageops::thumbnail(&src, tw, th);
        }
    }
    let sw = src.width();
    let sh = src.height();
    let maxx = sw * 32768;
    let maxy = sh * 32768;
    let process = |(row, bytes): (usize, &mut [u8])| {
        let y = (row as f64 + 0.5) / hf - q[0][1];
        for x in left..right {
            let dx = (x as f64 + 0.5) / wf - q[0][0];
            let den = m[2][0] * dx + m[2][1] * y + m[2][2];
            if den <= 0. {
                continue;
            }
            let u = (m[0][0] * dx + m[0][1] * y) / den;
            let v = (m[1][0] * dx + m[1][1] * y) / den;
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                continue;
            }
            let ux = ((u * maxx as f64) as u32).min(maxx - 1);
            let vy = ((v * maxy as f64) as u32).min(maxy - 1);
            let rgba = crate::raster::sample(&src, ux, vy, sw, sh, sampling as u32);
            bytes[x * 4..x * 4 + 4].copy_from_slice(&rgba);
        }
    };
    let stride = w as usize * 4;
    let rows = &mut out.as_mut()[top * stride..bottom * stride];
    #[cfg(not(target_arch = "wasm32"))]
    rows.par_chunks_mut(stride)
        .enumerate()
        .for_each(|(i, b)| process((i + top, b)));
    #[cfg(target_arch = "wasm32")]
    rows.chunks_mut(stride)
        .enumerate()
        .for_each(|(i, b)| process((i + top, b)));
    Ok(out)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{raster::Sampling, Asset, Clip, Edit, MediaKind, Project, Rate};
    use image::Rgba;
    fn pin(q: Quad) -> SurfacePin {
        SurfacePin {
            keys: vec![
                SurfaceKey {
                    tick: 0,
                    corners: q,
                },
                SurfaceKey {
                    tick: 40000,
                    corners: FULL,
                },
            ],
        }
    }
    const START: Quad = [[0.2, 0.1], [0.65, 0.23], [0.69, 0.75], [0.17, 0.92]];
    fn scene() -> Project {
        let mut p = Project::new(100, 100, Rate { num: 60, den: 1 }, 80000);
        p.assets.insert(
            "source".into(),
            Asset {
                kind: MediaKind::Video,
                path: "example.mp4".into(),
                duration: 80000,
                has_audio: false,
                generator: None,
            },
        );
        p.clips
            .push(Clip::new("panel".into(), "source".into(), 0, 0, 80000, 1));
        p
    }
    fn set(surface: Option<SurfacePin>) -> Edit {
        Edit::SetSurface {
            id: "panel".into(),
            surface,
        }
    }
    #[test]
    fn fly_produces_ordered_keys_for_both_long_and_short_clips() {
        for duration in [2, 23, 40000, 480000, 7200000, i64::MAX] {
            let curve = SurfacePin::fly(duration).unwrap();
            curve.validate().unwrap();
            assert_ne!(curve.at(0).unwrap(), FULL);
            assert_eq!(curve.at((duration / 2).min(240000)).unwrap(), FULL);
        }
    }
    #[test]
    fn preset_batch_is_editable_and_protects_existing_keys() {
        let mut p = scene();
        let edits: Vec<Edit> =
            serde_json::from_str(r#"[{"op":"fly_to_full_frame","id":"panel"}]"#).unwrap();
        p.apply(&edits).unwrap();
        assert_eq!(p.version, 2);
        assert_eq!(p.clips[0].surface.as_ref().unwrap().keys.len(), 17);
        p.apply(&[set(Some(pin(START)))]).unwrap();
        assert!(p.apply(&edits).is_err());
        assert_eq!(p.clips[0].surface, Some(pin(START)));
    }
    #[test]
    fn full_frame_has_no_resampling_and_stays_exact() {
        let src = RgbaImage::from_fn(37, 29, |x, y| Rgba([x as u8, y as u8, (x ^ y) as u8, 177]));
        for t in [40000, 40001, 80000] {
            let img = project(src.clone(), 37, 29, &pin(START), t, Sampling::Bilinear).unwrap();
            assert_eq!(img, src);
        }
    }
    #[test]
    fn maps_projective_center_not_affine_center() {
        // Diagonals of this trapezoid meet at (0.5,0.4), not (0.5,0.5).
        let p = pin([[0.25, 0.1], [0.75, 0.1], [1., 1.], [0., 1.]]);
        let img = RgbaImage::from_fn(101, 101, |x, y| Rgba([x as u8, y as u8, 200, 255]));
        let out = project(img, 101, 101, &p, 0, Sampling::Bilinear).unwrap();
        assert_eq!(out.get_pixel(0, 0).0, [0, 0, 0, 0]);
        assert_eq!(out.get_pixel(50, 40).0, [50, 50, 200, 255]);
        assert_eq!(out.get_pixel(50, 50).0[3], 255);
        assert!(out.get_pixel(50, 50).0[1] > 58);
    }
    #[test]
    fn invalid_tracks_and_intermediate_folds_are_atomic() {
        let mut p = scene();
        let mut duplicate = pin(START);
        duplicate.keys[1].tick = 0;
        for invalid in [
            pin([[0., 0.]; 4]),
            pin([FULL[2], FULL[3], FULL[0], FULL[1]]),
            pin([[f64::NAN, 0.], FULL[1], FULL[2], FULL[3]]),
            duplicate,
            SurfacePin { keys: vec![] },
        ] {
            assert!(p.apply(&[set(Some(invalid))]).is_err());
            assert!(p.clips[0].surface.is_none());
            assert_eq!(p.version, 1);
        }
    }
    #[test]
    fn key_replacement_and_timeline_split_keep_motion() {
        let mut p = scene();
        let mut curve = pin(START);
        curve.set_key(SurfaceKey {
            tick: 40000,
            corners: FULL,
        });
        assert_eq!(curve.keys.len(), 2);
        p.apply(&[set(Some(curve.clone()))]).unwrap();
        assert_eq!(p.version, 2);
        let mut p: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        p.apply(&[Edit::SplitClip {
            id: "panel".into(),
            new_id: "right".into(),
            tick: 18000,
        }])
        .unwrap();
        let right = p.clips.iter().find(|c| c.id == "right").unwrap();
        assert_eq!(right.source_in, 18000);
        for t in [18000, 21000, 39999, 40000, 49000] {
            assert_eq!(
                curve.at(t).unwrap(),
                right.surface.as_ref().unwrap().at(t - 18000).unwrap()
            );
        }
    }
    #[test]
    fn locks_media_type_schema_and_removal() {
        let mut p = scene();
        assert!(!serde_json::to_string(&p).unwrap().contains("surface"));
        p.tracks.entry(1).or_default().locked = true;
        assert!(p.apply(&[set(Some(pin(START)))]).is_err());
        p.tracks.clear();
        p.assets.get_mut("source").unwrap().kind = MediaKind::Audio;
        assert!(p.apply(&[set(Some(pin(START)))]).is_err());
        p.assets.get_mut("source").unwrap().kind = MediaKind::Video;
        p.apply(&[set(Some(pin(START)))]).unwrap();
        p.version = 1;
        assert!(p.validate().is_err());
        p.version = 2;
        p.apply(&[set(None)]).unwrap();
        assert!(p.clips[0].surface.is_none());
    }
}
