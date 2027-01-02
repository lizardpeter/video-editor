//! Guided translation tracking in the rendered canvas. Keep only two small templates.
//! Accepted positions become ordinary editable timeline layers.
use crate::{
    animation::{Curve, Easing, Keyframe, LayerMode, LayerSettings},
    generator::Generator,
    raster::MaskKind,
    Asset, Clip, Edit, MediaKind, MotionLayerTrack, Project, Property,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

pub const LIMIT: usize = 600;
pub fn resolution(p: &Project) -> (usize, usize) {
    let scale = 320. / p.width.max(p.height) as f64;
    (
        ((p.width as f64 * scale).round() as usize).max(1),
        ((p.height as f64 * scale).round() as usize).max(1),
    )
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub score: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Path {
    pub first: u64,
    pub size: [f64; 2],
    pub points: Vec<Point>,
    pub stop: Option<String>,
}

// Choose a chroma axis when the subject separates more clearly by color
// than by brightness. Keep the same projection throughout a run.
#[derive(Clone, Copy)]
enum Channel {
    Luma,
    RedBlue,
    RedGreen,
    GreenBlue,
}
impl Channel {
    fn project(self, rgb: &[u8]) -> Vec<u8> {
        rgb.chunks_exact(3)
            .map(|px| {
                let (r, g, b) = (px[0] as i32, px[1] as i32, px[2] as i32);
                (match self {
                    Self::Luma => (77 * r + 150 * g + 29 * b) >> 8,
                    Self::RedBlue => (r - b + 255) / 2,
                    Self::RedGreen => (r - g + 255) / 2,
                    Self::GreenBlue => (g - b + 255) / 2,
                }) as u8
            })
            .collect()
    }
    fn choose(
        data: &[u8],
        left: usize,
        top: usize,
        w: usize,
        bw: usize,
        bh: usize,
    ) -> (Self, Vec<u8>) {
        let mut best = (Self::Luma, vec![]);
        let mut quality = -1.;
        for ch in [Self::Luma, Self::RedBlue, Self::RedGreen, Self::GreenBlue] {
            let pixels = ch.project(data);
            let mut sums = [0.; 2];
            let mut counts = [0.; 2];
            for j in 0..bh {
                for i in 0..bw {
                    let center =
                        (i >= bw / 3 && i < 2 * bw / 3 && j >= bh / 3 && j < 2 * bh / 3) as usize;
                    sums[center] += pixels[(j + top) * w + left + i] as f64;
                    counts[center] += 1.;
                }
            }
            let score = (sums[0] / counts[0] - sums[1] / counts[1]).abs()
                + if matches!(ch, Self::Luma) { 12. } else { 0. };
            if score > quality {
                quality = score;
                best = (ch, pixels)
            }
        }
        best
    }
}

#[derive(Clone)]
struct Patch {
    values: Vec<f64>,
    norm: f64,
}
impl Patch {
    fn read(data: &[u8], start: usize, offsets: &[usize]) -> Result<Self> {
        let mean =
            offsets.iter().map(|&i| data[start + i] as f64).sum::<f64>() / offsets.len() as f64;
        let values: Vec<_> = offsets
            .iter()
            .map(|&i| data[start + i] as f64 - mean)
            .collect();
        let norm = values.iter().map(|v| v * v).sum::<f64>().sqrt();
        ensure!(
            norm >= 6. * (values.len() as f64).sqrt(),
            "Low contrast. Select a distinctive detail."
        );
        Ok(Self { values, norm })
    }
}
// A rotating subject can change silhouette faster than a template can adapt.
// Follow the centroid of a strong, isolated color accent when present.
struct Accent {
    channel: usize,
    mass: f64,
    recent_mass: f64,
    center: (f64, f64),
}
impl Accent {
    fn measure(channel: usize, data: &[u8], stride: usize, rect: [usize; 4]) -> (f64, f64, f64) {
        let [left, top, w, h] = rect;
        let (mut mass, mut x, mut y) = (0., 0., 0.);
        for j in top..top + h {
            for i in left..left + w {
                let k = (j * stride + i) * 3;
                let v = data[k + channel] as f64
                    - data[k + (channel + 1) % 3].max(data[k + (channel + 2) % 3]) as f64;
                let weight = (v - 42.).clamp(0., 100.);
                x += i as f64 * weight;
                y += j as f64 * weight;
                mass += weight;
            }
        }
        (mass, x / mass.max(1.), y / mass.max(1.))
    }
    fn detect(data: &[u8], stride: usize, rect: [usize; 4]) -> Option<Self> {
        let [l, t, w, h] = rect;
        let mut best = None;
        let mut highest = 0.;
        for channel in 0..3 {
            let (mass, x, y) = Self::measure(channel, data, stride, rect);
            let (inner, _, _) =
                Self::measure(channel, data, stride, [l + w / 4, t + h / 4, w / 2, h / 2]);
            let density = mass / (w * h) as f64;
            if (4.0..=52.).contains(&density) && inner > 0.30 * mass && inner > highest {
                best = Some(Self {
                    channel,
                    mass,
                    recent_mass: mass,
                    center: (x, y),
                });
                highest = inner;
            }
        }
        best
    }
}
pub struct Tracker {
    accent: Option<Accent>,
    channel: Channel,
    w: usize,
    h: usize,
    bw: usize,
    bh: usize,
    offsets: Vec<usize>,
    anchor: Patch,
    prev: Patch,
    pos: (i32, i32),
    velocity: (i32, i32),
    pub path: Path,
}
impl Tracker {
    pub fn new(p: &Project, first: u64, rect: [f64; 4], data: &[u8]) -> Result<Self> {
        let (w, h) = resolution(p);
        ensure!(
            data.len() == w * h * 3 && p.fps.frame_tick(first)? < p.duration,
            "Invalid tracking frame"
        );
        let [x, y, a, b] = rect;
        ensure!(
            x >= 0. && y >= 0. && x + a <= 1. && y + b <= 1. && a > 0. && b > 0.,
            "Use normalized left, top, width and height inside the frame"
        );
        let bw = (a * w as f64).round() as usize;
        let bh = (b * h as f64).round() as usize;
        ensure!(
            bw >= 7 && bh >= 7 && bw <= w / 2 && bh <= h / 2,
            "Choose a detail at least 7 analysis pixels wide and tall, up to half the frame"
        );
        let left = ((x * w as f64).round() as usize).min(w - bw);
        let top = ((y * h as f64).round() as usize).min(h - bh);
        let mut offsets = vec![];
        for j in (0..bh).step_by(bh.div_ceil(20)) {
            for i in (0..bw).step_by(bw.div_ceil(20)) {
                offsets.push(j * w + i)
            }
        }
        let accent = Accent::detect(data, w, [left, top, bw, bh]);
        let (channel, pixels) = Channel::choose(data, left, top, w, bw, bh);
        let anchor = Patch::read(&pixels, top * w + left, &offsets)?;
        let path = Path {
            first,
            size: [a, b],
            points: vec![Point {
                x: x + a / 2.,
                y: y + b / 2.,
                score: 1.,
            }],
            stop: None,
        };
        Ok(Self {
            accent,
            channel,
            w,
            h,
            bw,
            bh,
            offsets,
            prev: anchor.clone(),
            anchor,
            pos: (left as i32, top as i32),
            velocity: (0, 0),
            path,
        })
    }
    fn score(&self, data: &[u8], start: usize) -> (f64, f64) {
        let (mut s, mut sq, mut recent, mut original) = (0., 0., 0., 0.);
        for ((&i, &r), &o) in self
            .offsets
            .iter()
            .zip(&self.prev.values)
            .zip(&self.anchor.values)
        {
            let v = data[start + i] as f64;
            s += v;
            sq += v * v;
            recent += v * r;
            original += v * o;
        }
        let n = self.offsets.len() as f64;
        let energy = sq - s * s / n;
        if energy < 36. * n {
            return (-1., -1.);
        }
        let norm = energy.sqrt();
        (
            recent / (norm * self.prev.norm),
            original / (norm * self.anchor.norm),
        )
    }
    pub fn step(&mut self, data: &[u8]) -> Result<bool> {
        self.attempt(data, 0)
    }
    fn attempt(&mut self, data: &[u8], gap: usize) -> Result<bool> {
        ensure!(
            self.path.stop.is_none()
                && self.path.points.len() < LIMIT
                && data.len() == self.w * self.h * 3,
            "Invalid tracking step"
        );
        let dt = gap as i32 + 1;
        let recovering = gap > 0;
        let predict = |v: i32| v * dt;
        let speed = |d: f64| (d / dt as f64).round().clamp(-14., 14.) as i32;
        if let Some(accent) = &mut self.accent {
            // Search around the observed color, preserving the user's offset in the
            // output. Centering the search on an off-axis box clips the subject
            // and compounds the centroid error during a turn.
            let window = |center: f64, v: i32, extent: usize, limit: usize| {
                (center + 0.5 + predict(v) as f64 - extent as f64 / 2.)
                    .round()
                    .clamp(0., (limit - extent) as f64) as usize
            };
            let left = window(accent.center.0, self.velocity.0, self.bw, self.w);
            let top = window(accent.center.1, self.velocity.1, self.bh, self.h);
            let (mass, cx, cy) =
                Accent::measure(accent.channel, data, self.w, [left, top, self.bw, self.bh]);
            let ratio = mass / accent.mass;
            let dx = cx - accent.center.0;
            let dy = cy - accent.center.1;
            let prev = self.path.points.last().unwrap();
            let next = Point {
                x: prev.x + dx / self.w as f64,
                y: prev.y + dy / self.h as f64,
                score: ratio.min(1. / ratio),
            };
            let (a, b) = (self.path.size[0] / 2., self.path.size[1] / 2.);
            if !(0.5..=1.9).contains(&ratio)
                || (recovering && !(0.75..=1.33).contains(&(mass / accent.recent_mass)))
                || dx.abs().max(dy.abs()) > 32. * dt as f64
                || !(a..=1. - a).contains(&next.x)
                || !(b..=1. - b).contains(&next.y)
            {
                self.path.stop = Some("Color area changed or left the frame".into());
                return Ok(false);
            }
            self.velocity = (speed(dx), speed(dy));
            accent.recent_mass = mass;
            accent.center = (cx, cy);
            self.path.points.push(next);
            return Ok(true);
        }
        let pixels = self.channel.project(data);
        let data = &pixels[..];
        let (x, y) = self.pos;
        let cx = (x + predict(self.velocity.0)).clamp(0, (self.w - self.bw) as i32);
        let cy = (y + predict(self.velocity.1)).clamp(0, (self.h - self.bh) as i32);
        let mut matches = Vec::with_capacity(37 * 37);
        for j in (cy - 18).max(0)..=(cy + 18).min((self.h - self.bh) as i32) {
            for i in (cx - 18).max(0)..=(cx + 18).min((self.w - self.bw) as i32) {
                let (r, a) = self.score(data, j as usize * self.w + i as usize);
                let score = 0.72 * r + 0.28 * a;
                matches.push((score, r, a, i, j));
            }
        }
        let &(score, recent, anchor, i, j) = matches
            .iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .context("Tracking window left the frame")?;
        let ambiguous = matches.iter().any(|&(s, _, _, u, v)| {
            score - s < 0.025
                && ((u - i).unsigned_abs() as usize > (self.bw / 3).max(3)
                    || (v - j).unsigned_abs() as usize > (self.bh / 3).max(3))
        });
        let reason = if recent < 0.68
            || anchor < 0.28
            || score < 0.61
            || (recovering && (anchor < 0.72 || recent < 0.8))
        {
            Some("Lost contrast or appearance changed")
        } else if ambiguous {
            Some("Ambiguous match")
        } else {
            None
        };
        if let Some(reason) = reason {
            self.path.stop = Some(reason.into());
            return Ok(false);
        }
        let prev = self.path.points.last().unwrap();
        let point = Point {
            x: prev.x + (i - x) as f64 / self.w as f64,
            y: prev.y + (j - y) as f64 / self.h as f64,
            score: score.min(1.),
        };
        self.prev = Patch::read(data, j as usize * self.w + i as usize, &self.offsets)?;
        self.velocity = (speed((i - x) as f64), speed((j - y) as f64));
        self.pos = (i, j);
        self.path.points.push(point);
        Ok(true)
    }
}

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum Output {
    Spotlight {
        track: i32,
        opacity: f64,
        feather: f64,
    },
    Cover {
        track: i32,
    },
    Attach {
        target: String,
    },
}
fn guard(c: &Clip) -> Edit {
    Edit::AssertClipWindow {
        id: c.id.clone(),
        asset: c.asset.clone(),
        track: c.track,
        start: c.start,
        source_in: c.source_in,
        duration: c.duration,
    }
}
impl Path {
    pub fn edits(&self, p: &Project, source: &str, id: &str, out: Output) -> Result<Vec<Edit>> {
        self.sized_edits(p, source, id, out, &vec![self.size; self.points.len()])
    }
    fn sized_edits(
        &self,
        p: &Project,
        source: &str,
        id: &str,
        out: Output,
        sizes: &[[f64; 2]],
    ) -> Result<Vec<Edit>> {
        let n = self.points.len();
        ensure!((2..=LIMIT).contains(&n), "Need at least two tracked frames");
        ensure!(sizes.len() == n, "Missing tracking sizes");
        let [w, h] = self.size;
        ensure!(
            w > 0.
                && h > 0.
                && w <= 0.5
                && h <= 0.5
                && self
                    .points
                    .iter()
                    .all(|v| (-0.01..=1.01).contains(&v.x) && (-0.01..=1.01).contains(&v.y)),
            "Invalid path"
        );
        let start = p.fps.frame_tick(self.first)?;
        let end = p
            .fps
            .frame_tick(self.first.checked_add(n as u64).context("Frame overflow")?)?
            .min(p.duration);
        let last = p.fps.frame_tick(self.first + n as u64 - 1)?;
        let clip = |key: &str| -> Result<&Clip> {
            let c = p
                .clips
                .iter()
                .find(|c| c.id == key)
                .context("Unknown clip")?;
            ensure!(
                c.includes_video() && p.assets[&c.asset].kind != MediaKind::Audio
                    && p.track_visible(c.track)
                    && c.start <= start
                    && last < end
                    && last < c.end().unwrap(),
                "Stay inside one visible picture clip"
            );
            Ok(c)
        };
        let src = clip(source)?;
        let end = end.min(src.end().unwrap());
        let mut ops = vec![guard(src)];
        let mut tracks = vec![];
        let mut add =
            |property, mode, origin: i64, eval: &dyn Fn(&Point, [f64; 2]) -> f64| -> Result<()> {
                let mut keys = vec![];
                for (i, pt) in self.points.iter().enumerate() {
                    keys.push(Keyframe {
                        tick: p.fps.frame_tick(self.first + i as u64)? - origin,
                        value: eval(pt, sizes[i]),
                        easing: Easing::Linear,
                    });
                }
                tracks.push(MotionLayerTrack {
                    property,
                    mode,
                    keys,
                });
                Ok(())
            };
        let mut settings = LayerSettings {
            name: "Subject track".into(),
            ..Default::default()
        };
        let layer_clip = match out {
            Output::Attach { target } => {
                let dst = clip(&target)?;
                ensure!(
                    source != target && dst.surface.is_none(),
                    "Choose a separate unpinned overlay"
                );
                ops.push(guard(dst));
                let first = self.points[0];
                add(Property::X, LayerMode::Add, dst.start, &|v, _| {
                    (v.x - first.x) * p.width as f64
                })?;
                add(Property::Y, LayerMode::Add, dst.start, &|v, _| {
                    (v.y - first.y) * p.height as f64
                })?;
                if sizes.iter().any(|v| *v != self.size) {
                    add(Property::ScaleX, LayerMode::Multiply, dst.start, &|_, s| {
                        s[0] / w
                    })?;
                    add(Property::ScaleY, LayerMode::Multiply, dst.start, &|_, s| {
                        s[1] / h
                    })?;
                }
                target
            }
            Output::Spotlight { track, .. } | Output::Cover { track } => {
                ensure!(
                    track > src.track
                        && p.track_visible(track)
                        && !p.track_locked(track)
                        && !p
                            .clips
                            .iter()
                            .any(|c| c.track == track && c.start < end && c.end().unwrap() > start),
                    "Choose an empty, visible, unlocked track above the subject"
                );
                ensure!(
                    !p.assets.contains_key(id) && !p.clips.iter().any(|c| c.id == id),
                    "Choose an unused layer ID"
                );
                let (opacity, feather, spot) = match out {
                    Output::Spotlight {
                        opacity, feather, ..
                    } => (opacity, feather, true),
                    _ => (1., 0., false),
                };
                ensure!(
                    (0.0..=1.).contains(&opacity) && (0.0..=0.5).contains(&feather),
                    "Invalid mask settings"
                );
                let mut c = Clip::new(id.into(), id.into(), start, 0, end - start, track);
                c.mask.kind = if spot {
                    MaskKind::Ellipse
                } else {
                    MaskKind::Rectangle
                };
                c.mask.invert = spot;
                c.mask.feather = Curve::constant(feather);
                c.opacity = Curve::constant(opacity);
                let g = Generator {
                    width: 2,
                    height: 2,
                    color_a: [0, 0, 0, 255],
                    ..Default::default()
                };
                // A fitted square spans the short axis. Expand it to the exact canvas.
                let side = p.width.min(p.height) as f64;
                c.scale_x = Curve::constant(p.width as f64 / side);
                c.scale_y = Curve::constant(p.height as f64 / side);
                ensure!(
                    p.width.max(p.height) as f64 <= 16. * side,
                    "Canvas too narrow for a tracking mask"
                );
                ops.push(Edit::AddAsset {
                    id: id.into(),
                    asset: Asset::generated("Tracked matte".into(), end - start, g),
                });
                ops.push(Edit::AddClip { clip: c });
                add(
                    Property::MaskLeft,
                    LayerMode::Override,
                    start,
                    &|v, [w, _]| v.x - w / 2.,
                )?;
                add(
                    Property::MaskRight,
                    LayerMode::Override,
                    start,
                    &|v, [w, _]| v.x + w / 2.,
                )?;
                add(
                    Property::MaskTop,
                    LayerMode::Override,
                    start,
                    &|v, [_, h]| v.y - h / 2.,
                )?;
                add(
                    Property::MaskBottom,
                    LayerMode::Override,
                    start,
                    &|v, [_, h]| v.y + h / 2.,
                )?;
                settings.hold_after = true;
                id.into()
            }
        };
        ops.push(Edit::AddMotionLayer {
            id: layer_clip,
            layer_id: id.into(),
            settings,
            tracks,
        });
        let mut trial = p.clone();
        trial.apply(&ops)?;
        Ok(ops)
    }
}

/// Absolute, zero-based correction frame and normalized canvas rectangle.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    pub frame: u64,
    pub rect: [f64; 4],
}

/// The exported path stays contiguous. Missing samples are never emitted
/// unless a later measurement or an explicit guide closes the gap.
#[derive(Serialize)]
pub struct Report {
    #[serde(flatten)]
    pub path: Path,
    pub sizes: Vec<[f64; 2]>,
    pub guides: Vec<Guide>,
    pub interpolated: Vec<u64>,
    pub recovered: Vec<u64>,
}

pub struct Guided {
    tracker: Tracker,
    next: u64,
    max_gap: usize,
    pub report: Report,
}

impl Guided {
    pub fn new(
        p: &Project,
        first: u64,
        rect: [f64; 4],
        data: &[u8],
        max_gap: usize,
    ) -> Result<Self> {
        ensure!(max_gap <= 12, "Recovery must be 0–12 frames");
        let tracker = Tracker::new(p, first, rect, data)?;
        let report = Report {
            path: tracker.path.clone(),
            sizes: vec![tracker.path.size],
            guides: vec![Guide { frame: first, rect }],
            interpolated: vec![],
            recovered: vec![],
        };
        Ok(Self {
            tracker,
            next: first.checked_add(1).context("Frame overflow")?,
            max_gap,
            report,
        })
    }

    /// False means stop, unless the caller has a later explicit guide.
    pub fn step(&mut self, data: &[u8]) -> Result<bool> {
        let path = &self.report.path;
        ensure!(
            self.next - path.first < LIMIT as u64,
            "Tracking limit reached"
        );
        let gap = (self.next - path.first) as usize - path.points.len();
        if gap > self.max_gap {
            return Ok(false);
        }
        // Failed attempts leave the templates and velocity untouched.
        self.tracker.path.stop = None;
        if !self.tracker.attempt(data, gap)? {
            if gap == 0 {
                self.report.path.stop = self.tracker.path.stop.clone();
            }
            self.next += 1;
            return Ok(gap < self.max_gap);
        }
        if gap > 0 {
            self.report.recovered.push(self.next);
        }
        self.append(self.next, *self.tracker.path.points.last().unwrap());
        Ok(true)
    }

    pub fn correct(&mut self, p: &Project, guide: Guide, data: &[u8]) -> Result<()> {
        let first = self.report.path.first;
        ensure!(
            guide.frame >= self.next && guide.frame - first < LIMIT as u64,
            "Correction must be later and inside the tracking range"
        );
        let tracker = Tracker::new(p, guide.frame, guide.rect, data)?;
        self.tracker = tracker;
        self.append(guide.frame, self.tracker.path.points[0]);
        // Interpolate scale between explicit guides, holding the last size
        // until a new guide is committed. Never infer zoom from color mass.
        let start = (self.report.guides.last().unwrap().frame - first) as usize;
        let end = (guide.frame - first) as usize;
        let sizes = &mut self.report.sizes;
        let from = sizes[start];
        let to = sizes[end];
        for (i, size) in sizes[start + 1..end].iter_mut().enumerate() {
            let t = (i + 1) as f64 / (end - start) as f64;
            *size = std::array::from_fn(|j| from[j] + t * (to[j] - from[j]));
        }
        self.report.guides.push(guide);
        Ok(())
    }

    fn append(&mut self, frame: u64, pt: Point) {
        let r = &mut self.report;
        let last = *r.path.points.last().unwrap();
        let start = r.path.first + r.path.points.len() as u64 - 1;
        for f in start + 1..frame {
            let t = (f - start) as f64 / (frame - start) as f64;
            r.interpolated.push(f);
            r.path.points.push(Point {
                x: last.x + t * (pt.x - last.x),
                y: last.y + t * (pt.y - last.y),
                score: 0.,
            });
            r.sizes.push(self.tracker.path.size);
        }
        r.path.points.push(pt);
        r.sizes.push(self.tracker.path.size);
        r.path.stop = None;
        self.next = frame + 1;
    }

    pub fn edits(&self, p: &Project, source: &str, id: &str, out: Output) -> Result<Vec<Edit>> {
        ensure!(
            self.report.interpolated.is_empty() || !matches!(out, Output::Cover { .. }),
            "A cover cannot bridge unobserved frames. Mark each missing frame or split the pass."
        );
        self.report
            .path
            .sized_edits(p, source, id, out, &self.report.sizes)
    }
}
