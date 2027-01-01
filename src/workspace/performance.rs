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
