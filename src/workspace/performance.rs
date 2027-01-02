//! Measure work received by the workspace. No inference about monitor presentation.
use web_time::Instant;
#[derive(Default)]
pub(super) struct Metrics {
    start: Option<Instant>,
    request: Option<Instant>,
    updates: u32,
    frames: u32,
    ui_rate: f64,
    preview_rate: f64,
    latency_ms: f64,
}
impl Metrics {
    pub fn request(&mut self) {
        self.request = Some(Instant::now());
    }
    pub fn accept(&mut self, playing: bool) {
        if let Some(t) = self.request.take() {
            self.latency_ms = t.elapsed().as_secs_f64() * 1000.;
        }
        if playing {
            self.frames += 1;
        }
    }
    pub fn update(&mut self, playing: bool) {
        if !playing {
            self.start = None;
            self.updates = 0;
            self.frames = 0;
            return;
        }
        let now = Instant::now();
        if let Some(start) = self.start {
            self.updates += 1;
            let elapsed = now.duration_since(start).as_secs_f64();
            if elapsed >= 1. {
                self.ui_rate = self.updates as f64 / elapsed;
                self.preview_rate = self.frames as f64 / elapsed;
                self.updates = 0;
                self.frames = 0;
                self.start = Some(now);
            }
        } else {
            self.start = Some(now);
            self.ui_rate = 0.;
            self.preview_rate = 0.;
        }
    }
    pub fn label(&self) -> String {
        if self.start.is_some() {
            if self.ui_rate == 0. {
                return "Sampling playback…".into();
            }
            format!(
                "UI {:.0} Hz   •   Preview {:.1} fps",
                self.ui_rate, self.preview_rate
            )
        } else if self.latency_ms > 0. {
            format!("Preview  {:.1} ms", self.latency_ms)
        } else {
            "Preview  —".into()
        }
    }
}

// Bound both decoded bytes and retained GPUI atlas entries. Device textures
// hold a backing buffer in addition to the atlas allocation.
const MAX_FRAMES: usize = 180;
pub(super) fn capacity(w: u32, h: u32) -> usize {
    let bytes = u64::from(w)
        .saturating_mul(h.into())
        .saturating_mul(8)
        .max(1);
    ((256 * 1024 * 1024 / bytes) as usize).min(MAX_FRAMES)
}
#[derive(Default)]
pub(super) struct Cache {
    frames: std::collections::VecDeque<(u64, super::Texture, bool)>,
    pub warm: Option<(u64, u64)>,
}
impl Cache {
    pub fn get(&mut self, f: u64) -> Option<(super::Texture, bool)> {
        let at = self.frames.iter().position(|x| x.0 == f)?;
        let item = self.frames.remove(at)?;
        let hit = (item.1.clone(), item.2);
        self.frames.push_back(item);
        Some(hit)
    }
    pub fn put(&mut self, f: u64, image: super::Texture, device: bool, cap: usize) {
        if cap == 0 {
            return;
        }
        self.frames.retain(|x| x.0 != f);
        while self.frames.len() >= cap {
            self.frames.pop_front();
        }
        self.frames.push_back((f, image, device))
    }
    pub fn clear(&mut self) {
        self.frames.clear();
        self.warm = None
    }
}
impl super::Editor {
    pub(super) fn clear_previews(&mut self) {
        self.cache.clear();
        self.requested = None;
        self.displayed = None;
        self.last_image = None;
        self.scope_texture = None;
        self.cached = false;
    }
    pub(super) fn cache_range(&mut self) {
        if self.cache.warm.take().is_some() {
            self.status = "Caching stopped".into();
            return;
        }
        if self.p.clips.is_empty() && self.p.captions.is_empty() {
            self.status = "Add a clip before caching".into();
            return;
        }
        if self.media_tab == 3 {
            self.status = "Switch to Edit to cache a range".into();
            return;
        }
        let Some(range) = self.p.timeline_range else {
            self.status = "Set In and Out to cache a range".into();
            return;
        };
        let frame = |t| crate::timeline_tools::frame_at(self.p.fps, t, u64::MAX);
        let (start, end) = (frame(range.start), frame(range.end));
        let cap = capacity(self.p.width, self.p.height);
        if cap == 0 {
            self.status = "Canvas exceeds the cache budget".into();
            return;
        }
        if start >= end || end - start > cap as u64 {
            self.status = format!("Choose a range of 1–{cap} frames at this resolution");
            return;
        }
        self.stop_playback();
        self.cache.warm = Some((start, end));
        self.status = format!("Caching {} frames…", end - start);
    }
    pub(super) fn cache_next(&mut self, ctx: &super::Wake) {
        let Some((mut f, end)) = self.cache.warm else {
            return;
        };
        while f < end && self.cache.get(f).is_some() {
            f += 1;
        }
        if f == end {
            self.cache.warm = None;
            self.status = "Range cached · Shift + Space to review".into();
            ctx.request_repaint();
        } else {
            self.cache.warm = Some((f, end));
            self.prefetch = true;
            self.launch(ctx, Some(f), false)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_budget() {
        assert_eq!(capacity(1920, 1080), 16);
        assert_eq!(capacity(3840, 2160), 4);
        assert_eq!(capacity(128, 128), 180);
        assert_eq!(capacity(u32::MAX, u32::MAX), 0);
    }
}
