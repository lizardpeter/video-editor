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
    timings: Breakdown,
}
/// Optional wall-clock trace. The remainder includes event dispatch, layout,
/// drawing, presentation and idle time. It is not a GPU timestamp.
#[derive(Default)]
struct Breakdown {
    render_ms: f64,
    worker_jobs: u32,
    workspace_ms: f64,
    cache_hits: u32,
}
impl Metrics {
    pub fn workspace(&mut self, start: Instant) {
        self.timings.workspace_ms += start.elapsed().as_secs_f64() * 1000.;
    }
    pub fn worker(&mut self, elapsed: std::time::Duration) {
        self.timings.worker_jobs += 1;
        self.timings.render_ms += elapsed.as_secs_f64() * 1000.;
    }
    pub fn hit(&mut self) {
        self.timings.cache_hits += 1;
    }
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
                if super::tracing() {
                    let t = std::mem::take(&mut self.timings);
                    super::log_timings(format_args!("playback ui_hz={:.2} preview_fps={:.2} build_ui_ms={:.2} render_ms={:.2} jobs={} hits={}",
                        self.ui_rate, self.preview_rate, t.workspace_ms / self.updates.max(1) as f64,
                        t.render_ms / t.worker_jobs.max(1) as f64, t.worker_jobs, t.cache_hits));
                }
                self.updates = 0;
                self.frames = 0;
                self.start = Some(now);
            }
        } else {
            self.start = Some(now);
            self.timings = Breakdown::default();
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Quality {
    #[default]
    Full,
    Half,
    Quarter,
}
impl Quality {
    fn next(self) -> Self {
        match self {
            Self::Full => Self::Half,
            Self::Half => Self::Quarter,
            Self::Quarter => Self::Full,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "Full",
            Self::Half => "Half",
            Self::Quarter => "Quarter",
        }
    }
    fn divisor(self) -> u32 {
        match self {
            Self::Full => 1,
            Self::Half => 2,
            Self::Quarter => 4,
        }
    }
    fn size(self, w: u32, h: u32) -> (u32, u32) {
        let divisor = self.divisor();
        // Round to an even canvas for the native media and fallback renderers.
        let dim = |n: u32| ((n + divisor) / (2 * divisor)).max(1) * 2;
        (dim(w), dim(h))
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
    fn effective_quality(&self) -> Quality {
        if self.media_tab == 3 {
            Quality::Full
        } else {
            self.quality
        }
    }
    pub(super) fn preview_divisor(&self) -> u32 {
        self.effective_quality().divisor()
    }
    pub(super) fn preview_size(&self) -> (u32, u32) {
        self.effective_quality().size(self.p.width, self.p.height)
    }
    pub(super) fn cache_capacity(&self) -> usize {
        let (w, h) = self.preview_size();
        capacity(w, h)
    }
    pub(super) fn cycle_quality(&mut self) {
        if self.media_tab == 3 {
            self.status = "Color scopes always use full resolution".into();
            return;
        }
        self.quality = self.quality.next();
        self.clear_previews();
        let (w, h) = self.preview_size();
        self.status = format!(
            "{} preview · {w} × {h} · Cache up to {} frames",
            self.quality.label(),
            self.cache_capacity()
        );
    }
    pub(super) fn clear_previews(&mut self) {
        self.reset_renderer();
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
        let cap = self.cache_capacity();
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
    fn even_preview_sizes_are_bounded() {
        assert_eq!(Quality::Quarter.size(2, 2), (2, 2));
        assert_eq!(Quality::Quarter.size(1080, 1920), (270, 480));
        assert_eq!(Quality::Half.size(382, 214), (192, 108));
        assert_eq!(Quality::Quarter.size(3840, 2160), (960, 540));
    }
    #[test]
    fn cache_budget() {
        assert_eq!(capacity(1920, 1080), 16);
        assert_eq!(capacity(3840, 2160), 4);
        assert_eq!(capacity(128, 128), 180);
        assert_eq!(capacity(u32::MAX, u32::MAX), 0);
    }
}
