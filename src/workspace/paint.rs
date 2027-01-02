//! Source-space painting. Only the source decoder differs across platforms.
use super::{mpsc, source_frame, view, Clip, Editor, Receiver, Texture, Wake};
use crate::roto::{self, Matte};
use editor_interface::Action;

pub(super) struct Studio {
    clip: String,
    start: i64,
    end: i64,
    span: i64,
    source: Receiver<Result<image::RgbaImage, String>>,
    canvas: Option<Canvas>,
    matte: Option<Matte>,
    error: Option<String>,
    whole: bool,
    copy: bool,
    radius: f32,
    soft: f32,
    erase: bool,
    last: Option<[f32; 2]>,
}
struct Canvas {
    original: image::RgbaImage,
    tex: Option<Texture>,
    alpha: Vec<u8>,
    history: Vec<Vec<u8>>,
}
impl Canvas {
    fn refresh(&mut self, ctx: &Wake) {
        let mut img = self.original.clone();
        for (px, &a) in img.pixels_mut().zip(&self.alpha) {
            if a != 0 {
                let t = a as u32 * 48 / 100;
                let mix = |v: u8, b: u32| ((v as u32 * (255 - t) + b * t + 127) / 255) as u8;
                *px = image::Rgba([mix(px[0], 26), mix(px[1], 225), mix(px[2], 255), 255]);
            }
        }
        self.tex = Some(view::texture(img, ctx));
    }
    fn checkpoint(&mut self) {
        if self.history.len() >= 24 {
            self.history.remove(0);
        }
        self.history.push(self.alpha.clone());
    }
}
impl Studio {
    fn setup(&mut self, ctx: &Wake, img: image::RgbaImage) -> anyhow::Result<()> {
        let (w, h) = img.dimensions();
        let scale = 1f64.min(1024. / w.max(h) as f64);
        let m = self.matte.get_or_insert_with(|| Matte {
            width: ((w as f64 * scale).round() as u32).max(1),
            height: ((h as f64 * scale).round() as u32).max(1),
            invert: false,
            passthrough: !self.copy,
            frames: vec![],
        });
        let (w, h) = (m.width, m.height);

        let n = (w * h) as usize;
        let alpha = if let Some(key) = m
            .frames
            .iter()
            .find(|f| f.start <= self.start && self.start < f.end)
        {
            roto::decode(&key.alpha, n)?
        } else {
            vec![0; n]
        };
        let img = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
        let original = img;
        let tex = None;
        let mut canvas = Canvas {
            original,
            tex,
            alpha,
            history: vec![],
        };
        canvas.refresh(ctx);
        self.radius = (w.min(h) as f32 * 0.036).max(2.);
        self.canvas = Some(canvas);
        Ok(())
    }
}
impl Editor {
    pub(super) fn open_paint(&mut self, ctx: &Wake, c: &Clip) {
        self.stop_playback();
        let tick = self.p.fps.frame_tick(self.frame).unwrap_or(-1);
        if tick < c.start || tick >= c.start + c.duration {
            self.status = "Move the playhead inside the selected clip".into();
            return;
        }
        let start = c.visual_tick(tick - c.start);
        let span = c.source_in + c.duration;
        let t = self
            .p
            .fps
            .frame_tick(self.frame + 1)
            .unwrap_or(c.start + c.duration)
            - c.start;
        let end = if t >= c.duration {
            span
        } else {
            c.visual_tick(t).max(start + 1).min(span)
        };
        let (tx, source) = mpsc::channel();
        source_frame(ctx, self, &c.asset, false, start, tx);
        self.paint = Some(Studio {
            clip: c.id.clone(),
            start,
            end,
            span,
            source,
            canvas: None,
            matte: c.roto.clone(),
            error: None,
            whole: false,
            copy: c.roto.is_none(),
            radius: 12.,
            soft: 0.2,
            erase: false,
            last: None,
        });
    }

    pub(super) fn mask_action(&mut self, cmd: &str, ctx: &Wake) {
        let Some(mut s) = self.paint.take() else {
            return;
        };
        if cmd == "cancel" {
            return;
        }
        if let Some(c) = &mut s.canvas {
            match cmd {
                "paint" => s.erase = false,
                "erase" => s.erase = true,
                "whole" => s.whole = !s.whole,
                "copy" => s.copy = !s.copy,
                "smaller" => s.radius = (s.radius / 1.3).max(1.),
                "larger" => s.radius = (s.radius * 1.3).min(512.),
                "soft" => s.soft = (s.soft + 0.1).min(1.),
                "hard" => s.soft = (s.soft - 0.1).max(0.),
                "undo" => {
                    if let Some(a) = c.history.pop() {
                        c.alpha = a;
                        c.refresh(ctx)
                    }
                }
                "clear" | "fill" => {
                    c.checkpoint();
                    c.alpha.fill(if cmd == "clear" { 0 } else { 255 });
                    c.refresh(ctx)
                }
                _ => {}
            }
        }
        let apply = cmd == "apply" && s.canvas.is_some();
        if apply {
            let c = self.p.clips.iter().find(|c| c.id == s.clip).unwrap();
            let (start, end) = if s.whole {
                (c.source_in, s.span)
            } else {
                (s.start, s.end)
            };
            let m = s.matte.as_ref().unwrap();
            match m.paint_interval(start, end, &s.canvas.as_ref().unwrap().alpha) {
                Ok(mut matte) => {
                    if s.copy {
                        matte.passthrough = false;
                    } else if c.roto.is_none() {
                        matte.passthrough = true;
                    }
                    let rev = self.revision;
                    self.action(
                        &s.clip,
                        Action::Mask {
                            new_id: s.copy.then(|| self.unique("foreground")),
                            matte,
                        },
                    );
                    if self.revision != rev {
                        return;
                    }
                    s.error = Some(self.status.clone());
                }
                Err(e) => s.error = Some(e.to_string()),
            }
        }
        self.paint = Some(s);
    }

