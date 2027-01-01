//! Editable source-space alpha. Half-open windows use the same source clock as
//! decoding, so split, slip, ramp and transformed copies share the same masks.
use anyhow::{ensure, Context, Result};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Matte {
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub invert: bool,
    /// Outside keyed windows, pass the original through or hide a foreground copy.
    #[serde(default)]
    pub passthrough: bool,
    pub frames: Vec<Frame>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Frame {
    pub start: i64,
    pub end: i64,
    /// Hex-encoded zlib stream of row-major, straight, 8-bit coverage.
    pub alpha: String,
}

pub fn encode(alpha: &[u8]) -> Result<String> {
    ensure!(
        !alpha.is_empty() && alpha.len() <= 1024 * 1024,
        "Invalid matte dimensions"
    );
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    z.write_all(alpha)?;
    use std::fmt::Write;
    let mut hex = String::new();
    for b in z.finish()? {
        write!(hex, "{b:02x}")?;
    }
    Ok(hex)
}

pub fn decode(hex: &str, pixels: usize) -> Result<Vec<u8>> {
    ensure!(
        pixels > 0
            && pixels <= 1024 * 1024
            && hex.len() <= 4 * 1024 * 1024
            && hex.len() % 2 == 0
            && hex.is_ascii(),
        "Invalid matte size"
    );
    let data = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()?;
    let mut z = ZlibDecoder::new(data.as_slice());
    let mut out = Vec::with_capacity(pixels);
    (&mut z).take(pixels as u64 + 1).read_to_end(&mut out)?;
    ensure!(
        out.len() == pixels && z.total_in() == data.len() as u64,
        "Invalid matte payload"
    );
    Ok(out)
}

impl Matte {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=1024).contains(&self.width)
                && (1..=1024).contains(&self.height)
                && (1..=600).contains(&self.frames.len()),
            "Invalid mask dimensions or count"
        );
        let n = (self.width * self.height) as usize;
        ensure!(
            n * self.frames.len() <= 96 * 1024 * 1024,
            "Too many mask pixels"
        );
        let mut end = 0;
        let mut bytes = 0;
        for f in &self.frames {
            ensure!(f.start >= end && f.end > f.start, "Invalid mask windows");
            bytes += f.alpha.len();
            ensure!(bytes <= 16 * 1024 * 1024, "Mask exceeds 16 MiB");
            decode(&f.alpha, n).context("Invalid mask frame")?;
            end = f.end;
        }
        Ok(())
    }

    pub fn apply(&self, image: &mut RgbaImage, source_tick: i64) -> Result<()> {
        let i = self.frames.partition_point(|f| f.end <= source_tick);
        let Some(frame) = self.frames.get(i).filter(|f| f.start <= source_tick) else {
            if !self.passthrough {
                for p in image.pixels_mut() {
                    p[3] = 0;
                }
            }
            return Ok(());
        };
        let (w, h) = image.dimensions();
        let mask = decode(&frame.alpha, (self.width * self.height) as usize)?;
        let axis = |count: u32, span: u32| {
            (0..count)
                .map(|i| {
                    let x = (((i as f64 + 0.5) * span as f64 / count as f64 - 0.5) * 256.)
                        .round()
                        .clamp(0., ((span - 1) * 256) as f64) as u32;
                    (
                        (x / 256) as usize,
                        (x / 256 + 1).min(span - 1) as usize,
                        x % 256,
                    )
                })
                .collect::<Vec<_>>()
        };
        let xs = axis(w, self.width);
        let ys = axis(h, self.height);
        for (y, row) in image.rows_mut().enumerate() {
            let (top, bottom, dy) = ys[y];
            for (p, &(l, r, dx)) in row.zip(xs.iter()) {
                let mix = |j: usize| {
                    let a = &mask[j * self.width as usize..];
                    u32::from(a[l]) * (256 - dx) + u32::from(a[r]) * dx
                };
                let a = (mix(top) * (256 - dy) + mix(bottom) * dy + 32768) >> 16;
                let alpha = if self.invert { 255 - a } else { a };
                p[3] = ((u32::from(p[3]) * alpha + 127) / 255) as u8;
            }
        }
        Ok(())
    }
}

