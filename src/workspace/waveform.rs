//! Source peaks, before clip gain, fades and mixer automation. Never store PCM in the view.
use super::{Editor, MediaKind, Receiver, Wake};
use gpui::{prelude::*, *};
use std::{
    collections::HashMap,
    sync::{mpsc, Arc},
};

pub(super) struct Peaks {
    pub duration: i64,
    values: Vec<f32>,
    scale: f32,
}
#[derive(Default)]
pub(super) struct Cache {
    entries: HashMap<String, Option<Arc<Peaks>>>,
    pending: Option<(String, Receiver<Option<Peaks>>)>,
}
impl Cache {
    pub fn invalidate(&mut self, id: &str) {
        self.entries.remove(id);
        if self.pending.as_ref().is_some_and(|(key, _)| key == id) {
            self.pending = None;
        }
    }
    pub fn get(&self, id: &str) -> Option<Arc<Peaks>> {
        self.entries.get(id)?.clone()
    }
}
impl Editor {
    pub(super) fn update_waveforms(&mut self, cx: &Wake) {
        let cache = &mut self.waves;
        if let Some((id, rx)) = &cache.pending {
            let peaks = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => None,
            };
            cache.entries.insert(id.clone(), peaks.map(Arc::new));
            cache.pending = None;
        }
        if self.is_playing() || self.exporting {
            return;
        }
        let Some(id) = self
            .monitor
            .iter()
            .map(|m| &m.id)
            .chain(
                self.p
                    .clips
                    .iter()
                    .filter(|c| c.includes_audio())
                    .map(|c| &c.asset),
            )
            .find(|id| {
                self.p
                    .assets
                    .get(*id)
                    .is_some_and(|a| a.has_audio || a.kind == MediaKind::Audio)
                    && !self.waves.entries.contains_key(*id)
            })
            .cloned()
        else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        super::source_peaks(cx, self, &id, tx);
        self.waves.pending = Some((id, rx));
    }
}
impl Peaks {
    pub(super) fn new(duration: i64, values: Vec<f32>) -> Self {
        let peak = values.iter().fold(0f32, |a, b| a.max(b.abs()));
        Self {
            duration,
            values,
            scale: 1. / peak.clamp(0.0625, 1.),
        }
    }
    fn amplitude(&self, start: i64, end: i64) -> (f32, f32) {
        if start >= self.duration || end <= start || self.duration <= 0 {
            return (0., 0.);
        }
        let n = self.values.len() / 2;
        let den = i128::from(self.duration);
        let bin = |tick: i64| i128::from(tick.clamp(0, self.duration)) * n as i128;
        let first = (bin(start) / den) as usize;
        let last = ((bin(end) + den - 1) / den) as usize;
        self.values[2 * first..2 * last]
            .chunks_exact(2)
            .fold((0., 0.), |(lo, hi), pair| {
                (lo.min(pair[0]), hi.max(pair[1]))
            })
    }
}
pub(super) fn strip(peaks: Arc<Peaks>, start: i64, duration: i64, color: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            let visible = b.intersect(&w.content_mask().bounds);
            let width = f32::from(b.size.width);
            let height = f32::from(b.size.height);
            if width <= 0.
                || height <= 0.
                || visible.size.width <= px(0.)
                || visible.size.height <= px(0.)
            {
                return;
            }
            let x0 = f32::from(visible.origin.x - b.origin.x).floor() as usize;
            let x1 = (x0 as f32 + f32::from(visible.size.width)).ceil() as usize;
            let tick = |x: usize| {
                start + ((x as f64 / width as f64).min(1.) * duration as f64).round() as i64
            };
            let half = height / 2.;
            for x in (x0..x1).step_by(2) {
                let (low, high) = peaks.amplitude(tick(x), tick(x + 2));
                let (low, high) = (low * peaks.scale, high * peaks.scale);
                let origin = b.origin + point(px(x as f32), px(half * (1. - high)));
                w.paint_quad(fill(
                    Bounds::new(origin, size(px(1.6), px(((high - low) * half).max(1.)))),
                    rgb(color),
                ));
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::Peaks;
    #[test]
    fn zoom_and_trim_use_source_time() {
        let p = Peaks {
            duration: 4000,
            scale: 1.,
            values: vec![0., 0., -1., 0.5, -0.2, 0.1, 0., 0.],
        };
        assert_eq!(p.amplitude(1000, 2000), (-1., 0.5));
        assert_eq!(p.amplitude(2000, 4000), (-0.2, 0.1));
        assert_eq!(p.amplitude(0, 4000), (-1., 0.5));
        assert_eq!(p.amplitude(4000, 4500), (0., 0.));
    }
}