    pub(super) fn end_stroke(&mut self) {
        if let Some(s) = self.paint.as_mut() {
            s.last = None
        }
    }
}
use super::view::{column, row, Workspace};
use gpui::{prelude::*, *};
impl Workspace {
    pub(super) fn stroke(&mut self, p: Point<Pixels>) {
        let Some(s) = self.editor.paint.as_mut() else {
            return;
        };
        let Some(c) = s.canvas.as_mut() else { return };
        let b = self.mask_bounds.get();
        let (w, h) = c.original.dimensions();
        let bw = f32::from(b.size.width);
        let bh = f32::from(b.size.height);
        let k = (bw / w as f32).min(bh / h as f32);
        if k <= 0. {
            return;
        }
        let d = p - b.origin;
        let x = (f32::from(d.x) - (bw - w as f32 * k) * 0.5) / k;
        let y = (f32::from(d.y) - (bh - h as f32 * k) * 0.5) / k;
        if x < 0. || y < 0. || x >= w as f32 || y >= h as f32 {
            s.last = None;
            return;
        }
        if s.last.is_none() {
            c.checkpoint()
        }
        let next = [x, y];
        if s.last != Some(next) {
            roto::stroke(
                &mut c.alpha,
                w as usize,
                s.last.unwrap_or(next),
                next,
                s.radius,
                s.soft,
                s.erase,
            );
            c.refresh(&self.wake);
        }
        s.last = Some(next);
    }
    pub(super) fn mask_view(&mut self, cx: &mut Context<Self>) -> Div {
        let s = self.editor.paint.as_mut().unwrap();
        if s.canvas.is_none() && s.error.is_none() {
            match s.source.try_recv() {
                Ok(Ok(img)) => {
                    if let Err(e) = s.setup(&self.wake, img) {
                        s.error = Some(e.to_string())
                    }
                }
                Ok(Err(e)) => s.error = Some(e),
                Err(mpsc::TryRecvError::Disconnected) => {
                    s.error = Some("Source decoder unavailable".into())
                }
                _ => (),
            }
        }
        let s = self.editor.paint.as_ref().unwrap();
        let bar = row()
            .h(px(57.))
            .gap_2()
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Paint mask"),
            )
            .child(
                div()
                    .flex_1()
                    .child(format!("{}   ·   Frame {}", s.clip, self.editor.frame)),
            )
            .child(self.tool(cx, "cancel", "Cancel", false, false))
            .child(self.tool(cx, "apply", "Apply mask", true, false));
        let tools = row()
            .h(px(48.))
            .gap_1()
            .child(self.tool(cx, "paint", "Paint", false, !s.erase))
            .child(self.tool(cx, "erase", "Erase", false, s.erase))
            .child(self.tool(cx, "smaller", "−", false, false))
            .child(format!("Brush {:.0}", s.radius))
            .child(self.tool(cx, "larger", "+", false, false))
            .child(self.tool(cx, "hard", "−", false, false))
            .child(format!("Soft {:.0}%", s.soft * 100.))
            .child(self.tool(cx, "soft", "+", false, false))
            .child(self.tool(cx, "undo", "Undo stroke", false, false))
            .child(self.tool(cx, "clear", "Clear", false, false))
            .child(self.tool(cx, "fill", "Fill", false, false))
            .child(div().flex_1())
            .child(self.tool(
                cx,
                "whole",
                if s.whole { "Entire clip" } else { "This frame" },
                false,
                s.whole,
            ))
            .child(self.tool(cx, "copy", "New foreground", false, s.copy));
        let bounds = self.mask_bounds.clone();
        let mut area = column()
            .flex_1()
            .min_h_0()
            .relative()
            .bg(rgb(0x03060c))
            .items_center()
            .justify_center()
            .cursor_crosshair()
            .child(
                canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
                    .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    s.painting = true;
                    s.stroke(e.position);
                    cx.notify()
                }),
            );
        if let Some(tex) = s.canvas.as_ref().and_then(|c| c.tex.as_ref()) {
            area = area.child(
                img(tex.image())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
        } else {
            area = area.child(s.error.clone().unwrap_or("Opening source frame…".into()))
        }
        column()
            .size_full()
            .child(bar)
            .child(tools)
            .child(area)
            .child(
                div().h(px(32.)).child(
                    s.error
                        .clone()
                        .unwrap_or("Cyan shows the selected area in the source frame".into()),
                ),
            )
    }
}
