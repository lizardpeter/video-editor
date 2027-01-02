//! Source monitor. Marks are local to a take and independent of program in/out.
use super::{
    source_frame,
    view::{self, Texture, Wake, Workspace},
    widgets, Editor, MediaKind, Receiver,
};
use gpui::{prelude::*, *};
use std::sync::mpsc;

type Pending = (u64, Receiver<Result<image::RgbaImage, String>>);
pub(super) struct Monitor {
    pub id: String,
    frame: u64,
    last: u64,
    first: u64,
    out: u64,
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
        self.monitor = Some(Monitor {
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
    pub(super) fn monitor_action(&mut self, cmd: &str) {
        let Some(m) = self.monitor.as_mut() else {
            return;
        };
        match cmd {
            "cancel" => self.monitor = None,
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
            "insert-source" => {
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
                self.insert_source(id, start, end - start);
                if self.revision != rev {
                    self.monitor = None;
                }
            }
            _ => {}
        }
    }
    fn update_source(&mut self, ctx: &Wake) {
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
                if *f == tick {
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
            source_frame(
                ctx,
                self,
                &m.id,
                false,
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
        let e=&self.editor;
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
            .child(self.tool(cx, "cancel", "Close", false, false));
        let mut bar = view::row()
            .w_full()
            .flex_wrap()
            .gap_2()
            .justify_center()
            .child(div().text_color(rgb(0x8dcaff)).child(tc(m.frame)));
        for id in ["first", "prev", "next", "last"] {
            bar = bar.child(
                self.tool(cx, id, "", false, false)
                    .child(super::design::symbol(id, 15., 0xe1eaff)),
            );
        }
        bar = bar
            .child(self.tool(cx, "mark-in", "In", false, m.first > 0))
            .child(self.tool(cx, "mark-out", "Out", false, m.out < m.last))
            .child(self.tool(cx, "clear-range", "Clear", false, false))
            .child(self.tool(cx, "insert-source", "Add selection", true, false));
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
    }
}
