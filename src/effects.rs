//! Source-space effects. Deterministic across seeks, mask and transform follow.
use crate::{
    animation::{Curve, Easing, Keyframe},
    Clip, MediaKind,
};
use anyhow::{ensure, Result};
use image::{Rgba, RgbaImage};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Ripple,
    Prism,
    Push,
    KeyGreen,
    Sparks,
    Extrude,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effect {
    pub kind: Kind,
    pub amount: Curve,
    #[serde(default)]
    pub phase: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ramp {
    pub bias: f64,
    pub length: i64,
    #[serde(default)]
    pub offset: i64,
}
impl Clip {
    pub fn visual_tick(&self, t: i64) -> i64 {
        let Some(r) = &self.ramp else {
            return self.source_in + t;
        };
        let u = (r.offset + t) as f64 / r.length as f64;
        // Integral of a linear speed curve. Both endpoints stay fixed.
        let mapped = ((u + r.bias * u * (u - 1.)) * r.length as f64).round() as i64;
        self.source_in - r.offset + mapped.min(r.length - 1)
    }
    pub fn validate_fx(&self, kind: MediaKind, has_audio: bool) -> Result<()> {
        ensure!(self.effects.len() <= 8, "At most 8 source effects");
        ensure!(
            kind != MediaKind::Audio || (self.effects.is_empty() && self.ramp.is_none()),
            "Expected a visual source"
        );
        for e in &self.effects {
            ensure!(
                e.amount.valid() && e.phase >= 0 && e.phase.checked_add(self.duration).is_some(),
                "Invalid effect envelope"
            );
        }
        if let Some(r) = &self.ramp {
            ensure!(
                kind == MediaKind::Video && (!has_audio || self.gain == 0.),
                "Speed ramps require silent video or zero gain. Use a separate sound layer."
            );
            ensure!(
                r.length >= 2
                    && r.offset >= 0
                    && self.source_in >= r.offset
                    && r.offset
                        .checked_add(self.duration)
                        .is_some_and(|end| end <= r.length)
                    && (-0.95..=0.95).contains(&r.bias),
                "Invalid speed ramp"
            );
            ensure!(
                (self.source_in - r.offset).checked_add(r.length).is_some(),
                "Source time overflow"
            );
        }
        Ok(())
    }
}
pub fn pulse(kind: Kind, duration: i64) -> Effect {
    let mut amount = Curve::constant(1.);
    if matches!(kind, Kind::Prism | Kind::Ripple | Kind::Push) && duration > 1 {
        amount.keys = vec![
            Keyframe {
                tick: 0,
                value: 1.,
                easing: Easing::PowerOut { exponent: 3. },
            },
            Keyframe {
                tick: duration.min(120000),
                value: 0.,
                easing: Easing::Linear,
            },
        ];
    }
    Effect {
        kind,
        amount,
        phase: 0,
    }
}
pub fn process(mut img: RgbaImage, effects: &[Effect], tick: i64) -> Result<RgbaImage> {
    let (w, h) = img.dimensions();
    ensure!(
        w != 0 && h != 0 && u64::from(w) * u64::from(h) <= 16_777_216,
        "Source effects support up to 16 Mi pixels"
    );
    for fx in effects {
        let a = fx.amount.sample(tick).clamp(0., 1.);
        if a <= 0. {
            continue;
        }
        let time = (tick + fx.phase) as f64 / 240000.;
        if fx.kind == Kind::Sparks {
            let mut seed = 1777u32;
            let mut random = || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed as f64 / u32::MAX as f64
            };
            for _ in 0..135 {
                let z = random();
                let x = ((random() + time * 0.035 * z).fract() * w as f64) as i32;
                let y = ((random() - time * (0.1 + z * 0.3)).rem_euclid(1.) * h as f64) as i32;
                let radius = (1. + z * f64::from(w.min(h)) * 0.006) as i32;
                for j in -radius..=radius {
                    for i in -radius..=radius {
                        if let Some(px) = img.get_pixel_mut_checked((x + i) as u32, (y + j) as u32)
                        {
                            let f = (1. - (i * i + j * j) as f64 / (radius * radius) as f64)
                                .max(0.)
                                .powi(2)
                                * a
                                * (0.4 + 0.6 * z);
                            let alpha = px[3] as f64 / 255. * (1. - f) + f;
                            if alpha > 0. {
                                for (k, v) in [255., 181., 91.].iter().enumerate() {
                                    px[k] = ((px[k] as f64 * (alpha - f) + v * f) / alpha).round()
                                        as u8;
                                }
                                px[3] = (alpha * 255.).round() as u8;
                            }
                        }
                    }
                }
            }
            continue;
        }
        let mut out = RgbaImage::new(w, h);
        let render = |(row, line): (usize, &mut [u8])| {
            let y = row as f64;
            let cy = y + 0.5 - h as f64 * 0.5;
            let sample = |x: f64, y: f64| -> Rgba<u8> {
                let u = ((x + 0.5) * 32768.).clamp(0., (w * 32768 - 1) as f64) as u32;
                let v = ((y + 0.5) * 32768.).clamp(0., (h * 32768 - 1) as f64) as u32;
                Rgba(crate::raster::sample(
                    &img,
                    u,
                    v,
                    w,
                    h,
                    crate::raster::Sampling::Bilinear as u32,
                ))
            };
            for (x, chunk) in line.chunks_exact_mut(4).enumerate() {
                let mut p = *img.get_pixel(x as u32, row as u32);
                let x = x as f64;
                let cx = x + 0.5 - w as f64 * 0.5;
                match fx.kind {
                    Kind::KeyGreen => {
                        let green = (p[1] as f64 - p[0].max(p[2]) as f64 - 10.) / 65.;
                        let key = green.clamp(0., 1.) * a;
                        p[3] = (p[3] as f64 * (1. - key)).round() as u8;
                        p[1] = (p[1] as f64 * (1. - key) + p[0].max(p[2]) as f64 * key) as u8;
                    }
                    Kind::Ripple => {
                        let r = cx.hypot(cy) / w.min(h) as f64;
                        let d = (r * 31. - time * 19.).sin() * 0.055 * a;
                        p = sample(x + cx * d, y + cy * d);
                    }
                    Kind::Prism => {
                        let d = w as f64 * 0.014 * a;
                        p[0] = sample(x + d, y)[0];
                        p[2] = sample(x - d, y)[2];
                    }
                    Kind::Push => {
                        let mut sums = [0u32; 4];
                        for i in 0..7 {
                            let d = a * i as f64 * 0.051;
                            let q = sample(x - cx * d, y - cy * d);
                            for k in 0..3 {
                                sums[k] += u32::from(q[k]) * u32::from(q[3]);
                            }
                            sums[3] += u32::from(q[3]);
                        }
                        for k in 0..3 {
                            p[k] = (sums[k] / sums[3].max(1)) as u8;
                        }
                        p[3] = (sums[3] / 7) as u8;
                    }
                    Kind::Extrude => {
                        if p[3] < 128 {
                            for i in 1..=(a * w.min(h) as f64 * 0.035).round().min(96.) as i32 {
                                if let Some(q) = img.get_pixel_checked(
                                    (x as i32 - i / 2) as u32,
                                    (row as i32 - i) as u32,
                                ) {
                                    if q[3] > 128 {
                                        p = Rgba([q[0] / 4, q[1] / 3, q[2] / 2, q[3]]);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    Kind::Sparks => unreachable!(),
                }
                chunk.copy_from_slice(&p.0);
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        out.as_mut()
            .par_chunks_mut(w as usize * 4)
            .enumerate()
            .for_each(render);
        #[cfg(target_arch = "wasm32")]
        out.as_mut()
            .chunks_mut(w as usize * 4)
            .enumerate()
            .for_each(render);
        img = out;
    }
    Ok(img)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seek_and_key() {
        let mut x = RgbaImage::from_pixel(64, 64, Rgba([0, 255, 0, 255]));
        x.put_pixel(30, 30, Rgba([254, 0, 0, 255]));
        let out = process(x.clone(), &[pulse(Kind::KeyGreen, 480000)], 0).unwrap();
        assert_eq!(out[(0, 0)][3], 0);
        assert_eq!(out[(30, 30)][3], 255);
        let sparks = [pulse(Kind::Sparks, 480000)];
        assert_eq!(
            process(x.clone(), &sparks, 48000).unwrap(),
            process(x.clone(), &sparks, 48000).unwrap()
        );
        assert_eq!(
            process(x.clone(), &[pulse(Kind::Push, 480000)], 120000).unwrap(),
            x
        );
    }
    #[test]
    fn ramp_trim_preserves_source() {
        let mut c = Clip::new("c".into(), "a".into(), 0, 0, 240000, 0);
        c.ramp = Some(Ramp {
            bias: 0.8,
            length: 240000,
            offset: 0,
        });
        assert_eq!(c.visual_tick(120000), 72000);
        let trimmed = crate::timeline::trim_window(&c, 60000, 192000).unwrap();
        for t in [0, 63000, 131000] {
            assert_eq!(c.visual_tick(60000 + t), trimmed.visual_tick(t));
        }
        assert!(c.validate_fx(MediaKind::Video, true).is_err());
    }
}
