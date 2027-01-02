//! Source monitor. Marks are local to a take and independent of program in/out.
use super::{
    view::{self, Texture, Wake, Workspace},
    widgets, Editor, MediaKind, Receiver, SourceReader,
};
use gpui::{prelude::*, *};
use std::sync::mpsc;

type Pending = (u64, Receiver<Result<image::RgbaImage, String>>);
pub(super) struct Monitor {
    pub id: String,
    pub(super) frame: u64,
    pub(super) last: u64,
    reader: SourceReader,
    target: i32,
    streams: crate::Streams,
    first: u64,
    pub(super) out: u64,
    tex: Option<Texture>,
    shown: Option<u64>,
    pending: Option<Pending>,
    error: Option<String>,
    dragging: bool,
    bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
}
impl Monitor {
    fn position(&mut self, pos: Point<Pixels>) {
        let b = self.bounds.get();
        let ratio = (f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.)).clamp(0., 1.);
        self.frame = (ratio as f64 * self.last as f64).round() as u64;
    }
}
impl Editor {
    pub(super) fn inspect_source(&mut self, id: String) {
        let Some(a) = self.p.assets.get(&id) else {
            return;
        };
        if a.generator.is_some() || self.exporting {
            return;
        }
        let last = ((i128::from(a.duration) * i128::from(self.p.fps.num) - 1)
            / (i128::from(crate::TICKS_PER_SECOND) * i128::from(self.p.fps.den)))
        .max(0) as u64;
        self.stop_playback();
        self.clear_source_cache();
        self.status = "Ready".into();
        let target = self
            .p
            .clips
            .iter()
            .find(|c| Some(&c.id) == self.selected.as_ref())
            .map(|c| c.track)
            .unwrap_or_else(|| self.destinations()[0]);
        self.monitor = Some(Monitor {
            reader: Default::default(),
            target,
            streams: crate::Streams::All,
            id,
            frame: 0,
            last,
            first: 0,
            out: last,
            tex: None,
            shown: None,
            pending: None,
            error: None,
            dragging: false,
            bounds: Default::default(),
        });
    }
    fn destinations(&self) -> Vec<i32> {
        let mut lanes: Vec<_> = self
            .p
            .tracks
            .keys()
            .copied()
            .chain(self.p.clips.iter().map(|c| c.track))
            .collect();
        lanes.sort_unstable();
        lanes.dedup();
        if lanes.is_empty() {
            lanes.push(0);
        }
        lanes
    }
    pub(super) fn monitor_action(&mut self, cmd: &str) {
        if self.monitor.is_none() {
            return;
        }
        if cmd == "source-streams" {
            use crate::Streams;
            let m = self.monitor.as_mut().unwrap();
            let a = &self.p.assets[&m.id];
            if a.kind == MediaKind::Video && a.has_audio {
                m.streams = match m.streams {
                    Streams::All => Streams::Video,
                    Streams::Video => Streams::Audio,
                    Streams::Audio => Streams::All,
                };
            }
            return;
        }
        if cmd == "target" {
            let tracks = self.destinations();
            let m = self.monitor.as_mut().unwrap();
            let at = tracks.iter().position(|t| *t == m.target).unwrap_or(0);
            m.target = tracks[(at + 1) % tracks.len()];
            self.status = "Ready".into();
            return;
        }
        if matches!(cmd, "play" | "start" | "play-range") {
            if self.is_playing() && cmd != "play-range" {
                if cmd == "play" {
                    self.stop_playback()
                }
                return;
            }
            self.stop_playback();
            let m = self.monitor.as_mut().unwrap();
            if cmd == "play-range" || m.frame >= m.out {
                m.frame = m.first
            }
            self.playback_end = Some(m.out + 1);
            self.start_playback();
            return;
        }
        if cmd != "mark-in" {
            self.stop_playback();
        }
        if cmd == "cancel" {
            self.clear_source_cache();
        }

        let Some(m) = self.monitor.as_mut() else {
            return;
        };
        match cmd {
            "cancel" => {
                self.monitor = None;
                self.status = "Ready".into()
            }
            "audio" => self.audio_enabled = !self.audio_enabled,
            "prev" => m.frame = m.frame.saturating_sub(1),
            "next" => m.frame = (m.frame + 1).min(m.last),
            "first" => m.frame = 0,
            "last" => m.frame = m.last,
            "mark-in" => {
                m.first = m.frame;
                if m.first > m.out {
                    m.out = m.last
                }
            }
            "mark-out" => {
                m.out = m.frame;
                if m.out < m.first {
                    m.first = 0
                }
            }
            "clear-range" => {
                m.first = 0;
                m.out = m.last;
            }
            "insert-source" | "insert" | "overwrite" => {
                use crate::assembly::Placement;
                let target = match cmd {
                    "insert" => Some((m.target, Placement::Insert)),
                    "overwrite" => Some((m.target, Placement::Overwrite)),
                    _ => None,
                };
                let id = m.id.clone();
                let start = self.p.fps.frame_tick(m.first).unwrap_or(0);
                let duration = self.p.assets[&id].duration;
                let end = self
                    .p
                    .fps
                    .frame_tick(m.out + 1)
                    .unwrap_or(duration)
                    .min(duration);
                let rev = self.revision;
                let streams = m.streams;
                self.place_source(id, start, end - start, target, streams);
                if self.revision != rev {
                    self.monitor = None;
                    self.clear_source_cache();
                }
            }
            _ => {}
        }
    }
    fn update_source(&mut self, ctx: &Wake) {
        let playing = self.is_playing();
        let Some(mut m) = self.monitor.take() else {
            return;
        };
        let Some(a) = self.p.assets.get(&m.id) else {
            return;
        };
        let tick = if a.kind == MediaKind::Image {
            0
        } else {
            m.frame
        };
        if let Some((f, rx)) = &m.pending {
            let result = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(_) => Some(Err("Source decoder closed".into())),
            };
            if let Some(result) = result {
                if *f == tick || (playing && self.is_playing() && *f < tick) {
                    m.shown = Some(tick);
                    match result {
                        Ok(image) => {
                            m.tex = Some(view::texture(image, ctx));
                            m.error = None;
                        }
                        Err(error) => {
                            m.tex = None;
                            m.error = Some(error);
                        }
                    }
                }
                m.pending = None;
            }
        }
        if a.kind != MediaKind::Audio && m.shown != Some(tick) && m.pending.is_none() {
            let (tx, rx) = mpsc::channel();
            m.reader.request(
                ctx,
                self,
                &m.id,
                self.p.fps.frame_tick(tick).unwrap_or(0),
                tx,
            );
            m.pending = Some((tick, rx));
        }
        self.monitor = Some(m);
    }
}
impl Workspace {
    pub(super) fn source_drag(&mut self, pos: Point<Pixels>, end: bool) -> bool {
        let Some(m) = self.editor.monitor.as_mut() else {
            return false;
        };
        if m.dragging {
            m.position(pos);
            m.dragging = !end;
        }
        true
    }
    pub(super) fn source_view(&mut self, cx: &mut Context<Self>) -> Div {
        self.editor.update_source(&self.wake);
        let e = &self.editor;
        let Some(m) = &e.monitor else { return div() };
        let asset = &e.p.assets[&m.id];
        let name = asset
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let tc = |f| widgets::timecode(f, e.p.fps);
        let small = self.width < 720.;
        let mut preview = view::column()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(rgb(0x060b16))
            .rounded_lg()
            .overflow_hidden()
            .items_center()
            .justify_center();
        if let Some(peaks) = e
            .waves
            .get(&m.id)
            .filter(|_| asset.kind == MediaKind::Audio)
        {
            preview = preview.child(div().w_full().h(px(140.)).child(super::waveform::strip(
                peaks,
                0,
                asset.duration,
                0x65edd3,
            )));
        } else if asset.kind == MediaKind::Audio {
            preview = preview.child("Source audio");
        } else if let Some(err) = &m.error {
            preview = preview.child(err.clone());
        } else if let Some(tex) = &m.tex {
            preview = preview.child(img(tex.image()).size_full().object_fit(ObjectFit::Contain));
        } else {
            preview = preview.child("Opening source…");
        }
        let ratio = |f: u64| f as f32 / (m.last + 1) as f32;
        let bounds = m.bounds.clone();
        let mut scrub = div()
            .relative()
            .w_full()
            .flex_none()
            .h(px(44.))
            .rounded_md()
            .overflow_hidden()
            .bg(rgb(0x0b1228))
            .cursor_pointer()
            .child(
                canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .size_full()
                    .absolute(),
            )
            .child(
                div()
                    .absolute()
                    .h_full()
                    .left(relative(ratio(m.first)))
                    .w(relative(ratio(m.out + 1 - m.first)))
                    .bg(rgba(0x276be78c))
                    .border_b_2()
                    .border_color(rgb(0x739eff)),
            );
        if asset.kind != MediaKind::Audio {
            if let Some(peaks) = e.waves.get(&m.id) {
                scrub = scrub.child(
                    div()
                        .absolute()
                        .inset_0()
                        .size_full()
                        .child(super::waveform::strip(peaks, 0, asset.duration, 0x82ebdc)),
                );
            }
        }
        let scrub = scrub
            .child(
                div()
                    .absolute()
                    .left(relative(ratio(m.frame)))
                    .h_full()
                    .w(px(3.))
                    .bg(rgb(0xff5577)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, event: &MouseDownEvent, _, cx| {
                    s.editor.stop_playback();
                    if let Some(m) = &mut s.editor.monitor {
                        m.dragging = true;
                        m.position(event.position);
                        cx.notify()
                    }
                }),
            );
        let header = view::row()
            .gap_2()
            .child(super::design::heading("monitor", "Source"))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_color(rgb(0xb6c9ea))
                    .child(name),
            )
            .child(
                self.tool(cx, "audio", "", false, e.audio_enabled)
                    .child(super::design::symbol(
                        if e.audio_enabled { "audio" } else { "muted" },
                        16.,
                        0xe1eaff,
                    )),
            )
            .child(self.tool(cx, "cancel", "Close", false, false));
        let mut bar = view::row()
            .w_full()
            .flex_wrap()
            .gap_2()
            .justify_center()
            .child(div().text_color(rgb(0x8dcaff)).child(tc(m.frame)));
        for id in ["first", "prev", "play", "next", "last"] {
            let icon = if id == "play" && e.is_playing() {
                "pause"
            } else {
                id
            };
            bar = bar.child(
                self.tool(cx, id, "", id == "play", false)
                    .child(super::design::symbol(icon, 15., 0xe1eaff)),
            );
        }
        bar = bar
            .child(self.tool(cx, "mark-in", "In", false, m.first > 0))
            .child(self.tool(cx, "mark-out", "Out", false, m.out < m.last))
            .child(self.tool(cx, "clear-range", "Clear", false, false))
            .child(self.tool(cx, "play-range", "Play range", false, false));
        let z = e.p.track(m.target);
        let label = if z.name.is_empty() {
            format!("Track {}", i64::from(m.target) + 1)
        } else {
            z.name
        };
        let label: String = label.chars().take(if small { 12 } else { 20 }).collect();
        let actions = view::row()
            .flex_wrap()
            .justify_center()
            .gap_2()
            .child(self.tool(
                cx,
                "target",
                format!(
                    "Target · {}{}  ↻",
                    label,
                    if z.locked { " (locked)" } else { "" }
                ),
                false,
                true,
            ))
            .when(asset.kind == MediaKind::Video && asset.has_audio, |row| {
                let label = match m.streams {
                    crate::Streams::All => "Video + audio",
                    crate::Streams::Video => "Video only",
                    crate::Streams::Audio => "Audio only",
                };
                row.child(self.tool(
                    cx,
                    "source-streams",
                    format!("{label}  ↻"),
                    false,
                    m.streams != crate::Streams::All,
                ))
            })
            .child(self.tool(cx, "insert", "Insert", false, false))
            .child(self.tool(cx, "overwrite", "Overwrite", false, false))
            .child(self.tool(cx, "insert-source", "New track", true, false));
        let status = div()
            .truncate()
            .text_size(px(12.))
            .text_color(rgb(0xb0c7ed))
            .child(if e.status == "Ready" {
                format!(
                    "Program  {}    ·    {} fps",
                    tc(e.frame),
                    e.p.fps.num as f64 / e.p.fps.den as f64
                )
            } else {
                e.status.clone()
            });
        let details = view::row()
            .justify_between()
            .text_color(rgb(0x9ec1ea))
            .child(format!("In  {}", tc(m.first)))
            .child(format!("{} frames", m.out + 1 - m.first))
            .child(format!("Out  {}", tc(m.out)));
        view::panel()
            .my(px(if small { 8. } else { 20. }))
            .p_3()
            .gap_3()
            .flex_1()
            .min_h_0()
            .child(header)
            .child(preview)
            .child(details)
            .child(scrub)
            .child(bar)
            .child(actions)
            .child(status)
    }
}
