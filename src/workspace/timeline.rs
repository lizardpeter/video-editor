//! Timeline input and drawing use the same scroll-relative bounds.
use super::view::{panel, row, Workspace};
use crate::{
    timeline::{DragKind, DragPreview},
    MediaKind, TICKS_PER_SECOND,
};
use gpui::{prelude::*, *};
fn gutter(width: f32) -> f32 {
    if width < 720. {
        102.
    } else {
        166.
    }
}
impl super::Editor {
    fn head_ratio(&self) -> f32 {
        self.p.fps.frame_tick(self.frame).unwrap_or(0) as f32 / self.p.duration as f32
    }
    pub(super) fn set_zoom(&mut self, zoom: f32) {
        let anchor = self.head_ratio();
        let screen = ((anchor - self.timeline_pan) * self.timeline_zoom).clamp(0., 1.);
        self.timeline_zoom = zoom.clamp(1., 128.);
        self.timeline_pan =
            (anchor - screen / self.timeline_zoom).clamp(0., 1. - 1. / self.timeline_zoom);
    }
    fn follow_head(&mut self) {
        if self.last_head != self.frame {
            let head = self.head_ratio();
            let frac = (head - self.timeline_pan) * self.timeline_zoom;
            if !(0.0..=1.0).contains(&frac) {
                self.timeline_pan =
                    (head - 0.20 / self.timeline_zoom).clamp(0., 1. - 1. / self.timeline_zoom);
            }
            self.last_head = self.frame;
        }
    }
    fn toggle_track(&mut self, track: i32, cmd: &str) {
        if self.exporting {
            return;
        }
        let mut z = self.p.track(track);
        match cmd {
            "V" => z.visible = !z.visible,
            "M" => z.muted = !z.muted,
            "S" => z.solo = !z.solo,
            "L" => z.locked = !z.locked,
            _ => return,
        }
        self.edit(&[super::Edit::SetTrack { track, settings: z }]);
    }
}
const RULER: f32 = 27.;
const TRACK: f32 = 52.;
pub(super) struct Drag {
    clip: String,
    kind: DragKind,
    origin: f32,
    preview: Option<DragPreview>,
}
impl Workspace {
    fn tracks(&self) -> Vec<i32> {
        let p = &self.editor.p;
        let mut t: Vec<_> = p
            .tracks
            .keys()
            .copied()
            .chain(p.clips.iter().map(|c| c.track))
            .collect();
        t.sort_unstable_by(|a, b| b.cmp(a));
        t.dedup();
        if t.is_empty() {
            t.push(0)
        }
        t
    }
    fn seek(&mut self, x: f32, width: f32) {
        self.editor.stop_playback();
        let fraction = (self.editor.timeline_pan + (x - gutter(self.width)) / width).clamp(0., 1.);
        let p = &self.editor.p;
        let total =
            p.duration as f64 * p.fps.num as f64 / (TICKS_PER_SECOND as f64 * p.fps.den as f64);
        self.editor.frame = ((fraction as f64 * total).round() as u64).min(self.max());
    }
    fn scroll_timeline(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(38.));
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        let w = (f32::from(self.track_bounds.get().size.width) - gutter(self.width)).max(1.);
        let e = &mut self.editor;
        if event.modifiers.control || event.modifiers.platform {
            e.set_zoom(e.timeline_zoom * 2f32.powf(dy / 180.));
        } else if event.modifiers.shift || dx.abs() > dy.abs() {
            let d = if dx.abs() > dy.abs() { dx } else { dy };
            e.timeline_pan =
                (e.timeline_pan - d / (w * e.timeline_zoom)).clamp(0., 1. - 1. / e.timeline_zoom);
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }
    fn ruler_press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.editor.exporting {
            return;
        }
        let b = self.track_bounds.get();
        let x = f32::from(event.position.x - b.origin.x);
        let g = gutter(self.width);
        if x >= g {
            self.controls.focus = None;
            self.ruler = true;
            self.seek(
                x,
                (f32::from(b.size.width) - g).max(1.) * self.editor.timeline_zoom,
            );
            cx.notify();
        }
    }
    fn press(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.controls.focus = None;
        let b = self.track_bounds.get();
        let local = e.position - b.origin;
        let x = f32::from(local.x);
        let y = f32::from(local.y);
        let g = gutter(self.width);
        let width = (f32::from(b.size.width) - g).max(1.) * self.editor.timeline_zoom;
        if x < g || self.editor.exporting {
            return;
        }
        self.editor.stop_playback();
        let track = self.tracks().get((y / TRACK) as usize).copied();
        let duration = self.editor.p.duration;
        let edge = |t: i64| {
            g + (t as f64 / duration as f64 - self.editor.timeline_pan as f64) as f32 * width
        };
        let hit = self.editor.p.clips.iter().rev().find(|c| {
            y >= 0.
                && Some(c.track) == track
                && x >= edge(c.start)
                && x <= edge(c.start + c.duration)
        });
        if let Some(c) = hit {
            let l = edge(c.start);
            let r = edge(c.start + c.duration);
            let size = ((r - l) / 3.).min(7.);
            self.editor.selected = Some(c.id.clone());
            self.editor.inspector_tab = 0;
            if !self.editor.p.track_locked(c.track) {
                self.drag = Some(Drag {
                    clip: c.id.clone(),
                    kind: if x - l < size {
                        DragKind::TrimStart
                    } else if r - x < size {
                        DragKind::TrimEnd
                    } else {
                        DragKind::Move
                    },
                    origin: x,
                    preview: None,
                });
            }
        } else {
            self.ruler = true;
            self.seek(x, width);
        }
        cx.notify();
    }
    pub fn move_clip(&mut self, p: Point<Pixels>, shift: bool, end: bool) {
        let b = self.track_bounds.get();
        let local = p - b.origin;
        let x = f32::from(local.x);
        let y = f32::from(local.y);
        let width =
            (f32::from(b.size.width) - gutter(self.width)).max(1.) * self.editor.timeline_zoom;
        if self.ruler {
            self.seek(x, width);
            self.ruler = !end;
            return;
        }
        let Some(mut d) = self.drag.take() else {
            return;
        };
        let Some(c) = self.editor.p.clips.iter().find(|c| c.id == d.clip) else {
            return;
        };
        let unit = self.editor.p.duration as f64 / width as f64;
        if (x - d.origin).abs() > 2.
            || d.preview.is_some()
            || y >= 0.
                && self
                    .tracks()
                    .get((y / TRACK) as usize)
                    .is_some_and(|t| *t != c.track)
        {
            let track = if d.kind == DragKind::Move && y >= 0. {
                self.tracks()
                    .get((y / TRACK) as usize)
                    .copied()
                    .unwrap_or(c.track)
            } else {
                c.track
            };
            let base = c.start
                + if d.kind == DragKind::TrimEnd {
                    c.duration
                } else {
                    0
                };
            let tick = base.saturating_add(((x - d.origin) as f64 * unit).round() as i64);
            let head = self
                .editor
                .p
                .fps
                .frame_tick(self.editor.frame)
                .unwrap_or_default();
            match crate::timeline::drag(
                &self.editor.p,
                &d.clip,
                d.kind,
                tick,
                track,
                (8. * unit).round() as i64,
                head,
                self.editor.timeline_snap && !shift,
            ) {
                Ok(v) => d.preview = Some(v),
                Err(err) => {
                    d.preview = None;
                    self.editor.status = err.to_string()
                }
            }
        }
        if end {
            if let Some(p) = d
                .preview
                .filter(|p| p.start != c.start || p.duration != c.duration || p.track != c.track)
            {
                self.editor.edit(&[p.edit]);
            }
        } else {
            self.drag = Some(d)
        }
    }
    pub fn timeline(&mut self, cx: &mut Context<Self>, available: f32) -> Div {
        self.editor.follow_head();
        let e = &self.editor;
        let tracks = self.tracks();
        let g = gutter(self.width);
        let lane = (available - g).max(1.);
        let zoom = e.timeline_zoom;
        let width = lane * zoom;
        let pan = e.timeline_pan;
        let x = |tick: i64| g + (tick as f64 / e.p.duration as f64 - pan as f64) as f32 * width;
        let mut bar = row()
            .h(px(46.))
            .flex_none()
            .gap(px(5.))
            .child(super::design::heading("timeline", "Timeline").mr_1());
        for (id, label, min) in [
            ("split", "Split", 0.),
            ("duplicate", "Duplicate", 995.),
            ("delete", "Delete", 1130.),
            ("ripple", "Ripple", 750.),
            ("snap", "Snap", 410.),
            ("marker", "Marker", 505.),
            ("mark-in", "In", 630.),
            ("mark-out", "Out", 630.),
            ("clear-range", "Clear", 810.),
            ("out", "−", 0.),
            ("fit", "Fit", 405.),
            ("in", "+", 0.),
        ] {
            if available < min || id == "clear-range" && e.p.timeline_range.is_none() {
                continue;
            }
            let selected = id == "snap" && e.timeline_snap
                || matches!(id, "mark-in" | "mark-out") && e.p.timeline_range.is_some();
            bar = bar.child(self.tool(cx, id, label, false, selected).h(px(27.)).px_2());
        }
        if available >= 1180. {
            let label = match e.trim_mode {
                crate::assembly::Trim::Slip => "Slip",
                crate::assembly::Trim::Roll => "Roll",
                crate::assembly::Trim::Slide => "Slide",
            };
            bar = bar
                .child(div().w(px(1.)).h(px(18.)).mx_1().bg(rgb(0x39507b)))
                .child(
                    self.tool(cx, "trim-mode", label, false, true)
                        .h(px(27.))
                        .px_2(),
                )
                .child(
                    self.tool(cx, "trim-left", "−1", false, false)
                        .h(px(27.))
                        .px_2(),
                )
                .child(
                    self.tool(cx, "trim-right", "+1", false, false)
                        .h(px(27.))
                        .px_2(),
                );
        }
        bar = bar.child(div().flex_1());
        if available > 900. {
            if e.cached && available > 1220. {
                bar = bar.child(div().text_color(rgb(0x61dfcc)).child("Cached").mr_2());
            } else if e.device_preview && available > 1090. {
                bar = bar.child(div().text_color(rgb(0x61dfcc)).child("Vulkan").mr_2());
            }
            bar = bar.child(div().text_color(rgb(0x91add3)).child(e.metrics.label()));
        }
        let mut ruler = div()
            .relative()
            .w_full()
            .flex_none()
            .h(px(RULER))
            .overflow_hidden()
            .bg(rgb(0x091125))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::ruler_press))
            .on_scroll(cx.listener(Self::scroll_timeline));
        let seconds = e.p.duration as f64 / TICKS_PER_SECOND as f64;
        let target = seconds * 80. / width as f64;
        let power = 10f64.powf(target.log10().floor());
        let step = [1., 2., 5., 10.]
            .into_iter()
            .map(|k| k * power)
            .find(|k| *k >= target)
            .unwrap_or(power * 10.);
        let first = (pan as f64 * seconds * 5. / step).floor() as u64;
        let last = ((pan as f64 + 1. / zoom as f64) * seconds * 5. / step).ceil() as u64;
        for i in first..=last {
            let time = i as f64 * step / 5.;
            let left = x((time * TICKS_PER_SECOND as f64).round() as i64);
            if left < g || left > available {
                continue;
            }
            if i % 5 == 0 {
                let text = if step >= 1. {
                    format!("{:02}:{:02}", time as u64 / 60, time as u64 % 60)
                } else {
                    super::widgets::timecode(
                        (time * e.p.fps.num as f64 / e.p.fps.den as f64).round() as u64,
                        e.p.fps,
                    )
                };
                ruler = ruler.child(
                    div()
                        .absolute()
                        .left(px(left + 3.))
                        .top(px(1.))
                        .text_size(px(11.))
                        .text_color(rgb(0xa7b9d6))
                        .child(text),
                );
            }
            ruler = ruler.child(
                div()
                    .absolute()
                    .left(px(left))
                    .bottom_0()
                    .h(px(if i % 5 == 0 { 10. } else { 5. }))
                    .w(px(1.))
                    .bg(rgb(0x51627f)),
            );
        }
        if let Some(range) = e.p.timeline_range {
            let a = x(range.start).max(g);
            let b = x(range.end).min(available);
            if b > a {
                ruler = ruler.child(
                    div()
                        .absolute()
                        .left(px(a))
                        .w(px(b - a))
                        .h_full()
                        .bg(rgba(0x67bcff30))
                        .border_b_2()
                        .border_color(rgb(0x60dbff)),
                );
            }
        }
        for m in &e.p.markers {
            let left = x(m.tick);
            if left >= g && left <= available {
                ruler = ruler.child(
                    div()
                        .absolute()
                        .left(px(left - 4.))
                        .bottom_0()
                        .size(px(9.))
                        .bg(rgb(if m.kind == crate::rhythm::CueKind::Manual {
                            0xffc557
                        } else {
                            0x67efd5
                        }))
                        .rounded_sm(),
                );
            }
        }
        let measure = self.track_bounds.clone();
        let mut body = div()
            .relative()
            .flex_none()
            .w_full()
            .overflow_hidden()
            .h(px(tracks.len() as f32 * TRACK))
            .bg(rgb(0x0b1530))
            .child(
                canvas(move |b, _, _| measure.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
                    .size_full(),
            )
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_scroll(cx.listener(Self::scroll_timeline));
        let active =
            e.p.clips
                .iter()
                .find(|c| Some(&c.id) == e.selected.as_ref())
                .map(|c| c.track);
        for (i, &t) in tracks.iter().enumerate() {
            let y = i as f32 * TRACK;
            let settings = e.p.track(t);
            let name = if settings.name.is_empty() {
                format!("Track {}", i64::from(t) + 1)
            } else {
                settings.name.clone()
            };
            let mut controls = row().gap(px(3.));
            for (label, on) in [
                ("V", settings.visible),
                ("M", settings.muted),
                ("S", settings.solo),
                ("L", settings.locked),
            ] {
                let bg = match (label, on) {
                    (_, false) => 0x202f4b,
                    ("V", true) => 0x2355aa,
                    ("M", true) => 0xb63f5b,
                    ("S", true) => 0xaf6b16,
                    _ => 0x7f51a0,
                };
                controls = controls.child(
                    div()
                        .id(SharedString::from(format!("track-{t}-{label}")))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .w(px(if g > 120. { 27. } else { 20. }))
                        .h(px(20.))
                        .rounded(px(5.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .bg(rgb(bg))
                        .text_color(rgb(if on { 0xffffff } else { 0xb1c0d8 }))
                        .hover(|s| s.bg(rgb(0x4676c5)))
                        .child(label)
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.controls.focus = None;
                            s.editor.toggle_track(t, label);
                            cx.notify();
                        })),
                );
            }
            let selected = Some(t) == active;
            body = body.child(
                div()
                    .absolute()
                    .top(px(y))
                    .left_0()
                    .h(px(TRACK - 1.))
                    .w_full()
                    .bg(rgb(if selected {
                        0x1b3154
                    } else if i % 2 == 0 {
                        0x101c34
                    } else {
                        0x14213b
                    }))
                    .child(
                        super::view::column()
                            .w(px(g - 1.))
                            .h_full()
                            .justify_center()
                            .gap(px(3.))
                            .px(px(if g > 120. { 10. } else { 4. }))
                            .bg(rgb(if selected { 0x23457b } else { 0x182947 }))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(name),
                            )
                            .child(controls),
                    ),
            );
        }
        let indices: std::collections::HashMap<_, _> =
            tracks.iter().enumerate().map(|(i, &t)| (t, i)).collect();
        let mut ghost = None;
        for c in &e.p.clips {
            let prev = self
                .drag
                .as_ref()
                .filter(|d| d.clip == c.id)
                .and_then(|d| d.preview.as_ref());
            let (start, dur, t) = prev.map_or((c.start, c.duration, c.track), |v| {
                (v.start, v.duration, v.track)
            });
            let a = &e.p.assets[&c.asset];
            let on = e.selected.as_ref() == Some(&c.id);
            let kind = if c.includes_video() {
                a.kind
            } else {
                MediaKind::Audio
            };
            let (bg, line) = match kind {
                MediaKind::Audio => (0x104a47, 0x38e1bf),
                _ if c.roto.is_some() => (0x533e85, 0xc59aff),
                MediaKind::Video => (0x194579, 0x63b8ff),
                _ if a.generator.as_ref().is_some_and(|g| g.title.is_some()) => {
                    (0x49368a, 0xb298ff)
                }
                _ if a.generator.is_some() => (0x184768, 0x49d7f5),
                _ => (0x433980, 0x9185ff),
            };
            let y = indices.get(&t).copied().unwrap_or(0) as f32 * TRACK + 2.;
            let left = x(start).max(g);
            let right = x(start + dur).min(available);
            if right <= left {
                continue;
            }
            let len = (right - left - 1.).max(1.);
            let muted = if kind == MediaKind::Audio {
                !e.p.track_audible(t) || c.gain == 0.
            } else {
                !e.p.track_visible(t)
            };
            let mut clip = div()
                .absolute()
                .overflow_hidden()
                .left(px(left))
                .top(px(y))
                .h(px(TRACK - 5.))
                .w(px(len))
                .rounded(px(5.))
                .bg(super::design::wash(bg + 0x10101c, bg))
                .cursor_pointer()
                .child(div().w_full().h(px(3.)).bg(rgb(line)))
                .when(muted, |d| d.opacity(0.47))
                .when(on, |d| d.border_2().border_color(rgb(0xffcf74)));
            let wave = if c.includes_audio() {
                e.waves.get(&c.asset)
            } else {
                None
            };
            if len > 28. {
                let mut title = row()
                    .gap(px(6.))
                    .px_1()
                    .h(px(if wave.is_some() { 18. } else { 39. }))
                    .overflow_hidden();
                if len > 110. && wave.is_none() && kind != MediaKind::Audio {
                    if let Some(thumbnail) = e.bin.thumbnail(&c.asset) {
                        title = title.child(
                            img(thumbnail.image())
                                .flex_none()
                                .w(px(52.))
                                .h(px(31.))
                                .object_fit(ObjectFit::Cover)
                                .rounded_sm(),
                        );
                    } else if let Some(generator) = &a.generator {
                        title = title.child(
                            div()
                                .text_size(px(15.))
                                .text_color(rgb(line))
                                .font_weight(FontWeight::BOLD)
                                .child(if generator.title.is_some() {
                                    "Tt"
                                } else {
                                    "Fx"
                                }),
                        );
                    }
                }
                if c.streams != crate::Streams::All {
                    title = title.child(
                        div()
                            .text_color(rgb(line))
                            .text_size(px(11.))
                            .child(if c.includes_video() { "V" } else { "A" }),
                    );
                }
                title = title.child(
                    div().truncate().flex_1().text_size(px(12.)).child(
                        a.path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                    ),
                );
                if len > 210. {
                    title = title.child(
                        div()
                            .text_color(rgb(0xb6c9ea))
                            .text_size(px(11.))
                            .child(format!("{:.2} s", crate::seconds(dur))),
                    );
                }
                clip = clip.child(title);
            }
            if let Some(peaks) = wave {
                let trim = if prev.is_some()
                    && self
                        .drag
                        .as_ref()
                        .is_some_and(|d| d.kind == DragKind::TrimStart)
                {
                    start - c.start
                } else {
                    0
                };
                let offset = |pos: f32| {
                    (((pos - x(start)) as f64 / width as f64 * e.p.duration as f64).round() as i64)
                        .clamp(0, dur)
                };
                let a0 = offset(left);
                clip = clip.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(2.))
                        .h(px(20.))
                        .child(super::waveform::strip(
                            peaks,
                            c.source_in + trim + a0,
                            offset(right) - a0,
                            if e.p.track_audible(t) && c.gain > 0. {
                                0x84f5d2
                            } else {
                                0x8c9bb0
                            },
                        )),
                );
            }
            if prev.is_some() {
                if on {
                    ghost = Some(clip);
                }
            } else {
                body = body.child(clip);
            }
        }
        if let Some(clip) = ghost {
            body = body.child(clip);
        }
        if e.p.clips.is_empty() {
            body = body.child(
                div()
                    .absolute()
                    .left(px(g + 16.))
                    .top(px(16.))
                    .text_size(px(12.))
                    .text_color(rgb(0x859ec8))
                    .child("Add a source from the media pool"),
            );
        }
        let head = x(e.p.fps.frame_tick(e.frame).unwrap_or(0));
        if head >= g && head <= available {
            body = body.child(
                div()
                    .absolute()
                    .left(px(head))
                    .top_0()
                    .h_full()
                    .w(px(2.))
                    .bg(rgb(0xff517b)),
            );
            ruler = ruler
                .child(
                    div()
                        .absolute()
                        .left(px(head - 4.))
                        .top_0()
                        .w(px(10.))
                        .h(px(12.))
                        .bg(rgb(0xff517b))
                        .rounded_sm(),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(head))
                        .top_0()
                        .h_full()
                        .w(px(2.))
                        .bg(rgb(0xff517b)),
                );
        }
        ruler = ruler.child(
            row()
                .absolute()
                .left_0()
                .h_full()
                .w(px(g - 2.))
                .px_2()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(0x78ccff))
                        .child(super::widgets::timecode(e.frame, e.p.fps)),
                )
                .when(g > 120., |d| {
                    d.child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(0x91add3))
                            .child(format!("{:.1}×", zoom)),
                    )
                }),
        );
        panel()
            .flex_none()
            .h(px(self.bottom))
            .px(px(10.))
            .pb_2()
            .child(bar)
            .child(ruler)
            .child(
                div()
                    .id("tracks")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}