impl crate::Clip {
    pub fn filter_source(&self, mut img: RgbaImage, local: i64) -> Result<RgbaImage> {
        if let Some(m) = &self.roto {
            m.apply(&mut img, self.visual_tick(local))?;
        }
        if self.effects.is_empty() {
            Ok(img)
        } else {
            crate::effects::process(img, &self.effects, local)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Asset, Clip, Edit, MediaKind, Project, Rate};
    use image::Rgba;
    fn mask() -> Matte {
        Matte {
            width: 2,
            height: 1,
            invert: false,
            passthrough: false,
            frames: vec![
                Frame {
                    start: 8000,
                    end: 16000,
                    alpha: encode(&[255, 0]).unwrap(),
                },
                Frame {
                    start: 16000,
                    end: 24000,
                    alpha: encode(&[0, 128]).unwrap(),
                },
            ],
        }
    }
    fn pixels() -> RgbaImage {
        RgbaImage::from_pixel(2, 1, Rgba([4, 8, 10, 128]))
    }
    #[test]
    fn source_alpha_and_gaps() {
        let mut m = mask();
        for (tick, alpha) in [
            (7999, [0, 0]),
            (8000, [128, 0]),
            (15999, [128, 0]),
            (16000, [0, 64]),
            (24000, [0, 0]),
        ] {
            let mut img = pixels();
            m.apply(&mut img, tick).unwrap();
            assert_eq!([img[(0, 0)][3], img[(1, 0)][3]], alpha);
        }
        m.invert = true;
        let mut img = RgbaImage::from_pixel(3, 1, Rgba([12, 13, 14, 255]));
        m.apply(&mut img, 8000).unwrap();
        assert_eq!(
            img.pixels().map(|p| p[3]).collect::<Vec<_>>(),
            [0, 127, 255]
        );
        m.passthrough = true;
        let mut img = pixels();
        m.apply(&mut img, 0).unwrap();
        assert_eq!(img, pixels());
    }
    #[test]
    fn reject_bad_data() {
        let mut m = mask();
        m.frames[0].end += 1;
        assert!(m.validate().is_err());
        for s in ["ff", "☃", "00ff", "xyz0", &encode(&[1; 3]).unwrap()] {
            assert!(decode(s, 2).is_err());
        }
    }
    #[test]
    fn transactions_and_split() {
        let mut p = Project::new(64, 64, Rate { num: 30, den: 1 }, 24000);
        p.assets.insert(
            "a".into(),
            Asset {
                path: "v.mp4".into(),
                kind: MediaKind::Video,
                duration: 24000,
                has_audio: false,
                generator: None,
            },
        );
        p.clips
            .push(Clip::new("c".into(), "a".into(), 0, 0, 24000, 0));
        let set = |roto| Edit::SetRoto {
            id: "c".into(),
            roto,
        };
        let mut bad = mask();
        bad.width = 0;
        assert!(p.apply(&[set(Some(bad))]).is_err());
        assert!(p.clips[0].roto.is_none());
        p.apply(&[set(Some(mask()))]).unwrap();
        assert_eq!(p.version, 4);
        let saved = serde_json::to_string(&p).unwrap();
        let mut p: Project = serde_json::from_str(&saved).unwrap();
        p.apply(&[Edit::SplitClip {
            id: "c".into(),
            new_id: "d".into(),
            tick: 16000,
        }])
        .unwrap();
        let right = p.clips.iter().find(|c| c.id == "d").unwrap();
        assert_eq!(right.filter_source(pixels(), 0).unwrap()[(1, 0)][3], 64);
        assert!(crate::frame_plan::Sample::from_clip(right, 16000).filtered);
        p.apply(&[
            set(None),
            Edit::SetRoto {
                id: "d".into(),
                roto: None,
            },
        ])
        .unwrap();
        assert_eq!(p.version, 1);
    }
}

/// Replace a source-time interval, retaining both sides of any overlapping key.
/// The caller owns the draft until the project transaction validates.
impl Matte {
    pub fn paint_interval(&self, start: i64, end: i64, coverage: &[u8]) -> Result<Self> {
        ensure!(
            start >= 0
                && end > start
                && (self.width as u64) * (self.height as u64) == coverage.len() as u64,
            "Invalid brush window"
        );
        let mut next = self.clone();
        next.frames.clear();
        for f in &self.frames {
            if f.end <= start || f.start >= end {
                next.frames.push(f.clone());
                continue;
            }
            if f.start < start {
                next.frames.push(Frame {
                    end: start,
                    ..f.clone()
                });
            }
            if f.end > end {
                next.frames.push(Frame {
                    start: end,
                    ..f.clone()
                });
            }
        }
        next.frames.push(Frame {
            start,
            end,
            alpha: encode(coverage)?,
        });
        next.frames.sort_unstable_by_key(|f| f.start);
        next.validate()?;
        Ok(next)
    }
}

/// Round brush with a continuous center line, in source pixel coordinates.
pub fn stroke(
    alpha: &mut [u8],
    width: usize,
    from: [f32; 2],
    to: [f32; 2],
    radius: f32,
    softness: f32,
    erase: bool,
) {
    if width == 0 || alpha.is_empty() || alpha.len() % width != 0 || radius <= 0. {
        return;
    }
    let [x, y] = from;
    let [dx, dy] = [to[0] - x, to[1] - y];
    let norm = (dx * dx + dy * dy).max(f32::EPSILON);
    let bounds = |a: f32, b: f32, max: usize| {
        (a.min(b) - radius).floor() as usize..((a.max(b) + radius).ceil() as usize).min(max)
    };
    let feather = (radius * softness.clamp(0., 1.)).max(0.5);
    for j in bounds(y, to[1], alpha.len() / width) {
        for i in bounds(x, to[0], width) {
            let u = i as f32 + 0.5 - x;
            let v = j as f32 + 0.5 - y;
            let t = ((u * dx + v * dy) / norm).clamp(0., 1.);
            let d = ((u - t * dx).powi(2) + (v - t * dy).powi(2)).sqrt();
            let a = (255. * ((radius - d) / feather).clamp(0., 1.)).round() as u8;
            let p = &mut alpha[j * width + i];
            *p = if erase {
                (*p).min(255 - a)
            } else {
                (*p).max(a)
            };
        }
    }
}

#[cfg(test)]
mod brush_tests {
    use super::*;
    #[test]
    fn continuous_paint_erase_and_partial_replacement() {
        let mut alpha = vec![0; 64 * 32];
        stroke(&mut alpha, 64, [0., 16.], [64., 16.], 4., 0.2, false);
        assert!(alpha[16 * 64..17 * 64].iter().all(|v| *v == 255));
        let m = Matte {
            width: 64,
            height: 32,
            invert: true,
            passthrough: true,
            frames: vec![],
        }
        .paint_interval(5, 45, &alpha)
        .unwrap();
        stroke(&mut alpha, 64, [14., 16.], [14., 16.], 3., 0., true);
        assert_eq!(alpha[16 * 64 + 14], 0);
        let n = m.paint_interval(10, 20, &alpha).unwrap();
        assert!(n.invert && n.passthrough);
        assert_eq!(
            n.frames
                .iter()
                .map(|f| (f.start, f.end))
                .collect::<Vec<_>>(),
            [(5, 10), (10, 20), (20, 45)]
        );
        assert_eq!(n.frames[0].alpha, m.frames[0].alpha);
        assert_eq!(n.frames[2].alpha, m.frames[0].alpha);
        assert_eq!(decode(&n.frames[1].alpha, alpha.len()).unwrap(), alpha);
        assert!(m.paint_interval(2, 2, &alpha).is_err());
        assert!(m.paint_interval(4, 8, &alpha[..2]).is_err());
    }
}
