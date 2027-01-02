//! Timeline input and drawing use the same scroll-relative bounds.
use super::view::{panel, row, Workspace};
use crate::{
    timeline::{DragKind, DragPreview},
    MediaKind, TICKS_PER_SECOND,
};
use gpui::{prelude::*, *};
const GUTTER: f32 = 96.;
const RULER: f32 = 27.;
const TRACK: f32 = 46.;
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
        self.editor.frame =
            (((x - GUTTER) / width).clamp(0., 1.) * self.max() as f32).round() as u64;
    }
    fn press(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.controls.focus = None;
        let b = self.track_bounds.get();
        let local = e.position - b.origin;
        let x = f32::from(local.x);
        let y = f32::from(local.y);
        let width = (f32::from(b.size.width) - GUTTER).max(1.);
        if x < GUTTER || self.editor.exporting {
            return;
        }
        self.editor.stop_playback();
        let track = self.tracks().get(((y - RULER) / TRACK) as usize).copied();
        let duration = self.editor.p.duration;
        let edge = |t: i64| GUTTER + (t as f64 * width as f64 / duration as f64) as f32;
        let hit = self.editor.p.clips.iter().rev().find(|c| {
            y >= RULER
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
        let width = (f32::from(b.size.width) - GUTTER).max(1.);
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
            || y >= RULER
                && self
                    .tracks()
                    .get(((y - RULER) / TRACK) as usize)
                    .is_some_and(|t| *t != c.track)
        {
            let track = if d.kind == DragKind::Move {
                self.tracks()
                    .get(((y - RULER) / TRACK) as usize)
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
            if let Some(p) = d.preview {
                self.editor.edit(&[p.edit]);
            }
        } else {
            self.drag = Some(d)
        }
    }
    pub fn timeline(&self, cx: &mut Context<Self>, available: f32) -> Div {
        let e = &self.editor;
        let tracks = self.tracks();
        let width = (available * e.timeline_zoom - GUTTER).max(1.);
        let x = |tick: i64| GUTTER + (tick as f64 / e.p.duration as f64 * width as f64) as f32;
        let mut bar = row()
            .h(px(48.))
            .flex_none()
            .gap(px(6.))
            .child(super::design::heading("timeline", "Timeline").mr_2());
        for (id, t) in [
            ("split", "Split"),
            ("duplicate", "Duplicate"),
            ("delete", "Delete"),
            ("snap", "Snap"),
            ("out", "−"),
            ("fit", "Fit"),
            ("in", "+"),
        ] {
            if available < 680. && matches!(id, "duplicate" | "delete" | "fit") {
                continue;
            }
            if available < 410. && matches!(id, "snap") {
                continue;
            }
            bar = bar.child(
                self.tool(cx, id, t, false, id == "snap" && e.timeline_snap)
                    .h(px(26.)),
            )
        }
        if available > 855. {
            if let Some(c) =
                e.p.clips
                    .iter()
                    .find(|c| Some(&c.id) == e.selected.as_ref())
            {
                let z = e.p.track(c.track);
                bar = bar.child(
                    div()
                        .ml_2()
                        .child(format!("Track {}", i64::from(c.track) + 1)),
                );
                for (id, t, active) in [
                    ("visible", "V", z.visible),
                    ("mute", "M", z.muted),
                    ("solo", "S", z.solo),
                    ("lock", "L", z.locked),
                ] {
                    bar = bar.child(self.tool(cx, id, t, false, active).h(px(26.)));
                }
            }
        }
        bar = bar.child(div().flex_1()).when(available > 720., |d| {
            d.when(e.device_preview && available > 1010., |d| {
                d.child(div().text_color(rgb(0x61dfcc)).child("Vulkan").mr_2())
            })
            .child(div().text_color(rgb(0x91add3)).child(e.metrics.label()))
        });
        let measure = self.track_bounds.clone();
        let h = RULER + tracks.len() as f32 * TRACK;
        let mut body = div()
            .relative()
            .flex_none()
            .w(px(width + GUTTER))
            .h(px(h))
            .bg(rgb(0x0b1530))
            .child(
                canvas(move |b, _, _| measure.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
                    .size_full(),
            )
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press));
        let seconds = e.p.duration as f64 / TICKS_PER_SECOND as f64;
        let step = (seconds / (width / 83.).max(1.) as f64).ceil().max(1.);
        for i in 0..=((seconds / step * 5.) as usize).min(4000) {
            let t = i as f64 * step / 5.;
            let left = GUTTER + width * (t / seconds) as f32;
            if i % 5 == 0 {
                body = body.child(
                    div()
                        .absolute()
                        .left(px(left + 3.))
                        .top(px(1.))
                        .text_size(px(11.))
                        .text_color(rgb(0x9aacc5))
                        .child(format!("{:02}:{:02}", t as u64 / 60, t as u64 % 60)),
                );
            }
            body = body.child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(if i % 5 == 0 { 17. } else { 21. }))
                    .h(px(if i % 5 == 0 { 10. } else { 6. }))
                    .w(px(1.))
                    .bg(rgb(0x485670)),
            );
        }
        for (i, t) in tracks.iter().enumerate() {
            let y = RULER + i as f32 * TRACK;
            body = body.child(
                row()
                    .absolute()
                    .left_0()
                    .top(px(y))
                    .w_full()
                    .h(px(TRACK - 1.))
                    .bg(rgb(if i % 2 == 0 { 0x12213e } else { 0x152746 }))
                    .child(
                        div()
                            .w(px(GUTTER))
                            .px_2()
                            .text_color(rgb(0xadbed7))
                            .text_size(px(12.))
                            .child(format!("Track {}", i64::from(*t) + 1)),
                    ),
            );
        }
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
            let (bg, line) = match a.kind {
                MediaKind::Audio => (0x11544e, 0x26cfba),
                _ if c.roto.is_some() => (0x533e85, 0xc59aff),
                MediaKind::Video => (0x1b447d, 0x55abff),
                _ if a.generator.as_ref().is_some_and(|g| g.title.is_some()) => {
                    (0x4d3894, 0xb298ff)
                }
                _ if a.generator.is_some() => (0x184768, 0x49d7f5),
                _ => (0x433980, 0x9185ff),
            };
            let y = RULER + tracks.iter().position(|k| *k == t).unwrap_or(0) as f32 * TRACK + 2.;
            let len = (x(start + dur) - x(start) - 1.).max(1.);
            let mut clip = div()
                .absolute()
                .overflow_hidden()
                .left(px(x(start)))
                .top(px(y))
                .h(px(TRACK - 5.))
                .w(px(len))
                .rounded(px(5.))
                .bg(super::design::wash(bg + 0x10101c, bg))
                .cursor_pointer()
                .child(div().w_full().h(px(3.)).bg(rgb(line)))
                .when(on, |d| d.border_2().border_color(rgb(0xffcf74)));
            if len > 27. {
                clip = clip.child(
                    div().truncate().px_2().pt_1().text_size(px(12.)).child(
                        a.path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                    ),
                )
            }
            body = body.child(clip);
        }
        if let Some(r) = e.p.timeline_range {
            body = body.child(
                div()
                    .absolute()
                    .top(px(23.))
                    .left(px(x(r.start)))
                    .w(px(x(r.end) - x(r.start)))
                    .h(px(3.))
                    .bg(rgb(0x68cdf9)),
            )
        }
        if e.p.clips.is_empty() {
            body = body.child(
                div()
                    .absolute()
                    .left(px(GUTTER + 16.))
                    .top(px(RULER + 13.))
                    .text_color(rgb(0x859ec8))
                    .child("Add a source from the media pool"),
            );
        }
        for m in &e.p.markers {
            body = body.child(
                div()
                    .absolute()
                    .left(px(x(m.tick)))
                    .top(px(17.))
                    .size(px(8.))
                    .bg(rgb(0xfbc764))
                    .rounded_full(),
            );
        }
        let play = x(e.p.fps.frame_tick(e.frame).unwrap_or(0));
        body = body
            .child(
                div()
                    .absolute()
                    .left(px(play))
                    .top_0()
                    .h_full()
                    .w(px(2.))
                    .bg(rgb(0xff517b)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(play - 4.))
                    .top_0()
                    .w(px(10.))
                    .h(px(12.))
                    .bg(rgb(0xff517b))
                    .rounded_sm(),
            );
        panel()
            .flex_none()
            .h(px(self.bottom))
            .px(px(10.))
            .pb_2()
            .child(bar)
            .child(
                div()
                    .id("tracks")
                    .flex_1()
                    .min_h_0()
                    .overflow_scroll()
                    .child(body),
            )
    }
}
